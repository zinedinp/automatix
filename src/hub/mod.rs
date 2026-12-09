//! The one input hub of a process: devices, seats, the event queue and the
//! thread that reads the gamepads.
//!
//! | File | Contents |
//! |---|---|
//! | `builder.rs` | [`Builder`], [`Delivery`], the gamepad thread |
//! | `shared.rs` | what every thread shares, [`Status`] |
//! | `producer.rs` | putting events in: checked, recorded, delivered |
//! | `guard.rs` | clamping, rate limits, finding mirrored pads |
//! | `command.rs` | what the gamepad thread does to pads |

mod builder;
mod command;
mod guard;
mod producer;
mod shared;

#[cfg(feature = "winit")]
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
use std::time::Duration;

use crossbeam_queue::ArrayQueue;

pub use builder::{Builder, Callback, Delivery, Waker};
pub(crate) use command::Command;
pub(crate) use producer::Producer;
pub use shared::Status;
use shared::{Hub, lock};

use crate::controller::{
    AudioControl, AudioRoute, ButtonLayout, Deadzone, Live, MicLight, Side, State, StickCurve,
    TriggerEffect, Volume, millis, strength,
};
use crate::device::{Device, DeviceId, Kind};
use crate::diagnostics::{self, Diagnostic, Feature, Host, Inputs};
use crate::error::CommandError;
use crate::event::Event;
use crate::seat::{Claim, Mode, Routed, SeatId, Seats};

/// The input hub: one per process.
pub struct Automatix {
    hub: Arc<Hub>,
    /// Puts in what this thread reads: fed events, polled gamepads.
    producer: Producer,
    worker: Option<std::thread::JoinHandle<()>>,
    /// The driver [`Self::drain`] reads under [`Delivery::Poll`].
    #[cfg(feature = "controller")]
    poll: Option<crate::backend::sdl::Starter>,
    /// winit's devices, by id and kind: on Wayland every device has the
    /// same id, so the keyboard, the mouse and touch are told apart by kind.
    #[cfg(feature = "winit")]
    pub(crate) winit_ids: HashMap<(winit::event::DeviceId, Kind), DeviceId>,
}

impl std::fmt::Debug for Automatix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Automatix")
            .field("status", &self.status())
            .field("devices", &self.hub.read_devices().len())
            .finish_non_exhaustive()
    }
}

/// The events waiting, with their seats filled in.
pub struct Drain<'a> {
    queue: &'a ArrayQueue<Event>,
    seats: MutexGuard<'a, Seats>,
    pending: Option<Event>,
}

impl Iterator for Drain<'_> {
    type Item = Event;

    fn next(&mut self) -> Option<Event> {
        if let Some(event) = self.pending.take() {
            return Some(event);
        }
        loop {
            let Routed { event, notice } = self.seats.route(self.queue.pop()?);
            match (notice, event) {
                (Some(notice), event) => {
                    self.pending = event;
                    return Some(notice);
                }
                (None, Some(event)) => return Some(event),
                (None, None) => {}
            }
        }
    }
}

impl Automatix {
    #[must_use]
    pub const fn builder() -> Builder {
        Builder::new()
    }

