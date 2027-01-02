//! The recording: a thread that takes the window's pictures as Windows gives
//! them, has the graphics card reduce and encode them, and keeps the last
//! seconds. The pictures stay on the graphics card until they are encoded.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use ffmpeg_next::ffi;
use hydra_capture::frame::{self, Rect};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_RATIONAL;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows::core::{Interface, factory};

use crate::cut::Mark;
use crate::loopback::Listener;
use crate::ring::{Packet, Ring};
use crate::save::{self, Format, Track};
use crate::sound::Sound;
use crate::{Error, Settings};

/// Memory a recording may take, whatever its length.
const MOST_BYTES: usize = 192 << 20;
/// A whole picture this often, in seconds.
const KEY_EVERY: u32 = 2;
/// How often the window is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// A still window sends no pictures: the last one is given again this often.
const AGAIN_AFTER: Duration = Duration::from_millis(250);

#[derive(Default)]
struct State {
    ring: Option<Ring>,
    format: Format,
    error: Option<Error>,
}

struct Shared {
    stop: AtomicBool,
    done: AtomicBool,
    pictures: AtomicU64,
    state: Mutex<State>,
    sound: Arc<Mutex<Option<Sound>>>,
    /// A picture came (or it is time to stop).
    came: Mutex<bool>,
    wake: Condvar,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn signal(&self) {
        *self.came.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_one();
    }

    fn wait(&self, at_most: Duration) {
        let came = self.came.lock().unwrap_or_else(|e| e.into_inner());
        let (mut came, _) = self
            .wake
            .wait_timeout_while(came, at_most, |came| !*came)
            .unwrap_or_else(|e| e.into_inner());
        *came = false;
    }
}

/// A window being recorded; dropping it stops.
pub struct Recorder {
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Recorder {
    /// Starts at once, and answers before the first picture: what goes wrong
    /// is in [`Recorder::error`].
    pub fn start(window: isize, settings: Settings) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            done: AtomicBool::new(false),
            pictures: AtomicU64::new(0),
            state: Mutex::default(),
            sound: Arc::default(),
            came: Mutex::new(false),
            wake: Condvar::new(),
        });
        let mine = shared.clone();
        let thread = std::thread::Builder::new()
            .name("clips".into())
            .spawn(move || {
                if let Err(error) = run(window, settings, &mine) {
                    log::warn!("[clips] {error}");
                    mine.state().error = Some(error);
                }
                mine.done.store(true, Ordering::Release);
            })?;
        Ok(Recorder {
            shared,
            thread: Some(thread),
        })
    }

    /// The window is gone, or it can't be recorded.
    pub fn is_over(&self) -> bool {
        self.shared.done.load(Ordering::Acquire)
    }

    pub fn error(&self) -> Option<Error> {
        self.shared.state().error.clone()
    }

    /// How many pictures were encoded, and the memory the last ones take.
    pub fn figures(&self) -> (u64, usize) {
        let bytes = self.shared.state().ring.as_ref().map_or(0, Ring::bytes);
        (self.shared.pictures.load(Ordering::Relaxed), bytes)
    }

    /// Writes the last seconds; the recording goes on meanwhile. The clip's
    /// length. `marks`: how long ago each thing happened, and its words.
    pub fn save(
        &self,
        path: &Path,
        title: &str,
        marks: &[(Duration, String)],
    ) -> Result<Duration, Error> {
        let (packets, format) = {
            let state = self.shared.state();
            let clip = state.ring.as_ref().map(Ring::clip).unwrap_or_default();
            (clip, state.format.clone())
        };
        let (Some(first), Some(last)) = (packets.first(), packets.last()) else {
            return Err(self.error().unwrap_or(Error::Empty));
        };
        let end = last.at + 1_000_000 / i64::from(format.fps.max(1));
        let track = self
            .shared
            .sound
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|sound| Track {
                rate: sound.rate(),
                samples: sound.read(first.at, end),
            });
        let length = Duration::from_micros((end - first.at).max(0) as u64);
        let marks: Vec<Mark> = marks
            .iter()
            .filter_map(|(ago, words)| {
                Some(Mark {
                    at: length.checked_sub(*ago)?.as_secs_f64(),
                    words: words.clone(),
                })
            })
            .collect();
        save::write(path, &format, &packets, track.as_ref(), title, &marks)?;
        Ok(length)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.signal();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

// ---- the graphics card ----------------------------------------------------

struct Card {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
}

