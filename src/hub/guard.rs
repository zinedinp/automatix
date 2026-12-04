//! Keeping bad input out: values clamped, non-finite ones dropped, a rate
//! limit per device, and mirrors (a remapper's copy of a pad) found.

use std::collections::HashMap;

use crate::controller::{Axis, Button};
use crate::device::DeviceId;

/// Events one device may send per second; a DualSense with both sensors
/// on sends about 2000.
const EVENTS_PER_SECOND: u32 = 8000;
/// The largest sensor reading kept (rad/s, m/s²): far beyond any real one.
const SENSOR_LIMIT: f32 = 1000.0;
/// How close two presses must be to count as one mirrored press.
const MIRROR_WINDOW_NS: u64 = 8_000_000;
/// Matching presses in a row that make a mirror.
const MIRROR_MATCHES: u8 = 3;
/// Presses kept to compare against.
const RECENT: usize = 16;

/// `value` for `axis` clamped to its range, `None` if it is not finite.
pub(crate) fn axis(axis: Axis, value: f32) -> Option<f32> {
    if !value.is_finite() {
        return None;
    }
    Some(if axis.is_trigger() {
        value.clamp(0.0, 1.0)
    } else {
        value.clamp(-1.0, 1.0)
    })
}

/// A sensor reading clamped, `None` if any part is not finite.
pub(crate) fn sensor(data: [f32; 3]) -> Option<[f32; 3]> {
    data.iter()
        .all(|v| v.is_finite())
        .then(|| data.map(|v| v.clamp(-SENSOR_LIMIT, SENSOR_LIMIT)))
}

/// A touchpad position clamped to 0..=1, `None` if not finite.
pub(crate) fn unit(x: f32, y: f32, pressure: f32) -> Option<(f32, f32, f32)> {
    (x.is_finite() && y.is_finite() && pressure.is_finite()).then(|| {
        (
            x.clamp(0.0, 1.0),
            y.clamp(0.0, 1.0),
            pressure.clamp(0.0, 1.0),
        )
    })
}

/// A per-device event budget over one-second windows.
#[derive(Debug, Default)]
pub(crate) struct Budget {
    windows: HashMap<DeviceId, (u64, u32)>,
}

impl Budget {
    /// Whether `device` may send another event at `time_ns`.
    pub(crate) fn allow(&mut self, device: DeviceId, time_ns: u64) -> bool {
        let (start, count) = self.windows.entry(device).or_insert((time_ns, 0));
        if time_ns.saturating_sub(*start) >= 1_000_000_000 {
            *start = time_ns;
            *count = 0;
        }
        *count += 1;
        *count <= EVENTS_PER_SECOND
    }

    pub(crate) fn forget(&mut self, device: DeviceId) {
        self.windows.remove(&device);
    }
}

#[derive(Clone, Copy, Debug)]
struct Press {
    device: DeviceId,
    is_virtual: bool,
    button: Button,
    time_ns: u64,
}

/// Finds a hardware pad and a virtual one pressing the same buttons at the
/// same moments: the virtual one is a remapper's copy.
#[derive(Debug, Default)]
pub(crate) struct Mirrors {
    recent: Vec<Press>,
    /// Matches per (hardware, virtual) pair.
    matches: HashMap<(DeviceId, DeviceId), u8>,
}

impl Mirrors {
    /// Notes a press; returns `(hardware, virtual)` once they are found to
    /// mirror each other.
    pub(crate) fn press(
        &mut self,
        device: DeviceId,
        is_virtual: bool,
        button: Button,
        time_ns: u64,
    ) -> Option<(DeviceId, DeviceId)> {
        self.recent
            .retain(|p| time_ns.saturating_sub(p.time_ns) <= MIRROR_WINDOW_NS);
        let twin = self.recent.iter().find(|p| {
            p.device != device
                && p.is_virtual != is_virtual
                && p.button == button
                && p.time_ns.abs_diff(time_ns) <= MIRROR_WINDOW_NS
        });
        let found = twin.and_then(|twin| {
            let pair = if is_virtual {
                (twin.device, device)
            } else {
                (device, twin.device)
            };
            let count = self.matches.entry(pair).or_insert(0);
            *count = count.saturating_add(1);
            (*count >= MIRROR_MATCHES).then_some(pair)
        });
        if self.recent.len() == RECENT {
            self.recent.remove(0);
        }
        self.recent.push(Press {
            device,
            is_virtual,
            button,
            time_ns,
        });
        found
    }

    pub(crate) fn forget(&mut self, device: DeviceId) {
        self.recent.retain(|p| p.device != device);
        self.matches.retain(|&(a, b), _| a != device && b != device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_clamped_and_nan_dropped() {
        assert_eq!(axis(Axis::LeftX, 3.0), Some(1.0));
        assert_eq!(axis(Axis::LeftTrigger, -0.5), Some(0.0));
        assert_eq!(axis(Axis::RightY, f32::NAN), None);
        assert_eq!(sensor([1.0, f32::INFINITY, 0.0]), None);
        assert_eq!(sensor([5000.0, -1.0, 0.0]), Some([SENSOR_LIMIT, -1.0, 0.0]));
        assert_eq!(unit(1.5, -0.1, 0.5), Some((1.0, 0.0, 0.5)));
        assert_eq!(unit(f32::NAN, 0.0, 0.0), None);
    }

    #[test]
    fn a_flood_is_cut_per_second() {
        let mut budget = Budget::default();
        let id = DeviceId(1);
        let allowed = (0..EVENTS_PER_SECOND + 100)
            .filter(|&i| budget.allow(id, u64::from(i)))
            .count();
        assert_eq!(allowed, EVENTS_PER_SECOND as usize);
        assert!(budget.allow(id, 1_000_000_000), "a new window");
        assert!(budget.allow(DeviceId(2), 5), "per device");
    }

    #[test]
    fn three_twin_presses_make_a_mirror() {
        let mut mirrors = Mirrors::default();
        let (pad, copy) = (DeviceId(1), DeviceId(2));
        let mut found = None;
        for (i, button) in [Button::South, Button::East, Button::North]
            .into_iter()
            .enumerate()
        {
            let t = i as u64 * 100_000_000;
            assert_eq!(mirrors.press(pad, false, button, t), None);
            found = mirrors.press(copy, true, button, t + 1_000_000);
        }
        assert_eq!(found, Some((pad, copy)));
    }

    #[test]
    fn unrelated_presses_are_no_mirror() {
        let mut mirrors = Mirrors::default();
        for i in 0..10 {
            let t = i * 100_000_000;
            assert_eq!(mirrors.press(DeviceId(1), false, Button::South, t), None);
            // Another button, or too late.
            assert_eq!(mirrors.press(DeviceId(2), true, Button::East, t), None);
            assert_eq!(
                mirrors.press(DeviceId(2), true, Button::South, t + 50_000_000),
                None
            );
        }
        // Two hardware pads never mirror each other.
        for i in 0..5 {
            let t = 2_000_000_000 + i * 100_000_000;
            mirrors.press(DeviceId(3), false, Button::West, t);
            assert_eq!(mirrors.press(DeviceId(4), false, Button::West, t), None);
        }
    }
}
