//! Records a window of its own, behind the others, and says what it cost:
//! `cargo run -p hydra-clips --example try_clip -- <file.mp4> [seconds] [still|resize|read]`.
//! `still` stops drawing halfway, `resize` changes the window's size, `read`
//! only reads the file. The file is then read again, and a picture of it is
//! left beside, in BMP. A sound too low to be heard is played meanwhile.
//! `game` records nothing: it plays a game for the app, in front, and presses
//! Alt+G near the end.

#[cfg(windows)]
fn main() {
    windows_only::run();
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod windows_only {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use hydra_clips::{Recorder, Settings};
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe { DefWindowProcW(window, message, w, l) }
    }

    /// Processor time of this process, in seconds.
    fn spent() -> f64 {
        let mut t = [FILETIME::default(); 4];
        let [made, ended, kernel, user] = &mut t;
        unsafe {
            let _ = GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user);
        }
        let of =
            |t: &FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64;
        (of(&t[2]) + of(&t[3])) / 1e7
    }

    pub fn run() {
        let mut arguments = std::env::args().skip(1);
        let path = PathBuf::from(arguments.next().expect("a file"));
        let seconds: u64 = arguments.next().and_then(|s| s.parse().ok()).unwrap_or(12);
        let how = arguments.next().unwrap_or_default();
        if how == "read" {
            read(&path).expect("a file that reads");
            return;
        }
        let (mut width, height) = (1280, 720);
        let window = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                lpszClassName: w!("MarelleClipTry"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let game = how == "game";
            let window = CreateWindowExW(
                if game {
                    WINDOW_EX_STYLE::default()
                } else {
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
                },
                w!("MarelleClipTry"),
                w!("clip"),
                if game { WS_OVERLAPPEDWINDOW } else { WS_POPUP },
                0,
                0,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .expect("a window");
            if game {
                let before = GetForegroundWindow();
                let _ = ShowWindow(window, SW_SHOWNORMAL);
                let _ = SetForegroundWindow(window);
                play(window, seconds);
                let _ = DestroyWindow(window);
                let _ = SetForegroundWindow(before);
                return;
            }
            let _ = SetWindowPos(
                window,
                Some(HWND_BOTTOM),
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            window
        };
        let settings = Settings {
            seconds: 5,
            height: 1080,
            fps: 60,
            sound: true,
        };
        let _hum = hum();
        let recorder = Recorder::start(window.0 as isize, settings).expect("a thread");
        let (started, cost) = (Instant::now(), spent());
        let mut drawn = 0u32;
        while started.elapsed() < Duration::from_secs(seconds) {
            let half = started.elapsed() > Duration::from_secs(seconds / 2);
            if half && how == "still" {
                std::thread::sleep(Duration::from_millis(12));
                continue;
            }
            if half && how == "resize" && width == 1280 {
                width = 960;
                unsafe {
                    let _ = SetWindowPos(
                        window,
                        None,
                        0,
                        0,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
            paint(window, width, height, drawn);
            drawn += 1;
            std::thread::sleep(Duration::from_millis(12));
            if recorder.is_over() {
                break;
            }
        }
        let took = started.elapsed().as_secs_f64();
        let (pictures, bytes) = recorder.figures();
        println!("error: {:?}", recorder.error());
        println!(
            "{drawn} drawn, {pictures} encoded in {took:.1} s, {:.1} MB kept, processor {:.1} % of one core",
            bytes as f64 / 1e6,
            (spent() - cost) / took * 100.
        );
        let writing = Instant::now();
        println!(
            "saved: {:?} in {:?}",
            recorder.save(&path, "Essai", &[]),
            writing.elapsed()
        );
        drop(recorder);
        unsafe {
            let _ = DestroyWindow(window);
        }
        println!("{} bytes", std::fs::metadata(&path).map_or(0, |m| m.len()));
        read(&path).expect("a file that reads");
    }

    /// One picture: a bar that goes from left to right, a red corner.
    fn paint(window: HWND, width: i32, height: i32, drawn: u32) {
        unsafe {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            let dc = GetDC(Some(window));
            let x = (drawn * 8 % width as u32) as i32;
            for (rect, colour) in [
                (
                    RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    0x0020111bu32,
                ),
                (
                    RECT {
                        left: x,
                        top: 200,
                        right: x + 160,
                        bottom: 520,
                    },
                    0x005bf1e8,
                ),
                (
                    RECT {
                        left: 0,
                        top: 0,
                        right: 100,
                        bottom: 100,
                    },
                    0x000000ff,
                ),
            ] {
                let brush = CreateSolidBrush(COLORREF(colour));
                FillRect(dc, &rect, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(window), dc);
        }
    }

    /// The game: Alt+G six seconds before the end, if it is still in front.
    unsafe fn play(window: HWND, seconds: u64) {
        let started = Instant::now();
        let press = Duration::from_secs(seconds.saturating_sub(6));
        let (mut drawn, mut pressed) = (0, false);
        while started.elapsed() < Duration::from_secs(seconds) {
            paint(window, 1280, 720, drawn);
            drawn += 1;
            std::thread::sleep(Duration::from_millis(12));
            if !pressed && started.elapsed() > press {
                pressed = true;
                let front = unsafe { GetForegroundWindow() } == window;
                println!("in front: {front}");
                if front {
                    keys(&[
                        (VK_MENU, false),
                        (VK_G, false),
                        (VK_G, true),
                        (VK_MENU, true),
                    ]);
                }
            }
        }
    }

    fn keys(keys: &[(VIRTUAL_KEY, bool)]) {
        for (key, up) in keys {
            let input = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: *key,
                        wScan: unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16,
                        dwFlags: if *up {
                            KEYEVENTF_KEYUP
                        } else {
                            KEYBD_EVENT_FLAGS::default()
                        },
                        ..Default::default()
                    },
                },
            };
            unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// 40 Hz, very quiet: the recording must have it.
    fn hum() -> Option<cpal::Stream> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?;
        let (rate, channels) = (config.sample_rate() as f32, config.channels() as usize);
        let mut at = 0f32;
        let stream = device
            .build_output_stream(
                config.config(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    for frame in data.chunks_mut(channels) {
                        at = (at + 40. / rate) % 1.;
                        frame.fill((at * std::f32::consts::TAU).sin() * 0.05);
                    }
                },
                |error| println!("hum: {error}"),
                None,
            )
            .ok()?;
        stream.play().ok()?;
        Some(stream)
    }

    /// Decodes everything: what a player would show.
    fn read(path: &std::path::Path) -> Result<(), ffmpeg_next::Error> {
        use ffmpeg_next as ff;
        let mut input = ff::format::input(path)?;
        println!("read again: {:.2} s", input.duration() as f64 / 1e6);
        let (mut pictures, mut samples, mut peak) = (0u32, 0usize, 0f32);
        let mut decoders = Vec::new();
        for stream in input.streams() {
            let context = ff::codec::context::Context::from_parameters(stream.parameters())?;
            decoders.push((stream.time_base(), context.decoder()));
        }
        let mut open = Vec::new();
        for (clock, decoder) in decoders {
            open.push((
                clock,
                decoder.medium(),
                match decoder.medium() {
                    ff::media::Type::Video => (Some(decoder.video()?), None),
                    _ => (None, Some(decoder.audio()?)),
                },
            ));
        }
        let (mut last, mut longest, mut kept) = (None::<f64>, 0f64, None);
        let mut packets: Vec<(usize, Option<ff::Packet>)> =
            input.packets().map(|(s, p)| (s.index(), Some(p))).collect();
        packets.extend((0..open.len()).map(|n| (n, None)));
        for (n, packet) in packets {
            let (clock, _, (video, audio)) = &mut open[n];
            if let Some(video) = video {
                match packet {
                    Some(packet) => video.send_packet(&packet)?,
                    None => video.send_eof()?,
                }
                let mut frame = ff::frame::Video::empty();
                while video.receive_frame(&mut frame).is_ok() {
                    let at = frame.pts().unwrap_or(0) as f64 * f64::from(*clock);
                    if let Some(last) = last {
                        assert!(at > last, "pictures out of order");
                        longest = longest.max(at - last);
                    } else {
                        println!(
                            "first picture at {at:.3} s, {}x{} {:?}",
                            frame.width(),
                            frame.height(),
                            frame.color_space()
                        );
                    }
                    last = Some(at);
                    pictures += 1;
                    if pictures == 60 {
                        kept = Some(frame.clone());
                    }
                }
            } else if let Some(audio) = audio {
                match packet {
                    Some(packet) => audio.send_packet(&packet)?,
                    None => audio.send_eof()?,
                }
                let mut frame = ff::frame::Audio::empty();
                while audio.receive_frame(&mut frame).is_ok() {
                    samples += frame.samples();
                    peak = frame
                        .plane::<f32>(0)
                        .iter()
                        .fold(peak, |p, s| p.max(s.abs()));
                }
            }
        }
        println!("{pictures} pictures, the last at {last:?} s, {longest:.3} s apart at most");
        println!("{samples} samples of sound, the loudest {peak:.3}");
        if let Some(frame) = kept {
            // BT.709, 16 to 235, by hand: what the file says it is
            let (w, h) = (frame.width() as usize, frame.height() as usize);
            let mut bmp = b"BM".to_vec();
            for value in [
                54 + (w * h * 4) as u32,
                0,
                54,
                40,
                w as u32,
                (-(h as i32)) as u32,
                1 | 32 << 16,
                0,
                0,
                0,
                0,
                0,
                0,
            ] {
                bmp.extend(value.to_le_bytes());
            }
            let of = |plane: usize, x: usize, y: usize| {
                f32::from(frame.data(plane)[y * frame.stride(plane) + x])
            };
            for y in 0..h {
                for x in 0..w {
                    let l = (of(0, x, y) - 16.) * 255. / 219.;
                    let (b, r) = (of(1, x / 2, y / 2) - 128., of(2, x / 2, y / 2) - 128.);
                    let (b, r) = (b * 255. / 224., r * 255. / 224.);
                    for value in [
                        l + 1.8556 * b,
                        l - 0.1873 * b - 0.4681 * r,
                        l + 1.5748 * r,
                        255.,
                    ] {
                        bmp.push(value.round().clamp(0., 255.) as u8);
                    }
                }
            }
            std::fs::write(path.with_extension("bmp"), bmp).expect("a picture");
        }
        Ok(())
    }
}
