//! Building the hub: how events are delivered, and the gamepad thread it
//! may start.

#[cfg(feature = "winit")]
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use crossbeam_queue::ArrayQueue;

use super::Automatix;
use super::producer::Producer;
use super::shared::{Hub, Status};
use crate::controller::{ButtonLayout, Deadzone, StickCurve};
use crate::error::Error;
use crate::event::Event;
use crate::seat::{Mode, SeatId, Seats, VirtualPolicy};

/// Wakes the application when events arrive (an event loop proxy, say).
pub type Waker = Box<dyn Fn() + Send + Sync>;
/// Takes every event as it happens, on the thread that read it.
pub type Callback = Box<dyn Fn(Event) + Send + Sync>;

/// How events reach the application; fixed when it is built.
pub enum Delivery {
    /// [`Automatix::drain`] reads the gamepads itself, on the calling thread.
    Poll,
    /// A thread of its own reads the gamepads into a fixed-size queue that
    /// [`Automatix::drain`] empties; `waker` runs once per batch.
    Thread { waker: Option<Waker> },
    /// A thread of its own hands each event to the callback; keyboard, mouse
    /// and touch events fed in reach it on the feeding thread.
    Callback(Callback),
}

impl std::fmt::Debug for Delivery {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Poll => "Poll",
            Self::Thread { .. } => "Thread",
            Self::Callback(_) => "Callback",
        })
    }
}

/// Where a trigger presses its button unless set otherwise.
pub(super) const DEFAULT_TRIGGER_THRESHOLD: f32 = 0.5;

/// A trigger threshold that a trigger at rest never reaches and a full
/// pull always does.
pub(super) fn clamp_threshold(threshold: f32) -> f32 {
    if threshold.is_finite() {
        threshold.clamp(0.05, 0.95)
    } else {
        DEFAULT_TRIGGER_THRESHOLD
    }
}

/// A rumble factor in 0..=1.
pub(super) fn clamp_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

/// Whether a hub lives in this process.
pub(super) static RUNNING: AtomicBool = AtomicBool::new(false);

/// Builds the [`Automatix`].
#[derive(Debug)]
pub struct Builder {
    mode: Mode,
    delivery: Delivery,
    policy: VirtualPolicy,
    sensors: bool,
    capacity: usize,
    remembered: Vec<(String, SeatId)>,
    deadzone: Deadzone,
    curve: StickCurve,
    layout: ButtonLayout,
    trigger_threshold: f32,
    rumble_scale: f32,
}

impl Builder {
    pub(super) const fn new() -> Self {
        Self {
            mode: Mode::Single,
            delivery: Delivery::Poll,
            policy: VirtualPolicy::Allow,
            sensors: false,
            capacity: 1024,
            remembered: Vec::new(),
            deadzone: Deadzone::DEFAULT,
            curve: StickCurve::Linear,
            layout: ButtonLayout::ByPosition,
            trigger_threshold: DEFAULT_TRIGGER_THRESHOLD,
            rumble_scale: 1.0,
        }
    }

    /// One player or several; changeable later.
    #[must_use]
    pub fn mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    #[must_use]
    pub fn delivery(mut self, delivery: Delivery) -> Self {
        self.delivery = delivery;
        self
    }

