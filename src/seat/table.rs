//! The seat table: who owns which device, who is remembered, and routing
//! events to their seat.

use std::collections::{HashMap, HashSet};

use super::{Claim, Mode, SeatId, VirtualPolicy};
use crate::device::{Device, DeviceId, Kind, Origin};
use crate::event::Event;

/// An event with the seat filled in, and the notice it caused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Routed {
    pub(crate) event: Option<Event>,
    pub(crate) notice: Option<Event>,
}

#[derive(Clone, Copy, Debug)]
struct Known {
    kind: Kind,
    origin: Origin,
    key_hash: u64,
}

/// The seat table.
#[derive(Debug, Default)]
pub(crate) struct Seats {
    mode: Mode,
    policy: VirtualPolicy,
    known: HashMap<DeviceId, Known>,
    owner: HashMap<DeviceId, SeatId>,
    /// Device keys (hashed) remembered for a seat.
    remembered: HashMap<u64, SeatId>,
    /// Devices whose [`Event::UnclaimedActivity`] went out.
    announced: HashSet<DeviceId>,
}

fn key_hash(key: &str) -> u64 {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(key)
}

impl Seats {
    pub(crate) fn new(mode: Mode, policy: VirtualPolicy) -> Self {
        Self {
            mode,
            policy,
            ..Self::default()
        }
    }

    pub(crate) const fn mode(&self) -> Mode {
        self.mode
    }

