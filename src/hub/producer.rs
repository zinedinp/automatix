//! Putting events in: checked, recorded into the pad's state, and passed
//! on by queue or callback.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::guard::{self, Budget, Mirrors};
use super::shared::{Entry, Hub, lock};
use crate::controller::{Axis, Button, Live, Side};
#[cfg(feature = "controller")]
use crate::device::{Connection, Power};
use crate::device::{Device, DeviceId};
use crate::event::Event;
use crate::seat::Routed;
use crate::touch::Phase;

/// One thread's way of putting events in: its own rate limits, mirror
/// finder and state handles, so the hot path takes no lock.
pub(crate) struct Producer {
    hub: Arc<Hub>,
    budget: Budget,
    mirrors: Mirrors,
    /// Each device's state, whether it is virtual, and whether its face
    /// buttons sit the Nintendo way.
    live: HashMap<DeviceId, (Arc<Live>, bool, bool)>,
    muted: HashSet<DeviceId>,
    woken: bool,
}

impl Producer {
    pub(super) fn new(hub: Arc<Hub>) -> Self {
        Self {
            hub,
            budget: Budget::default(),
            mirrors: Mirrors::default(),
            live: HashMap::new(),
            muted: HashSet::new(),
            woken: false,
        }
    }

    #[cfg(feature = "controller")]
    pub(crate) fn hub(&self) -> &Hub {
        &self.hub
    }

    /// A fresh device id.
    pub(crate) fn next_id(&self) -> DeviceId {
        DeviceId(self.hub.next_id.fetch_add(1, Ordering::Relaxed))
    }

    /// Registers `device` and announces it.
    pub(crate) fn add(&mut self, device: Device) {
        let id = device.id;
        let is_virtual = device.origin.is_virtual();
        let nintendo = device.family.is_some_and(crate::Family::nintendo_layout);
        let live = Arc::new(Live::new(self.hub.deadzone));
        for side in [Side::Left, Side::Right] {
            live.set_curve(side, self.hub.curve);
        }
        // A virtual pad with a hardware pad's serial is that pad's copy.
        let twin = device
            .serial
            .as_deref()
            .filter(|s| !s.is_empty())
            .and_then(|serial| {
                self.hub.read_devices().iter().find_map(|e| {
                    (e.device.serial.as_deref() == Some(serial)
                        && e.device.origin.is_virtual() != is_virtual)
                        .then_some(e.device.id)
                })
            });
        lock(&self.hub.seats).added(&device);
        self.hub.write_devices().push(Entry {
            device,
            live: Arc::clone(&live),
        });
        self.live.insert(id, (live, is_virtual, nintendo));
        self.deliver(Event::Added(id));
        if let Some(twin) = twin {
            if is_virtual {
                self.mute(twin, id);
            } else {
                self.mute(id, twin);
            }
        }
    }

    /// Unregisters `device`; a pad it mirrored speaks again.
    pub(crate) fn remove(&mut self, device: DeviceId) {
        let unmuted: Vec<DeviceId> = {
            let mut devices = self.hub.write_devices();
            devices.retain(|e| e.device.id != device);
            devices
                .iter_mut()
                .filter(|e| e.device.mirror_of == Some(device))
                .map(|e| {
                    e.device.mirror_of = None;
                    e.device.id
                })
                .collect()
        };
        lock(&self.hub.seats).removed(device);
        self.live.remove(&device);
        self.muted.remove(&device);
        self.budget.forget(device);
        self.mirrors.forget(device);
        self.deliver(Event::Removed(device));
        for id in unmuted {
            self.muted.remove(&id);
            self.deliver(Event::Changed(id));
        }
    }

    /// `device`'s battery or connection changed.
    #[cfg(feature = "controller")]
    pub(crate) fn changed(&mut self, device: DeviceId, power: Power, connection: Connection) {
        let mut devices = self.hub.write_devices();
        if let Some(entry) = devices.iter_mut().find(|e| e.device.id == device)
            && (entry.device.power != power || entry.device.connection != connection)
        {
            entry.device.power = power;
            entry.device.connection = connection;
            drop(devices);
            self.deliver(Event::Changed(device));
        }
    }

    /// `hardware` only mirrors `copy`: its input is dropped.
    fn mute(&mut self, hardware: DeviceId, copy: DeviceId) {
        if !self.muted.insert(hardware) {
            return;
        }
        if let Some(entry) = self
            .hub
            .write_devices()
            .iter_mut()
            .find(|e| e.device.id == hardware)
        {
            entry.device.mirror_of = Some(copy);
        }
        self.deliver(Event::Changed(hardware));
    }

