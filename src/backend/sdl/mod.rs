//! The gamepad driver: SDL3's joystick, HIDAPI and sensor subsystems,
//! without its video. Every `unsafe` of the crate is here.
//!
//! - [`Starter`] brings the driver up, and again with growing pauses while
//!   it fails.
//! - [`Backend`] opens pads, turns SDL's events into [`Event`]s and carries
//!   out [`Command`]s.
//! - `describe.rs` reads what an open pad is and can do.

mod describe;

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int};
use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sdl3_sys::error::SDL_GetError;
use sdl3_sys::events::{
    SDL_EVENT_GAMEPAD_ADDED, SDL_EVENT_GAMEPAD_AXIS_MOTION, SDL_EVENT_GAMEPAD_BUTTON_DOWN,
    SDL_EVENT_GAMEPAD_BUTTON_UP, SDL_EVENT_GAMEPAD_REMOVED, SDL_EVENT_GAMEPAD_SENSOR_UPDATE,
    SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN, SDL_EVENT_GAMEPAD_TOUCHPAD_MOTION,
    SDL_EVENT_GAMEPAD_TOUCHPAD_UP, SDL_EVENT_JOYSTICK_AXIS_MOTION,
    SDL_EVENT_JOYSTICK_BATTERY_UPDATED, SDL_EVENT_JOYSTICK_BUTTON_DOWN,
    SDL_EVENT_JOYSTICK_BUTTON_UP, SDL_EVENT_USER, SDL_Event, SDL_GamepadSensorEvent,
    SDL_GamepadTouchpadEvent, SDL_PollEvent, SDL_PushEvent, SDL_WaitEventTimeout,
};
use sdl3_sys::gamepad::{
    SDL_CloseGamepad, SDL_Gamepad, SDL_GetGamepadConnectionState, SDL_GetGamepads, SDL_OpenGamepad,
    SDL_RumbleGamepad, SDL_RumbleGamepadTriggers, SDL_SendGamepadEffect, SDL_SetGamepadLED,
    SDL_SetGamepadPlayerIndex, SDL_SetGamepadSensorEnabled,
};
#[cfg(not(windows))]
use sdl3_sys::hints::SDL_HINT_JOYSTICK_HIDAPI_PS3;
#[cfg(windows)]
use sdl3_sys::hints::SDL_HINT_JOYSTICK_HIDAPI_PS3_SIXAXIS_DRIVER;
use sdl3_sys::hints::{
    SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, SDL_HINT_JOYSTICK_HIDAPI,
    SDL_HINT_JOYSTICK_HIDAPI_8BITDO, SDL_HINT_JOYSTICK_HIDAPI_COMBINE_JOY_CONS,
    SDL_HINT_JOYSTICK_HIDAPI_GAMECUBE, SDL_HINT_JOYSTICK_HIDAPI_JOY_CONS,
    SDL_HINT_JOYSTICK_HIDAPI_NINTENDO_CLASSIC, SDL_HINT_JOYSTICK_HIDAPI_STEAM,
    SDL_HINT_JOYSTICK_HIDAPI_STEAMDECK, SDL_HINT_JOYSTICK_HIDAPI_SWITCH2,
    SDL_HINT_JOYSTICK_HIDAPI_WII, SDL_HINT_JOYSTICK_THREAD, SDL_HINT_NO_SIGNAL_HANDLERS,
    SDL_SetHint,
};
use sdl3_sys::init::{SDL_INIT_GAMEPAD, SDL_Init, SDL_Quit};
use sdl3_sys::joystick::{SDL_JoystickID, SDL_SetJoystickEventsEnabled};
use sdl3_sys::sensor::{SDL_SENSOR_ACCEL, SDL_SENSOR_GYRO, SDL_SensorType};
use sdl3_sys::stdinc::SDL_free;

use crate::controller::vendor::sony;
use crate::controller::{Axis, Button, Controls, Family, Sensor};
use crate::device::{Caps, DeviceId};
use crate::event::Event;
use crate::hub::{Command, Producer};
use crate::seat::SeatId;
use crate::touch::Phase;

