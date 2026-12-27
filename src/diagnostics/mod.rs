//! What keeps a device from working fully, and how to fix it on this
//! system.
//!
//! [`Automatix::diagnostics`](crate::Automatix::diagnostics) lists each
//! problem found as a [`Diagnostic`]: the [`Issue`], how bad it is, and the
//! [`Fix`]es for this system, best first (a package to install with the
//! system's package manager, an official download, or steps to take).
//! Features a device has switched off (no rumble through a streaming
//! tool's virtual pad, input blocked by the game's [`VirtualPolicy`]) are
//! [`Issue::Limited`], with the [`Reason`].
//!
//! Every type has English [`Display`](std::fmt::Display) text; a game that
//! words things its own way matches on the variants instead.
//!
//! [`VirtualPolicy`]: crate::VirtualPolicy

mod checks;
mod fix;
mod platform;
#[cfg(windows)]
mod windows;

pub(crate) use checks::{Inputs, Window, diagnose};
pub use fix::Fix;
pub(crate) use platform::Host;
pub use platform::{Distro, Os, PackageManager};

use crate::device::DeviceId;

/// A problem found, with its fixes for this system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub issue: Issue,
    pub severity: Severity,
    /// Best first; empty when there is nothing the player can do.
    pub fixes: Vec<Fix>,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.issue)?;
        for fix in &self.fixes {
            write!(f, "\n  - {fix}")?;
        }
        Ok(())
    }
}

/// How bad an issue is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    /// Works, with less: no rumble, no gyro.
    Degraded,
    /// A device, or all of them, does not work.
    Broken,
}

/// What is wrong.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Issue {
    /// The gamepad driver does not start; SDL's words. It is retried with
    /// growing pauses.
    DriverFailed(String),
    /// Linux: the HID nodes cannot be opened, so the PlayStation, Nintendo
    /// and Steam drivers cannot run; their pads lose features or are not
    /// seen. Udev rules fix it.
    NoHidAccess,
    /// Linux: the same for a Wii Remote or Wii U Pro Controller. The usual
    /// udev rules leave them out; they need one of their own. Until then the
    /// system's driver reads them, without player lights and battery.
    WiiNeedsUdevRule,
    /// Windows: the GameCube adapter is plugged in but no pad shows up; it
    /// needs the WinUSB driver.
    GameCubeAdapterNeedsWinUsb,
    /// Windows: a PlayStation 3 pad is plugged in but not read; it needs a
    /// driver.
    Ps3NeedsDriver,
    /// Windows: a PlayStation 3 pad runs on DsHidMini, but not in its SXS
    /// mode, the one SDL reads: it shows up as an Xbox pad (or not at all),
    /// without its PlayStation buttons, rumble and lights. The player sets
    /// the mode in DsHidMini's own app.
    Ps3NeedsSxsMode,
    /// Steam Input wraps this pad and hides its gyro and touchpad.
    SteamInputHidesSensors(DeviceId),
    /// Linux, Wayland session: Steam Input sends this pad's input only
    /// while the game's window is an X11 one. Steam, an X11 client, never
    /// sees a native Wayland window focused, so there the pad does nothing.
    SteamInputNeedsX11(DeviceId),
    /// A device has `feature` switched off, for `reason`.
    Limited {
        device: DeviceId,
        feature: Feature,
        reason: Reason,
    },
}

impl Issue {
    #[must_use]
    pub const fn severity(&self) -> Severity {
        match self {
            Self::DriverFailed(_)
            | Self::GameCubeAdapterNeedsWinUsb
            | Self::Ps3NeedsDriver
            | Self::SteamInputNeedsX11(_)
            | Self::Limited {
                feature: Feature::Input,
                ..
            } => Severity::Broken,
            Self::NoHidAccess
            | Self::WiiNeedsUdevRule
            | Self::Ps3NeedsSxsMode
            | Self::SteamInputHidesSensors(_)
            | Self::Limited { .. } => Severity::Degraded,
        }
    }

    /// The device it is about, if one.
    #[must_use]
    pub const fn device(&self) -> Option<DeviceId> {
        match *self {
            Self::SteamInputHidesSensors(device)
            | Self::SteamInputNeedsX11(device)
            | Self::Limited { device, .. } => Some(device),
            _ => None,
        }
    }
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DriverFailed(error) => write!(f, "The controller driver does not start: {error}"),
            Self::NoHidAccess => f.write_str(
                "This system does not let games open controllers directly: PlayStation, \
                 Nintendo and Steam controllers may lose rumble, lights and motion, or not work",
            ),
            Self::WiiNeedsUdevRule => f.write_str(
                "This system does not let games open the Wii controller directly: it works \
                 without its player lights and battery level",
            ),
            Self::GameCubeAdapterNeedsWinUsb => f.write_str(
                "The GameCube controller adapter is plugged in but needs the WinUSB driver",
            ),
            Self::Ps3NeedsDriver => {
                f.write_str("A PlayStation 3 controller is plugged in but needs a driver")
            }
            Self::Ps3NeedsSxsMode => f.write_str(
                "A PlayStation 3 controller runs on DsHidMini, but not in SXS mode: games see it                  as another controller, without its PlayStation buttons, rumble and lights",
            ),
            Self::SteamInputHidesSensors(device) => write!(
                f,
                "Steam Input hides the gyro and touchpad of controller {}",
                device.get()
            ),
            Self::SteamInputNeedsX11(device) => write!(
                f,
                "Steam Input passes controller {} on only to X11 windows: in a native Wayland \
                 window the game gets nothing from it",
                device.get()
            ),
            Self::Limited {
                device,
                feature,
                reason,
            } => write!(f, "Device {}: no {feature}, {reason}", device.get()),
        }
    }
}

/// Something a device can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Feature {
    Rumble,
    TriggerRumble,
    AdaptiveTriggers,
    /// The light bar's colour.
    Led,
    /// The lights showing the player number.
    PlayerLed,
    /// Settings for the headphone jack, speaker and microphone.
    Audio,
    Gyro,
    Touchpad,
    /// Its input reaching the game at all.
    Input,
}

impl std::fmt::Display for Feature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Rumble => "rumble",
            Self::TriggerRumble => "trigger rumble",
            Self::AdaptiveTriggers => "adaptive triggers",
            Self::Led => "light bar",
            Self::PlayerLed => "player lights",
            Self::Audio => "audio settings",
            Self::Gyro => "gyro",
            Self::Touchpad => "touchpad",
            Self::Input => "input",
        })
    }
}

/// Why a device lacks a feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// The device has none.
    Hardware,
    /// Steam Input stands between the device and the game and does not
    /// pass it on.
    SteamInput,
    /// A remapper's or streaming tool's virtual pad (Parsec, ViGEm,
    /// DS4Windows, ...) does not carry it.
    Remapper,
    /// A virtual pad an application made.
    SdlVirtual,
    /// The game blocks virtual devices for safety
    /// ([`VirtualPolicy::Block`](crate::VirtualPolicy::Block)).
    Policy,
    /// The device only mirrors this other one, whose input counts instead.
    Mirrored(DeviceId),
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hardware => f.write_str("the device has none"),
            Self::SteamInput => f.write_str("Steam Input does not pass it on"),
            Self::Remapper => f.write_str(
                "it is a remapping or streaming tool's virtual controller, which does not carry it",
            ),
            Self::SdlVirtual => f.write_str("it is a virtual controller made by an application"),
            Self::Policy => f.write_str("the game blocks virtual devices for safety"),
            Self::Mirrored(device) => write!(
                f,
                "it only mirrors device {}, whose input counts instead",
                device.get()
            ),
        }
    }
}
