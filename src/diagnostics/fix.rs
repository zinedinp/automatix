//! The fixes for each issue, by system: a package to install, an official
//! download, or steps to take. Only official sources: the vendor's or
//! project's own page, and the system's own package manager.

use super::platform::{Distro, Os, PackageManager};
use super::{Feature, Issue, Reason};

/// One way to fix an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fix {
    /// Install a package: the command to run.
    Install {
        manager: PackageManager,
        command: &'static str,
    },
    /// Download and install from the official page.
    Download {
        name: &'static str,
        url: &'static str,
    },
    /// Something to do by hand.
    Steps(&'static str),
}

impl std::fmt::Display for Fix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Install { manager, command } => write!(f, "Install with {manager}: {command}"),
            Self::Download { name, url } => write!(f, "Download {name}: {url}"),
            Self::Steps(steps) => f.write_str(steps),
        }
    }
}

const STEAM_DEVICES: Fix = Fix::Download {
    name: "Valve's controller udev rules (steam-devices)",
    url: "https://github.com/ValveSoftware/steam-devices",
};
const RELOAD_UDEV: Fix = Fix::Steps(
    "Then reload the rules (sudo udevadm control --reload-rules && sudo udevadm trigger) \
     and plug the controller in again.",
);
/// Before 73, so logind's `73-seat-late.rules` still sees the tag.
const WII_RULE: Fix = Fix::Steps(
    "Create /etc/udev/rules.d/70-wii-controllers.rules as root, with this line: \
     KERNEL==\"hidraw*\", KERNELS==\"0005:057E:0306.*|0005:057E:0330.*\", MODE=\"0660\", \
     TAG+=\"uaccess\"",
);
const RELOAD_UDEV_WIRELESS: Fix = Fix::Steps(
    "Then reload the rules (sudo udevadm control --reload-rules && sudo udevadm trigger) \
     and turn the controller off and on again.",
);
const ZADIG: Fix = Fix::Download {
    name: "Zadig",
    url: "https://zadig.akeo.ie/",
};
const ZADIG_STEPS: Fix = Fix::Steps(
    "In Zadig choose Options > List All Devices, pick \"WUP-028\", select WinUSB, press \
     Replace Driver, then plug the adapter in again.",
);
const DS_HID_MINI: Fix = Fix::Download {
    name: "DsHidMini",
    url: "https://github.com/nefarius/DsHidMini/releases",
};
const DSHIDMINI_SXS: Fix = Fix::Steps(
    "Open the DsHidMini ControlApp, select the PLAYSTATION(R)3 Controller, set      \"HID Device Mode\" to SXS and click Save. The controller restarts by itself.",
);
const BTH_PS3: Fix = Fix::Download {
    name: "BthPS3 (for Bluetooth)",
    url: "https://github.com/nefarius/BthPS3",
};
const HID_HIDE: Fix = Fix::Download {
    name: "HidHide",
    url: "https://github.com/nefarius/HidHide",
};
const STEAM_INPUT_OFF: Fix = Fix::Steps(
    "In Steam, open the game's Properties > Controller and choose \"Disable Steam Input\", \
     so the game reads the controller itself.",
);
const X11_WINDOW: Fix = Fix::Steps(
    "Or open the game's window through XWayland: in Steam, set the game's Properties > \
     General > Launch Options to \"SDL_VIDEODRIVER=x11 env -u WAYLAND_DISPLAY %command%\".",
);
const CONNECT_DIRECTLY: Fix = Fix::Steps(
    "Connect the controller to this computer directly, or turn on rumble and motion \
     forwarding in the remapping or streaming tool.",
);
const CLOSE_REMAPPER: Fix = Fix::Steps(
    "Close the remapper (DS4Windows, reWASD, ...), or let it hide the original controller.",
);