impl Card {
    fn new() -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
        // SAFETY: plain creation; both results are checked.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
        let context: ID3D11DeviceContext = context.ok_or_else(windows::core::Error::empty)?;
        let dxgi: IDXGIDevice = device.cast()?;
        // SAFETY: the encoder uses the device from its own threads; a small
        // work given before the game's keeps the recording even.
        let winrt = unsafe {
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let _ = dxgi.SetGPUThreadPriority(5);
            CreateDirect3D11DeviceFromDXGIDevice(&dxgi)?.cast()?
        };
        Ok(Card {
            device,
            context,
            winrt,
        })
    }
}

/// Has the graphics card bring a picture to the clip's size and colours.
struct Reducer {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    maker: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
}

impl Reducer {
    fn new(card: &Card, from: (u32, u32), to: (u32, u32), fps: u32) -> windows::core::Result<Self> {
        let device: ID3D11VideoDevice = card.device.cast()?;
        let context: ID3D11VideoContext = card.context.cast()?;
        let rate = DXGI_RATIONAL {
            Numerator: fps,
            Denominator: 1,
        };
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: from.0,
            InputHeight: from.1,
            OutputFrameRate: rate,
            OutputWidth: to.0,
            OutputHeight: to.1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        };
        // Bits of D3D11_VIDEO_PROCESSOR_COLOR_SPACE: the screen's full range
        // of red, green and blue in; BT.709 (bit 2) from 16 to 235 (bit 4) out.
        let screen = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 };
        let video = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
            _bitfield: 1 << 2 | 1 << 4,
        };
        // SAFETY: descriptions that live through the calls.
        unsafe {
            let maker = device.CreateVideoProcessorEnumerator(&content)?;
            let processor = device.CreateVideoProcessor(&maker, 0)?;
            context.VideoProcessorSetStreamFrameFormat(
                &processor,
                0,
                D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            );
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            context.VideoProcessorSetStreamColorSpace(&processor, 0, &screen);
            context.VideoProcessorSetOutputColorSpace(&processor, &video);
            Ok(Reducer {
                device,
                context,
                maker,
                processor,
            })
        }
    }

    /// `part` is what to keep of the picture.
    fn reduce(
        &self,
        picture: &ID3D11Texture2D,
        part: RECT,
        to: &ID3D11Texture2D,
    ) -> windows::core::Result<()> {
        let from = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: Default::default(),
        };
        let into = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: Default::default(),
        };
        let (mut input, mut output) = (None, None);
        // SAFETY: the views are checked by `?`, and the stream's reference to
        // the input view is given back after the call.
        unsafe {
            self.device.CreateVideoProcessorInputView(
                picture,
                &self.maker,
                &from,
                Some(&mut input),
            )?;
            self.device.CreateVideoProcessorOutputView(
                to,
                &self.maker,
                &into,
                Some(&mut output),
            )?;
            let output = output.ok_or_else(windows::core::Error::empty)?;
            self.context
                .VideoProcessorSetStreamSourceRect(&self.processor, 0, true, Some(&part));
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: std::mem::ManuallyDrop::new(input),
                ..Default::default()
            };
            let done = self.context.VideoProcessorBlt(
                &self.processor,
                &output,
                0,
                std::slice::from_ref(&stream),
            );
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface);
            done
        }
    }
}

// ---- the encoder ----------------------------------------------------------

/// An FFmpeg object freed with it.
struct Owned<T>(*mut T, unsafe extern "C" fn(*mut *mut T));

impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        // SAFETY: made by the matching allocation, freed once.
        unsafe { (self.1)(&mut self.0) }
    }
}

fn check(code: i32) -> Result<i32, String> {
    if code >= 0 {
        Ok(code)
    } else {
        Err(ffmpeg_next::Error::from(code).to_string())
    }
}

/// Windows' H.264 encoder on the graphics card, fed with its own textures.
struct Encoder {
    context: Owned<ffi::AVCodecContext>,
    frames: Owned<ffi::AVBufferRef>,
    _device: Owned<ffi::AVBufferRef>,
    packet: Owned<ffi::AVPacket>,
    /// The pictures it still reads: FFmpeg would lend their textures again.
    reading: VecDeque<(i64, Owned<ffi::AVFrame>)>,
}

