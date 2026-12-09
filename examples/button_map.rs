//! A window that asks for one control after another on the first gamepad
//! and writes down what arrives for each: to check a pad's mapping, or to
//! find where SDL puts the buttons of one it does not know well.
//!
//! The window shows a sketch of a pad. The control to press is yellow, the
//! controls held right now are white, and after each press it flashes green
//! (as expected) or red (something else arrived, drawn where it arrived).
//! The title says the control in the pad's own names.
//!
//! Pressure-sensitive buttons (the PlayStation 3's) light up as far as they
//! are pressed, and free input's title says the pressure.
//!
//! After the steps comes free input: anything pressed is shown and written
//! down, also the buttons beyond the pad's mapping (extra back buttons and
//! the like), which sit in a row along the bottom.
//!
//! - Space: the pad has no such control, skip it;
//! - Backspace: back one step;
//! - F: on to free input now;
//! - Esc: done. What was found so far is still written.
//! - Pads with player lights count through them: each step (and each press
//!   in free input) moves the pad on a seat, 1 to 8, shown in the title.
//! - `--out=PATH`: where the report goes (default `button_map.txt`). It
//!   is also printed.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use automatix::{
    Automatix, Axis, Button, Caps, Controls, Delivery, Device, DeviceId, Event, Family, Kind, Mode,
    Origin, SeatId, State, Vendor,
};
use minifb::{Key, KeyRepeat, Window, WindowOptions};
use miraculix::cast::Cast;

const SIZE: (usize, usize) = (640, 390);
/// How far from rest an axis must move to count.
const PRESS: f32 = 0.6;
/// How close to rest every axis must be before the next step counts.
const REST: f32 = 0.3;
/// How long a step's result shows before the next step.
const SHOW_RESULT: Duration = Duration::from_millis(450);

const BACKGROUND: u32 = 0x0010_1010;
const BODY: u32 = 0x0026_2626;
const IDLE: u32 = 0x0058_5858;
const HELD: u32 = 0x00ff_ffff;
const TARGET: u32 = 0x00ff_d000;
const GOOD: u32 = 0x0000_c040;
const BAD: u32 = 0x00e0_3030;

/// One thing to press or move.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    Button(Button),
    /// An axis moved towards its positive end, or its negative one.
    Axis(Axis, bool),
    /// A button beyond the pad's mapping, by its index.
    Extra(u8),
}

impl std::fmt::Display for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Button(button) => write!(f, "{button:?}"),
            Self::Axis(axis, true) => write!(f, "{axis:?}+"),
            Self::Axis(axis, false) => write!(f, "{axis:?}-"),
            Self::Extra(index) => write!(f, "Extra{index}"),
        }
    }
}

/// How a step ended.
#[derive(Clone, Copy, Debug)]
enum Outcome {
    Got(Control),
    Skipped,
}

/// The order the steps come in, before dropping what the pad lacks.
const ORDER: [Control; 34] = [
    Control::Button(Button::South),
    Control::Button(Button::East),
    Control::Button(Button::West),
    Control::Button(Button::North),
    Control::Button(Button::DpadUp),
    Control::Button(Button::DpadDown),
    Control::Button(Button::DpadLeft),
    Control::Button(Button::DpadRight),
    Control::Button(Button::LeftShoulder),
    Control::Button(Button::RightShoulder),
    Control::Axis(Axis::LeftTrigger, true),
    Control::Axis(Axis::RightTrigger, true),
    Control::Axis(Axis::LeftX, false),
    Control::Axis(Axis::LeftX, true),
    Control::Axis(Axis::LeftY, false),
    Control::Axis(Axis::LeftY, true),
    Control::Button(Button::LeftStick),
    Control::Axis(Axis::RightX, false),
    Control::Axis(Axis::RightX, true),
    Control::Axis(Axis::RightY, false),
    Control::Axis(Axis::RightY, true),
    Control::Button(Button::RightStick),
    Control::Button(Button::Back),
    Control::Button(Button::Start),
    Control::Button(Button::Guide),
    Control::Button(Button::Misc1),
    Control::Button(Button::Touchpad),
    Control::Button(Button::LeftPaddle1),
    Control::Button(Button::RightPaddle1),
    Control::Button(Button::LeftPaddle2),
    Control::Button(Button::RightPaddle2),
    Control::Button(Button::Misc2),
    Control::Button(Button::Misc3),
    Control::Button(Button::Misc4),
];

