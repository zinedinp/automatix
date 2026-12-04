//! Touch screens.
//!
//! What there is: [`Event::Touch`](crate::Event::Touch) in window pixels,
//! fed from winit (feature `touch`) or by hand.
//!
//! TODO:
//! - a seat's touch state in [`Automatix::snapshot`](crate::Automatix::snapshot),
//!   as gamepad touchpads have;
//! - the screen's size and the window it maps to;
//! - telling a touch screen from a pen.

/// A touch's phase, on a touch screen or a gamepad's touchpad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Down,
    Moved,
    Up,
}
