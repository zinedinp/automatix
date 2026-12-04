//! A controller's parts in generic terms, one file each: what they are
//! called, the [`Controls`](super::Controls) they make up, and how to read
//! them from a [`State`](super::State).
//!
//! | Part | File |
//! |---|---|
//! | every button, face buttons, paddles | `buttons.rs` |
//! | every axis | `axis.rs` |
//! | d-pad | `dpad.rs` |
//! | sticks, dead zones | `stick.rs` |
//! | bumpers, triggers, adaptive trigger effects | `shoulder.rs` |
//! | touchpad, scaling it to an area | `touchpad.rs` |
//! | gyro, accelerometer | `motion.rs` |
//! | rumble motors | `rumble.rs` |
//! | headphones, speaker, microphone | `audio.rs` |

mod audio;
mod axis;
mod buttons;
mod dpad;
mod motion;
mod rumble;
mod shoulder;
mod stick;
mod touchpad;

pub(crate) use audio::AudioControl;
pub use audio::{
    AudioFormat, AudioLink, AudioRoute, AudioSupport, Channel, Codec, MicLight, Transport, Volume,
};
pub use axis::Axis;
pub use buttons::{Button, ButtonLayout};
pub use motion::Sensor;
pub(crate) use rumble::{millis, strength};
pub use shoulder::TriggerEffect;
pub use stick::{Deadzone, StickCurve};
pub use touchpad::{FINGERS, Finger, Fit, Rect, TouchMap};

/// Which hand: of the sticks, bumpers and triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}