fn main() {
    let out = std::env::args()
        .find_map(|a| a.strip_prefix("--out=").map(str::to_owned))
        .unwrap_or_else(|| "button_map.txt".to_owned());
    let mut hub = Automatix::builder()
        .mode(Mode::Shared)
        .delivery(Delivery::Poll)
        .build()
        .expect("one hub per process");
    let mut window =
        Window::new("button map", SIZE.0, SIZE.1, WindowOptions::default()).expect("a window");
    window.set_target_fps(60);
    let mut canvas = Canvas::new();
    let mut title = String::new();
    let mut pad: Option<Device> = None;
    let mut app = App::default();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let events: Vec<Event> = hub.drain().collect();
        if pad.is_none() {
            pad = hub.devices().into_iter().find(|d| d.kind == Kind::Gamepad);
            if let Some(found) = &pad {
                app.steps = steps_for(found.controls, found.origin);
                println!(
                    "{} ({} steps, {} extra buttons)",
                    describe(found),
                    app.steps.len(),
                    found.extra_buttons
                );
            }
        }
        let Some(device) = pad.clone() else {
            set_title(&mut window, &mut title, "button map: connect a controller");
            canvas.clear();
            update(&mut window, &canvas);
            continue;
        };
        let vendor = device.family.map_or(Vendor::Other, Family::vendor);
        let state = hub.state(device.id).unwrap_or_default();
        let keys = window.get_keys_pressed(KeyRepeat::No);
        app.track_extras(&events, device.id);
        let now = if app.free {
            app.free_input(&events, device.id, &state, device.family)
        } else {
            app.step(&keys, &events, device.id, &state, device.family)
        };

        // Each step (and each press in free input) moves the pad on a seat,
        // which pads with player lights show.
        let presses = app.outcomes.len() + app.pressed.len();
        let seat = SeatId::new(u8::try_from(presses % usize::from(SeatId::COUNT)).unwrap_or(0))
            .unwrap_or(SeatId::FIRST);
        if hub.seat_of(device.id) != Some(seat) {
            let _ = hub.claim(device.id, seat, true);
        }
        let now = if device.caps.contains(Caps::PLAYER_LED) {
            format!("[P{}] {now}", seat.index() + 1)
        } else {
            now
        };

        canvas.vendor = vendor;
        canvas.draw(&app, &device, &state);
        set_title(&mut window, &mut title, &now);
        update(&mut window, &canvas);
    }

    if let Some(device) = &pad {
        let report = report(device, &app);
        print!("\n{report}");
        match std::fs::write(&out, &report) {
            Ok(()) => println!("written to {out}"),
            Err(error) => println!("could not write {out}: {error}"),
        }
    }
}

/// Where the window is: the steps, then free input.
#[derive(Default)]
struct App {
    steps: Vec<Control>,
    outcomes: Vec<Outcome>,
    /// Off until every control is back at rest, so one press counts once.
    armed: bool,
    /// The last step's result, while it shows.
    shown: Option<(Outcome, Instant)>,
    /// After the steps (or F): every press is shown and written down.
    free: bool,
    /// What free input saw, in order.
    pressed: Vec<Control>,
    /// The extra buttons held now, a bit each.
    extras: u64,
    /// The sticks and triggers pushed far last frame.
    pushed: Vec<Control>,
}

impl App {
    /// Keeps [`Self::extras`] current.
    fn track_extras(&mut self, events: &[Event], device: DeviceId) {
        for event in events {
            if let Event::ExtraButton {
                device: from,
                index,
                down,
                ..
            } = *event
                && from == device
                && index < 64
            {
                if down {
                    self.extras |= 1 << index;
                } else {
                    self.extras &= !(1 << index);
                }
            }
        }
    }

