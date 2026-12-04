//! A gamepad's latest state, written by the input thread and copied out by
//! any other without locks (a seqlock over atomics). Reading single parts
//! (`stick`, `trigger`, `dpad`) is with each part under `component/`.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering, fence};

use super::{Axis, Button, Deadzone, FINGERS, Finger, Sensor, Side, StickCurve};

/// A gamepad's (or a seat's) state at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    /// Held buttons, by [`Button::bit`].
    pub buttons: u64,
    /// By [`Axis`] order: sticks -1..=1 (through their [`Deadzone`]),
    /// triggers 0..=1.
    pub axes: [f32; 6],
    pub gyro: [f32; 3],
    pub accel: [f32; 3],
    /// The first touchpad's fingers.
    pub fingers: [Finger; FINGERS],
    /// How hard each button is pressed, 0..=1, by [`Button`] order; only
    /// on pads that sense it ([`Controls::PRESSURE`](crate::Controls::PRESSURE)),
    /// 0 elsewhere. Read it through [`Self::pressure`].
    pub pressures: [f32; Button::ALL.len()],
}

impl State {
    #[must_use]
    pub const fn held(&self, button: Button) -> bool {
        self.buttons & button.bit() != 0
    }

    #[must_use]
    pub const fn axis(&self, axis: Axis) -> f32 {
        self.axes[axis as usize]
    }

    /// How far `button` is pressed, 0..=1: its pressure on a pad that
    /// senses it (the PlayStation 3's face buttons, d-pad and L1/R1),
    /// otherwise 1 while held and 0 when not. So every button reads as
    /// analog, and a game need not know which pads sense pressure.
    #[must_use]
    pub fn pressure(&self, button: Button) -> f32 {
        let sensed = self.pressures[button as usize];
        if sensed > 0.0 {
            sensed
        } else if self.held(button) {
            1.0
        } else {
            0.0
        }
    }

    /// Several pads as one: buttons held on any, each axis from the pad
    /// pushing it furthest, motion from the first that has any.
    #[must_use]
    pub fn merge(states: impl IntoIterator<Item = Self>) -> Self {
        let mut out = Self::default();
        let moves = |v: &[f32; 3]| v.iter().any(|c| c.abs() > 0.0);
        for state in states {
            out.buttons |= state.buttons;
            for (o, s) in out.axes.iter_mut().zip(state.axes) {
                if s.abs() > o.abs() {
                    *o = s;
                }
            }
            if !moves(&out.gyro) {
                out.gyro = state.gyro;
            }
            if !moves(&out.accel) {
                out.accel = state.accel;
            }
            for (o, s) in out.fingers.iter_mut().zip(state.fingers) {
                if !o.down {
                    *o = s;
                }
            }
            for (o, s) in out.pressures.iter_mut().zip(state.pressures) {
                *o = o.max(s);
            }
        }
        out
    }
}

/// [`State`] shared between one writer and any readers.
#[derive(Debug)]
pub(crate) struct Live {
    seq: AtomicU64,
    buttons: AtomicU64,
    axes: [AtomicU32; 6],
    gyro: [AtomicU32; 3],
    accel: [AtomicU32; 3],
    /// x and y bits packed, `u64::MAX` when up.
    fingers: [AtomicU64; FINGERS],
    pressures: [AtomicU32; Button::ALL.len()],
    /// The sticks as the driver reads them, before the dead zone; by
    /// [`Axis`] order.
    raw_sticks: [AtomicU32; 4],
    /// Each stick's dead zone, `inner` and `outer` bits packed; set by any
    /// thread, used by the writer.
    deadzones: [AtomicU64; 2],
    /// Each stick's curve ([`StickCurve::pack`]); set by any thread.
    curves: [AtomicU64; 2],
}

fn pack(zone: Deadzone) -> u64 {
    u64::from(zone.inner.to_bits()) << 32 | u64::from(zone.outer.to_bits())
}

fn unpack(packed: u64) -> Deadzone {
    let [i0, i1, i2, i3, o0, o1, o2, o3] = packed.to_be_bytes();
    Deadzone {
        inner: f32::from_bits(u32::from_be_bytes([i0, i1, i2, i3])),
        outer: f32::from_bits(u32::from_be_bytes([o0, o1, o2, o3])),
    }
}

const UP: u64 = u64::MAX;

