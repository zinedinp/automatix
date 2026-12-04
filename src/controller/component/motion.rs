//! Motion sensors: gyro and accelerometer. Off unless the hub is built
//! with [`Builder::sensors`](crate::Builder::sensors): they send hundreds of
//! events a second.

use crate::controller::Controls;

/// A motion sensor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sensor {
    /// Radians per second around x, y, z.
    Gyro,
    /// Metres per second squared along x, y, z.
    Accel,
}

impl Controls {
    pub const GYRO: Self = Self::flag(41);
    pub const ACCEL: Self = Self::flag(42);
}