    /// One frame of the steps; the window's title.
    fn step(
        &mut self,
        keys: &[Key],
        events: &[Event],
        device: DeviceId,
        state: &State,
        family: Option<Family>,
    ) -> String {
        // The result of the last step shows a moment, then the next one.
        if let Some((_, since)) = self.shown
            && since.elapsed() >= SHOW_RESULT
        {
            self.shown = None;
        }
        let step = self.outcomes.len();
        if self.shown.is_none() && (step == self.steps.len() || keys.contains(&Key::F)) {
            self.free = true;
            println!("free input: press anything, Esc ends");
            return "free input: press anything   (Esc: done)".to_owned();
        }
        if self.shown.is_none() {
            for key in keys {
                match key {
                    Key::Space => {
                        let want = self.steps[step];
                        println!("{:>2} {}: skipped", step + 1, label(want, family));
                        self.outcomes.push(Outcome::Skipped);
                        self.shown = Some((Outcome::Skipped, Instant::now()));
                    }
                    Key::Backspace => {
                        self.outcomes.pop();
                    }
                    _ => {}
                }
            }
        }
        if !self.armed {
            self.armed = at_rest(state) && self.extras == 0;
        } else if self.shown.is_none()
            && let Some(got) = first_press(events, device, self.steps[step], state)
        {
            let want = self.steps[step];
            let verdict = if got == want {
                String::new()
            } else {
                format!("  <- expected {want}")
            };
            println!("{:>2} {}: {got}{verdict}", step + 1, label(want, family));
            self.outcomes.push(Outcome::Got(got));
            self.shown = Some((Outcome::Got(got), Instant::now()));
            self.armed = false;
        }
        let step = self.outcomes.len();
        match self.steps.get(step) {
            Some(&want) => format!(
                "{}/{}: {}   (Space: missing, Backspace: back, F: free input, Esc: stop)",
                step + 1,
                self.steps.len(),
                label(want, family),
            ),
            None => "done".to_owned(),
        }
    }

    /// One frame of free input; the window's title.
    fn free_input(
        &mut self,
        events: &[Event],
        device: DeviceId,
        state: &State,
        family: Option<Family>,
    ) -> String {
        let mut new: Vec<Control> = events
            .iter()
            .filter_map(|event| match *event {
                Event::Button {
                    device: from,
                    button,
                    down: true,
                    ..
                } if from == device && !is_trigger(button) => Some(Control::Button(button)),
                Event::ExtraButton {
                    device: from,
                    index,
                    down: true,
                    ..
                } if from == device => Some(Control::Extra(index)),
                _ => None,
            })
            .collect();
        let pushed: Vec<Control> = held(state, 0)
            .into_iter()
            .filter(|c| matches!(c, Control::Axis(..)))
            .collect();
        new.extend(pushed.iter().filter(|c| !self.pushed.contains(c)));
        self.pushed = pushed;
        for &control in &new {
            println!("free: {} ({control})", label(control, family));
        }
        self.pressed.extend(&new);
        match self.pressed.last() {
            Some(&last) => format!(
                "free input: {} ({last}){}   (Esc: done)",
                label(last, family),
                pressed_hardest(state, family)
            ),
            None => format!(
                "free input: press anything{}   (Esc: done)",
                pressed_hardest(state, family)
            ),
        }
    }
}

/// The steps for a pad with `controls`, in [`ORDER`]. Behind Steam Input
/// the guide button opens Steam's overlay instead of reaching the game, so
/// it is not asked for.
fn steps_for(controls: Controls, origin: Origin) -> Vec<Control> {
    ORDER
        .into_iter()
        .filter(|&control| match control {
            Control::Button(Button::Guide) if origin == Origin::Steam => false,
            Control::Button(button) => controls.contains(Controls::button(button)),
            Control::Axis(axis, _) => controls.contains(Controls::axis(axis)),
            Control::Extra(_) => false,
        })
        .collect()
}