impl Encoder {
    fn new(card: &Card, size: (u32, u32), settings: &Settings) -> Result<Self, String> {
        ffmpeg_next::init().map_err(|e| e.to_string())?;
        // SAFETY: FFmpeg's documented order: the device, its frames, then the
        // encoder; everything is checked and freed by `Owned`.
        unsafe {
            let device = ffi::av_hwdevice_ctx_alloc(ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA);
            if device.is_null() {
                return Err("no Direct3D 11 in FFmpeg".into());
            }
            let device = Owned(device, ffi::av_buffer_unref);
            let hardware = (*((*device.0).data as *mut ffi::AVHWDeviceContext)).hwctx
                as *mut ffi::AVD3D11VADeviceContext;
            // FFmpeg releases it with the device: a reference of its own
            (*hardware).device = card.device.clone().into_raw() as *mut _;
            check(ffi::av_hwdevice_ctx_init(device.0))?;

            let frames = ffi::av_hwframe_ctx_alloc(device.0);
            if frames.is_null() {
                return Err("no frames".into());
            }
            let frames = Owned(frames, ffi::av_buffer_unref);
            let described = (*frames.0).data as *mut ffi::AVHWFramesContext;
            (*described).format = ffi::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*described).sw_format = ffi::AVPixelFormat::AV_PIX_FMT_NV12;
            (*described).width = size.0 as i32;
            (*described).height = size.1 as i32;
            (*described).initial_pool_size = 0;
            let textures = (*described).hwctx as *mut ffi::AVD3D11VAFramesContext;
            (*textures).BindFlags =
                (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            check(ffi::av_hwframe_ctx_init(frames.0))?;

            let codec = ffi::avcodec_find_encoder_by_name(c"h264_mf".as_ptr());
            if codec.is_null() {
                return Err("FFmpeg has no h264_mf".into());
            }
            let context = ffi::avcodec_alloc_context3(codec);
            if context.is_null() {
                return Err("no encoder".into());
            }
            let context = Owned(context, ffi::avcodec_free_context);
            let c = context.0;
            let bits = settings.bitrate(size.0, size.1);
            (*c).width = size.0 as i32;
            (*c).height = size.1 as i32;
            (*c).pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*c).sw_pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_NV12;
            (*c).time_base = ffi::AVRational {
                num: 1,
                den: 1_000_000,
            };
            (*c).framerate = ffi::AVRational {
                num: settings.fps as i32,
                den: 1,
            };
            (*c).bit_rate = bits;
            (*c).rc_max_rate = bits * 3 / 2;
            (*c).gop_size = (settings.fps * KEY_EVERY) as i32;
            (*c).max_b_frames = 0;
            (*c).profile = ffi::AV_PROFILE_H264_HIGH;
            (*c).color_range = ffi::AVColorRange::AVCOL_RANGE_MPEG;
            (*c).colorspace = ffi::AVColorSpace::AVCOL_SPC_BT709;
            (*c).color_primaries = ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*c).color_trc = ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            (*c).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*c).hw_frames_ctx = ffi::av_buffer_ref(frames.0);
            for (name, value) in [
                (c"hw_encoding", c"1"),
                (c"rate_control", c"pc_vbr"),
                (c"scenario", c"live_streaming"),
            ] {
                check(ffi::av_opt_set(
                    (*c).priv_data,
                    name.as_ptr(),
                    value.as_ptr(),
                    0,
                ))?;
            }
            check(ffi::avcodec_open2(c, codec, std::ptr::null_mut()))?;
            let packet = ffi::av_packet_alloc();
            if packet.is_null() {
                return Err("no packet".into());
            }
            Ok(Encoder {
                context,
                frames,
                _device: device,
                packet: Owned(packet, ffi::av_packet_free),
                reading: VecDeque::new(),
            })
        }
    }

    fn headers(&self) -> Vec<u8> {
        let c = self.context.0;
        // SAFETY: the encoder's own buffer, of the length it says.
        unsafe {
            if (*c).extradata.is_null() || (*c).extradata_size <= 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts((*c).extradata, (*c).extradata_size as usize).to_vec()
        }
    }

    /// A texture to draw the next picture in.
    fn blank(&self) -> Result<Owned<ffi::AVFrame>, String> {
        // SAFETY: a new frame, freed by `Owned`.
        unsafe {
            let frame = ffi::av_frame_alloc();
            if frame.is_null() {
                return Err("no frame".into());
            }
            let frame = Owned(frame, ffi::av_frame_free);
            check(ffi::av_hwframe_get_buffer(self.frames.0, frame.0, 0))?;
            Ok(frame)
        }
    }

    /// Encodes a picture drawn in `frame`; what is ready goes to `out`.
    fn encode(
        &mut self,
        frame: Owned<ffi::AVFrame>,
        at: i64,
        length: i64,
        mut out: impl FnMut(Packet),
    ) -> Result<(), String> {
        // SAFETY: the frame, the packet and the encoder are ours; the
        // packet's bytes are copied before it is used again.
        unsafe {
            (*frame.0).pts = at;
            (*frame.0).duration = length;
            check(ffi::avcodec_send_frame(self.context.0, frame.0))?;
            self.reading.push_back((at, frame));
            loop {
                let got = ffi::avcodec_receive_packet(self.context.0, self.packet.0);
                if got == ffi::AVERROR(ffi::EAGAIN) || got == ffi::AVERROR_EOF {
                    break;
                }
                check(got)?;
                let packet = self.packet.0;
                let data = std::slice::from_raw_parts((*packet).data, (*packet).size as usize);
                let shown = (*packet).pts;
                out(Packet {
                    data: data.into(),
                    at: shown,
                    read_at: (*packet).dts,
                    key: (*packet).flags & ffi::AV_PKT_FLAG_KEY != 0,
                });
                ffi::av_packet_unref(packet);
                while self.reading.front().is_some_and(|(at, _)| *at <= shown) {
                    self.reading.pop_front();
                }
            }
        }
        Ok(())
    }
}