    /// Checks, records and passes on one input event.
    pub(crate) fn emit(&mut self, event: Event) {
        let device = event.device();
        if self.muted.contains(&device) {
            return;
        }
        let time_ns = match event {
            Event::Button { time_ns, .. }
            | Event::ExtraButton { time_ns, .. }
            | Event::Pressure { time_ns, .. }
            | Event::Axis { time_ns, .. }
            | Event::Touchpad { time_ns, .. }
            | Event::Sensor { time_ns, .. } => time_ns,
            _ => self.hub.now_ns(),
        };
        if !self.budget.allow(device, time_ns) {
            return;
        }
        let Some(event) = sanitize(event) else {
            return;
        };
        let (live, is_virtual, nintendo) = match self.live.get(&device) {
            Some((live, is_virtual, nintendo)) => (Some(Arc::clone(live)), *is_virtual, *nintendo),
            None => (None, false, false),
        };
        let event = relabel(event, self.hub.layout(), nintendo);
        if let Event::Button {
            button, down: true, ..
        } = event
            && let Some((hardware, copy)) = self.mirrors.press(device, is_virtual, button, time_ns)
        {
            self.mute(hardware, copy);
            if hardware == device {
                return;
            }
        }
        if let Some(live) = live {
            if let Event::Axis {
                device,
                seat,
                axis,
                value,
                time_ns,
            } = event
                && let Some(side) = axis.stick_side()
            {
                // The dead zone works on both axes at once: one axis moving
                // can change the other's value, and drift inside it changes
                // nothing, so sends nothing.
                let (before, after) = live.stick(side, axis, value);
                for ((axis, before), value) in Axis::stick(side).into_iter().zip(before).zip(after)
                {
                    if value.to_bits() != before.to_bits() {
                        self.deliver(Event::Axis {
                            device,
                            seat,
                            axis,
                            value,
                            time_ns,
                        });
                    }
                }
                return;
            }
            record(&live, &event);
            self.deliver(event);
            if let Event::Axis {
                device,
                seat,
                axis,
                value,
                time_ns,
            } = event
                && let Some(side) = axis.trigger_side()
            {
                let button = Button::trigger(side);
                let threshold = self.hub.trigger_threshold();
                let held = live.held(button);
                // Released a little below the threshold, so a trigger
                // resting on it does not flicker.
                let down = if held {
                    value >= threshold * RELEASE
                } else {
                    value >= threshold
                };
                if down != held {
                    self.emit(Event::Button {
                        device,
                        seat,
                        button,
                        down,
                        time_ns,
                    });
                }
            }
            return;
        }
        self.deliver(event);
    }

    fn deliver(&mut self, event: Event) {
        if let Some(callback) = &self.hub.callback {
            let Routed { event, notice } = lock(&self.hub.seats).route(event);
            if let Some(notice) = notice {
                callback(notice);
            }
            if let Some(event) = event {
                callback(event);
            }
        } else {
            if self.hub.queue.force_push(event).is_some() {
                self.hub.dropped.fetch_add(1, Ordering::Relaxed);
            }
            self.woken = true;
        }
    }

    /// Wakes the application once for everything since the last flush.
    pub(crate) fn flush(&mut self) {
        if std::mem::take(&mut self.woken)
            && let Some(waker) = &self.hub.waker
        {
            waker();
        }
    }
}

/// Where a trigger lets go, as a share of its threshold.
const RELEASE: f32 = 0.75;

/// `event` with its face buttons named as `layout` names them.
fn relabel(event: Event, layout: crate::ButtonLayout, nintendo: bool) -> Event {
    match event {
        Event::Button {
            device,
            seat,
            button,
            down,
            time_ns,
        } => Event::Button {
            device,
            seat,
            button: button.in_layout(layout, nintendo),
            down,
            time_ns,
        },
        Event::Pressure {
            device,
            seat,
            button,
            value,
            time_ns,
        } => Event::Pressure {
            device,
            seat,
            button: button.in_layout(layout, nintendo),
            value,
            time_ns,
        },
        other => other,
    }
}

/// `event` with its values in range, `None` if they are not numbers.
fn sanitize(event: Event) -> Option<Event> {
    Some(match event {
        Event::Axis {
            device,
            seat,
            axis,
            value,
            time_ns,
        } => Event::Axis {
            device,
            seat,
            axis,
            value: guard::axis(axis, value)?,
            time_ns,
        },
        Event::Pressure {
            device,
            seat,
            button,
            value,
            time_ns,
        } => Event::Pressure {
            device,
            seat,
            button,
            value: value.is_finite().then(|| value.clamp(0.0, 1.0))?,
            time_ns,
        },
        Event::Sensor {
            device,
            seat,
            sensor,
            data,
            time_ns,
        } => Event::Sensor {
            device,
            seat,
            sensor,
            data: guard::sensor(data)?,
            time_ns,
        },
        Event::Touchpad {
            device,
            seat,
            pad,
            finger,
            phase,
            x,
            y,
            pressure,
            time_ns,
        } => {
            let (x, y, pressure) = guard::unit(x, y, pressure)?;
            Event::Touchpad {
                device,
                seat,
                pad,
                finger,
                phase,
                x,
                y,
                pressure,
                time_ns,
            }
        }
        Event::MouseMotion { dx, dy, .. } if !(dx.is_finite() && dy.is_finite()) => return None,
        Event::MouseWheel { dx, dy, .. } if !(dx.is_finite() && dy.is_finite()) => return None,
        Event::Touch { x, y, .. } if !(x.is_finite() && y.is_finite()) => return None,
        other => other,
    })
}

/// Keeps a pad's state current.
fn record(live: &Live, event: &Event) {
    match *event {
        Event::Button { button, down, .. } => live.button(button, down),
        Event::Axis { axis, value, .. } => live.axis(axis, value),
        Event::Sensor { sensor, data, .. } => live.sensor(sensor, data),
        Event::Pressure { button, value, .. } => live.pressure(button, value),
        Event::Touchpad {
            pad: 0,
            finger,
            phase,
            x,
            y,
            ..
        } => live.finger(usize::from(finger), phase != Phase::Up, x, y),
        _ => {}
    }
}