/// Whether SDL is up, so [`wake`] may push to its queue; held while it
/// goes down.
static ALIVE: Mutex<bool> = Mutex::new(false);

/// The longest pause between two tries to start the driver.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Driver settings, set before init: every HIDAPI driver on, input without
/// focus, and SDL's hands off the process's signals.
///
/// The PlayStation 3 pad needs a driver on Windows (Sony's or DsHidMini),
/// and neither answers what SDL's own PS3 driver asks first, which then
/// leaves the pad to `DirectInput`: no lights, no rumble, no pressure. So
/// there SDL's driver for Sony's takes it, and SDL's own stays off as SDL
/// has it by default; setting it would also have no bearing on its driver
/// for other makers' PS3 pads, which follows the HIDAPI switch.
#[cfg(windows)]
const PS3_HINT: (*const c_char, &CStr) = (SDL_HINT_JOYSTICK_HIDAPI_PS3_SIXAXIS_DRIVER, c"1");
#[cfg(not(windows))]
const PS3_HINT: (*const c_char, &CStr) = (SDL_HINT_JOYSTICK_HIDAPI_PS3, c"1");

const HINTS: [(*const c_char, &CStr); 14] = [
    (SDL_HINT_NO_SIGNAL_HANDLERS, c"1"),
    (SDL_HINT_JOYSTICK_ALLOW_BACKGROUND_EVENTS, c"1"),
    (SDL_HINT_JOYSTICK_THREAD, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_JOY_CONS, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_COMBINE_JOY_CONS, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_NINTENDO_CLASSIC, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_SWITCH2, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_WII, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_GAMECUBE, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_8BITDO, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_STEAM, c"1"),
    (SDL_HINT_JOYSTICK_HIDAPI_STEAMDECK, c"1"),
    PS3_HINT,
];

/// SDL's last error.
fn error() -> String {
    // SAFETY: SDL_GetError returns a valid NUL-terminated string (empty when
    // there is no error), owned by SDL and valid until the next SDL call on
    // this thread; it is copied at once.
    unsafe { text(SDL_GetError()) }.unwrap_or_default()
}

