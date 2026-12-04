//! The sticks: two axes each (down positive), a click, and the dead zone
//! that keeps a drifting stick still.

use super::Side;
use crate::controller::{Axis, Button, Controls, State};

impl Axis {
    /// The x and y axes of `side`'s stick.
    #[must_use]
    pub const fn stick(side: Side) -> [Self; 2] {
        match side {
            Side::Left => [Self::LeftX, Self::LeftY],
            Side::Right => [Self::RightX, Self::RightY],
        }
    }

    /// The stick this axis belongs to; `None` for the triggers.
    #[must_use]
    pub const fn stick_side(self) -> Option<Side> {
        match self {
            Self::LeftX | Self::LeftY => Some(Side::Left),
            Self::RightX | Self::RightY => Some(Side::Right),
            Self::LeftTrigger | Self::RightTrigger => None,
        }
    }
}

/// A stick's dead zone: how far it must move before it counts, and from
/// where on it counts as fully pushed.
///
/// Radial, so the same in every direction, and rescaled: just past `inner`
/// the stick reads close to 0 and rises smoothly, rather than jumping to
/// `inner`. The hub applies it to every stick
/// ([`Builder::deadzone`](crate::Builder::deadzone),
/// [`Automatix::set_deadzone`](crate::Automatix::set_deadzone)), so events,
/// [`State`] and snapshots all see the result, and a stick resting inside
/// it sends no events at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deadzone {
    /// Below this distance from the centre (0..1) the stick reads 0: drift,
    /// and a worn stick's off-centre rest.
    pub inner: f32,
    /// From this distance on the stick reads fully pushed: pads that never
    /// quite reach 1, mostly on the diagonals.
    pub outer: f32,
}

impl Deadzone {
    /// The raw stick.
    pub const NONE: Self = Self {
        inner: 0.0,
        outer: 1.0,
    };
    /// What the hub uses unless told otherwise: enough for most pads'
    /// drift.
    pub const DEFAULT: Self = Self {
        inner: 0.1,
        outer: 0.95,
    };

    /// A stick's x and y (-1..=1) through the dead zone.
    #[must_use]
    pub fn apply(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let inner = self.inner.clamp(0.0, 0.99);
        let outer = self.outer.clamp(inner + 0.01, 1.0);
        let length = x.hypot(y);
        if length <= inner {
            return [0.0, 0.0];
        }
        let scale = ((length - inner) / (outer - inner)).min(1.0) / length;
        [(x * scale).clamp(-1.0, 1.0), (y * scale).clamp(-1.0, 1.0)]
    }
}

impl Default for Deadzone {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How a stick's distance from the centre turns into its value, after the
/// dead zone; the direction stays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StickCurve {
    /// As far as it is pushed.
    #[default]
    Linear,
    /// The distance to this power (1..=4): finer near the centre, for
    /// aiming.
    Exponential(f32),
    /// Fine near the centre and near the edge, quick between (a
    /// smoothstep): small corrections and fast turns from one stick.
    Classic,
}

impl StickCurve {
    /// A stick's x and y (-1..=1) through the curve.
    #[must_use]
    pub fn apply(self, [x, y]: [f32; 2]) -> [f32; 2] {
        let length = x.hypot(y);
        if length <= 0.0 || self == Self::Linear {
            return [x, y];
        }
        let d = length.min(1.0);
        let curved = match self {
            Self::Linear => d,
            Self::Exponential(power) => d.powf(power.clamp(1.0, 4.0)),
            Self::Classic => d * d * 2.0f32.mul_add(-d, 3.0),
        };
        let scale = curved / length;
        [(x * scale).clamp(-1.0, 1.0), (y * scale).clamp(-1.0, 1.0)]
    }

    /// Packed into 64 bits, for an atomic.
    pub(crate) fn pack(self) -> u64 {
        match self {
            Self::Linear => 0,
            Self::Exponential(power) => 1 << 32 | u64::from(power.to_bits()),
            Self::Classic => 2 << 32,
        }
    }

