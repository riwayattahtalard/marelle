//! This computer's microphone and speakers, for as long as the call lasts.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{Mixer, Settings};

/// A microphone or an output, by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

/// What the threads of a call share.
pub(crate) struct Shared {
    pub settings: Mutex<Settings>,
    pub mixer: Mutex<Mixer>,
    pub muted: AtomicBool,
    pub key: AtomicBool,
    pub talking: AtomicBool,
    pub stop: AtomicBool,
    /// Why the microphone or the output isn't there, if so.
    pub trouble: [Mutex<Option<String>>; 2],
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Call {
    shared: Arc<Shared>,
    #[cfg(windows)]
    _devices: crate::call::windows::Threads,
}

impl Call {
    /// Each packet of this player's voice goes to `send`.
    pub fn start(
        settings: Settings,
        muted: bool,
        send: impl FnMut(Vec<u8>) + Send + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            settings: Mutex::new(settings),
            mixer: Mutex::default(),
            muted: AtomicBool::new(muted),
            key: AtomicBool::new(false),
            talking: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            trouble: Default::default(),
        });
        #[cfg(not(windows))]
        drop(send);
        Call {
            #[cfg(windows)]
            _devices: windows::Threads::start(&shared, send),
            shared,
        }
    }

    /// Closes the microphone and the output at once, whoever still holds this.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
        #[cfg(windows)]
        self._devices.wake();
    }

    /// A packet of somebody else's voice, as the server gives it.
    pub fn receive(&self, packet: &[u8]) {
        lock(&self.shared.mixer).receive(packet);
    }

    pub fn people(&self, volumes: BTreeMap<u8, f32>) {
        lock(&self.shared.mixer).people(volumes);
    }

    pub fn set(&self, settings: Settings) {
        *lock(&self.shared.settings) = settings;
    }

    pub fn mute(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    /// The key to talk is held, or not any more.
    pub fn key(&self, held: bool) {
        self.shared.key.store(held, Ordering::Relaxed);
    }

    pub fn talking(&self) -> bool {
        self.shared.talking.load(Ordering::Relaxed)
    }

    pub fn others_talking(&self) -> Vec<u8> {
        lock(&self.shared.mixer).talking()
    }

    /// Why the microphone isn't heard.
    pub fn microphone_trouble(&self) -> Option<String> {
        lock(&self.shared.trouble[0]).clone()
    }

    pub fn output_trouble(&self) -> Option<String> {
        lock(&self.shared.trouble[1]).clone()
    }
}

/// The microphones or the outputs of this computer. It can take a moment.
pub fn devices(microphones: bool) -> Vec<Device> {
    #[cfg(windows)]
    return windows::devices(microphones);
    #[cfg(not(windows))]
    {
        let _ = microphones;
        Vec::new()
    }
}

#[cfg(windows)]
mod windows {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    use super::{Device, Shared, lock};
    use crate::microphone::Now;
    use crate::rate::Resampler;
    use crate::{Microphone, RATE};

    /// How often the devices are looked at: the headphones are plugged in, the
    /// player chose another one.
    const LOOK_EVERY: Duration = Duration::from_secs(1);

    fn id(device: &cpal::Device) -> String {
        device.id().map(|id| id.to_string()).unwrap_or_default()
    }

    pub fn devices(microphones: bool) -> Vec<Device> {
        let host = cpal::default_host();
        let Ok(all) = host.devices() else {
            return Vec::new();
        };
        all.filter(|device| {
            if microphones {
                device.supports_input() && !device.supports_output()
            } else {
                device.supports_output()
            }
        })
        .filter_map(|device| {
            let name = device.description().ok()?.name().to_string();
            let id = id(&device);
            (!id.is_empty()).then_some(Device { id, name })
        })
        .collect()
    }

    /// The one chosen while it is there, else Windows' own.
    fn wanted(microphone: bool, chosen: Option<&str>) -> Option<cpal::Device> {
        let host = cpal::default_host();
        chosen
            .and_then(|chosen| host.devices().ok()?.find(|device| id(device) == chosen))
            .or_else(|| {
                if microphone {
                    host.default_input_device()
                } else {
                    host.default_output_device()
                }
            })
    }

    pub struct Threads {
        shared: Arc<Shared>,
        threads: Vec<JoinHandle<()>>,
    }

    impl Threads {
        pub fn start(shared: &Arc<Shared>, mut send: impl FnMut(Vec<u8>) + Send + 'static) -> Self {
            let (sound, heard) = mpsc::channel::<Vec<f32>>();
            let spawn = |name: &str, run: Box<dyn FnOnce() + Send>| {
                std::thread::Builder::new()
                    .name(name.into())
                    .spawn(run)
                    .inspect_err(|error| log::error!("[voice] {error}"))
                    .ok()
            };
            let (a, b, c) = (shared.clone(), shared.clone(), shared.clone());
            let threads = [
                spawn(
                    "voice-microphone",
                    Box::new(move || follow(&a, true, |device| listen(device, &a, sound.clone()))),
                ),
                spawn(
                    "voice-output",
                    Box::new(move || follow(&b, false, |device| play(device, &b))),
                ),
                spawn(
                    "voice-encoder",
                    Box::new(move || {
                        let mut microphone = match Microphone::new() {
                            Ok(microphone) => microphone,
                            Err(error) => {
                                log::error!("[voice] {error}");
                                *lock(&c.trouble[0]) = Some(error);
                                return;
                            }
                        };
                        while !c.stop.load(Ordering::Acquire) {
                            let sound = match heard.recv_timeout(LOOK_EVERY) {
                                Ok(sound) => sound,
                                Err(RecvTimeoutError::Timeout) => {
                                    c.talking.store(false, Ordering::Relaxed);
                                    continue;
                                }
                                Err(RecvTimeoutError::Disconnected) => break,
                            };
                            let settings = lock(&c.settings).clone();
                            let now = Now {
                                muted: c.muted.load(Ordering::Relaxed),
                                key: c.key.load(Ordering::Relaxed),
                                others: settings.speakers && !lock(&c.mixer).talking().is_empty(),
                            };
                            microphone.push(&sound, &settings, now, &mut send);
                            c.talking.store(microphone.talking(), Ordering::Relaxed);
                        }
                    }),
                ),
            ];
            Threads {
                shared: shared.clone(),
                threads: threads.into_iter().flatten().collect(),
            }
        }
    }

