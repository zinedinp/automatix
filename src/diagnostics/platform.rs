//! Which system this is, for fixes that differ by system: its package
//! manager, and on Linux whether the HID nodes can be opened.

/// The operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Os {
    Windows,
    MacOs,
    Linux(Distro),
    Android,
    Ios,
    FreeBsd,
    OpenBsd,
    NetBsd,
    DragonFly,
    Other,
}

/// A Linux distribution, by its family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Distro {
    /// Debian, Ubuntu, Mint, Pop!_OS, ...
    Debian,
    /// Fedora, RHEL, CentOS, Nobara, ...
    Fedora,
    /// Arch, Artix, Manjaro, EndeavourOS, SteamOS 3, ...
    Arch,
    /// openSUSE and SUSE.
    OpenSuse,
    Other,
}

/// How software is installed on a system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageManager {
    Winget,
    Brew,
    Apt,
    Dnf,
    Pacman,
    Zypper,
    /// FreeBSD's and DragonFly's `pkg`.
    Pkg,
    /// OpenBSD's `pkg_add`.
    PkgAdd,
    /// NetBSD's `pkgin`.
    Pkgin,
}

impl std::fmt::Display for PackageManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Winget => "winget",
            Self::Brew => "Homebrew",
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::Pacman => "pacman",
            Self::Zypper => "zypper",
            Self::Pkg => "pkg",
            Self::PkgAdd => "pkg_add",
            Self::Pkgin => "pkgin",
        })
    }
}

impl Os {
    /// The system this runs on.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else if cfg!(target_os = "linux") {
            Self::Linux(
                std::fs::read_to_string("/etc/os-release")
                    .map_or(Distro::Other, |text| distro(&text)),
            )
        } else if cfg!(target_os = "freebsd") {
            Self::FreeBsd
        } else if cfg!(target_os = "openbsd") {
            Self::OpenBsd
        } else if cfg!(target_os = "netbsd") {
            Self::NetBsd
        } else if cfg!(target_os = "dragonfly") {
            Self::DragonFly
        } else {
            Self::Other
        }
    }

    /// Its usual package manager, if it has one.
    #[must_use]
    pub const fn package_manager(self) -> Option<PackageManager> {
        Some(match self {
            Self::Windows => PackageManager::Winget,
            Self::MacOs => PackageManager::Brew,
            Self::Linux(Distro::Debian) => PackageManager::Apt,
            Self::Linux(Distro::Fedora) => PackageManager::Dnf,
            Self::Linux(Distro::Arch) => PackageManager::Pacman,
            Self::Linux(Distro::OpenSuse) => PackageManager::Zypper,
            Self::FreeBsd | Self::DragonFly => PackageManager::Pkg,
            Self::OpenBsd => PackageManager::PkgAdd,
            Self::NetBsd => PackageManager::Pkgin,
            // Apps come from a store; drivers are the system's.
            Self::Android | Self::Ios | Self::Linux(Distro::Other) | Self::Other => return None,
        })
    }
}

/// The distribution `/etc/os-release` names, by its `ID` and `ID_LIKE`.
fn distro(os_release: &str) -> Distro {
    let ids = os_release
        .lines()
        .filter_map(|line| {
            line.strip_prefix("ID=")
                .or_else(|| line.strip_prefix("ID_LIKE="))
        })
        .flat_map(|value| value.trim_matches('"').split_whitespace())
        .map(str::to_ascii_lowercase);
    for id in ids {
        let found = match id.as_str() {
            "debian" | "ubuntu" => Distro::Debian,
            "fedora" | "rhel" | "centos" => Distro::Fedora,
            // Artix names no ID_LIKE.
            "arch" | "archlinux" | "artix" | "manjaro" | "steamos" => Distro::Arch,
            id if id.starts_with("opensuse") || id == "suse" || id == "sles" => Distro::OpenSuse,
            _ => continue,
        };
        return found;
    }
    Distro::Other
}

/// The system, with what the checks need to know about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Host {
    pub(crate) os: Os,
    /// Linux: some `/dev/hidraw*` exists but cannot be opened.
    /// Wii pads aside.
    pub(crate) hidraw_blocked: bool,
    /// Linux: the same for a Wii pad, which needs a rule of its own.
    pub(crate) wii_hidraw_blocked: bool,
    /// Windows: PlayStation 3 pads on the DsHidMini driver.
    pub(crate) dshidmini: DsHidMini,
    /// Linux and the BSDs: a Wayland session (`WAYLAND_DISPLAY` set).
    pub(crate) wayland_session: bool,
}

/// What the DsHidMini driver makes of the PlayStation 3 pads plugged in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DsHidMini {
    /// One is plugged in.
    pub(crate) ps3: bool,
    /// One is in XInput mode: it shows up as an Xbox pad.
    pub(crate) as_xinput: bool,
}

impl Host {
    pub(crate) fn current() -> Self {
        Self {
            os: Os::current(),
            hidraw_blocked: cfg!(target_os = "linux") && hidraw_blocked(needs_hidraw),
            wii_hidraw_blocked: cfg!(target_os = "linux") && hidraw_blocked(is_wii),
            dshidmini: dshidmini(),
            wayland_session: cfg!(all(
                unix,
                not(any(
                    target_os = "macos",
                    target_os = "ios",
                    target_os = "android"
                ))
            )) && std::env::var_os("WAYLAND_DISPLAY")
                .is_some_and(|v| !v.is_empty()),
        }
    }
}

