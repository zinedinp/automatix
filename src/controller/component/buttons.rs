//! Buttons: every one in a single list in SDL's order (their bits in
//! [`State::buttons`](crate::State::buttons) follow it), and the groups
//! with no file of their own: the face buttons and the back paddles.

use crate::controller::Controls;

/// A gamepad button by its position, in SDL's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Button {
    /// The bottom face button (Xbox A, PlayStation Cross, Nintendo B).
    South,
    East,
    West,
    North,
    Back,
    Guide,
    Start,
    LeftStick,
    RightStick,
    LeftShoulder,
    RightShoulder,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    /// Share, capture, mute or the like.
    Misc1,
    RightPaddle1,
    LeftPaddle1,
    RightPaddle2,
    LeftPaddle2,
    /// The touchpad's click.
    Touchpad,
    Misc2,
    Misc3,
    Misc4,
    Misc5,
    Misc6,
}

impl Button {
    /// Every button, in SDL's order.
    pub const ALL: [Self; 26] = [
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::Back,
        Self::Guide,
        Self::Start,
        Self::LeftStick,
        Self::RightStick,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
        Self::Misc1,
        Self::RightPaddle1,
        Self::LeftPaddle1,
        Self::RightPaddle2,
        Self::LeftPaddle2,
        Self::Touchpad,
        Self::Misc2,
        Self::Misc3,
        Self::Misc4,
        Self::Misc5,
        Self::Misc6,
    ];

    /// The buttons a pad can sense pressure on, in the order SDL's
    /// PlayStation 3 driver reports them.
    pub const PRESSURE: [Self; 10] = [
        Self::South,
        Self::East,
        Self::West,
        Self::North,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::DpadUp,
        Self::DpadDown,
        Self::DpadLeft,
        Self::DpadRight,
    ];

    /// The button at SDL's index.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Its bit in [`State::buttons`](crate::State::buttons).
    #[must_use]
    pub const fn bit(self) -> u64 {
        1 << self as u32
    }

    /// The name glyph assets use (`south`, `dpad_up`, ...).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::North => "north",
            Self::Back => "back",
            Self::Guide => "guide",
            Self::Start => "start",
            Self::LeftStick => "left_stick",
            Self::RightStick => "right_stick",
            Self::LeftShoulder => "left_shoulder",
            Self::RightShoulder => "right_shoulder",
            Self::DpadUp => "dpad_up",
            Self::DpadDown => "dpad_down",
            Self::DpadLeft => "dpad_left",
            Self::DpadRight => "dpad_right",
            Self::Misc1 => "misc1",
            Self::RightPaddle1 => "right_paddle1",
            Self::LeftPaddle1 => "left_paddle1",
            Self::RightPaddle2 => "right_paddle2",
            Self::LeftPaddle2 => "left_paddle2",
            Self::Touchpad => "touchpad",
            Self::Misc2 => "misc2",
            Self::Misc3 => "misc3",
            Self::Misc4 => "misc4",
            Self::Misc5 => "misc5",
            Self::Misc6 => "misc6",
        }
    }
}

impl Controls {
    /// The four face buttons.
    pub const FACE: Self = Self::button(Button::South)
        .with(Self::button(Button::East))
        .with(Self::button(Button::West))
        .with(Self::button(Button::North));
    /// Buttons that sense how hard they are pressed: the PlayStation 3's
    /// face buttons, d-pad and L1/R1. Their pressure comes as
    /// [`Event::Pressure`](crate::Event::Pressure) and in
    /// [`State::pressure`](crate::State::pressure).
    pub const PRESSURE: Self = Self::flag(43);
    /// The four back paddles.
    pub const PADDLES: Self = Self::button(Button::LeftPaddle1)
        .with(Self::button(Button::LeftPaddle2))
        .with(Self::button(Button::RightPaddle1))
        .with(Self::button(Button::RightPaddle2));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_keep_sdl_order() {
        assert_eq!(Button::from_index(0), Some(Button::South));
        assert_eq!(Button::from_index(20), Some(Button::Touchpad));
        assert_eq!(Button::from_index(26), None);
    }
}