    impl Threads {
        pub fn wake(&self) {
            for thread in &self.threads {
                thread.thread().unpark();
            }
        }
    }

    impl Drop for Threads {
        fn drop(&mut self) {
            self.shared.stop.store(true, Ordering::Release);
            self.wake();
            // closing a device can take a moment: nobody waits for it
            self.threads.clear();
        }
    }

    struct Open {
        _stream: cpal::Stream,
        lost: Arc<AtomicBool>,
        id: String,
    }

    /// Keeps the right device open.
    fn follow(
        shared: &Shared,
        microphone: bool,
        open: impl Fn(&cpal::Device) -> Result<(cpal::Stream, Arc<AtomicBool>), String>,
    ) {
        let mut now: Option<Open> = None;
        while !shared.stop.load(Ordering::Acquire) {
            let chosen = {
                let settings = lock(&shared.settings);
                if microphone {
                    settings.input.clone()
                } else {
                    settings.output.clone()
                }
            };
            let device = wanted(microphone, chosen.as_deref());
            let same = match (&now, &device) {
                (Some(now), Some(device)) => {
                    now.id == id(device) && !now.lost.load(Ordering::Acquire)
                }
                (None, None) => true,
                _ => false,
            };
            if !same || now.is_none() {
                drop(now.take());
                let opened = device
                    .as_ref()
                    .ok_or_else(String::new)
                    .and_then(|device| Ok((open(device)?, id(device))));
                let trouble = match opened {
                    Ok(((stream, lost), id)) => {
                        now = Some(Open {
                            _stream: stream,
                            lost,
                            id,
                        });
                        None
                    }
                    Err(error) => Some(error),
                };
                let mut told = lock(&shared.trouble[usize::from(!microphone)]);
                if *told != trouble {
                    if let Some(error) = &trouble {
                        log::warn!("[voice] microphone {microphone}: {error}");
                    }
                    *told = trouble;
                }
            }
            std::thread::park_timeout(LOOK_EVERY);
        }
    }

    fn on_error(lost: &Arc<AtomicBool>) -> impl FnMut(cpal::Error) + Send + 'static {
        let lost = lost.clone();
        move |error| {
            // a missed block is only a short silence
            if error.kind() != cpal::ErrorKind::Xrun {
                log::warn!("[voice] {error}");
                lost.store(true, Ordering::Release);
            }
        }
    }

    fn listen(
        device: &cpal::Device,
        _: &Shared,
        sound: mpsc::Sender<Vec<f32>>,
    ) -> Result<(cpal::Stream, Arc<AtomicBool>), String> {
        let config = device.default_input_config().map_err(|e| e.to_string())?;
        let channels = usize::from(config.channels()).max(1);
        let mut resampler = Resampler::new(config.sample_rate(), RATE);
        let lost = Arc::new(AtomicBool::new(false));
        let mut mono = Vec::new();
        let stream = device
            .build_input_stream(
                config.config(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    mono.clear();
                    // one of a pair of microphones can be silent: the louder
                    // of the first two is enough
                    mono.extend(data.chunks_exact(channels).map(|all| {
                        all.iter()
                            .take(2)
                            .fold(0f32, |kept, s| if s.abs() > kept.abs() { *s } else { kept })
                    }));
                    let mut out = Vec::with_capacity(mono.len());
                    resampler.push(&mono, &mut out);
                    let _ = sound.send(out);
                },
                on_error(&lost),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((stream, lost))
    }

    fn play(
        device: &cpal::Device,
        shared: &Arc<Shared>,
    ) -> Result<(cpal::Stream, Arc<AtomicBool>), String> {
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let channels = usize::from(config.channels()).max(1);
        let mut resampler = Resampler::new(RATE, config.sample_rate());
        let lost = Arc::new(AtomicBool::new(false));
        let (shared, mut ours, mut theirs) = (shared.clone(), Vec::new(), Vec::new());
        let stream = device
            .build_output_stream(
                config.config(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let frames = data.len() / channels;
                    if theirs.len() < frames {
                        let volume = lock(&shared.settings).volume;
                        ours.resize(resampler.needed(frames - theirs.len()), 0.);
                        lock(&shared.mixer).fill(&mut ours, volume);
                        resampler.push(&ours, &mut theirs);
                    }
                    let count = theirs.len().min(frames);
                    for (frame, sample) in data
                        .chunks_mut(channels)
                        .zip(theirs.drain(..count).chain(std::iter::repeat(0.)))
                    {
                        // the surround speakers stay silent
                        frame.fill(0.);
                        frame.iter_mut().take(2).for_each(|s| *s = sample);
                    }
                },
                on_error(&lost),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((stream, lost))
    }
}