/// The fixes for `issue` on `os`, best first.
pub(super) fn fixes(issue: &Issue, os: Os) -> Vec<Fix> {
    match issue {
        Issue::NoHidAccess => {
            let package = match os {
                Os::Linux(Distro::Debian) => {
                    Some((PackageManager::Apt, "sudo apt install steam-devices"))
                }
                Os::Linux(Distro::Fedora) => {
                    Some((PackageManager::Dnf, "sudo dnf install steam-devices"))
                }
                Os::Linux(Distro::OpenSuse) => {
                    Some((PackageManager::Zypper, "sudo zypper install steam-devices"))
                }
                _ => None,
            };
            let mut fixes: Vec<Fix> = package
                .map(|(manager, command)| Fix::Install { manager, command })
                .into_iter()
                .collect();
            fixes.extend([STEAM_DEVICES, RELOAD_UDEV]);
            fixes
        }
        Issue::WiiNeedsUdevRule => vec![WII_RULE, RELOAD_UDEV_WIRELESS],
        Issue::GameCubeAdapterNeedsWinUsb => vec![
            Fix::Install {
                manager: PackageManager::Winget,
                command: "winget install --id akeo.ie.Zadig --exact",
            },
            ZADIG,
            ZADIG_STEPS,
        ],
        Issue::Ps3NeedsSxsMode => vec![DSHIDMINI_SXS, DS_HID_MINI],
        Issue::Ps3NeedsDriver => vec![
            Fix::Install {
                manager: PackageManager::Winget,
                command: "winget install --id Nefarius.DsHidMini --exact",
            },
            DS_HID_MINI,
            BTH_PS3,
        ],
        Issue::Limited {
            feature: Feature::Input,
            reason: Reason::Mirrored(_),
            ..
        } => {
            let mut fixes = vec![CLOSE_REMAPPER];
            if os == Os::Windows {
                fixes.push(HID_HIDE);
            }
            fixes
        }
        Issue::Limited {
            reason: Reason::Remapper,
            ..
        } => vec![CONNECT_DIRECTLY],
        Issue::SteamInputNeedsX11(_) => vec![STEAM_INPUT_OFF, X11_WINDOW],
        Issue::SteamInputHidesSensors(_)
        | Issue::Limited {
            reason: Reason::SteamInput,
            ..
        } => vec![STEAM_INPUT_OFF],
        Issue::DriverFailed(_) | Issue::Limited { .. } => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceId;

    #[test]
    fn udev_rules_come_from_the_distro_when_it_has_them() {
        let debian = fixes(&Issue::NoHidAccess, Os::Linux(Distro::Debian));
        assert_eq!(
            debian[0],
            Fix::Install {
                manager: PackageManager::Apt,
                command: "sudo apt install steam-devices"
            }
        );
        let arch = fixes(&Issue::NoHidAccess, Os::Linux(Distro::Arch));
        assert_eq!(arch, [STEAM_DEVICES, RELOAD_UDEV], "Valve's own rules");
    }

    #[test]
    fn a_wii_pad_gets_its_own_rule_not_valves() {
        for distro in [Distro::Debian, Distro::Arch] {
            let found = fixes(&Issue::WiiNeedsUdevRule, Os::Linux(distro));
            assert_eq!(found, [WII_RULE, RELOAD_UDEV_WIRELESS]);
        }
    }

    #[test]
    fn a_mirror_points_at_hidhide_only_on_windows() {
        let mirrored = Issue::Limited {
            device: DeviceId(1),
            feature: Feature::Input,
            reason: Reason::Mirrored(DeviceId(2)),
        };
        assert!(fixes(&mirrored, Os::Windows).contains(&HID_HIDE));
        assert!(!fixes(&mirrored, Os::Linux(Distro::Debian)).contains(&HID_HIDE));
    }

    #[test]
    fn blocked_by_policy_has_nothing_to_fix() {
        let blocked = Issue::Limited {
            device: DeviceId(1),
            feature: Feature::Input,
            reason: Reason::Policy,
        };
        assert_eq!(fixes(&blocked, Os::Windows), []);
    }
}
