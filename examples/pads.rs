//! Lists the gamepads, gives each a seat on its first press, and prints
//! their presses and what keeps them from working fully.
//!
//! - `--sensors`: gyro and accelerometer on.
//! - `--remember`: a pad remembers the seat it took, and takes it again
//!   when it reconnects; its player lights show it from the start.
//! - `--seconds=N`: stop after N seconds.
//! - `--deadzone=X`: the sticks' inner dead zone (default 0.1), 0 for raw
//!   sticks. The state lines show each stick through it and, in brackets,
//!   as the driver reads it.
//! - Sticks, triggers, touchpad and motion are not printed per event (a
//!   DualSense sends hundreds a second): twice a second each moving pad gets
//!   one line with its state.
//! - On a pad with a seat: South rumbles, East sets the light bar to the
//!   next colour, West toggles a resistance effect on the right trigger
//!   (DualSense), North rumbles the triggers. Each prints whether it was
//!   sent and, if not, why.
//! - Audio (DualSense): the mute button turns the microphone off and on,
//!   d-pad left steps the sound between headphones, speaker and both, and
//!   d-pad up and down turn headphones and speaker up and down. To hear
//!   it, connect the pad by USB and play something on its sound card.

use std::time::{Duration, Instant};

use automatix::{
    AudioRoute, Automatix, Button, CommandError, Deadzone, Delivery, DeviceId, Event, Kind, Mode,
    Phase, Side, State, TriggerEffect, Volume,
};

/// Light bar colours East steps through; never the blue SDL gives player 1.
const COLOURS: [(&str, [u8; 3]); 6] = [
    ("red", [255, 0, 0]),
    ("green", [0, 255, 0]),
    ("magenta", [255, 0, 255]),
    ("orange", [255, 128, 0]),
    ("cyan", [0, 255, 255]),
    ("white", [255, 255, 255]),
];

/// The routes d-pad left steps through.
const ROUTES: [AudioRoute; 3] = [
    AudioRoute::Speaker,
    AudioRoute::Both,
    AudioRoute::Headphones,
];

