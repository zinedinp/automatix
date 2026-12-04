//! The set of controls a pad has, and the sets a game asks for. The named
//! sets ([`Controls::FACE`], [`Controls::STICKS`], ...) live with their
//! part under `component/`.

use super::{Axis, Button};

/// A set of controls: buttons, axes, touchpad and motion sensors.
///
/// Bits 0..32 are buttons ([`Button::bit`]), 32..40 axes, 40.. the other
/// parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Controls(u64);

impl Controls {
    pub const EMPTY: Self = Self(0);

    /// Bit `bit`, for the parts that are neither button nor axis.
    pub(crate) const fn flag(bit: u32) -> Self {
        Self(1 << bit)
    }

    /// Just `button`.
    #[must_use]
    pub const fn button(button: Button) -> Self {
        Self(button.bit())
    }

    /// Just `axis`.
    #[must_use]
    pub const fn axis(axis: Axis) -> Self {
        Self(1 << (32 + axis as u32))
    }

    /// Both sets.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every control of `other` is in.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether any control of `other` is in.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Those of `self` not in `other`.
    #[must_use]
    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// The controls a game needs: all of `all`, and one of `any` unless it is
/// empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Requirement {
    pub all: Controls,
    pub any: Controls,
}

impl Requirement {
    /// Two sticks, four shoulder buttons, four face buttons and a d-pad:
    /// first and third person 3D games.
    pub const FULL_3D: Self = Self {
        all: Controls::STICKS
            .with(Controls::SHOULDERS)
            .with(Controls::FACE)
            .with(Controls::DPAD),
        any: Controls::EMPTY,
    };
    /// Two face buttons, start and something to steer with (d-pad or stick):
    /// 2D games, a single Joy-Con held sideways, NES/SNES and Dreamcast pads.
    pub const CLASSIC_2D: Self = Self {
        all: Controls::button(Button::South)
            .with(Controls::button(Button::East))
            .with(Controls::button(Button::Start)),
        any: Controls::button(Button::DpadUp).with(Controls::axis(Axis::LeftX)),
    };
    /// A touchpad or a gyro to point with: games played with a cursor.
    pub const POINTER: Self = Self {
        all: Controls::EMPTY,
        any: Controls::TOUCHPAD.with(Controls::GYRO),
    };

    /// Whether `controls` satisfy it.
    #[must_use]
    pub const fn met_by(self, controls: Controls) -> bool {
        controls.contains(self.all) && (self.any.is_empty() || controls.intersects(self.any))
    }

    /// What of `all` `controls` lack.
    #[must_use]
    pub const fn missing(self, controls: Controls) -> Controls {
        self.all.without(controls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_pad() -> Controls {
        Controls::STICKS
            .with(Controls::SHOULDERS)
            .with(Controls::FACE)
            .with(Controls::DPAD)
            .with(Controls::button(Button::Start))
            .with(Controls::button(Button::Back))
    }

    #[test]
    fn the_parts_take_their_own_bits() {
        let parts = [
            Controls::FACE,
            Controls::DPAD,
            Controls::PADDLES,
            Controls::STICKS,
            Controls::TOUCHPAD,
            Controls::GYRO,
            Controls::ACCEL,
        ];
        for (i, a) in parts.iter().enumerate() {
            for b in &parts[i + 1..] {
                assert!(!a.intersects(*b), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_full_pad_meets_every_profile_but_pointer() {
        let pad = full_pad();
        assert!(Requirement::FULL_3D.met_by(pad));
        assert!(Requirement::CLASSIC_2D.met_by(pad));
        assert!(!Requirement::POINTER.met_by(pad));
        assert!(Requirement::POINTER.met_by(pad.with(Controls::GYRO)));
    }

    #[test]
    fn a_sideways_joy_con_is_only_classic() {
        let joy_con = Controls::FACE
            .with(Controls::axis(Axis::LeftX))
            .with(Controls::axis(Axis::LeftY))
            .with(Controls::button(Button::LeftShoulder))
            .with(Controls::button(Button::RightShoulder))
            .with(Controls::button(Button::Start));
        assert!(Requirement::CLASSIC_2D.met_by(joy_con));
        assert!(!Requirement::FULL_3D.met_by(joy_con));
        let missing = Requirement::FULL_3D.missing(joy_con);
        assert!(missing.contains(Controls::DPAD));
        assert!(missing.contains(Controls::axis(Axis::RightX)));
        assert!(!missing.intersects(Controls::FACE));
    }
}
