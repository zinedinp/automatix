//! Keyboards and mice, told apart by device.
//!
//! Their events ([`Event::Key`](crate::Event::Key),
//! [`Event::MouseMotion`](crate::Event::MouseMotion), ...) come from the
//! windowing layer: fed in with [`Automatix::feed`](crate::Automatix::feed),
//! or by the winit adapter (feature `winit`).

/// A mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}
