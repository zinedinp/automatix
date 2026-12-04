//! The shoulders: a bumper and a trigger on each side, and what a trigger
//! can push back with (adaptive triggers, the DualSense's).

use super::Side;
use crate::controller::{Axis, Button, Controls, State};

impl Button {
    /// `side`'s bumper (L1, R1, L, R).
    #[must_use]
    pub const fn bumper(side: Side) -> Self {
        match side {
            Side::Left => Self::LeftShoulder,
            Side::Right => Self::RightShoulder,
        }
    }

    /// `side`'s trigger as a button: held while pulled past the threshold.
    #[must_use]
    pub const fn trigger(side: Side) -> Self {
        match side {
            Side::Left => Self::LeftTrigger,
            Side::Right => Self::RightTrigger,
        }
    }
}

impl Axis {
    /// The trigger this axis is; `None` for the sticks.
    #[must_use]
    pub const fn trigger_side(self) -> Option<Side> {
        match self {
            Self::LeftTrigger => Some(Side::Left),
            Self::RightTrigger => Some(Side::Right),
            _ => None,
        }
    }

    /// `side`'s trigger (L2, R2, ZL, ZR).
    #[must_use]
    pub const fn trigger(side: Side) -> Self {
        match side {
            Side::Left => Self::LeftTrigger,
            Side::Right => Self::RightTrigger,
        }
    }
}

impl Controls {
    /// Both bumpers and both triggers.
    pub const SHOULDERS: Self = Self::shoulder(Side::Left).with(Self::shoulder(Side::Right));

    /// `side`'s bumper and trigger.
    #[must_use]
    pub const fn shoulder(side: Side) -> Self {
        Self::button(Button::bumper(side)).with(Self::axis(Axis::trigger(side)))
    }
}

impl State {
    /// How far `side`'s trigger is pulled, 0..=1.
    #[must_use]
    pub const fn trigger(&self, side: Side) -> f32 {
        self.axis(Axis::trigger(side))
    }
}

/// How a trigger pushes back as it is pulled, on pads with adaptive
/// triggers ([`Caps::ADAPTIVE_TRIGGERS`](crate::Caps::ADAPTIVE_TRIGGERS)).
/// An effect lasts until it is replaced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TriggerEffect {
    /// Free movement.
    Off,
    /// Even resistance from `start` (0..=1 of the pull) to the end, with
    /// `force` in 0..=1.
    Resistance { start: f32, force: f32 },
    /// The DualSense's own 11-byte effect block, for effects not named here.
    Raw([u8; 11]),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shoulder_is_a_bumper_and_a_trigger() {
        let mut state = State::default();
        state.axes[Axis::LeftTrigger as usize] = 0.25;
        assert!((state.trigger(Side::Left) - 0.25).abs() < f32::EPSILON);
        assert!(Controls::shoulder(Side::Right).contains(Controls::button(Button::RightShoulder)));
        assert!(Controls::SHOULDERS.contains(Controls::axis(Axis::LeftTrigger)));
    }
}