/// The first button pressed or axis moved far in `events` from `device`,
/// while `want` is asked for. A stick moved far counts as the axis furthest
/// out in `state` (a slightly slanted push is still left, right, up or
/// down), and while a trigger is asked for, extra buttons do not count:
/// some pads (the PlayStation 3's) send a digital copy of their triggers,
/// which comes before the trigger is far in.
fn first_press(
    events: &[Event],
    device: DeviceId,
    want: Control,
    state: &State,
) -> Option<Control> {
    let trigger_wanted = matches!(
        want,
        Control::Axis(Axis::LeftTrigger | Axis::RightTrigger, _)
    );
    events.iter().find_map(|event| match *event {
        Event::Button {
            device: from,
            button,
            down: true,
            ..
        } if from == device && !is_trigger(button) => Some(Control::Button(button)),
        Event::ExtraButton {
            device: from,
            index,
            down: true,
            ..
        } if from == device && !trigger_wanted => Some(Control::Extra(index)),
        Event::Axis {
            device: from,
            value,
            ..
        } if from == device && value.abs() > PRESS => {
            let furthest = Axis::ALL
                .into_iter()
                .max_by(|&a, &b| state.axis(a).abs().total_cmp(&state.axis(b).abs()))?;
            Some(Control::Axis(furthest, state.axis(furthest) > 0.0))
        }
        _ => None,
    })
}