impl Live {
    pub(crate) fn new(deadzone: Deadzone) -> Self {
        Self {
            raw_sticks: Default::default(),
            deadzones: std::array::from_fn(|_| AtomicU64::new(pack(deadzone))),
            curves: Default::default(),
            seq: AtomicU64::new(0),
            buttons: AtomicU64::new(0),
            axes: Default::default(),
            gyro: Default::default(),
            accel: Default::default(),
            fingers: std::array::from_fn(|_| AtomicU64::new(UP)),
            pressures: Default::default(),
        }
    }

    /// Changes the state; only one thread may write.
    fn write(&self, change: impl FnOnce(&Self)) {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        change(self);
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }

    pub(crate) fn button(&self, button: Button, down: bool) {
        self.write(|s| {
            if down {
                s.buttons.fetch_or(button.bit(), Ordering::Relaxed);
            } else {
                s.buttons.fetch_and(!button.bit(), Ordering::Relaxed);
            }
        });
    }

    pub(crate) fn pressure(&self, button: Button, value: f32) {
        self.write(|s| s.pressures[button as usize].store(value.to_bits(), Ordering::Relaxed));
    }

    pub(crate) fn axis(&self, axis: Axis, value: f32) {
        self.write(|s| s.axes[axis as usize].store(value.to_bits(), Ordering::Relaxed));
    }

    /// Records a stick axis as the driver read it, and the stick through
    /// its dead zone; returns the stick's x and y before and after.
    pub(crate) fn stick(&self, side: Side, axis: Axis, raw: f32) -> ([f32; 2], [f32; 2]) {
        let [x, y] = Axis::stick(side);
        let load = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        self.raw_sticks[axis as usize].store(raw.to_bits(), Ordering::Relaxed);
        let pair = [
            load(&self.raw_sticks[x as usize]),
            load(&self.raw_sticks[y as usize]),
        ];
        let after = self.curve(side).apply(self.deadzone(side).apply(pair));
        let before = [load(&self.axes[x as usize]), load(&self.axes[y as usize])];
        self.write(|s| {
            s.axes[x as usize].store(after[0].to_bits(), Ordering::Relaxed);
            s.axes[y as usize].store(after[1].to_bits(), Ordering::Relaxed);
        });
        (before, after)
    }

    /// `side`'s stick as the driver reads it; x and y may be from two
    /// moments a few microseconds apart.
    pub(crate) fn raw_stick(&self, side: Side) -> [f32; 2] {
        Axis::stick(side)
            .map(|a| f32::from_bits(self.raw_sticks[a as usize].load(Ordering::Relaxed)))
    }

    pub(crate) fn deadzone(&self, side: Side) -> Deadzone {
        unpack(self.deadzones[side as usize].load(Ordering::Relaxed))
    }

    /// Takes effect at the stick's next movement.
    pub(crate) fn set_deadzone(&self, side: Side, zone: Deadzone) {
        self.deadzones[side as usize].store(pack(zone), Ordering::Relaxed);
    }

    pub(crate) fn curve(&self, side: Side) -> StickCurve {
        StickCurve::unpack(self.curves[side as usize].load(Ordering::Relaxed))
    }

    /// Takes effect at the stick's next movement.
    pub(crate) fn set_curve(&self, side: Side, curve: StickCurve) {
        self.curves[side as usize].store(curve.pack(), Ordering::Relaxed);
    }

    /// Whether `button` is held; for the writer.
    pub(crate) fn held(&self, button: Button) -> bool {
        self.buttons.load(Ordering::Relaxed) & button.bit() != 0
    }

    pub(crate) fn sensor(&self, sensor: Sensor, data: [f32; 3]) {
        self.write(|s| {
            let slots = match sensor {
                Sensor::Gyro => &s.gyro,
                Sensor::Accel => &s.accel,
            };
            for (slot, v) in slots.iter().zip(data) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
        });
    }

    pub(crate) fn finger(&self, finger: usize, down: bool, x: f32, y: f32) {
        let Some(slot) = self.fingers.get(finger) else {
            return;
        };
        let packed = if down {
            u64::from(x.to_bits()) << 32 | u64::from(y.to_bits())
        } else {
            UP
        };
        self.write(|_| slot.store(packed, Ordering::Relaxed));
    }