#[cfg(windows)]
fn dshidmini() -> DsHidMini {
    super::windows::dshidmini()
}

#[cfg(not(windows))]
fn dshidmini() -> DsHidMini {
    DsHidMini::default()
}

/// Whether some `/dev/hidraw*` of a controller `wanted` picks by its vendor
/// and product exists but may not be opened for reading and writing. Any
/// other error is no matter of access: a Bluetooth pad's node fails to open
/// while the pad disconnects.
///
/// Only controllers: the udev rules open up those, and the HID nodes of
/// keyboards, mice and headsets stay root's on every system.
fn hidraw_blocked(wanted: fn(u16, u16) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/hidraw") else {
        return false;
    };
    entries.filter_map(Result::ok).any(|e| {
        let uevent = std::fs::read_to_string(e.path().join("device/uevent")).unwrap_or_default();
        hid_ids(&uevent).is_some_and(|(vendor, product)| wanted(vendor, product))
            && std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(std::path::Path::new("/dev").join(e.file_name()))
                .is_err_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied)
    })
}

/// The vendor and product in a HID device's `uevent`:
/// `HID_ID=bus:vendor:product`, in hex.
fn hid_ids(uevent: &str) -> Option<(u16, u16)> {
    let id = uevent.lines().find_map(|l| l.strip_prefix("HID_ID="))?;
    let mut ids = id
        .split(':')
        .skip(1)
        .map(|id| u32::from_str_radix(id, 16).ok()?.try_into().ok());
    Some((ids.next()??, ids.next()??))
}

/// Whether SDL drives this pad through its HID node, and Valve's udev rules
/// open that up.
fn needs_hidraw(vendor: u16, product: u16) -> bool {
    use crate::controller::vendor::{nintendo, sony, valve};
    [sony::ID, nintendo::ID, valve::ID].contains(&vendor) && !is_wii(vendor, product)
}

/// Whether this is a Wii Remote or Wii U Pro Controller: SDL drives them
/// through their HID nodes too, but Valve's udev rules leave them out.
fn is_wii(vendor: u16, product: u16) -> bool {
    use crate::controller::vendor::nintendo;
    vendor == nintendo::ID && [nintendo::WII_REMOTE, nintendo::WII_SHARED].contains(&product)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distros_are_known_by_id_or_family() {
        assert_eq!(
            distro("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n"),
            Distro::Debian
        );
        assert_eq!(
            distro("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            Distro::Debian
        );
        assert_eq!(
            distro("ID=nobara\nID_LIKE=\"rhel centos fedora\"\n"),
            Distro::Fedora
        );
        assert_eq!(distro("ID=endeavouros\nID_LIKE=arch\n"), Distro::Arch);
        assert_eq!(distro("ID=steamos\nID_LIKE=arch\n"), Distro::Arch);
        assert_eq!(distro("NAME=\"Artix Linux\"\nID=artix\n"), Distro::Arch);
        assert_eq!(distro("ID=\"opensuse-tumbleweed\"\n"), Distro::OpenSuse);
        assert_eq!(distro("ID=nixos\n"), Distro::Other);
        assert_eq!(distro(""), Distro::Other);
    }

    #[test]
    fn every_system_but_unknown_ones_has_a_package_manager() {
        assert_eq!(Os::Windows.package_manager(), Some(PackageManager::Winget));
        assert_eq!(
            Os::Linux(Distro::Arch).package_manager(),
            Some(PackageManager::Pacman)
        );
        assert_eq!(Os::FreeBsd.package_manager(), Some(PackageManager::Pkg));
        assert_eq!(Os::Linux(Distro::Other).package_manager(), None);
        assert_eq!(Os::Android.package_manager(), None);
        assert_eq!(Os::Ios.package_manager(), None);
    }

    #[test]
    fn only_controllers_hid_nodes_count() {
        let uevent = |id| format!("DRIVER=hid-generic\nHID_ID={id}\nHID_NAME=x\n");
        let dualsense = uevent("0003:0000054C:00000CE6");
        let joycon = uevent("0005:0000057E:00002006");
        let mouse = uevent("0003:00001B1C:00001B4C");
        let wii_u_pro = uevent("0005:0000057E:00000330");
        assert_eq!(hid_ids(&dualsense), Some((0x054c, 0x0ce6)));
        assert_eq!(hid_ids(&joycon), Some((0x057e, 0x2006)));
        assert_eq!(hid_ids("HID_NAME=x\n"), None);
        assert_eq!(hid_ids("HID_ID=0003:0000054C\n"), None);
        let is = |uevent: &str, wanted: fn(u16, u16) -> bool| {
            hid_ids(uevent).is_some_and(|(vendor, product)| wanted(vendor, product))
        };
        assert!(is(&dualsense, needs_hidraw) && !is(&dualsense, is_wii));
        assert!(is(&joycon, needs_hidraw) && !is(&joycon, is_wii));
        assert!(!is(&mouse, needs_hidraw) && !is(&mouse, is_wii));
        assert!(is(&wii_u_pro, is_wii), "has a rule of its own");
        assert!(!is(&wii_u_pro, needs_hidraw), "not in Valve's rules");
    }
}