// ---- the window -----------------------------------------------------------

struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Capture {
    fn start(
        card: &Card,
        window: HWND,
        fps: u32,
        shared: &Arc<Shared>,
    ) -> windows::core::Result<Self> {
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: a window that is gone is an error, not a fault.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(window) }?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &card.winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            3,
            size,
        )?;
        let wake = shared.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            wake.signal();
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIsBorderRequired(false);
        // Windows 11 24H2: a game at 200 pictures a second doesn't send them
        // all. Twice what is needed, to choose evenly among them (in 100 ns).
        let _ = session.SetMinUpdateInterval(windows::Foundation::TimeSpan {
            Duration: 5_000_000 / i64::from(fps.max(1)),
        });
        session.StartCapture()?;
        Ok(Capture {
            pool,
            session,
            size,
        })
    }

    /// The newest picture that waits.
    fn newest(&self) -> Option<Direct3D11CaptureFrame> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = newest.replace(frame) {
                let _ = old.Close();
            }
        }
        newest
    }
}

/// A picture lent by Windows, given back when dropped.
struct Held(Direct3D11CaptureFrame);

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

/// What to keep of a picture of the window: its inside, without the title
/// bar of a game in a window.
fn inside(window: isize, width: u32, height: u32) -> RECT {
    let whole = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    let Some((outer, client)) =
        hydra_capture::window_capture::window_rects(&window.to_string()) as Option<(Rect, Rect)>
    else {
        return whole;
    };
    frame::client_area_crop(outer, client, (width, height)).map_or(whole, |crop| RECT {
        left: crop.x as i32,
        top: crop.y as i32,
        right: (crop.x + crop.width) as i32,
        bottom: (crop.y + crop.height) as i32,
    })
}

fn sides(part: &RECT) -> (u32, u32) {
    (
        (part.right - part.left).max(1) as u32,
        (part.bottom - part.top).max(1) as u32,
    )
}

/// The film being made, for one size of the window.
struct Film {
    reducer: Reducer,
    encoder: Encoder,
    from: (u32, u32),
    to: (u32, u32),
}