    /// The events since the last call. Under [`Delivery::Poll`] this reads
    /// the gamepads first.
    pub fn drain(&mut self) -> Drain<'_> {
        #[cfg(feature = "controller")]
        self.poll_pads();
        Drain {
            queue: &self.hub.queue,
            seats: lock(&self.hub.seats),
            pending: None,
        }
    }

    #[cfg(feature = "controller")]
    fn poll_pads(&mut self) {
        if let Some(starter) = &mut self.poll
            && let Some(backend) = starter.backend(&mut self.producer)
        {
            backend.wait(0, &mut self.producer);
            while let Some(command) = self.hub.commands.pop() {
                if let Err(error) = backend.run(command) {
                    self.hub.command_failed(command.device(), error);
                }
            }
        }
    }

    /// Puts in an event read elsewhere (the windowing layer's keyboard,
    /// mouse and touch).
    pub fn feed(&mut self, event: Event) {
        self.producer.emit(event);
        self.producer.flush();
    }

    /// Registers a device read elsewhere; a gamepad's family comes from its
    /// ids and name.
    pub fn feed_device(
        &mut self,
        kind: Kind,
        name: &str,
        vendor: u16,
        product: u16,
        path: Option<String>,
    ) -> DeviceId {
        let id = self.producer.next_id();
        let mut device = Device::new(id, kind, name);
        device.vendor = vendor;
        device.product = product;
        device.path = path;
        if kind == Kind::Gamepad {
            device.family = Some(crate::controller::classify(
                crate::controller::PadType::Unknown,
                vendor,
                product,
                name,
            ));
        }
        self.producer.add(device);
        id
    }

    pub fn feed_removed(&mut self, device: DeviceId) {
        self.producer.remove(device);
        self.producer.flush();
    }

    #[must_use]
    pub fn status(&self) -> Status {
        self.hub.status()
    }

    /// Why the driver last failed to start.
    #[must_use]
    pub fn last_error(&self) -> Option<String> {
        lock(&self.hub.last_error).clone()
    }

    /// The last command a pad refused since this was last asked, with the
    /// driver's reason. Commands are carried out on the gamepad thread, so
    /// a refusal shows here, not in the command's own result.
    #[must_use]
    pub fn take_command_error(&self) -> Option<(DeviceId, String)> {
        lock(&self.hub.command_error).take()
    }

    /// Events lost to a full queue so far.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.hub.dropped.load(Ordering::Relaxed)
    }

    /// Every device now connected.
    #[must_use]
    pub fn devices(&self) -> Vec<Device> {
        self.hub
            .read_devices()
            .iter()
            .map(|e| e.device.clone())
            .collect()
    }

    #[must_use]
    pub fn device(&self, id: DeviceId) -> Option<Device> {
        self.hub
            .read_devices()
            .iter()
            .find(|e| e.device.id == id)
            .map(|e| e.device.clone())
    }

    /// A gamepad's latest state.
    #[must_use]
    pub fn state(&self, device: DeviceId) -> Option<State> {
        self.hub
            .read_devices()
            .iter()
            .find(|e| e.device.id == device)
            .map(|e| e.live.read())
    }

    /// `device`'s shared state.
    fn live(&self, device: DeviceId) -> Option<Arc<Live>> {
        self.hub
            .read_devices()
            .iter()
            .find(|e| e.device.id == device)
            .map(|e| Arc::clone(&e.live))
    }

    /// Gives `side`'s stick of `device` its own dead zone (a worn stick
    /// that drifts more, a player who wants it finer); it takes effect at
    /// the stick's next movement.
    ///
    /// # Errors
    /// [`CommandError::UnknownDevice`] for a device that is gone.
    pub fn set_deadzone(
        &self,
        device: DeviceId,
        side: Side,
        deadzone: Deadzone,
    ) -> Result<(), CommandError> {
        let live = self.live(device).ok_or(CommandError::UnknownDevice)?;
        live.set_deadzone(side, deadzone);
        Ok(())
    }

    /// The dead zone of `side`'s stick of `device`.
    #[must_use]
    pub fn deadzone(&self, device: DeviceId, side: Side) -> Option<Deadzone> {
        self.live(device).map(|live| live.deadzone(side))
    }

    /// `side`'s stick of `device` as the driver reads it, before the dead
    /// zone: to show a player how far their stick drifts.
    #[must_use]
    pub fn raw_stick(&self, device: DeviceId, side: Side) -> Option<[f32; 2]> {
        self.live(device).map(|live| live.raw_stick(side))
    }

    /// Gives `side`'s stick of `device` a curve, applied after its dead
    /// zone; it takes effect at the stick's next movement.
    ///
    /// # Errors
    /// [`CommandError::UnknownDevice`] for a device that is gone.
    pub fn set_stick_curve(
        &self,
        device: DeviceId,
        side: Side,
        curve: StickCurve,
    ) -> Result<(), CommandError> {
        let live = self.live(device).ok_or(CommandError::UnknownDevice)?;
        live.set_curve(side, curve);
        Ok(())
    }

    /// The curve of `side`'s stick of `device`.
    #[must_use]
    pub fn stick_curve(&self, device: DeviceId, side: Side) -> Option<StickCurve> {
        self.live(device).map(|live| live.curve(side))
    }

    /// Which Nintendo face button is which, for every pad from the next
    /// press on. A button held while it changes stays held under its old
    /// name until let go.
    pub fn set_button_layout(&self, layout: ButtonLayout) {
        self.hub.set_layout(layout);
    }

    #[must_use]
    pub fn button_layout(&self) -> ButtonLayout {
        self.hub.layout()
    }

    /// How far (0.05..=0.95) a trigger is pulled to press its button; it
    /// lets go a quarter below.
    pub fn set_trigger_threshold(&self, threshold: f32) {
        self.hub.trigger_threshold.store(
            builder::clamp_threshold(threshold).to_bits(),
            Ordering::Relaxed,
        );
    }

    #[must_use]
    pub fn trigger_threshold(&self) -> f32 {
        self.hub.trigger_threshold()
    }

    /// Every rumble's strength from now on, 0 (off) to 1 (as asked).
    pub fn set_rumble_scale(&self, scale: f32) {
        self.hub
            .rumble_scale
            .store(builder::clamp_scale(scale).to_bits(), Ordering::Relaxed);
    }

    #[must_use]
    pub fn rumble_scale(&self) -> f32 {
        self.hub.rumble_scale()
    }

    /// Turns `device`'s gyro and accelerometer on or off, whatever
    /// [`Builder::sensors`] said: on only while a game aims with them
    /// saves the pad's battery.
    ///
    /// # Errors
    /// The device is gone, has no gyro (with the reason), or too many
    /// commands are waiting.
    pub fn set_sensors(&self, device: DeviceId, on: bool) -> Result<(), CommandError> {
        self.check(device, Feature::Gyro)?;
        self.command(Command::Sensors { device, on })
    }

    /// The state of every gamepad `seat` owns, as one.
    #[must_use]
    pub fn snapshot(&self, seat: SeatId) -> State {
        let owned: Vec<DeviceId> = lock(&self.hub.seats).devices_of(seat).collect();
        let devices = self.hub.read_devices();
        State::merge(
            devices
                .iter()
                .filter(|e| e.device.kind == Kind::Gamepad && owned.contains(&e.device.id))
                .map(|e| e.live.read()),
        )
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        lock(&self.hub.seats).mode()
    }

    pub fn set_mode(&mut self, mode: Mode) {
        lock(&self.hub.seats).set_mode(mode);
    }

    #[must_use]
    pub fn seat_of(&self, device: DeviceId) -> Option<SeatId> {
        lock(&self.hub.seats).seat_of(device)
    }

    /// The devices `seat` owns.
    #[must_use]
    pub fn seat_devices(&self, seat: SeatId) -> Vec<DeviceId> {
        lock(&self.hub.seats).devices_of(seat).collect()
    }

    /// The first seat no device owns, to offer a new pad; `None` when all
    /// [`SeatId::COUNT`] are taken. Always seat 0 in [`Mode::Single`].
    #[must_use]
    pub fn free_seat(&self) -> Option<SeatId> {
        lock(&self.hub.seats).free_seat()
    }

    /// Gives `device` to `seat`; `confirmed` once the player agreed to a
    /// virtual device. A claimed pad shows its seat on its player lights,
    /// as does a remembered one from the moment it connects; a pad without
    /// a seat shows none.
    pub fn claim(&mut self, device: DeviceId, seat: SeatId, confirmed: bool) -> Claim {
        let claim = lock(&self.hub.seats).claim(device, seat, confirmed);
        if claim == Claim::Claimed {
            let index = self.seat_of(device).map(SeatId::index);
            self.show_seat(device, index);
        }
        claim
    }

    pub fn release(&mut self, device: DeviceId) {
        lock(&self.hub.seats).release(device);
        self.show_seat(device, None);
    }

    /// Shows the seat on a pad's player lights, where it has them.
    fn show_seat(&self, device: DeviceId, index: Option<u8>) {
        if self.check(device, Feature::PlayerLed).is_ok() {
            // Lights are a courtesy: a full queue must not fail the claim.
            let _ = self.command(Command::PlayerIndex { device, index });
        }
    }

    /// Remembers a device key ([`Device::key`]) for `seat`.
    pub fn remember(&mut self, key: &str, seat: SeatId) {
        lock(&self.hub.seats).remember(key, seat);
    }

    pub fn forget(&mut self, key: &str) {
        lock(&self.hub.seats).forget(key);
    }

    #[must_use]
    pub fn is_remembered(&self, device: DeviceId) -> bool {
        lock(&self.hub.seats).is_remembered(device)
    }

    /// Whether `seat` should pause while the window lacks focus.
    #[must_use]
    pub fn pauses_on_focus_loss(&self, seat: SeatId) -> bool {
        lock(&self.hub.seats).pauses_on_focus_loss(seat)
    }

    /// Rumbles a pad: motor strengths in 0..=1 for `duration`, times
    /// [`Self::rumble_scale`].
    ///
    /// # Errors
    /// The device is gone, cannot rumble (with the reason: a streaming
    /// tool's pad may carry none), or too many commands are waiting.
    pub fn rumble(
        &self,
        device: DeviceId,
        low: f32,
        high: f32,
        duration: Duration,
    ) -> Result<(), CommandError> {
        self.check(device, Feature::Rumble)?;
        let scale = self.hub.rumble_scale();
        if scale <= 0.0 {
            return Ok(());
        }
        self.command(Command::Rumble {
            device,
            low: strength(low * scale),
            high: strength(high * scale),
            ms: millis(duration),
        })
    }

    /// Rumbles a pad's triggers (Xbox One and later).
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn trigger_rumble(
        &self,
        device: DeviceId,
        left: f32,
        right: f32,
        duration: Duration,
    ) -> Result<(), CommandError> {
        self.check(device, Feature::TriggerRumble)?;
        let scale = self.hub.rumble_scale();
        if scale <= 0.0 {
            return Ok(());
        }
        self.command(Command::TriggerRumble {
            device,
            left: strength(left * scale),
            right: strength(right * scale),
            ms: millis(duration),
        })
    }

    /// Sets how `side`'s trigger pushes back (DualSense); it stays until
    /// replaced.
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_trigger_effect(
        &self,
        device: DeviceId,
        side: Side,
        effect: TriggerEffect,
    ) -> Result<(), CommandError> {
        self.check(device, Feature::AdaptiveTriggers)?;
        self.command(Command::TriggerEffect {
            device,
            side,
            effect,
        })
    }

    /// Sets where a pad plays the sound the system sends it: headphones,
    /// speaker or both (DualSense). It stays until replaced. A route to the
    /// speaker also turns the speaker up if no volume was set, because the
    /// pad's own speaker volume is too low to hear.
    ///
    /// Sound reaches the pad only over USB, where it is one of the
    /// system's sound cards (see [`AudioRoute`]).
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_audio_route(&self, device: DeviceId, route: AudioRoute) -> Result<(), CommandError> {
        self.audio(device, AudioControl::Route(route))
    }

    /// Sets a pad's headphone or speaker volume, or its microphone's gain,
    /// from 0 (silent) to 1 (DualSense). This is the pad's own amplifier,
    /// after the system's volume for the pad's sound card.
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_volume(
        &self,
        device: DeviceId,
        part: Volume,
        level: f32,
    ) -> Result<(), CommandError> {
        self.audio(device, AudioControl::Volume(part, level))
    }

    /// Turns a pad's microphone off or on again, with the mute button's
    /// light to match (DualSense). The pad does not do this by itself when
    /// the mute button ([`Button::Misc1`](crate::Button::Misc1)) is pressed.
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_mic_muted(&self, device: DeviceId, muted: bool) -> Result<(), CommandError> {
        self.audio(device, AudioControl::MicMuted(muted))
    }

    /// Sets the mute button's light alone, leaving the microphone as it is
    /// (DualSense): to make it pulse while a game listens, for example.
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_mic_light(&self, device: DeviceId, light: MicLight) -> Result<(), CommandError> {
        self.audio(device, AudioControl::MicLight(light))
    }

    fn audio(&self, device: DeviceId, control: AudioControl) -> Result<(), CommandError> {
        self.check(device, Feature::Audio)?;
        self.command(Command::Audio { device, control })
    }

    /// Sets a pad's light bar.
    ///
    /// # Errors
    /// As [`Self::rumble`].
    pub fn set_led(&self, device: DeviceId, rgb: [u8; 3]) -> Result<(), CommandError> {
        self.check(device, Feature::Led)?;
        self.command(Command::Led { device, rgb })
    }

    /// Whether `device` exists and has `feature`.
    fn check(&self, device: DeviceId, feature: Feature) -> Result<(), CommandError> {
        let devices = self.hub.read_devices();
        let entry = devices
            .iter()
            .find(|e| e.device.id == device)
            .ok_or(CommandError::UnknownDevice)?;
        match entry.device.lacks(feature) {
            Some(reason) => Err(CommandError::Unsupported { feature, reason }),
            None => Ok(()),
        }
    }

    fn command(&self, command: Command) -> Result<(), CommandError> {
        self.hub
            .commands
            .push(command)
            .map_err(|_| CommandError::Busy)?;
        if self.worker.is_some() {
            #[cfg(feature = "controller")]
            crate::backend::sdl::wake();
        }
        Ok(())
    }

    /// What keeps devices from working fully, worst first, with fixes for
    /// this system: a driver to install, Steam Input hiding the gyro, a
    /// streaming tool's pad without rumble, a device blocked by the
    /// [`VirtualPolicy`](crate::VirtualPolicy).
    #[must_use]
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let devices = self.devices();
        let hid_seen = lock(&self.hub.hid_seen).clone();
        let blocked: Vec<DeviceId> = {
            let seats = lock(&self.hub.seats);
            devices
                .iter()
                .map(|d| d.id)
                .filter(|&d| seats.is_blocked(d))
                .collect()
        };
        let driver_error = if self.status() == Status::Retrying {
            self.last_error()
        } else {
            None
        };
        diagnostics::diagnose(&Inputs {
            devices: &devices,
            hid_seen: &hid_seen,
            blocked: &blocked,
            driver_error: driver_error.as_deref(),
            host: Host::current(),
            window: self.window(),
        })
    }
}

