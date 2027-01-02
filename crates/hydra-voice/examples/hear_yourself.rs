//! Speak: you hear yourself a second later, as the others would.
//! `cargo run -p hydra-voice --example hear_yourself -- <seconds>`

use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

use hydra_voice::{Call, Settings, devices};

fn main() {
    let seconds: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    println!("microphones: {:#?}", devices(true));
    println!("outputs: {:#?}", devices(false));
    let call: Arc<OnceLock<Call>> = Arc::default();
    let (sent, packets) = mpsc::channel::<(Instant, Vec<u8>)>();
    let _ = call.set(Call::start(Settings::default(), false, move |packet| {
        let _ = sent.send((Instant::now(), packet));
    }));
    let end = Instant::now() + Duration::from_secs(seconds);
    let (mut count, mut bytes) = (0, 0);
    while Instant::now() < end {
        let Ok((at, packet)) = packets.recv_timeout(Duration::from_millis(500)) else {
            continue;
        };
        std::thread::sleep((at + Duration::from_secs(1)).saturating_duration_since(Instant::now()));
        count += 1;
        bytes += packet.len();
        call.get().unwrap().receive(&[&[0], &packet[..]].concat());
    }
    let call = call.get().unwrap();
    println!(
        "{count} packets, {bytes} bytes; microphone: {:?}, output: {:?}",
        call.microphone_trouble(),
        call.output_trouble()
    );
}
