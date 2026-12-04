//! What every thread of the hub shares: the queue, the devices and their
//! state, the seats, and the driver's status.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Instant;

use crossbeam_queue::ArrayQueue;

use super::Command;
use super::builder::{Callback, Waker};
use crate::controller::{ButtonLayout, Deadzone, Live, StickCurve};
use crate::device::{Device, DeviceId};
use crate::event::Event;
use crate::seat::Seats;

/// Whether gamepads can be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Built without the `controller` feature.
    Off,
    Starting,
    Ready,
    /// The driver failed to start; tried again with growing pauses
    /// ([`Automatix::diagnostics`](crate::Automatix::diagnostics) says why).
    Retrying,
}

pub(super) struct Entry {
    pub(super) device: Device,
    pub(super) live: Arc<Live>,
}

pub(crate) struct Hub {
    pub(super) queue: ArrayQueue<Event>,
    pub(super) dropped: AtomicU64,
    pub(super) devices: RwLock<Vec<Entry>>,
    pub(super) seats: Mutex<Seats>,
    pub(super) next_id: AtomicU64,
    pub(super) stop: AtomicBool,
    pub(super) status: AtomicU8,
    pub(super) last_error: Mutex<Option<String>>,
    /// The last command a pad refused, and SDL's reason.
    pub(super) command_error: Mutex<Option<(DeviceId, String)>>,
    pub(crate) commands: ArrayQueue<Command>,
    /// HID devices seen, as (vendor, product), for the diagnostics.
    pub(super) hid_seen: Mutex<Vec<(u16, u16)>>,
    pub(super) waker: Option<Waker>,
    pub(super) callback: Option<Callback>,
    #[cfg(feature = "controller")]
    pub(crate) sensors: bool,
    pub(super) epoch: Instant,
    /// Every new stick's dead zone.
    pub(super) deadzone: Deadzone,
    /// Every new stick's curve.
    pub(super) curve: StickCurve,
    /// [`ButtonLayout`] as 0 (by position) or 1 (by label).
    pub(super) layout: AtomicU8,
    /// How far a trigger is pulled to count as pressed, as `f32` bits.
    pub(super) trigger_threshold: AtomicU32,
    /// Every rumble's strength factor, as `f32` bits.
    pub(super) rumble_scale: AtomicU32,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hub {
    #[cfg(feature = "controller")]
    pub(super) fn stopping(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn status(&self) -> Status {
        match self.status.load(Ordering::Acquire) {
            0 => Status::Off,
            1 => Status::Starting,
            2 => Status::Ready,
            _ => Status::Retrying,
        }
    }

    fn set_status(&self, status: Status) {
        self.status.store(status as u8, Ordering::Release);
    }

    pub(crate) fn fail(&self, error: String) {
        *lock(&self.last_error) = Some(error);
        self.set_status(Status::Retrying);
    }

    /// The seat `device` sits on, by claim or because it was remembered.
    #[cfg(feature = "controller")]
    pub(crate) fn seat_of(&self, device: DeviceId) -> Option<crate::seat::SeatId> {
        lock(&self.seats).seat_of(device)
    }

    #[cfg(feature = "controller")]
    pub(crate) fn command_failed(&self, device: DeviceId, error: String) {
        *lock(&self.command_error) = Some((device, error));
    }

    #[cfg(feature = "controller")]
    pub(crate) fn ready(&self) {
        *lock(&self.last_error) = None;
        self.set_status(Status::Ready);
    }

    #[cfg(feature = "controller")]
    pub(crate) fn set_hid_seen(&self, seen: Vec<(u16, u16)>) {
        *lock(&self.hid_seen) = seen;
    }

    pub(super) fn layout(&self) -> ButtonLayout {
        if self.layout.load(Ordering::Relaxed) == 1 {
            ButtonLayout::ByLabel
        } else {
            ButtonLayout::ByPosition
        }
    }

    pub(super) fn set_layout(&self, layout: ButtonLayout) {
        self.layout
            .store(u8::from(layout == ButtonLayout::ByLabel), Ordering::Relaxed);
    }

    pub(super) fn trigger_threshold(&self) -> f32 {
        f32::from_bits(self.trigger_threshold.load(Ordering::Relaxed))
    }

    pub(super) fn rumble_scale(&self) -> f32 {
        f32::from_bits(self.rumble_scale.load(Ordering::Relaxed))
    }

    pub(super) fn now_ns(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }

    pub(super) fn read_devices(&self) -> RwLockReadGuard<'_, Vec<Entry>> {
        self.devices.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn write_devices(&self) -> RwLockWriteGuard<'_, Vec<Entry>> {
        self.devices.write().unwrap_or_else(PoisonError::into_inner)
    }
}