    pub(crate) fn unpack(packed: u64) -> Self {
        match packed >> 32 {
            1 => Self::Exponential(f32::from_bits(
                u32::try_from(packed & 0xffff_ffff).unwrap_or(0),
            )),
            2 => Self::Classic,
            _ => Self::Linear,
        }
    }
}

impl Button {
    /// Pressing `side`'s stick in.
    #[must_use]
    pub const fn stick_click(side: Side) -> Self {
        match side {
            Side::Left => Self::LeftStick,
            Side::Right => Self::RightStick,
        }
    }
}

impl Controls {
    /// Both sticks, both axes each.
    pub const STICKS: Self = Self::stick(Side::Left).with(Self::stick(Side::Right));

    /// Both axes of `side`'s stick.
    #[must_use]
    pub const fn stick(side: Side) -> Self {
        let [x, y] = Axis::stick(side);
        Self::axis(x).with(Self::axis(y))
    }
}

impl State {
    /// `side`'s stick as x and y in -1..=1, down positive.
    #[must_use]
    pub const fn stick(&self, side: Side) -> [f32; 2] {
        let [x, y] = Axis::stick(side);
        [self.axis(x), self.axis(y)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_is_its_two_axes() {
        let mut state = State::default();
        state.axes[Axis::RightX as usize] = 0.5;
        state.axes[Axis::RightY as usize] = -1.0;
        assert_eq!(state.stick(Side::Right), [0.5, -1.0]);
        assert_eq!(state.stick(Side::Left), [0.0, 0.0]);
        assert!(Controls::STICKS.contains(Controls::stick(Side::Left)));
    }

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn drift_inside_the_dead_zone_reads_zero() {
        let zone = Deadzone {
            inner: 0.1,
            outer: 0.9,
        };
        assert_eq!(zone.apply([0.06, -0.07]), [0.0, 0.0]);
        assert_eq!(zone.apply([0.0, 0.0]), [0.0, 0.0]);
    }

    #[test]
    fn past_the_dead_zone_the_stick_rises_smoothly_and_keeps_its_direction() {
        let zone = Deadzone {
            inner: 0.1,
            outer: 0.9,
        };
        // Just past inner: close to 0, not a jump to 0.1.
        let [x, _] = zone.apply([0.11, 0.0]);
        assert!(x > 0.0 && x < 0.02, "{x}");
        // Halfway between inner and outer reads half.
        assert!(close(zone.apply([0.5, 0.0]), [0.5, 0.0]));
        // Outer and past it read fully pushed, on the diagonal too.
        assert!(close(zone.apply([0.0, -0.95]), [0.0, -1.0]));
        let [dx, dy] = zone.apply([0.7, 0.7]);
        assert!((dx.hypot(dy) - 1.0).abs() < 1e-5 && (dx - dy).abs() < 1e-6);
    }

    #[test]
    fn curves_bend_the_distance_and_keep_the_direction() {
        assert_eq!(StickCurve::Linear.apply([0.3, -0.4]), [0.3, -0.4]);
        let [x, y] = StickCurve::Exponential(2.0).apply([0.3, -0.4]);
        assert!((x.hypot(y) - 0.25).abs() < 1e-5, "0.5 squared");
        assert!((x / y + 0.75).abs() < 1e-5, "same direction");
        let classic = StickCurve::Classic;
        assert!(close(classic.apply([0.5, 0.0]), [0.5, 0.0]));
        assert!(classic.apply([0.1, 0.0])[0] < 0.05);
        assert!(close(classic.apply([0.0, 1.0]), [0.0, 1.0]));
        assert_eq!(classic.apply([0.0, 0.0]), [0.0, 0.0]);
        for curve in [
            StickCurve::Linear,
            StickCurve::Exponential(1.5),
            StickCurve::Classic,
        ] {
            assert_eq!(StickCurve::unpack(curve.pack()), curve);
        }
    }

    #[test]
    fn no_dead_zone_is_the_raw_stick() {
        assert!(close(Deadzone::NONE.apply([0.03, -0.4]), [0.03, -0.4]));
        assert_eq!(Axis::LeftY.stick_side(), Some(Side::Left));
        assert_eq!(Axis::RightTrigger.stick_side(), None);
    }
}