impl Automatix {
    /// The game's window, as the winit adapter's events show it.
    #[cfg_attr(
        not(feature = "winit"),
        expect(clippy::unused_self, reason = "only the winit adapter sees the window")
    )]
    fn window(&self) -> diagnostics::Window {
        #[cfg(feature = "winit")]
        if let Some(&(id, _)) = self.winit_ids.keys().next() {
            return if crate::backend::winit_feed::is_wayland(id) {
                diagnostics::Window::Wayland
            } else {
                diagnostics::Window::Other
            };
        }
        diagnostics::Window::Unknown
    }
}

impl Drop for Automatix {
    fn drop(&mut self) {
        self.hub.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            #[cfg(feature = "controller")]
            crate::backend::sdl::wake();
            worker.thread().unpark();
            let _ = worker.join();
        }
        #[cfg(feature = "controller")]
        drop(self.poll.take());
        builder::RUNNING.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Button;
    use crate::diagnostics::Reason;
    use crate::error::Error;

    /// The only test that builds a hub: one per process.
    #[test]
    fn one_hub_per_process_that_routes_fed_input() {
        let mut hub = Automatix::builder()
            .mode(Mode::Shared)
            .capacity(16)
            .build()
            .unwrap();
        assert_eq!(
            Automatix::builder().build().unwrap_err(),
            Error::AlreadyRunning
        );
        assert!(hub.devices().iter().all(|d| d.kind == Kind::Gamepad));

        let keyboard = hub.feed_device(Kind::Keyboard, "Keyboard", 0, 0, None);
        let pad = hub.feed_device(Kind::Gamepad, "Pad", 0x054c, 0x0ce6, None);
        hub.claim(keyboard, SeatId::FIRST, false);
        hub.feed(Event::Key {
            device: keyboard,
            seat: None,
            scancode: 30,
            down: true,
        });
        let press = Event::Button {
            device: pad,
            seat: None,
            button: Button::South,
            down: true,
            time_ns: 1,
        };
        hub.feed(press);
        let events: Vec<Event> = hub.drain().collect();
        assert!(events.contains(&Event::Added(keyboard)));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Key {
                seat: Some(SeatId::FIRST),
                ..
            }
        )));
        assert!(events.contains(&Event::UnclaimedActivity(pad)));
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Button { seat: None, .. }))
        );
        assert!(hub.state(pad).unwrap().held(Button::South));

        let seat = hub.free_seat().unwrap();
        assert_eq!(seat, SeatId::new(1).unwrap(), "the keyboard has seat 0");
        assert_eq!(hub.snapshot(seat), State::default());
        assert_eq!(hub.claim(pad, seat, false), Claim::Claimed);
        assert!(hub.snapshot(seat).held(Button::South));

        // A fed pad has no motors: the command says why instead of vanishing.
        assert_eq!(
            hub.rumble(pad, 1.0, 1.0, Duration::from_millis(100)),
            Err(CommandError::Unsupported {
                feature: Feature::Rumble,
                reason: Reason::Hardware
            })
        );
        assert_eq!(
            hub.set_led(DeviceId::from_raw(999), [0, 0, 0]),
            Err(CommandError::UnknownDevice)
        );

        // Drift inside the dead zone sends nothing and leaves the stick at 0;
        // a pad's own dead zone can be finer.
        assert_eq!(hub.deadzone(pad, Side::Left), Some(Deadzone::DEFAULT));
        hub.drain().for_each(drop);
        let drift = |value| Event::Axis {
            device: pad,
            seat: None,
            axis: crate::controller::Axis::LeftX,
            value,
            time_ns: 2,
        };
        hub.feed(drift(0.06));
        assert_eq!(hub.drain().count(), 0, "drift is silent");
        assert_eq!(hub.state(pad).unwrap().stick(Side::Left), [0.0, 0.0]);
        assert_eq!(hub.raw_stick(pad, Side::Left), Some([0.06, 0.0]));
        hub.set_deadzone(pad, Side::Left, Deadzone::NONE).unwrap();
        hub.feed(drift(0.06));
        assert_eq!(hub.state(pad).unwrap().stick(Side::Left), [0.06, 0.0]);
        assert_eq!(hub.drain().count(), 1);
        assert_eq!(
            hub.set_deadzone(DeviceId::from_raw(999), Side::Left, Deadzone::NONE),
            Err(CommandError::UnknownDevice)
        );

        settings(&mut hub, pad);
        #[cfg(all(feature = "winit", feature = "keyboard"))]
        crate::backend::winit_feed::check_wayland(&mut hub);

        // A full queue drops the oldest events.
        for i in 0..40 {
            hub.feed(Event::Key {
                device: keyboard,
                seat: None,
                scancode: i,
                down: false,
            });
        }
        assert_eq!(hub.drain().count(), 16);
        assert!(hub.dropped() >= 24);

        hub.feed_removed(pad);
        assert!(hub.drain().any(|e| e == Event::Removed(pad)));
        assert!(hub.device(pad).is_none());
        drop(hub);
        drop(Automatix::builder().build().unwrap());
    }

    /// Trigger buttons, button layout, curves and rumble strength.
    fn settings(hub: &mut Automatix, pad: DeviceId) {
        // A trigger past its threshold is a button; it lets go a little
        // below, so resting on the threshold does not flicker.
        hub.drain().for_each(drop);
        let pull = |value| Event::Axis {
            device: pad,
            seat: None,
            axis: crate::controller::Axis::RightTrigger,
            value,
            time_ns: 3,
        };
        let trigger = |events: Vec<Event>| {
            events.iter().find_map(|e| match *e {
                Event::Button {
                    button: Button::RightTrigger,
                    down,
                    ..
                } => Some(down),
                _ => None,
            })
        };
        hub.set_trigger_threshold(0.4);
        hub.feed(pull(0.3));
        assert_eq!(trigger(hub.drain().collect()), None);
        hub.feed(pull(0.45));
        assert_eq!(trigger(hub.drain().collect()), Some(true));
        assert!(hub.state(pad).unwrap().held(Button::RightTrigger));
        hub.feed(pull(0.35));
        assert_eq!(trigger(hub.drain().collect()), None, "above the release");
        hub.feed(pull(0.2));
        assert_eq!(trigger(hub.drain().collect()), Some(false));
        assert!((hub.trigger_threshold() - 0.4).abs() < f32::EPSILON);

        // Nintendo's A is South once buttons go by label; other pads keep
        // theirs.
        let switch = hub.feed_device(Kind::Gamepad, "Pro Controller", 0x057e, 0x2009, None);
        hub.drain().for_each(drop);
        let east = |device| Event::Button {
            device,
            seat: None,
            button: Button::East,
            down: true,
            time_ns: 4,
        };
        hub.set_button_layout(ButtonLayout::ByLabel);
        hub.feed(east(switch));
        hub.feed(east(pad));
        let pressed: Vec<(DeviceId, Button)> = hub
            .drain()
            .filter_map(|e| match e {
                Event::Button { device, button, .. } => Some((device, button)),
                _ => None,
            })
            .collect();
        assert_eq!(pressed, [(switch, Button::South), (pad, Button::East)]);
        hub.set_button_layout(ButtonLayout::ByPosition);

        // Curves and rumble strength are settings like the dead zone.
        hub.set_stick_curve(pad, Side::Right, StickCurve::Classic)
            .unwrap();
        assert_eq!(hub.stick_curve(pad, Side::Right), Some(StickCurve::Classic));
        hub.set_rumble_scale(2.0);
        assert!((hub.rumble_scale() - 1.0).abs() < f32::EPSILON, "clamped");
        hub.set_rumble_scale(0.0);
        assert!(
            hub.rumble(pad, 1.0, 1.0, Duration::from_millis(1)).is_err(),
            "a pad without motors still says so"
        );
        hub.feed_removed(switch);
    }
}