fn run(window: isize, settings: Settings, shared: &Arc<Shared>) -> Result<(), Error> {
    let of_window = |e: windows::core::Error| Error::Window(e.to_string());
    let handle = HWND(window as *mut c_void);
    // Windows unloads its capture library with the last thread that uses
    // COM, even when its own threads still run in it: never let it.
    static STAYS: std::sync::Once = std::sync::Once::new();
    // SAFETY: kept for the life of the process, so never given back.
    STAYS.call_once(|| drop(unsafe { CoIncrementMTAUsage() }));
    // SAFETY: this thread's own COM and priority.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    let origin = Instant::now();
    let now = || origin.elapsed().as_micros() as i64;
    let length = 1_000_000 / i64::from(settings.fps.max(1));
    let card = Card::new().map_err(of_window)?;
    let mut capture = Capture::start(&card, handle, settings.fps, shared).map_err(of_window)?;
    // what is kept is a little longer than the pictures
    let _sound = settings
        .sound
        .then(|| Listener::start(origin, settings.seconds + 5, shared.sound.clone()));
    let mut looked: Option<Instant> = None;
    let mut part = RECT::default();
    let mut film: Option<Film> = None;
    let mut due = 0i64;
    let mut held: Option<Held> = None;

    while !shared.stop.load(Ordering::Acquire) {
        if looked.is_none_or(|at| at.elapsed() >= LOOK_EVERY) {
            looked = Some(Instant::now());
            // SAFETY: only asks whether the handle is a window.
            if !unsafe { IsWindow(Some(handle)) }.as_bool() {
                break;
            }
            part = inside(
                window,
                capture.size.Width as u32,
                capture.size.Height as u32,
            );
        }
        shared.wait(AGAIN_AFTER);
        let at = now();
        let picture = match capture.newest() {
            Some(picture) => Held(picture),
            None if at < due + AGAIN_AFTER.as_micros() as i64 => continue,
            None => match held.take() {
                Some(picture) => picture,
                None => continue,
            },
        };
        // the window changed size: the next pictures come at the new one
        let size = picture.0.ContentSize().map_err(of_window)?;
        if (size.Width, size.Height) != (capture.size.Width, capture.size.Height) {
            drop(picture);
            held = None;
            if size.Width > 0 && size.Height > 0 {
                capture
                    .pool
                    .Recreate(
                        &card.winrt,
                        DirectXPixelFormat::B8G8R8A8UIntNormalized,
                        3,
                        size,
                    )
                    .map_err(of_window)?;
                capture.size = size;
                looked = None;
            }
            continue;
        }
        // a tenth early is still this one's turn
        if at < due - length / 10 {
            held = Some(picture);
            continue;
        }
        due = if at - due > length {
            at + length
        } else {
            due + length
        };

        let from = sides(&part);
        let to = settings.size(from.0, from.1);
        if film.as_ref().is_none_or(|f| (f.from, f.to) != (from, to)) {
            // Another size is another film: what was kept can't go with it.
            // The headers must change with the size only.
            let whole = (capture.size.Width as u32, capture.size.Height as u32);
            let reducer = Reducer::new(&card, whole, to, settings.fps)
                .map_err(|e| Error::Encoder(e.to_string()))?;
            let encoder = match film.take() {
                Some(old) if old.to == to => old.encoder,
                _ => {
                    let encoder = Encoder::new(&card, to, &settings).map_err(Error::Encoder)?;
                    let mut state = shared.state();
                    let span = i64::from(settings.seconds) * 1_000_000;
                    state.ring = Some(Ring::new(span, MOST_BYTES));
                    state.format = Format {
                        width: to.0,
                        height: to.1,
                        fps: settings.fps,
                        headers: encoder.headers(),
                    };
                    encoder
                }
            };
            log::info!("[clips] {}x{} -> {}x{}", from.0, from.1, to.0, to.1);
            film = Some(Film {
                reducer,
                encoder,
                from,
                to,
            });
        }
        let Some(Film {
            reducer, encoder, ..
        }) = &mut film
        else {
            continue;
        };
        let surface: IDirect3DDxgiInterfaceAccess = picture
            .0
            .Surface()
            .and_then(|s| s.cast())
            .map_err(of_window)?;
        // SAFETY: the picture's own texture, held until it is closed.
        let texture: ID3D11Texture2D = unsafe { surface.GetInterface() }.map_err(of_window)?;
        let blank = encoder.blank().map_err(Error::Encoder)?;
        // SAFETY: FFmpeg's texture, borrowed for the call: `blank` holds it.
        let raw = unsafe { (*blank.0).data[0] } as *mut c_void;
        let into = unsafe { ID3D11Texture2D::from_raw_borrowed(&raw) }
            .ok_or_else(|| Error::Encoder("no texture".into()))?;
        reducer
            .reduce(&texture, part, into)
            .map_err(|e| Error::Encoder(e.to_string()))?;
        held = Some(picture);
        let mut ready = Vec::new();
        encoder
            .encode(blank, at, length, |packet| ready.push(packet))
            .map_err(Error::Encoder)?;
        shared.pictures.fetch_add(1, Ordering::Relaxed);
        if ready.is_empty() {
            continue;
        }
        let mut state = shared.state();
        for packet in ready {
            if state.format.headers.is_empty() && packet.key {
                let headers = encoder.headers();
                state.format.headers = if headers.is_empty() {
                    save::headers_in(&packet.data)
                } else {
                    headers
                };
            }
            if let Some(ring) = &mut state.ring {
                ring.push(packet);
            }
        }
    }
    Ok(())
}
