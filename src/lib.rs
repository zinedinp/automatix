//! # automatix
//!
//! Input devices for games: gamepads, keyboards, mice and touch screens,
//! registered with what they are and can do, and each owned by one of up to
//! eight player seats.
//!
//! - One hub per process ([`Automatix::builder`]), with the way events
//!   arrive chosen once: [`Delivery::Poll`], [`Delivery::Thread`] or
//!   [`Delivery::Callback`]. [`Automatix::snapshot`] reads a seat's latest
//!   state without locks at any time.
//! - [`Mode::Single`]: one player, every claimed device drives seat 0.
//!   [`Mode::Shared`]: up to [`SeatId::COUNT`] players, a device per seat,
//!   input without window focus.
//! - A new pad announces itself with [`Event::UnclaimedActivity`] on its
//!   first press; the game offers it a seat ([`Automatix::free_seat`]) and
//!   [`Automatix::claim`]s it.
//! - Virtual devices (Steam Input, remappers, streaming tools) are marked
//!   ([`Origin`]), held to a [`VirtualPolicy`], and a remapper's copy of a
//!   pad silences the pad. Values are clamped and every device rate-limited.
//! - Per pad and stick: [`Deadzone`], [`StickCurve`], [`ButtonLayout`],
//!   trigger buttons past [`Automatix::set_trigger_threshold`], rumble
//!   strength and sensors on demand.
//! - [`Family`] names the controller for its button glyphs, and
//!   [`Requirement`] says whether a pad has what a game needs.
//! - [`Automatix::diagnostics`] finds what keeps a device from working
//!   fully, with fixes for this system; commands a device cannot carry out
//!   fail with the reason ([`CommandError`]).
//!
//! ## Layout
//!
//! | Module | Contents |
//! |---|---|
//! | [`controller`] | gamepads: their parts in generic terms, and which controller each is, by vendor |
//! | [`keyboard`] | keyboards and mice |
//! | [`touch`] | touch screens |
//! | [`device`] | what any device is: id, kind, origin, capabilities |
//! | [`seat`] | which player owns which device |
//! | [`diagnostics`] | what is wrong or switched off, and how to fix it |
//! | `backend` | the drivers that find and read devices (SDL3, winit) |
//! | `hub` | the one hub of a process: queue, state, delivery |
//!
//! ## Features
//!
//! | Feature | Contents |
//! |---|---|
//! | `controller` | gamepads through SDL3, built from source and linked statically |
//! | `keyboard` | keyboards and mice by device |
//! | `touch` | touch screens |
//! | `winit` | feeds `keyboard` and `touch` from winit |

mod backend;
pub mod controller;
pub mod device;
pub mod diagnostics;
mod error;
pub mod event;
mod hub;
pub mod keyboard;
pub mod seat;
pub mod touch;

pub use controller::{
    AudioFormat, AudioLink, AudioRoute, AudioSupport, Axis, Button, ButtonLayout, Channel, Codec,
    Controls, Deadzone, FINGERS, Family, Finger, Fit, MicLight, PadType, Rect, Requirement, Sensor,
    Side, State, StickCurve, TouchMap, Transport, TriggerEffect, Vendor, Volume,
};
pub use device::{Caps, Connection, Device, DeviceId, Kind, Origin, Power};
pub use diagnostics::{Diagnostic, Feature, Fix, Issue, Reason, Severity};
pub use error::{CommandError, Error};
pub use event::Event;
pub use hub::{Automatix, Builder, Callback, Delivery, Drain, Status, Waker};
pub use keyboard::MouseButton;
pub use seat::{Claim, Mode, SeatId, VirtualPolicy};
pub use touch::Phase;
