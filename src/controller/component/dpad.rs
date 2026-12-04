//! The d-pad: four buttons, or read as one direction.

use crate::controller::{Button, Controls, State};

impl Controls {
    /// The four directions of the d-pad.
    pub const DPAD: Self = Self::button(Button::DpadUp)
        .with(Self::button(Button::DpadDown))
        .with(Self::button(Button::DpadLeft))
        .with(Self::button(Button::DpadRight));
}

impl State {
    /// The d-pad as a direction like a stick's: x right, y down, each -1, 0
    /// or 1. Opposite directions held together cancel.
    #[must_use]
    pub const fn dpad(&self) -> [i8; 2] {
        [
            direction(self.held(Button::DpadLeft), self.held(Button::DpadRight)),
            direction(self.held(Button::DpadUp), self.held(Button::DpadDown)),
        ]
    }
}

const fn direction(negative: bool, positive: bool) -> i8 {
    match (negative, positive) {
        (true, false) => -1,
        (false, true) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dpad_reads_as_a_direction() {
        let mut state = State::default();
        assert_eq!(state.dpad(), [0, 0]);
        state.buttons = Button::DpadUp.bit() | Button::DpadRight.bit();
        assert_eq!(state.dpad(), [1, -1]);
        state.buttons |= Button::DpadLeft.bit();
        assert_eq!(state.dpad(), [0, -1], "left and right cancel");
    }
}