    /// A consistent copy.
    pub(crate) fn read(&self) -> State {
        loop {
            let before = self.seq.load(Ordering::Acquire);
            if before % 2 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let load = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
            let state = State {
                buttons: self.buttons.load(Ordering::Relaxed),
                axes: std::array::from_fn(|i| load(&self.axes[i])),
                gyro: std::array::from_fn(|i| load(&self.gyro[i])),
                accel: std::array::from_fn(|i| load(&self.accel[i])),
                fingers: std::array::from_fn(|i| {
                    let packed = self.fingers[i].load(Ordering::Relaxed);
                    if packed == UP {
                        Finger::default()
                    } else {
                        let [x0, x1, x2, x3, y0, y1, y2, y3] = packed.to_be_bytes();
                        Finger {
                            down: true,
                            x: f32::from_bits(u32::from_be_bytes([x0, x1, x2, x3])),
                            y: f32::from_bits(u32::from_be_bytes([y0, y1, y2, y3])),
                        }
                    }
                }),
                pressures: std::array::from_fn(|i| load(&self.pressures[i])),
            };
            fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) == before {
                return state;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn every_button_reads_as_analog() {
        let live = Live::new(Deadzone::NONE);
        live.pressure(Button::South, 0.25);
        live.button(Button::Start, true);
        let state = live.read();
        assert!((state.pressure(Button::South) - 0.25).abs() < f32::EPSILON);
        assert!(!state.held(Button::South), "sensed before it clicks");
        assert!((state.pressure(Button::Start) - 1.0).abs() < f32::EPSILON);
        assert!(state.pressure(Button::East).abs() < f32::EPSILON);

        let mut harder = State::default();
        harder.pressures[Button::South as usize] = 0.75;
        let merged = State::merge([state, harder]);
        assert!((merged.pressure(Button::South) - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn writes_show_up_in_reads() {
        let shared = Live::new(Deadzone::NONE);
        shared.button(Button::South, true);
        shared.button(Button::Start, true);
        shared.button(Button::South, false);
        shared.axis(Axis::RightTrigger, 0.75);
        shared.sensor(Sensor::Gyro, [1.0, 2.0, 3.0]);
        shared.finger(1, true, 0.25, 0.5);
        let state = shared.read();
        assert!(state.held(Button::Start) && !state.held(Button::South));
        assert!((state.axis(Axis::RightTrigger) - 0.75).abs() < f32::EPSILON);
        assert_eq!(state.gyro, [1.0, 2.0, 3.0]);
        assert_eq!(
            state.fingers[1],
            Finger {
                down: true,
                x: 0.25,
                y: 0.5
            }
        );
        assert!(!state.fingers[0].down);
    }

    #[test]
    fn reads_never_see_half_a_write() {
        let shared = Arc::new(Live::new(Deadzone::NONE));
        let writer = {
            let shared = Arc::clone(&shared);
            std::thread::spawn(move || {
                for i in 0..20_000_u16 {
                    let v = f32::from(i);
                    shared.sensor(Sensor::Accel, [v, v, v]);
                }
            })
        };
        for _ in 0..20_000 {
            let [a, b, c] = shared.read().accel;
            assert!(
                a.to_bits() == b.to_bits() && b.to_bits() == c.to_bits(),
                "{a} {b} {c}"
            );
        }
        writer.join().unwrap();
    }

    #[test]
    fn sticks_go_through_their_dead_zone() {
        let live = Live::new(Deadzone {
            inner: 0.2,
            outer: 1.0,
        });
        let (before, after) = live.stick(Side::Left, Axis::LeftX, 0.1);
        assert_eq!((before, after), ([0.0; 2], [0.0; 2]), "drift is still");
        let (_, after) = live.stick(Side::Left, Axis::LeftY, 0.6);
        assert!(after[1] > 0.4, "{after:?}");
        assert_eq!(live.raw_stick(Side::Left), [0.1, 0.6]);
        assert_eq!(live.read().stick(Side::Left), after);

        live.set_curve(Side::Left, StickCurve::Exponential(2.0));
        let (_, curved) = live.stick(Side::Left, Axis::LeftY, 0.6);
        assert!(curved[1] < after[1], "{curved:?} {after:?}");
        assert_eq!(live.curve(Side::Right), StickCurve::Linear);

        live.set_deadzone(Side::Right, Deadzone::NONE);
        assert_eq!(live.deadzone(Side::Right), Deadzone::NONE);
        let (_, after) = live.stick(Side::Right, Axis::RightX, 0.05);
        assert_eq!(after, [0.05, 0.0]);
    }

    #[test]
    fn merging_takes_the_strongest_axis() {
        let mut a = State::default();
        let mut b = State::default();
        a.buttons = Button::South.bit();
        b.buttons = Button::East.bit();
        a.axes[0] = 0.2;
        b.axes[0] = -0.9;
        b.gyro = [0.5; 3];
        let merged = State::merge([a, b]);
        assert!(merged.held(Button::South) && merged.held(Button::East));
        assert!((merged.axes[0] + 0.9).abs() < f32::EPSILON);
        assert_eq!(merged.gyro, [0.5; 3]);
    }
}
