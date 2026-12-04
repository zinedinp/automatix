//! Seats: which player owns which device, for up to [`SeatId::COUNT`]
//! (eight) players at one machine.

mod table;

pub(crate) use table::{Routed, Seats};

/// A player's seat: one of [`SeatId::COUNT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SeatId(u8);

impl SeatId {
    /// How many seats there are: players at one machine.
    pub const COUNT: u8 = 8;
    /// The one seat of [`Mode::Single`], the first of [`Mode::Shared`].
    pub const FIRST: Self = Self(0);
    /// Every seat, in order.
    pub const ALL: [Self; Self::COUNT as usize] = [
        Self(0),
        Self(1),
        Self(2),
        Self(3),
        Self(4),
        Self(5),
        Self(6),
        Self(7),
    ];

    /// Seat `index` (from 0), `None` past the last.
    #[must_use]
    pub const fn new(index: u8) -> Option<Self> {
        if index < Self::COUNT {
            Some(Self(index))
        } else {
            None
        }
    }

    /// Its index, from 0: the player number less one.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }
}

impl std::fmt::Display for SeatId {
    /// "Player 1" to "Player 8".
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Player {}", self.0 + 1)
    }
}

/// One player or several at the same machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// One player: every claimed device drives seat 0, losing focus pauses.
    #[default]
    Single,
    /// Up to [`SeatId::COUNT`] players, each device owned by one seat;
    /// input keeps flowing without focus, and only seats with a keyboard or
    /// mouse pause.
    Shared,
}

/// What virtual devices may do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum VirtualPolicy {
    /// Treated like hardware.
    #[default]
    Allow,
    /// Their claims need [`Automatix::claim`](crate::Automatix::claim)'s
    /// `confirmed`: they never take a seat unnoticed.
    ConfirmOnClaim,
    /// Their input is dropped, e.g. in online play where a remapper could
    /// cheat; [`Automatix::diagnostics`](crate::Automatix::diagnostics)
    /// reports each blocked device.
    Block,
}

/// How a claim went.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Claim {
    Claimed,
    /// A virtual device under [`VirtualPolicy::ConfirmOnClaim`]: ask, then
    /// claim again with `confirmed`.
    NeedsConfirmation,
    /// A virtual device under [`VirtualPolicy::Block`].
    Blocked,
    /// No such device.
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_eight_seats() {
        assert_eq!(SeatId::ALL.len(), 8);
        assert_eq!(SeatId::new(7), Some(SeatId::ALL[7]));
        assert_eq!(SeatId::new(8), None);
        assert_eq!(SeatId::ALL[7].to_string(), "Player 8");
        for (i, seat) in SeatId::ALL.iter().enumerate() {
            assert_eq!(usize::from(seat.index()), i);
        }
    }
}
