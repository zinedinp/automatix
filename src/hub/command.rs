//! What only the gamepad thread may do to a pad, queued by the
//! application's thread.

use crate::controller::{AudioControl, Side, TriggerEffect};
use crate::device::DeviceId;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    Rumble {
        device: DeviceId,
        low: u16,
        high: u16,
        ms: u32,
    },
    TriggerRumble {
        device: DeviceId,
        left: u16,
        right: u16,
        ms: u32,
    },
    Led {
        device: DeviceId,
        rgb: [u8; 3],
    },
    PlayerIndex {
        device: DeviceId,
        index: Option<u8>,
    },
    TriggerEffect {
        device: DeviceId,
        side: Side,
        effect: TriggerEffect,
    },
    Audio {
        device: DeviceId,
        control: AudioControl,
    },
    Sensors {
        device: DeviceId,
        on: bool,
    },
}

impl Command {
    /// The pad it is for.
    #[cfg(feature = "controller")]
    pub(crate) const fn device(&self) -> DeviceId {
        match *self {
            Self::Rumble { device, .. }
            | Self::TriggerRumble { device, .. }
            | Self::Led { device, .. }
            | Self::PlayerIndex { device, .. }
            | Self::TriggerEffect { device, .. }
            | Self::Audio { device, .. }
            | Self::Sensors { device, .. } => device,
        }
    }
}