    #[must_use]
    pub fn virtual_policy(mut self, policy: VirtualPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// Turns gyros and accelerometers on (off by default: they send
    /// hundreds of events a second).
    #[must_use]
    pub fn sensors(mut self, on: bool) -> Self {
        self.sensors = on;
        self
    }

    /// The dead zone of every stick from the start ([`Deadzone::DEFAULT`]
    /// unless set; [`Deadzone::NONE`] for raw sticks). Single sticks are
    /// changed with [`Automatix::set_deadzone`].
    #[must_use]
    pub const fn deadzone(mut self, deadzone: Deadzone) -> Self {
        self.deadzone = deadzone;
        self
    }

    /// Every stick's curve from the start ([`StickCurve::Linear`] unless
    /// set); single sticks with [`Automatix::set_stick_curve`].
    #[must_use]
    pub const fn stick_curve(mut self, curve: StickCurve) -> Self {
        self.curve = curve;
        self
    }

    /// Which Nintendo face button is which; changeable later
    /// ([`Automatix::set_button_layout`]).
    #[must_use]
    pub const fn button_layout(mut self, layout: ButtonLayout) -> Self {
        self.layout = layout;
        self
    }

    /// How far (0..=1) a trigger is pulled to press
    /// [`Button::LeftTrigger`](crate::Button::LeftTrigger) or
    /// [`Button::RightTrigger`](crate::Button::RightTrigger); 0.5 unless set.
    #[must_use]
    pub fn trigger_threshold(mut self, threshold: f32) -> Self {
        self.trigger_threshold = clamp_threshold(threshold);
        self
    }

    /// Every rumble's strength, 0 (off) to 1 (as asked).
    #[must_use]
    pub fn rumble_scale(mut self, scale: f32) -> Self {
        self.rumble_scale = clamp_scale(scale);
        self
    }

    /// The queue's size; when full the oldest events go.
    #[must_use]
    pub fn capacity(mut self, events: usize) -> Self {
        self.capacity = events.max(16);
        self
    }

    /// A device key ([`Device::key`](crate::Device::key)) that takes `seat`
    /// without asking.
    #[must_use]
    pub fn remember(mut self, key: impl Into<String>, seat: SeatId) -> Self {
        self.remembered.push((key.into(), seat));
        self
    }

    /// Starts the hub; once per process.
    ///
    /// # Errors
    /// [`Error::AlreadyRunning`] while another hub lives.
    pub fn build(self) -> Result<Automatix, Error> {
        if RUNNING.swap(true, Ordering::AcqRel) {
            return Err(Error::AlreadyRunning);
        }
        let mut seats = Seats::new(self.mode, self.policy);
        for (key, seat) in &self.remembered {
            seats.remember(key, *seat);
        }
        let (waker, callback, threaded) = match self.delivery {
            Delivery::Poll => (None, None, false),
            Delivery::Thread { waker } => (waker, None, true),
            Delivery::Callback(callback) => (None, Some(callback), true),
        };
        let initial = if cfg!(feature = "controller") {
            Status::Starting
        } else {
            Status::Off
        };
        let hub = Arc::new(Hub {
            queue: ArrayQueue::new(self.capacity),
            dropped: AtomicU64::new(0),
            devices: RwLock::new(Vec::new()),
            seats: Mutex::new(seats),
            next_id: AtomicU64::new(1),
            stop: AtomicBool::new(false),
            status: AtomicU8::new(initial as u8),
            last_error: Mutex::new(None),
            command_error: Mutex::new(None),
            commands: ArrayQueue::new(64),
            hid_seen: Mutex::new(Vec::new()),
            waker,
            callback,
            #[cfg(feature = "controller")]
            sensors: self.sensors,
            epoch: Instant::now(),
            deadzone: self.deadzone,
            curve: self.curve,
            layout: AtomicU8::new(u8::from(self.layout == ButtonLayout::ByLabel)),
            trigger_threshold: AtomicU32::new(self.trigger_threshold.to_bits()),
            rumble_scale: AtomicU32::new(self.rumble_scale.to_bits()),
        });
        let worker = (threaded && cfg!(feature = "controller")).then(|| {
            let producer = Producer::new(Arc::clone(&hub));
            std::thread::Builder::new()
                .name("automatix".into())
                .spawn(move || run_thread(producer))
        });
        let worker = match worker {
            Some(Ok(handle)) => Some(handle),
            Some(Err(error)) => {
                hub.fail(format!("cannot start the input thread: {error}"));
                None
            }
            None => None,
        };
        Ok(Automatix {
            producer: Producer::new(Arc::clone(&hub)),
            hub,
            worker,
            #[cfg(feature = "controller")]
            poll: (!threaded).then(crate::backend::sdl::Starter::new),
            #[cfg(feature = "winit")]
            winit_ids: HashMap::new(),
        })
    }
}

/// The gamepad thread: starts the driver (again and again until it runs),
/// then reads it and carries out commands until asked to stop.
#[cfg(feature = "controller")]
fn run_thread(mut producer: Producer) {
    use std::time::Duration;
    /// How long the thread sleeps on the driver before looking at commands.
    const WAIT_MS: i32 = 100;
    let mut starter = crate::backend::sdl::Starter::new();
    while !producer.hub().stopping() {
        let backend = starter.backend(&mut producer);
        producer.flush();
        if let Some(backend) = backend {
            backend.wait(WAIT_MS, &mut producer);
            while let Some(command) = producer.hub().commands.pop() {
                if let Err(error) = backend.run(command) {
                    producer.hub().command_failed(command.device(), error);
                }
            }
            producer.flush();
        } else {
            std::thread::park_timeout(starter.until_next_try().min(Duration::from_millis(100)));
        }
    }
}

#[cfg(not(feature = "controller"))]
fn run_thread(_producer: Producer) {}
