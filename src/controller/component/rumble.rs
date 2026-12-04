//! Rumble: two motors in the body (low and high frequency) and, on Xbox
//! One and later pads, one in each trigger. Strengths are 0..=1 here and
//! SDL's 0..=65535 at the driver.

use std::time::Duration;

use miraculix::cast::Cast;

/// A strength in 0..=1 as SDL's 0..=65535.
pub(crate) fn strength(value: f32) -> u16 {
    (value.clamp(0.0, 1.0) * f32::from(u16::MAX))
        .round()
        .saturating_as()
}

/// A duration in whole milliseconds, saturating.
pub(crate) fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strengths_cover_the_range() {
        assert_eq!(strength(0.0), 0);
        assert_eq!(strength(1.0), u16::MAX);
        assert_eq!(strength(2.0), u16::MAX);
        assert_eq!(strength(-1.0), 0);
        assert_eq!(strength(0.5), 32768);
        assert_eq!(millis(Duration::from_secs(u64::MAX)), u32::MAX);
    }
}