/// How often moving pads get their state line.
const STATE_EVERY: Duration = Duration::from_millis(500);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sensors = args.iter().any(|a| a == "--sensors");
    let remember = args.iter().any(|a| a == "--remember");
    let seconds = args
        .iter()
        .find_map(|a| a.strip_prefix("--seconds=").and_then(|s| s.parse().ok()))
        .unwrap_or(3600);
    let deadzone = args
        .iter()
        .find_map(|a| a.strip_prefix("--deadzone=").and_then(|s| s.parse().ok()))
        .unwrap_or(Deadzone::DEFAULT.inner);
    let mut hub = Automatix::builder()
        .mode(Mode::Shared)
        .delivery(Delivery::Poll)
        .sensors(sensors)
        .deadzone(Deadzone {
            inner: deadzone,
            ..Deadzone::DEFAULT
        })
        .build()
        .expect("one hub per process");
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut shown = Vec::new();
    let mut toggles = Toggles::default();
    let mut next_state = Instant::now() + STATE_EVERY;
    let mut last_states: Vec<(DeviceId, State)> = Vec::new();
    while Instant::now() < end {
        let events: Vec<Event> = hub.drain().collect();
        for event in events {
            match event {
                Event::Added(id) | Event::Changed(id) => {
                    println!("{event:?}: {:#?}", hub.device(id));
                    if let Some(seat) = hub.seat_of(id) {
                        println!("{id:?} is back on {seat}");
                    }
                }
                Event::UnclaimedActivity(id) => match hub.free_seat() {
                    Some(seat) => {
                        println!("{id:?} takes {seat}: {:?}", hub.claim(id, seat, true));
                        if remember && let Some(device) = hub.device(id) {
                            hub.remember(&device.key(), seat);
                        }
                    }
                    None => println!("{id:?}: all eight seats are taken"),
                },
                Event::Button {
                    device,
                    seat: Some(seat),
                    button,
                    down: true,
                    ..
                } => {
                    println!("{seat}: {button:?} down");
                    let tried = command(&hub, device, button, &mut toggles);
                    if let Some((what, result)) = tried {
                        match result {
                            Ok(()) => println!("  {what}: sent"),
                            Err(error) => println!("  {what}: failed, {error}"),
                        }
                    }
                }
                Event::Button {
                    seat: Some(_),
                    down: false,
                    ..
                }
                | Event::Axis { .. }
                | Event::Sensor { .. }
                | Event::Touchpad {
                    phase: Phase::Moved,
                    ..
                } => {}
                other => println!("{other:?}"),
            }
        }
        if let Some((device, error)) = hub.take_command_error() {
            println!("  {device:?} refused the last command: {error}");
        }
        if Instant::now() >= next_state {
            next_state += STATE_EVERY;
            print_moving(&hub, &mut last_states);
        }
        let now = hub.diagnostics();
        if now != shown {
            for diagnostic in &now {
                println!("[{:?}] {diagnostic}", diagnostic.severity);
            }
            shown = now;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    println!(
        "status {:?}, last error {:?}",
        hub.status(),
        hub.last_error()
    );
}

/// What the buttons switched so far.
#[derive(Default)]
struct Toggles {
    colour: usize,
    resisting: bool,
    route: usize,
    /// Headphones and speaker, in quarters.
    volume: Option<u8>,
    muted: bool,
}

/// What a press of `button` tries on `device`, and how it went.
fn command(
    hub: &Automatix,
    device: DeviceId,
    button: Button,
    toggles: &mut Toggles,
) -> Option<(String, Result<(), CommandError>)> {
    Some(match button {
        Button::South => (
            "rumble".to_owned(),
            hub.rumble(device, 0.5, 1.0, Duration::from_millis(300)),
        ),
        Button::East => {
            let (name, rgb) = COLOURS[toggles.colour % COLOURS.len()];
            toggles.colour += 1;
            (format!("light bar {name}"), hub.set_led(device, rgb))
        }
        Button::Misc1 => {
            toggles.muted = !toggles.muted;
            (
                format!("microphone {}", if toggles.muted { "off" } else { "on" }),
                hub.set_mic_muted(device, toggles.muted),
            )
        }
        Button::DpadLeft => {
            let route = ROUTES[toggles.route % ROUTES.len()];
            toggles.route += 1;
            (
                format!("sound to {route:?}"),
                hub.set_audio_route(device, route),
            )
        }
        Button::DpadUp | Button::DpadDown => {
            let quarters = toggles.volume.unwrap_or(4);
            let quarters = if button == Button::DpadUp {
                (quarters + 1).min(4)
            } else {
                quarters.saturating_sub(1)
            };
            toggles.volume = Some(quarters);
            let level = f32::from(quarters) / 4.0;
            let result = hub
                .set_volume(device, Volume::Headphones, level)
                .and_then(|()| hub.set_volume(device, Volume::Speaker, level));
            (format!("volume {}%", u16::from(quarters) * 25), result)
        }
        Button::West => {
            toggles.resisting = !toggles.resisting;
            let effect = if toggles.resisting {
                TriggerEffect::Resistance {
                    start: 0.2,
                    force: 0.8,
                }
            } else {
                TriggerEffect::Off
            };
            (
                format!(
                    "right trigger {}",
                    if toggles.resisting { "stiff" } else { "free" }
                ),
                hub.set_trigger_effect(device, Side::Right, effect),
            )
        }
        Button::North => (
            "trigger rumble".to_owned(),
            hub.trigger_rumble(device, 1.0, 1.0, Duration::from_millis(300)),
        ),
        _ => return None,
    })
}

/// One line per pad whose sticks, triggers, touchpad or motion changed
/// since the last line.
fn print_moving(hub: &Automatix, last: &mut Vec<(DeviceId, State)>) {
    let pads: Vec<DeviceId> = hub
        .devices()
        .into_iter()
        .filter(|d| d.kind == Kind::Gamepad)
        .map(|d| d.id)
        .collect();
    last.retain(|(id, _)| pads.contains(id));
    for id in pads {
        let Some(state) = hub.state(id) else {
            continue;
        };
        let before = last.iter_mut().find(|(d, _)| *d == id);
        let moved = before.as_ref().is_none_or(|(_, s)| {
            changed(&s.axes, &state.axes, 0.01)
                || s.fingers != state.fingers
                || changed(&s.gyro, &state.gyro, 0.05)
                || changed(&s.accel, &state.accel, 0.05)
        });
        match before {
            Some((_, s)) => *s = state,
            None => last.push((id, state)),
        }
        if !moved || state == State::default() {
            continue;
        }
        let seat = hub
            .seat_of(id)
            .map_or_else(|| format!("{id:?}"), |s| s.to_string());
        let stick = |side| {
            let [x, y] = state.stick(side);
            let [raw_x, raw_y] = hub.raw_stick(id, side).unwrap_or_default();
            format!("{x:+.2} {y:+.2} ({raw_x:+.2} {raw_y:+.2})")
        };
        let fingers = state.fingers.iter().filter(|f| f.down).count();
        println!(
            "{seat}: left {}  right {}  \
             triggers {:.2} {:.2}  fingers {fingers}  \
             gyro {:+6.2} {:+6.2} {:+6.2}  accel {:+6.2} {:+6.2} {:+6.2}",
            stick(Side::Left),
            stick(Side::Right),
            state.trigger(Side::Left),
            state.trigger(Side::Right),
            state.gyro[0],
            state.gyro[1],
            state.gyro[2],
            state.accel[0],
            state.accel[1],
            state.accel[2],
        );
    }
}

/// Whether any value changed by more than `noise`.
fn changed(a: &[f32], b: &[f32], noise: f32) -> bool {
    a.iter().zip(b).any(|(x, y)| (x - y).abs() > noise)
}