/// An owned copy of an SDL string, `None` for null.
///
/// # Safety
/// `ptr` is null or a valid NUL-terminated string.
unsafe fn text(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: not null, so a valid NUL-terminated string (the caller's
    // promise).
    let text = unsafe { CStr::from_ptr(ptr) };
    Some(text.to_string_lossy().into_owned())
}

/// Wakes the gamepad thread from its wait.
pub(crate) fn wake() {
    let alive = ALIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if *alive {
        let mut event = SDL_Event::default();
        event.r#type = SDL_EVENT_USER.0;
        // SAFETY: SDL is initialised (`ALIVE`, held so it stays so) and
        // SDL_PushEvent may be called from any thread; it copies the event.
        unsafe { SDL_PushEvent(&raw mut event) };
    }
}

/// Brings the driver up, retrying with growing pauses while it fails.
pub(crate) struct Starter {
    backend: Option<Backend>,
    next_try: Instant,
    backoff: Duration,
}

impl Starter {
    pub(crate) fn new() -> Self {
        Self {
            backend: None,
            next_try: Instant::now(),
            backoff: Duration::from_secs(1),
        }
    }

    /// The running driver; started, with the pads already connected opened,
    /// if it is not running and it is time to try.
    pub(crate) fn backend(&mut self, out: &mut Producer) -> Option<&mut Backend> {
        if self.backend.is_none() && Instant::now() >= self.next_try {
            match Backend::init(out.hub().sensors) {
                Ok(mut backend) => {
                    out.hub().ready();
                    backend.scan(out);
                    self.backend = Some(backend);
                }
                Err(error) => {
                    out.hub().fail(error);
                    self.next_try = Instant::now() + self.backoff;
                    self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
                }
            }
        }
        self.backend.as_mut()
    }

    /// How long until the next try to start.
    pub(crate) fn until_next_try(&self) -> Duration {
        self.next_try.saturating_duration_since(Instant::now())
    }
}

/// An open pad.
struct Pad {
    handle: NonNull<SDL_Gamepad>,
    id: DeviceId,
    caps: Caps,
    /// What the pad was told about its audio (DualSense).
    audio: sony::Audio,
    /// The raw buttons its mapping leaves out, by raw index: the position
    /// in this list is [`Event::ExtraButton`]'s index.
    extra: Vec<u8>,
    /// The first raw axis of its buttons' pressure, in
    /// [`Button::PRESSURE`]'s order (PlayStation 3).
    pressure: Option<u8>,
    /// The player index that shows no seat: all lights off (Wii: all on).
    unseated: c_int,
}

/// The driver, on the thread that started it.
pub(crate) struct Backend {
    pads: HashMap<u32, Pad>,
    sensors: bool,
}

impl Backend {
    /// Starts SDL's gamepad subsystem.
    fn init(sensors: bool) -> Result<Self, String> {
        for (hint, value) in HINTS {
            // SAFETY: both are valid NUL-terminated strings; SDL copies them.
            unsafe { SDL_SetHint(hint, value.as_ptr()) };
        }
        // SAFETY: plain init call; a failure is reported by its result.
        if !unsafe { SDL_Init(SDL_INIT_GAMEPAD) } {
            return Err(error());
        }
        // The raw buttons a pad's mapping leaves out come only as joystick
        // events.
        // SAFETY: SDL is up.
        unsafe { SDL_SetJoystickEventsEnabled(true) };
        *ALIVE.lock().unwrap_or_else(PoisonError::into_inner) = true;
        Ok(Self {
            pads: HashMap::new(),
            sensors,
        })
    }

    /// Opens the pads already connected.
    fn scan(&mut self, out: &mut Producer) {
        let mut count = 0;
        // SAFETY: SDL is up; it returns an array of `count` ids, or null.
        let ids = unsafe { SDL_GetGamepads(&raw mut count) };
        if ids.is_null() {
            return;
        }
        let len = usize::try_from(count).unwrap_or(0);
        // SAFETY: SDL returned `len` valid ids at `ids`; copied before freeing.
        let list = unsafe { std::slice::from_raw_parts(ids, len) }.to_vec();
        // SAFETY: SDL allocated `ids` and hands it over to be freed.
        unsafe { SDL_free(ids.cast()) };
        for id in list {
            self.open(id, out);
        }
        out.hub().set_hid_seen(describe::hid_devices());
    }

    /// Waits up to `timeout_ms` for an event (0: not at all), then handles
    /// every event waiting.
    pub(crate) fn wait(&mut self, timeout_ms: i32, out: &mut Producer) {
        let mut event = SDL_Event::default();
        // SAFETY: SDL is up on this thread; `event` is a valid SDL_Event to
        // fill.
        let got = timeout_ms > 0 && unsafe { SDL_WaitEventTimeout(&raw mut event, timeout_ms) };
        if got {
            self.handle(&event, out);
        }
        // SAFETY: as above.
        while unsafe { SDL_PollEvent(&raw mut event) } {
            self.handle(&event, out);
        }
    }

    fn handle(&mut self, event: &SDL_Event, out: &mut Producer) {
        // SAFETY: every SDL_Event variant starts with the `type` field.
        let kind = unsafe { event.r#type };
        match kind {
            t if t == SDL_EVENT_GAMEPAD_ADDED.0 => {
                // SAFETY: `type` says this is a gamepad device event.
                let which = unsafe { event.gdevice.which };
                self.open(which, out);
                out.hub().set_hid_seen(describe::hid_devices());
            }
            t if t == SDL_EVENT_GAMEPAD_REMOVED.0 => {
                // SAFETY: as above.
                let which = unsafe { event.gdevice.which };
                if let Some(pad) = self.pads.remove(&which.0) {
                    // SAFETY: the pad was opened here and is closed once.
                    unsafe { SDL_CloseGamepad(pad.handle.as_ptr()) };
                    out.remove(pad.id);
                }
                out.hub().set_hid_seen(describe::hid_devices());
            }
            t if t == SDL_EVENT_GAMEPAD_BUTTON_DOWN.0 || t == SDL_EVENT_GAMEPAD_BUTTON_UP.0 => {
                // SAFETY: `type` says this is a gamepad button event.
                let e = unsafe { event.gbutton };
                if let (Some(pad), Some(button)) = (
                    self.pads.get(&e.which.0),
                    Button::from_index(usize::from(e.button)),
                ) {
                    out.emit(Event::Button {
                        device: pad.id,
                        seat: None,
                        button,
                        down: e.down,
                        time_ns: e.timestamp,
                    });
                }
            }
            t if t == SDL_EVENT_JOYSTICK_BUTTON_DOWN.0
                || t == SDL_EVENT_JOYSTICK_BUTTON_UP.0
                || t == SDL_EVENT_JOYSTICK_AXIS_MOTION.0 =>
            {
                if let Some(event) = self.beyond_mapping(t, event) {
                    out.emit(event);
                }
            }
            t if t == SDL_EVENT_GAMEPAD_AXIS_MOTION.0 => {
                // SAFETY: `type` says this is a gamepad axis event.
                let e = unsafe { event.gaxis };
                if let (Some(pad), Some(axis)) = (
                    self.pads.get(&e.which.0),
                    Axis::from_index(usize::from(e.axis)),
                ) {
                    out.emit(Event::Axis {
                        device: pad.id,
                        seat: None,
                        axis,
                        value: f32::from(e.value) / f32::from(i16::MAX),
                        time_ns: e.timestamp,
                    });
                }
            }
            t if t == SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN.0
                || t == SDL_EVENT_GAMEPAD_TOUCHPAD_MOTION.0
                || t == SDL_EVENT_GAMEPAD_TOUCHPAD_UP.0 =>
            {
                // SAFETY: `type` says this is a gamepad touchpad event.
                let e = unsafe { event.gtouchpad };
                if let Some(event) = self.touchpad(t, &e) {
                    out.emit(event);
                }
            }
            t if t == SDL_EVENT_GAMEPAD_SENSOR_UPDATE.0 => {
                // SAFETY: `type` says this is a gamepad sensor event.
                let e = unsafe { event.gsensor };
                if let Some(event) = self.sensor(&e) {
                    out.emit(event);
                }
            }
            t if t == SDL_EVENT_JOYSTICK_BATTERY_UPDATED.0 => {
                // SAFETY: `type` says this is a joystick battery event.
                let e = unsafe { event.jbattery };
                if let Some(pad) = self.pads.get(&e.which.0) {
                    // SAFETY: the pad is open.
                    let state = unsafe { SDL_GetGamepadConnectionState(pad.handle.as_ptr()) };
                    out.changed(
                        pad.id,
                        describe::power(e.state, e.percent),
                        describe::connection(state),
                    );
                }
            }
            // SDL_EVENT_USER is `wake`: nothing to do but return.
            _ => {}
        }
    }

    /// What a raw joystick event of type `t` carries beyond the pad's
    /// mapping: an extra button, or a button's pressure.
    fn beyond_mapping(&self, t: u32, event: &SDL_Event) -> Option<Event> {
        if t == SDL_EVENT_JOYSTICK_AXIS_MOTION.0 {
            // SAFETY: `type` says this is a joystick axis event.
            let e = unsafe { event.jaxis };
            let pad = self.pads.get(&e.which.0)?;
            let index = e.axis.checked_sub(pad.pressure?)?;
            Some(Event::Pressure {
                device: pad.id,
                seat: None,
                button: *Button::PRESSURE.get(usize::from(index))?,
                value: (f32::from(e.value) + 32768.0) / 65535.0,
                time_ns: e.timestamp,
            })
        } else {
            // SAFETY: `type` says this is a joystick button event.
            let e = unsafe { event.jbutton };
            let pad = self.pads.get(&e.which.0)?;
            let index = pad.extra.iter().position(|&raw| raw == e.button)?;
            Some(Event::ExtraButton {
                device: pad.id,
                seat: None,
                index: u8::try_from(index).ok()?,
                down: e.down,
                time_ns: e.timestamp,
            })
        }
    }

    /// A touchpad event of type `t`.
    fn touchpad(&self, t: u32, e: &SDL_GamepadTouchpadEvent) -> Option<Event> {
        let phase = if t == SDL_EVENT_GAMEPAD_TOUCHPAD_DOWN.0 {
            Phase::Down
        } else if t == SDL_EVENT_GAMEPAD_TOUCHPAD_UP.0 {
            Phase::Up
        } else {
            Phase::Moved
        };
        Some(Event::Touchpad {
            device: self.pads.get(&e.which.0)?.id,
            seat: None,
            pad: u8::try_from(e.touchpad).ok()?,
            finger: u8::try_from(e.finger).ok()?,
            phase,
            x: e.x,
            y: e.y,
            pressure: e.pressure,
            time_ns: e.timestamp,
        })
    }

    fn sensor(&self, e: &SDL_GamepadSensorEvent) -> Option<Event> {
        let sensor = match SDL_SensorType(e.sensor) {
            SDL_SENSOR_GYRO => Sensor::Gyro,
            SDL_SENSOR_ACCEL => Sensor::Accel,
            _ => return None,
        };
        Some(Event::Sensor {
            device: self.pads.get(&e.which.0)?.id,
            seat: None,
            sensor,
            data: e.data,
            time_ns: e.sensor_timestamp,
        })
    }

    /// Opens pad `which` and registers it.
    fn open(&mut self, which: SDL_JoystickID, out: &mut Producer) {
        if self.pads.contains_key(&which.0) {
            return;
        }
        // SAFETY: SDL is up; `which` came from SDL; null on failure.
        let Some(handle) = NonNull::new(unsafe { SDL_OpenGamepad(which) }) else {
            return;
        };
        let id = out.next_id();
        // SAFETY: `handle` is an open gamepad; it stays open while read.
        let mut device = unsafe { describe::describe(handle.as_ptr(), which, id) };
        // SAFETY: as above.
        let extra = unsafe { describe::extra_buttons(handle.as_ptr()) };
        device.extra_buttons = u8::try_from(extra.len()).unwrap_or(u8::MAX);
        let pressure = device.family.and_then(|family| {
            // SAFETY: as above.
            unsafe { describe::pressure_axes(handle.as_ptr(), family) }
        });
        if pressure.is_some() {
            device.controls.insert(Controls::PRESSURE);
        }
        let caps = device.caps;
        let unseated = self.unseated(device.family, caps);
        if self.sensors {
            for sensor in [SDL_SENSOR_GYRO, SDL_SENSOR_ACCEL] {
                // SAFETY: open gamepad; turning on a missing sensor fails
                // harmlessly.
                unsafe { SDL_SetGamepadSensorEnabled(handle.as_ptr(), sensor, true) };
            }
        }
        self.pads.insert(
            which.0,
            Pad {
                handle,
                id,
                caps,
                audio: sony::Audio::default(),
                extra,
                pressure,
                unseated,
            },
        );
        out.add(device);
        // The player lights show the seat: a remembered pad has taken its
        // seat already, any other has none until claimed. SDL would show
        // its own count of pads instead.
        if caps.contains(Caps::PLAYER_LED) {
            let index = out
                .hub()
                .seat_of(id)
                .map_or(unseated, |seat| c_int::from(seat.index()));
            // SAFETY: `handle` is the open gamepad just added.
            unsafe { SDL_SetGamepadPlayerIndex(handle.as_ptr(), index) };
        }
    }

    /// The player index that turns a new pad's player lights off (on Wii
    /// pads SDL then lights all four, as it does for the eighth seat). SDL's
    /// own is -1, but its PS3 driver for Sony's Windows driver (and
    /// DsHidMini) then writes past its report (SDL 3.4); any index past the
    /// four lights turns them all off there. The seats end before
    /// [`SeatId::COUNT`], and each such pad gets an index of its own: SDL
    /// moves a pad whose index another takes to the first free one, which
    /// would light it.
    fn unseated(&self, family: Option<Family>, caps: Caps) -> c_int {
        if !(cfg!(windows) && family == Some(Family::Ps3) && caps.contains(Caps::PLAYER_LED)) {
            return -1;
        }
        let taken: Vec<c_int> = self.pads.values().map(|pad| pad.unseated).collect();
        // One more index than pads always holds a free one.
        let first = c_int::from(SeatId::COUNT);
        let end = first.saturating_add(c_int::try_from(taken.len()).unwrap_or(c_int::MAX));
        (first..=end)
            .find(|index| !taken.contains(index))
            .unwrap_or(-1)
    }

    /// Carries out a command from the application.
    ///
    /// # Errors
    /// SDL's reason when the pad refused it; a pad already gone is no error.
    pub(crate) fn run(&mut self, command: Command) -> Result<(), String> {
        let Some(pad) = self.pads.values_mut().find(|p| p.id == command.device()) else {
            return Ok(());
        };
        let handle = pad.handle.as_ptr();
        let effect = |report: &[u8]| {
            let len = c_int::try_from(report.len()).unwrap_or(0);
            // SAFETY: `handle` is an open gamepad and `report` lives for
            // the call, which copies it.
            unsafe { SDL_SendGamepadEffect(handle, report.as_ptr().cast(), len) }
        };
        // SAFETY: `handle` is an open gamepad; these calls report failure
        // (no motor, no LED) by their result.
        let sent = unsafe {
            match command {
                Command::Rumble { low, high, ms, .. } => SDL_RumbleGamepad(handle, low, high, ms),
                Command::TriggerRumble {
                    left, right, ms, ..
                } => SDL_RumbleGamepadTriggers(handle, left, right, ms),
                Command::Led { rgb: [r, g, b], .. } => SDL_SetGamepadLED(handle, r, g, b),
                Command::PlayerIndex { index, .. } => {
                    SDL_SetGamepadPlayerIndex(handle, index.map_or(pad.unseated, c_int::from))
                }
                Command::TriggerEffect {
                    side, effect: e, ..
                } if pad.caps.contains(Caps::ADAPTIVE_TRIGGERS) => {
                    effect(&sony::trigger_report(side, e))
                }
                Command::Audio { control, .. } if pad.caps.contains(Caps::AUDIO) => {
                    pad.audio.set(control);
                    effect(&pad.audio.report())
                }
                Command::Sensors { on, .. } => {
                    let gyro = SDL_SetGamepadSensorEnabled(handle, SDL_SENSOR_GYRO, on);
                    // A pad without an accelerometer still has its gyro.
                    SDL_SetGamepadSensorEnabled(handle, SDL_SENSOR_ACCEL, on);
                    gyro
                }
                // The hub checked the caps; nothing to send.
                Command::TriggerEffect { .. } | Command::Audio { .. } => true,
            }
        };
        if sent { Ok(()) } else { Err(error()) }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        for pad in self.pads.values() {
            // SAFETY: each pad was opened here and is closed once.
            unsafe { SDL_CloseGamepad(pad.handle.as_ptr()) };
        }
        let mut alive = ALIVE.lock().unwrap_or_else(PoisonError::into_inner);
        *alive = false;
        // SAFETY: nothing of SDL is used after this; `wake` checks `ALIVE`,
        // held here.
        unsafe { SDL_Quit() };
    }
}
