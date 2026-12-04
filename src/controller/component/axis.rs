//! Axes: the sticks' and the triggers', in one list in SDL's order (their
//! slots in [`State::axes`](crate::State::axes) follow it).

/// A gamepad axis, in SDL's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Axis {
    LeftX,
    /// Down is positive.
    LeftY,
    RightX,
    /// Down is positive.
    RightY,
    LeftTrigger,
    RightTrigger,
}

impl Axis {
    /// Every axis, in SDL's order.
    pub const ALL: [Self; 6] = [
        Self::LeftX,
        Self::LeftY,
        Self::RightX,
        Self::RightY,
        Self::LeftTrigger,
        Self::RightTrigger,
    ];

    /// The axis at SDL's index.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Whether it rests at 0 and only goes positive.
    #[must_use]
    pub const fn is_trigger(self) -> bool {
        matches!(self, Self::LeftTrigger | Self::RightTrigger)
    }

    /// The name glyph assets use.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::LeftX => "left_x",
            Self::LeftY => "left_y",
            Self::RightX => "right_x",
            Self::RightY => "right_y",
            Self::LeftTrigger => "left_trigger",
            Self::RightTrigger => "right_trigger",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_keep_sdl_order() {
        assert_eq!(Axis::from_index(5), Some(Axis::RightTrigger));
        assert_eq!(Axis::from_index(6), None);
        assert!(Axis::LeftTrigger.is_trigger() && !Axis::LeftY.is_trigger());
    }
}