/// The pressure-sensitive button pressed hardest now, as ", pressure X
/// 42%", or nothing when none is pressed or the pad senses none.
fn pressed_hardest(state: &State, family: Option<Family>) -> String {
    Button::PRESSURE
        .into_iter()
        .map(|b| (b, state.pressures[b as usize]))
        .filter(|&(_, p)| p > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or_else(String::new, |(b, p)| {
            format!(
                ", pressure {} {:.0}%",
                label(Control::Button(b), family),
                p * 100.0
            )
        })
}

/// The colour `t` of the way from `from` to `to`.
fn blend(from: u32, to: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    [16, 8, 0]
        .into_iter()
        .map(|shift: u32| {
            let a = f32::from(u8::try_from((from >> shift) & 0xff).unwrap_or(0));
            let b = f32::from(u8::try_from((to >> shift) & 0xff).unwrap_or(0));
            let mixed: u8 = (a + (b - a) * t).round().saturating_as();
            u32::from(mixed) << shift
        })
        .fold(0, |colour, channel| colour | channel)
}

/// Whether nothing is held and every axis is near its rest.
/// A trigger's button: the trigger's axis already says it.
const fn is_trigger(button: Button) -> bool {
    matches!(button, Button::LeftTrigger | Button::RightTrigger)
}

fn at_rest(state: &State) -> bool {
    state.buttons == 0 && state.axes.iter().all(|v| v.abs() < REST)
}

/// What `state` and the extra buttons in `extras` hold or have moved far.
fn held(state: &State, extras: u64) -> Vec<Control> {
    let buttons = Button::SDL
        .into_iter()
        .filter(|&b| state.held(b))
        .map(Control::Button);
    let axes = Axis::ALL
        .into_iter()
        .filter(|&a| state.axis(a).abs() > PRESS)
        .map(|a| Control::Axis(a, state.axis(a) > 0.0));
    let extras = (0..64u8)
        .filter(move |&i| extras & (1 << i) != 0)
        .map(Control::Extra);
    buttons.chain(axes).chain(extras).collect()
}

/// The control in the pad maker's own words.
fn label(control: Control, family: Option<Family>) -> String {
    use Vendor::{Microsoft, Nintendo, Sony};
    let vendor = family.map_or(Vendor::Other, Family::vendor);
    let named = |nintendo: &str, sony: &str, other: &str| match vendor {
        Nintendo => nintendo.to_owned(),
        Sony => sony.to_owned(),
        _ => other.to_owned(),
    };
    match control {
        Control::Button(button) => match button {
            Button::South => named("B", "Cross", "A"),
            Button::East => named("A", "Circle", "B"),
            Button::West => named("Y", "Square", "X"),
            Button::North => named("X", "Triangle", "Y"),
            Button::Back => match (vendor, family) {
                (Microsoft, Some(Family::Xbox360)) => "Back".to_owned(),
                (Microsoft, _) => "View".to_owned(),
                (_, Some(Family::Ps3)) => "Select".to_owned(),
                (_, Some(Family::Ps4)) => "Share".to_owned(),
                _ => named("Minus (-)", "Create", "Back / Select"),
            },
            Button::Start => match (vendor, family) {
                (Microsoft, Some(Family::Xbox360)) => "Start".to_owned(),
                (Microsoft, _) => "Menu".to_owned(),
                (_, Some(Family::Ps3)) => "Start".to_owned(),
                _ => named("Plus (+)", "Options", "Start"),
            },
            Button::Guide => match vendor {
                Microsoft => "Xbox".to_owned(),
                _ => named("Home", "PS", "Guide / Home"),
            },
            Button::Misc1 => match vendor {
                Microsoft => "Share".to_owned(),
                _ => named("Capture", "Mute", "Misc1 (share, capture)"),
            },
            Button::LeftShoulder => named("L", "L1", "LB"),
            Button::RightShoulder => named("R", "R1", "RB"),
            Button::LeftStick => "left stick, pressed in".to_owned(),
            Button::RightStick => "right stick, pressed in".to_owned(),
            Button::DpadUp => "d-pad up".to_owned(),
            Button::DpadDown => "d-pad down".to_owned(),
            Button::DpadLeft => "d-pad left".to_owned(),
            Button::DpadRight => "d-pad right".to_owned(),
            Button::Touchpad => "touchpad click".to_owned(),
            Button::LeftPaddle1 => "left back paddle (upper)".to_owned(),
            Button::LeftPaddle2 => "left back paddle (lower)".to_owned(),
            Button::RightPaddle1 => "right back paddle (upper)".to_owned(),
            Button::RightPaddle2 => "right back paddle (lower)".to_owned(),
            other => format!("{other:?}"),
        },
        Control::Axis(axis, positive) => match (axis, positive) {
            (Axis::LeftTrigger, _) => named("ZL", "L2", "LT"),
            (Axis::RightTrigger, _) => named("ZR", "R2", "RT"),
            (Axis::LeftX, false) => "left stick left".to_owned(),
            (Axis::LeftX, true) => "left stick right".to_owned(),
            (Axis::LeftY, false) => "left stick up".to_owned(),
            (Axis::LeftY, true) => "left stick down".to_owned(),
            (Axis::RightX, false) => "right stick left".to_owned(),
            (Axis::RightX, true) => "right stick right".to_owned(),
            (Axis::RightY, false) => "right stick up".to_owned(),
            (Axis::RightY, true) => "right stick down".to_owned(),
        },
        Control::Extra(index) => format!("extra button {}", u16::from(index) + 1),
    }
}

/// The pad in one line.
fn describe(device: &Device) -> String {
    format!(
        "{} ({:04x}:{:04x}), {:?}, {:?}, {:?}",
        device.name, device.vendor, device.product, device.family, device.origin, device.connection,
    )
}

/// Each step: what was asked, what was expected and what arrived.
fn report(device: &Device, app: &App) -> String {
    let family = device.family;
    let (steps, outcomes) = (&app.steps, &app.outcomes);
    let mut text = format!(
        "pad: {}, {} extra buttons\n\n",
        describe(device),
        device.extra_buttons
    );
    let _ = writeln!(
        text,
        "{:<30} {:<16} {:<16} result",
        "control", "expected", "arrived"
    );
    let (mut right, mut wrong, mut skipped) = (0, 0, 0);
    for (i, &want) in steps.iter().enumerate() {
        let (arrived, result) = match outcomes.get(i) {
            None => ("-".to_owned(), "not asked"),
            Some(Outcome::Skipped) => {
                skipped += 1;
                ("-".to_owned(), "skipped")
            }
            Some(Outcome::Got(got)) if *got == want => {
                right += 1;
                (got.to_string(), "ok")
            }
            Some(Outcome::Got(got)) => {
                wrong += 1;
                (got.to_string(), "WRONG")
            }
        };
        let _ = writeln!(
            text,
            "{:<30} {:<16} {arrived:<16} {result}",
            label(want, family),
            want.to_string(),
        );
    }
    let _ = writeln!(
        text,
        "\n{right} ok, {wrong} wrong, {skipped} skipped, {} not asked",
        steps.len().saturating_sub(outcomes.len())
    );
    if app.free {
        let _ = writeln!(text, "\nfree input, in order:");
        for &control in &app.pressed {
            let _ = writeln!(text, "  {:<30} {control}", label(control, family));
        }
    }
    text
}

fn set_title(window: &mut Window, title: &mut String, now: &str) {
    if now != title {
        window.set_title(now);
        now.clone_into(title);
    }
}

fn update(window: &mut Window, canvas: &Canvas) {
    window
        .update_with_buffer(&canvas.pixels, SIZE.0, SIZE.1)
        .expect("the window takes the picture");
}

/// Where a control sits in the sketch.
enum Shape {
    /// Left, top, width, height.
    Rect(i32, i32, i32, i32),
    /// Centre and radius.
    Circle(i32, i32, i32),
    /// A stick pushed one way: its centre and the way.
    Push(i32, i32, i32, i32),
}

const STICK_RADIUS: i32 = 30;
/// The centres of the buttons between the sticks.
const BACK: (i32, i32) = (250, 135);
const START: (i32, i32) = (390, 135);

/// Where a pad's sticks, d-pad and middle buttons sit: their centres.
#[derive(Clone, Copy)]
struct Layout {
    left_stick: (i32, i32),
    right_stick: (i32, i32),
    dpad: (i32, i32),
    guide: (i32, i32),
    misc1: (i32, i32),
}

/// Xbox and Nintendo: the left stick above the d-pad.
const OFFSET: Layout = Layout {
    left_stick: (170, 150),
    right_stick: (400, 235),
    dpad: (235, 229),
    guide: (360, 192),
    misc1: (288, 188),
};

/// PlayStation: the d-pad above, both sticks below side by side, the PS
/// button (and the DualSense's mute button) between them.
const SIDE_BY_SIDE: Layout = Layout {
    left_stick: (245, 235),
    right_stick: (395, 235),
    dpad: (170, 150),
    guide: (320, 196),
    misc1: (320, 236),
};

impl Layout {
    fn of(vendor: Vendor) -> Self {
        if vendor == Vendor::Sony {
            SIDE_BY_SIDE
        } else {
            OFFSET
        }
    }
}
/// Symbols on buttons.
const SYMBOL: u32 = BACKGROUND;

fn shape(control: Control, layout: Layout) -> Shape {
    let stick = |(x, y): (i32, i32), dx, dy| Shape::Push(x, y, dx, dy);
    let Layout {
        left_stick,
        right_stick,
        dpad: (dx, dy),
        guide,
        misc1,
    } = layout;
    match control {
        // A row along the bottom, numbered by place.
        Control::Extra(index) => Shape::Rect(40 + i32::from(index) * 36, 362, 28, 16),
        Control::Button(button) => match button {
            Button::South => Shape::Circle(480, 180, 13),
            Button::East => Shape::Circle(510, 150, 13),
            Button::West => Shape::Circle(450, 150, 13),
            Button::North => Shape::Circle(480, 120, 13),
            Button::DpadUp => Shape::Rect(dx - 10, dy - 34, 20, 22),
            Button::DpadDown => Shape::Rect(dx - 10, dy + 12, 20, 22),
            Button::DpadLeft => Shape::Rect(dx - 34, dy - 10, 22, 20),
            Button::DpadRight => Shape::Rect(dx + 12, dy - 10, 22, 20),
            Button::LeftShoulder => Shape::Rect(110, 52, 110, 20),
            Button::RightShoulder => Shape::Rect(420, 52, 110, 20),
            Button::LeftStick => Shape::Circle(left_stick.0, left_stick.1, STICK_RADIUS),
            Button::RightStick => Shape::Circle(right_stick.0, right_stick.1, STICK_RADIUS),
            Button::Touchpad => Shape::Rect(270, 88, 100, 26),
            Button::Back => Shape::Circle(BACK.0, BACK.1, 12),
            Button::Start => Shape::Circle(START.0, START.1, 12),
            Button::Guide => Shape::Circle(guide.0, guide.1, 15),
            Button::Misc1 => Shape::Rect(misc1.0 - 12, misc1.1 - 12, 24, 24),
            Button::LeftPaddle1 => Shape::Rect(200, 292, 30, 14),
            Button::LeftPaddle2 => Shape::Rect(160, 292, 30, 14),
            Button::RightPaddle1 => Shape::Rect(410, 292, 30, 14),
            Button::RightPaddle2 => Shape::Rect(450, 292, 30, 14),
            Button::Misc2 => Shape::Rect(250, 330, 24, 12),
            Button::Misc3 => Shape::Rect(290, 330, 24, 12),
            Button::Misc4 => Shape::Rect(330, 330, 24, 12),
            Button::Misc5 => Shape::Rect(370, 330, 24, 12),
            Button::Misc6 => Shape::Rect(410, 330, 24, 12),
            Button::LeftTrigger => Shape::Rect(110, 18, 110, 26),
            Button::RightTrigger => Shape::Rect(420, 18, 110, 26),
        },
        Control::Axis(axis, positive) => {
            let way = if positive { 1 } else { -1 };
            match axis {
                Axis::LeftTrigger => Shape::Rect(110, 18, 110, 26),
                Axis::RightTrigger => Shape::Rect(420, 18, 110, 26),
                Axis::LeftX => stick(left_stick, way, 0),
                Axis::LeftY => stick(left_stick, 0, way),
                Axis::RightX => stick(right_stick, way, 0),
                Axis::RightY => stick(right_stick, 0, way),
            }
        }
    }
}

/// The digits, 3 by 5 dots, a row each with its left dot as the high bit.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];
/// A dot of a digit, in pixels.
const DOT: i32 = 2;
/// A digit's height, in pixels.
const GLYPH: i32 = 5 * DOT;
/// From one digit to the next: three dots and a gap.
const ADVANCE: i32 = 4 * DOT;
const TEXT: u32 = 0x00d0_d0d0;

/// Where `control`'s value goes: beside it, at its middle height, to the
/// right, or to the left (`true`, ending there) where the right is taken.
fn value_spot(control: Control, layout: Layout) -> (i32, i32, bool) {
    let leftward = matches!(
        control,
        Control::Button(Button::West | Button::DpadLeft | Button::RightShoulder)
            | Control::Axis(Axis::RightTrigger, _)
    );
    let (left, right, middle) = match shape(control, layout) {
        Shape::Rect(x, y, w, h) => (x, x + w, y + h / 2),
        Shape::Circle(x, y, r) => (x - r, x + r, y),
        Shape::Push(x, y, ..) => (x - STICK_RADIUS, x + STICK_RADIUS, y),
    };
    if leftward {
        (left - 5, middle - GLYPH / 2, true)
    } else {
        (right + 5, middle - GLYPH / 2, false)
    }
}

/// The window's pixels.
struct Canvas {
    pixels: Vec<u32>,
    /// Whose symbols the buttons get.
    vendor: Vendor,
}

impl Canvas {
    fn new() -> Self {
        Self {
            pixels: vec![BACKGROUND; SIZE.0 * SIZE.1],
            vendor: Vendor::Other,
        }
    }

    fn clear(&mut self) {
        self.pixels.fill(BACKGROUND);
    }

    /// The sketch: every control the steps ask for and the pad's extra
    /// buttons, what is held, and the step to do or the one just done.
    fn draw(&mut self, app: &App, device: &Device, state: &State) {
        self.clear();
        self.body();
        self.values(device, state);
        for &control in &app.steps {
            self.control(control, IDLE);
        }
        for index in 0..device.extra_buttons.min(16) {
            self.control(Control::Extra(index), IDLE);
        }
        // Pressure-sensitive buttons light up as far as they are pressed.
        for button in Button::PRESSURE {
            let pressure = state.pressure(button);
            if pressure > 0.0 {
                self.control(Control::Button(button), blend(IDLE, HELD, pressure));
            }
        }
        for control in held(state, app.extras) {
            self.control(control, HELD);
        }
        if app.free {
            return;
        }
        let step = app.outcomes.len();
        match app.shown {
            Some((Outcome::Got(got), _)) => {
                let want = app.steps[step - 1];
                self.control(got, if got == want { GOOD } else { BAD });
            }
            Some((Outcome::Skipped, _)) => self.control(app.steps[step - 1], IDLE),
            None if step < app.steps.len() => self.control(app.steps[step], TARGET),
            None => {}
        }
    }

    /// How far each analog button and trigger is in, 0 to 100, next to it.
    fn values(&mut self, device: &Device, state: &State) {
        let pressure = device.controls.contains(Controls::PRESSURE);
        let buttons = Button::PRESSURE
            .into_iter()
            .filter(|_| pressure)
            .map(|b| (Control::Button(b), state.pressure(b)));
        let triggers = [Axis::LeftTrigger, Axis::RightTrigger]
            .into_iter()
            .filter(|&a| device.controls.contains(Controls::axis(a)))
            .map(|a| (Control::Axis(a, true), state.axis(a)));
        let layout = Layout::of(self.vendor);
        for (control, value) in buttons.chain(triggers).collect::<Vec<_>>() {
            let percent: u8 = (value.clamp(0.0, 1.0) * 100.0).round().saturating_as();
            let (x, y, leftward) = value_spot(control, layout);
            self.number(x, y, percent, leftward);
        }
    }

    /// `value` in digits [`GLYPH`] high, its top at `y`, starting at `x`,
    /// or ending there when `leftward`.
    fn number(&mut self, x: i32, y: i32, value: u8, leftward: bool) {
        let digits: Vec<usize> = value
            .to_string()
            .chars()
            .filter_map(|c| c.to_digit(10))
            .filter_map(|d| usize::try_from(d).ok())
            .collect();
        let count = i32::try_from(digits.len()).unwrap_or(0);
        let start = if leftward {
            x - count * ADVANCE + DOT
        } else {
            x
        };
        for (place, &digit) in (0..).zip(&digits) {
            let left = start + place * ADVANCE;
            for (row, bits) in (0..).zip(DIGITS[digit]) {
                for column in 0..3 {
                    if bits & (0b100 >> column) != 0 {
                        self.rect(left + column * DOT, y + row * DOT, DOT, DOT, TEXT);
                    }
                }
            }
        }
    }

    /// The pad's outline.
    fn body(&mut self) {
        self.rect(80, 80, 480, 200, BODY);
        let Layout {
            left_stick,
            right_stick,
            ..
        } = Layout::of(self.vendor);
        self.circle(left_stick.0, left_stick.1, STICK_RADIUS + 4, BACKGROUND);
        self.circle(right_stick.0, right_stick.1, STICK_RADIUS + 4, BACKGROUND);
    }

    fn control(&mut self, control: Control, colour: u32) {
        match shape(control, Layout::of(self.vendor)) {
            Shape::Rect(x, y, w, h) => self.rect(x, y, w, h, colour),
            Shape::Circle(x, y, r) => self.circle(x, y, r, colour),
            Shape::Push(x, y, dx, dy) => {
                // The stick's rim in the colour, a knob pushed the way.
                self.circle(x, y, STICK_RADIUS, colour);
                self.circle(x, y, STICK_RADIUS - 4, BODY);
                self.circle(x + dx * 18, y + dy * 18, 10, colour);
            }
        }
        if let Control::Button(button) = control {
            self.symbol(button, colour);
        }
    }

    /// The symbol printed on `button`, if the pad's maker has one there:
    /// Nintendo's minus, plus, house (Home) and ringed square (Capture).
    fn symbol(&mut self, button: Button, colour: u32) {
        if self.vendor != Vendor::Nintendo {
            return;
        }
        match button {
            Button::Back => self.rect(BACK.0 - 6, BACK.1 - 1, 13, 3, SYMBOL),
            Button::Start => {
                self.rect(START.0 - 6, START.1 - 1, 13, 3, SYMBOL);
                self.rect(START.0 - 1, START.1 - 6, 3, 13, SYMBOL);
            }
            Button::Guide => {
                // A roof widening a pixel each side per row, then the walls
                // with a door.
                let (x, y) = OFFSET.guide;
                for row in 0..7 {
                    self.rect(x - row, y - 8 + row, 2 * row + 1, 1, SYMBOL);
                }
                self.rect(x - 5, y - 1, 11, 8, SYMBOL);
                self.rect(x - 1, y + 3, 3, 4, colour);
            }
            Button::Misc1 => {
                let (x, y) = OFFSET.misc1;
                self.circle(x, y, 7, SYMBOL);
                self.circle(x, y, 4, colour);
            }
            _ => {}
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, colour: u32) {
        for py in y..y + h {
            for px in x..x + w {
                self.put(px, py, colour);
            }
        }
    }

    fn circle(&mut self, x: i32, y: i32, r: i32, colour: u32) {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    self.put(x + dx, y + dy, colour);
                }
            }
        }
    }

    fn put(&mut self, x: i32, y: i32, colour: u32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x < SIZE.0 && y < SIZE.1 {
            self.pixels[y * SIZE.0 + x] = colour;
        }
    }
}
