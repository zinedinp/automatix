//! What comes out of [`Automatix::drain`](crate::Automatix::drain): one
//! event type for every kind of device.

use crate::controller::{Axis, Button, Sensor};
use crate::device::DeviceId;
use crate::keyboard::MouseButton;
use crate::seat::SeatId;
use crate::touch::Phase;

/// One input event. `seat` is the seat owning the device, if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// A device appeared; [`Automatix::device`](crate::Automatix::device) has it.
    Added(DeviceId),
    Removed(DeviceId),
    /// Its battery or connection changed, or it was found to mirror another.
    Changed(DeviceId),
    /// A device no seat owns pressed a button: offer it a seat. Sent once
    /// per connection until it is claimed.
    UnclaimedActivity(DeviceId),
    Button {
        device: DeviceId,
        seat: Option<SeatId>,
        button: Button,
        down: bool,
        /// Nanoseconds on the driver's clock.
        time_ns: u64,
    },
    /// A button the pad's mapping leaves out: a third-party pad's extra
    /// back buttons, mode keys and the like. `index` counts them from 0 in
    /// the pad's own order, the same for every pad of one model;
    /// [`Device::extra_buttons`](crate::Device::extra_buttons) says how
    /// many there are. Nothing is known about what they are for, so a game
    /// offers them only to players who bind them.
    ExtraButton {
        device: DeviceId,
        seat: Option<SeatId>,
        index: u8,
        down: bool,
        time_ns: u64,
    },
    /// How hard a pressure-sensitive button is pressed, 0..=1: the
    /// PlayStation 3's face buttons, d-pad and L1/R1
    /// ([`Controls::PRESSURE`](crate::Controls::PRESSURE)). It starts
    /// before the button's [`Event::Button`] and goes on while it is held.
    Pressure {
        device: DeviceId,
        seat: Option<SeatId>,
        button: Button,
        value: f32,
        time_ns: u64,
    },
    /// Sticks in -1..=1 (down positive), triggers in 0..=1.
    Axis {
        device: DeviceId,
        seat: Option<SeatId>,
        axis: Axis,
        value: f32,
        time_ns: u64,
    },
    /// A finger on a gamepad's touchpad, x and y in 0..=1.
    Touchpad {
        device: DeviceId,
        seat: Option<SeatId>,
        pad: u8,
        finger: u8,
        phase: Phase,
        x: f32,
        y: f32,
        pressure: f32,
        time_ns: u64,
    },
    Sensor {
        device: DeviceId,
        seat: Option<SeatId>,
        sensor: Sensor,
        data: [f32; 3],
        time_ns: u64,
    },
    /// A key by its platform scancode.
    Key {
        device: DeviceId,
        seat: Option<SeatId>,
        scancode: u32,
        down: bool,
    },
    /// Raw mouse motion, in device units.
    MouseMotion {
        device: DeviceId,
        seat: Option<SeatId>,
        dx: f64,
        dy: f64,
    },
    MouseButton {
        device: DeviceId,
        seat: Option<SeatId>,
        button: MouseButton,
        down: bool,
    },
    /// Wheel steps in lines, or pixels when `pixels`.
    MouseWheel {
        device: DeviceId,
        seat: Option<SeatId>,
        dx: f32,
        dy: f32,
        pixels: bool,
    },
    /// A finger on a touch screen, in window pixels.
    Touch {
        device: DeviceId,
        seat: Option<SeatId>,
        finger: u64,
        phase: Phase,
        x: f64,
        y: f64,
    },
}

impl Event {
    /// The device it is about.
    #[must_use]
    pub const fn device(&self) -> DeviceId {
        match *self {
            Self::Added(device)
            | Self::Removed(device)
            | Self::Changed(device)
            | Self::UnclaimedActivity(device)
            | Self::Button { device, .. }
            | Self::ExtraButton { device, .. }
            | Self::Pressure { device, .. }
            | Self::Axis { device, .. }
            | Self::Touchpad { device, .. }
            | Self::Sensor { device, .. }
            | Self::Key { device, .. }
            | Self::MouseMotion { device, .. }
            | Self::MouseButton { device, .. }
            | Self::MouseWheel { device, .. }
            | Self::Touch { device, .. } => device,
        }
    }

    /// The seat of an input event; `None` for device notices.
    #[must_use]
    pub const fn seat(&self) -> Option<SeatId> {
        match *self {
            Self::Added(_) | Self::Removed(_) | Self::Changed(_) | Self::UnclaimedActivity(_) => {
                None
            }
            Self::Button { seat, .. }
            | Self::ExtraButton { seat, .. }
            | Self::Pressure { seat, .. }
            | Self::Axis { seat, .. }
            | Self::Touchpad { seat, .. }
            | Self::Sensor { seat, .. }
            | Self::Key { seat, .. }
            | Self::MouseMotion { seat, .. }
            | Self::MouseButton { seat, .. }
            | Self::MouseWheel { seat, .. }
            | Self::Touch { seat, .. } => seat,
        }
    }

    /// Whether it is a deliberate press: a button, key, mouse button or
    /// touch going down. Stick drift and sensor noise never are.
    #[must_use]
    pub const fn is_press(&self) -> bool {
        matches!(
            self,
            Self::Button { down: true, .. }
                | Self::ExtraButton { down: true, .. }
                | Self::Key { down: true, .. }
                | Self::MouseButton { down: true, .. }
                | Self::Touch {
                    phase: Phase::Down,
                    ..
                }
        )
    }

    /// The same event owned by `owner`.
    pub(crate) fn with_seat(mut self, owner: Option<SeatId>) -> Self {
        match &mut self {
            Self::Added(_) | Self::Removed(_) | Self::Changed(_) | Self::UnclaimedActivity(_) => {}
            Self::Button { seat, .. }
            | Self::ExtraButton { seat, .. }
            | Self::Pressure { seat, .. }
            | Self::Axis { seat, .. }
            | Self::Touchpad { seat, .. }
            | Self::Sensor { seat, .. }
            | Self::Key { seat, .. }
            | Self::MouseMotion { seat, .. }
            | Self::MouseButton { seat, .. }
            | Self::MouseWheel { seat, .. }
            | Self::Touch { seat, .. } => *seat = owner,
        }
        self
    }
}