    /// Switching to [`Mode::Single`] moves every device to seat 0.
    pub(crate) fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if mode == Mode::Single {
            for seat in self.owner.values_mut() {
                *seat = SeatId::FIRST;
            }
        }
    }

    pub(crate) fn seat_of(&self, device: DeviceId) -> Option<SeatId> {
        self.owner.get(&device).copied()
    }

    /// The devices `seat` owns.
    pub(crate) fn devices_of(&self, seat: SeatId) -> impl Iterator<Item = DeviceId> + '_ {
        self.owner
            .iter()
            .filter(move |&(_, &s)| s == seat)
            .map(|(&d, _)| d)
    }

    /// The first seat no device owns; in [`Mode::Single`] always seat 0.
    pub(crate) fn free_seat(&self) -> Option<SeatId> {
        match self.mode {
            Mode::Single => Some(SeatId::FIRST),
            Mode::Shared => SeatId::ALL
                .into_iter()
                .find(|seat| !self.owner.values().any(|s| s == seat)),
        }
    }

    const fn blocked(&self, origin: Origin) -> bool {
        origin.is_virtual() && matches!(self.policy, VirtualPolicy::Block)
    }

    /// Whether `device`'s input is dropped by the [`VirtualPolicy`].
    pub(crate) fn is_blocked(&self, device: DeviceId) -> bool {
        self.known
            .get(&device)
            .is_some_and(|k| self.blocked(k.origin))
    }

    /// A device appeared: remembered ones take their seat, and in
    /// [`Mode::Single`] keyboards, mice and touch screens take seat 0.
    pub(crate) fn added(&mut self, device: &Device) {
        let key_hash = key_hash(&device.key());
        self.known.insert(
            device.id,
            Known {
                kind: device.kind,
                origin: device.origin,
                key_hash,
            },
        );
        if self.blocked(device.origin) {
            return;
        }
        let seat = match (self.remembered.get(&key_hash), self.mode) {
            (Some(_), Mode::Single) => Some(SeatId::FIRST),
            (Some(&seat), Mode::Shared) => Some(seat),
            (None, Mode::Single) if device.kind != Kind::Gamepad => Some(SeatId::FIRST),
            (None, _) => None,
        };
        if let Some(seat) = seat {
            self.owner.insert(device.id, seat);
        }
    }

    pub(crate) fn removed(&mut self, device: DeviceId) {
        self.known.remove(&device);
        self.owner.remove(&device);
        self.announced.remove(&device);
    }

    /// Gives `device` to `seat` (seat 0 in [`Mode::Single`]).
    pub(crate) fn claim(&mut self, device: DeviceId, seat: SeatId, confirmed: bool) -> Claim {
        let Some(known) = self.known.get(&device) else {
            return Claim::Unknown;
        };
        if known.origin.is_virtual() {
            match self.policy {
                VirtualPolicy::Block => return Claim::Blocked,
                VirtualPolicy::ConfirmOnClaim if !confirmed => return Claim::NeedsConfirmation,
                _ => {}
            }
        }
        let seat = if self.mode == Mode::Single {
            SeatId::FIRST
        } else {
            seat
        };
        self.owner.insert(device, seat);
        self.announced.remove(&device);
        Claim::Claimed
    }

    /// Takes `device` from its seat; it may announce itself again.
    pub(crate) fn release(&mut self, device: DeviceId) {
        self.owner.remove(&device);
        self.announced.remove(&device);
    }

    /// Remembers `key` (a [`Device::key`]) for `seat`: such a device takes
    /// it without asking from now on.
    pub(crate) fn remember(&mut self, key: &str, seat: SeatId) {
        self.remembered.insert(key_hash(key), seat);
    }

    pub(crate) fn forget(&mut self, key: &str) {
        self.remembered.remove(&key_hash(key));
    }

    /// Whether `device` is remembered.
    pub(crate) fn is_remembered(&self, device: DeviceId) -> bool {
        self.known
            .get(&device)
            .is_some_and(|k| self.remembered.contains_key(&k.key_hash))
    }

    /// Fills in the seat; a press on an unowned device announces it once.
    pub(crate) fn route(&mut self, event: Event) -> Routed {
        let device = event.device();
        if matches!(
            event,
            Event::Added(_) | Event::Removed(_) | Event::Changed(_) | Event::UnclaimedActivity(_)
        ) {
            return Routed {
                event: Some(event),
                notice: None,
            };
        }
        if self.is_blocked(device) {
            return Routed {
                event: None,
                notice: None,
            };
        }
        let seat = self.seat_of(device);
        let notice = (seat.is_none() && event.is_press() && self.announced.insert(device))
            .then_some(Event::UnclaimedActivity(device));
        Routed {
            event: Some(event.with_seat(seat)),
            notice,
        }
    }

    /// Whether `seat` should pause while the window lacks focus.
    pub(crate) fn pauses_on_focus_loss(&self, seat: SeatId) -> bool {
        match self.mode {
            Mode::Single => true,
            Mode::Shared => self.devices_of(seat).any(|d| {
                self.known
                    .get(&d)
                    .is_some_and(|k| matches!(k.kind, Kind::Keyboard | Kind::Mouse))
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{Axis, Button};

    fn device(id: u64, kind: Kind, origin: Origin) -> Device {
        let mut device = Device::new(DeviceId(id), kind, format!("dev{id}"));
        device.origin = origin;
        device
    }

    fn press(id: u64) -> Event {
        Event::Button {
            device: DeviceId(id),
            seat: None,
            button: Button::South,
            down: true,
            time_ns: 0,
        }
    }

    #[test]
    fn single_mode_gives_desktop_devices_seat_0_and_asks_for_pads() {
        let mut seats = Seats::new(Mode::Single, VirtualPolicy::Allow);
        seats.added(&device(1, Kind::Keyboard, Origin::Physical));
        seats.added(&device(2, Kind::Gamepad, Origin::Physical));
        assert_eq!(seats.seat_of(DeviceId(1)), Some(SeatId::FIRST));
        assert_eq!(seats.seat_of(DeviceId(2)), None);

        let routed = seats.route(press(2));
        assert_eq!(routed.notice, Some(Event::UnclaimedActivity(DeviceId(2))));
        assert_eq!(routed.event.and_then(|e| e.seat()), None);
        assert_eq!(seats.route(press(2)).notice, None, "announced once");

        assert_eq!(seats.claim(DeviceId(2), SeatId(3), false), Claim::Claimed);
        assert_eq!(
            seats.seat_of(DeviceId(2)),
            Some(SeatId::FIRST),
            "single has one seat"
        );
        assert_eq!(
            seats.route(press(2)).event.and_then(|e| e.seat()),
            Some(SeatId::FIRST)
        );
    }

    #[test]
    fn drift_never_announces() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::Allow);
        seats.added(&device(1, Kind::Gamepad, Origin::Physical));
        let drift = Event::Axis {
            device: DeviceId(1),
            seat: None,
            axis: Axis::LeftX,
            value: 0.2,
            time_ns: 0,
        };
        assert_eq!(seats.route(drift).notice, None);
        let release = Event::Button {
            device: DeviceId(1),
            seat: None,
            button: Button::South,
            down: false,
            time_ns: 0,
        };
        assert_eq!(seats.route(release).notice, None);
    }

    #[test]
    fn eight_players_fill_eight_seats() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::Allow);
        for id in 0..8 {
            seats.added(&device(id, Kind::Gamepad, Origin::Physical));
            let seat = seats.free_seat().expect("a seat is free");
            assert_eq!(u64::from(seat.index()), id, "seats fill in order");
            assert_eq!(seats.claim(DeviceId(id), seat, false), Claim::Claimed);
        }
        assert_eq!(seats.free_seat(), None, "all eight taken");
        seats.release(DeviceId(3));
        assert_eq!(seats.free_seat(), Some(SeatId(3)));
        for (id, seat) in SeatId::ALL.into_iter().enumerate() {
            let owned: Vec<DeviceId> = seats.devices_of(seat).collect();
            let expected = if id == 3 {
                vec![]
            } else {
                vec![DeviceId(id as u64)]
            };
            assert_eq!(owned, expected, "{seat}");
        }
    }

    #[test]
    fn remembered_devices_take_their_seat_without_asking() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::Allow);
        let pad = device(5, Kind::Gamepad, Origin::Physical);
        seats.remember(&pad.key(), SeatId(7));
        seats.added(&pad);
        assert!(seats.is_remembered(pad.id));
        assert_eq!(seats.seat_of(pad.id), Some(SeatId(7)));
        assert_eq!(seats.route(press(5)).notice, None);
        seats.forget(&pad.key());
        assert!(!seats.is_remembered(pad.id));
    }

    #[test]
    fn virtual_devices_follow_the_policy() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::ConfirmOnClaim);
        seats.added(&device(1, Kind::Gamepad, Origin::Remapper));
        assert_eq!(
            seats.claim(DeviceId(1), SeatId(1), false),
            Claim::NeedsConfirmation
        );
        assert_eq!(seats.claim(DeviceId(1), SeatId(1), true), Claim::Claimed);
        assert_eq!(seats.claim(DeviceId(9), SeatId(1), true), Claim::Unknown);

        let mut seats = Seats::new(Mode::Single, VirtualPolicy::Block);
        seats.added(&device(1, Kind::Keyboard, Origin::Remapper));
        assert!(seats.is_blocked(DeviceId(1)));
        assert_eq!(seats.seat_of(DeviceId(1)), None);
        assert_eq!(
            seats.claim(DeviceId(1), SeatId::FIRST, true),
            Claim::Blocked
        );
        let routed = seats.route(press(1));
        assert_eq!(
            routed,
            Routed {
                event: None,
                notice: None
            }
        );
    }

    #[test]
    fn only_seats_with_a_keyboard_or_mouse_pause_when_shared() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::Allow);
        seats.added(&device(1, Kind::Mouse, Origin::Physical));
        seats.added(&device(2, Kind::Gamepad, Origin::Physical));
        seats.claim(DeviceId(1), SeatId(0), false);
        seats.claim(DeviceId(2), SeatId(1), false);
        assert!(seats.pauses_on_focus_loss(SeatId(0)));
        assert!(!seats.pauses_on_focus_loss(SeatId(1)));
        seats.set_mode(Mode::Single);
        assert!(seats.pauses_on_focus_loss(SeatId(1)));
        assert_eq!(seats.seat_of(DeviceId(2)), Some(SeatId::FIRST));
    }

    #[test]
    fn removal_forgets_the_owner() {
        let mut seats = Seats::new(Mode::Shared, VirtualPolicy::Allow);
        seats.added(&device(1, Kind::Gamepad, Origin::Physical));
        seats.claim(DeviceId(1), SeatId(1), false);
        seats.removed(DeviceId(1));
        assert_eq!(seats.seat_of(DeviceId(1)), None);
        assert_eq!(seats.claim(DeviceId(1), SeatId(1), false), Claim::Unknown);
    }
}
