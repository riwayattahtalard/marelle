//! The sound the computer plays, block by block, on a thread of its own:
//! opening an output takes a moment, which the pictures don't wait for.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::sound::{Sample, Sound, stereo};

/// How often the default output is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// Follows the default output as long as it is held.
pub struct Listener {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn start(origin: Instant, seconds: u32, sound: Arc<Mutex<Option<Sound>>>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::Builder::new()
            .name("clips-sound".into())
            .spawn(move || {
                let mut now: Option<Loopback> = None;
                while !stopped.load(Ordering::Acquire) {
                    if now.as_ref().is_none_or(Loopback::to_change) {
                        drop(now.take());
                        match Loopback::start(origin, seconds, &sound) {
                            Ok(started) => now = Some(started),
                            Err(error) => log::debug!("[clips] sound: {error}"),
                        }
                    }
                    std::thread::park_timeout(LOOK_EVERY);
                }
            })
            .inspect_err(|error| log::warn!("[clips] sound: {error}"))
            .ok();
        Listener { stop, thread }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// Recording as long as it is held.
struct Loopback {
    _stream: cpal::Stream,
    lost: Arc<AtomicBool>,
    device: String,
}

fn name(device: &cpal::Device) -> String {
    device.id().map(|id| id.to_string()).unwrap_or_default()
}

impl Loopback {
    /// What the default output plays goes in `sound`, placed from `origin`.
    fn start(
        origin: Instant,
        seconds: u32,
        sound: &Arc<Mutex<Option<Sound>>>,
    ) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no sound output")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let (rate, channels) = (config.sample_rate(), usize::from(config.channels()).max(1));
        {
            let mut kept = sound.lock().unwrap_or_else(|e| e.into_inner());
            if kept.as_ref().is_none_or(|s| s.rate() != rate) {
                *kept = Some(Sound::new(rate, seconds));
            }
        }
        let lost = Arc::new(AtomicBool::new(false));
        let (failed, sound) = (lost.clone(), sound.clone());
        let mut block: Vec<Sample> = Vec::new();
        // an output opened for input: WASAPI's loopback
        let stream = device
            .build_input_stream(
                config.config(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    block.clear();
                    block.extend(data.chunks_exact(channels).map(stereo));
                    let length = block.len() as i64 * 1_000_000 / i64::from(rate.max(1));
                    let at = origin.elapsed().as_micros() as i64 - length;
                    if let Some(sound) = sound.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        sound.push(at, &block);
                    }
                },
                move |error: cpal::Error| {
                    // a missed block is only a short silence
                    if error.kind() != cpal::ErrorKind::Xrun {
                        log::warn!("[clips] sound: {error}");
                        failed.store(true, Ordering::Release);
                    }
                },
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Loopback {
            _stream: stream,
            lost,
            device: name(&device),
        })
    }

    /// The headphones were plugged in, the speaker went away.
    fn to_change(&self) -> bool {
        self.lost.load(Ordering::Acquire)
            || cpal::default_host()
                .default_output_device()
                .is_some_and(|device| name(&device) != self.device)
    }
}
