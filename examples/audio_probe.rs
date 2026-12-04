//! Steps a DualSense's audio through its routes on its own, every three
//! seconds, while the system plays something on the pad (USB).
//!
//! Each step also sets the mute button's light, which goes in the same
//! report as the route: if the light changes but the sound does not, the
//! report arrives and only its audio part is ignored; if neither changes,
//! the report does not arrive. Any report the driver refuses is printed.
//!
//! `--seconds=N` stops after N seconds (default 60).

use std::time::{Duration, Instant};

use automatix::{AudioRoute, Automatix, Caps, Delivery, Kind, MicLight};

const STEPS: [(AudioRoute, MicLight, &str); 3] = [
    (
        AudioRoute::Headphones,
        MicLight::Off,
        "headphones in stereo, speaker silent; light off",
    ),
    (
        AudioRoute::Speaker,
        MicLight::On,
        "speaker with the high tone only, headphones silent; light on",
    ),
    (
        AudioRoute::Both,
        MicLight::Pulse,
        "headphones the low tone in both ears, speaker the high tone; light pulsing",
    ),
];
const STEP: Duration = Duration::from_secs(3);

fn main() {
    let seconds = std::env::args()
        .find_map(|a| a.strip_prefix("--seconds=").and_then(|s| s.parse().ok()))
        .unwrap_or(60);
    let mut hub = Automatix::builder()
        .delivery(Delivery::Poll)
        .build()
        .expect("one hub per process");
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut next = Instant::now();
    let mut step = 0;
    let mut waiting = true;
    while Instant::now() < end {
        hub.drain().for_each(drop);
        if let Some((device, error)) = hub.take_command_error() {
            println!("  refused by {device:?}: {error}");
        }
        let pad = hub
            .devices()
            .into_iter()
            .find(|d| d.kind == Kind::Gamepad && d.caps.contains(Caps::AUDIO));
        let Some(pad) = pad else {
            if waiting {
                println!("waiting for a DualSense...");
                waiting = false;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if Instant::now() >= next {
            next += STEP;
            let (route, light, expect) = STEPS[step % STEPS.len()];
            step += 1;
            let route_result = hub.set_audio_route(pad.id, route);
            let light_result = hub.set_mic_light(pad.id, light);
            println!("{route:?}: expect {expect} ({route_result:?}, {light_result:?})");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
