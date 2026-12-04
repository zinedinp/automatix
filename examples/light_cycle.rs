//! Temporary: steps the first pad's light bar through colours, then a
//! smooth colour wheel.

use std::time::{Duration, Instant};

use automatix::{Automatix, Delivery, Kind, Mode};

fn main() {
    let mut hub = Automatix::builder()
        .mode(Mode::Shared)
        .delivery(Delivery::Poll)
        .build()
        .expect("one hub per process");
    let start = Instant::now();
    let pad = loop {
        hub.drain().for_each(drop);
        if let Some(pad) = hub.devices().into_iter().find(|d| d.kind == Kind::Gamepad) {
            break pad;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "no pad");
        std::thread::sleep(Duration::from_millis(20));
    };
    println!("{} {:?}", pad.name, pad.caps);
    let colours: [(&str, [u8; 3]); 7] = [
        ("red", [255, 0, 0]),
        ("yellow", [255, 255, 0]),
        ("green", [0, 255, 0]),
        ("cyan", [0, 255, 255]),
        ("blue", [0, 0, 255]),
        ("magenta", [255, 0, 255]),
        ("white", [255, 255, 255]),
    ];
    let wait = |hub: &mut Automatix, how_long: Duration| {
        let until = Instant::now() + how_long;
        while Instant::now() < until {
            hub.drain().for_each(drop);
            if let Some((_, error)) = hub.take_command_error() {
                println!("  refused: {error}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    if std::env::args().any(|a| a == "rumble") {
        let phases: [(&str, f32, f32, u64); 5] = [
            ("strong (left)", 1.0, 0.0, 2000),
            ("pause", 0.0, 0.0, 1000),
            ("weak (right)", 0.0, 1.0, 2000),
            ("pause", 0.0, 0.0, 1000),
            ("both", 1.0, 1.0, 2000),
        ];
        for (name, low, high, ms) in phases {
            println!("{name}");
            if let Err(error) = hub.rumble(pad.id, low, high, Duration::from_millis(ms)) {
                println!("  rumble: {error}");
            }
            wait(&mut hub, Duration::from_millis(ms));
        }
        println!("rising");
        for step in 0..=40_u16 {
            let v = f32::from(step) / 40.0;
            if let Err(error) = hub.rumble(pad.id, v, v, Duration::from_millis(200)) {
                println!("  rumble: {error}");
            }
            wait(&mut hub, Duration::from_millis(100));
        }
        let _ = hub.rumble(pad.id, 0.0, 0.0, Duration::ZERO);
        wait(&mut hub, Duration::from_millis(200));
        println!("done");
        return;
    }
    let wheel_only = std::env::args().any(|a| a == "wheel");
    for (name, rgb) in colours.into_iter().filter(|_| !wheel_only) {
        println!("{name}");
        if let Err(error) = hub.set_led(pad.id, rgb) {
            println!("  set_led: {error}");
        }
        wait(&mut hub, Duration::from_secs(2));
    }
    println!("colour wheel");
    let mut refused = 0;
    for step in 0..120_u16 {
        let hue = f32::from(step) / 120.0 * 6.0;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "v is clamped to 0..=1, so v * 255 fits in a u8"
        )]
        let part = |offset: f32| {
            let d = ((hue + offset) % 6.0 - 3.0).abs();
            let v = (d - 1.0).clamp(0.0, 1.0);
            (v * 255.0).round() as u8
        };
        let rgb = [part(0.0), part(4.0), part(2.0)];
        if let Err(error) = hub.set_led(pad.id, rgb) {
            refused += 1;
            println!("  {rgb:?}: {error}");
        }
        if step % 20 == 0 {
            println!("  {:>4.1}s {rgb:?}", f32::from(step) / 10.0);
        }
        wait(&mut hub, Duration::from_millis(100));
    }
    println!("done, {refused} refused");
}
