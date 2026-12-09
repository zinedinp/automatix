//! How devices get in: the drivers that find, open and read them.
//!
//! | Driver | Feature | Devices | Systems |
//! |---|---|---|---|
//! | `sdl/` | `controller` | gamepads: SDL3's joystick, HIDAPI and sensor subsystems | Windows, Linux, macOS, BSD |
//! | `winit_feed.rs` | `winit` | keyboards, mice and touch screens from the window's events | where winit runs |
//!
//! Every `unsafe` of the crate is under `sdl/`. What a driver cannot do on
//! a system, and how to fix it, is in [`diagnostics`](crate::diagnostics).

#[cfg(feature = "controller")]
pub(crate) mod sdl;
#[cfg(feature = "winit")]
pub(crate) mod winit_feed;
