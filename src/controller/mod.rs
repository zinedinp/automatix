//! Controllers (gamepads), organised two ways that do not mix:
//!
//! - **By function**, in generic terms: buttons, d-pad, sticks, shoulders
//!   (with adaptive triggers), touchpad, motion sensors and rumble, each in
//!   a file of its own under `component/`. This is all a game needs to
//!   speak; nothing here knows a vendor.
//! - **By vendor**, under `vendor/`: which product is which [`Family`] (for
//!   button glyphs), and a vendor's own protocols, such as the DualSense's
//!   trigger effects and audio settings.
//!
//! There is no type per controller: pads are found at run time and the
//! driver already maps them all to one layout. A controller is one row in
//! the family table (`family.rs`) and its product ids in its vendor's file.

mod component;
mod controls;
mod family;
mod state;
pub(crate) mod vendor;

pub(crate) use component::{AudioControl, millis, strength};
pub use component::{
    AudioFormat, AudioLink, AudioRoute, AudioSupport, Axis, Button, ButtonLayout, Channel, Codec,
    Deadzone, FINGERS, Finger, Fit, MicLight, Rect, Sensor, Side, StickCurve, TouchMap, Transport,
    TriggerEffect, Volume,
};
pub use controls::{Controls, Requirement};
pub use family::{Family, PadType, classify};
pub(crate) use state::Live;
pub use state::State;
pub use vendor::Vendor;
