//! Finding the issues: from the devices, the HID devices the driver saw,
//! the game's policy, the driver's state and the system.

use super::fix::fixes;
use super::platform::{Host, Os};
use super::{Diagnostic, Feature, Issue, Reason};
use crate::controller::Family;
use crate::controller::vendor::{nintendo, sony};
use crate::device::{Caps, Device, DeviceId, Kind, Origin};

/// What the checks look at.
#[derive(Debug)]
pub(crate) struct Inputs<'a> {
    pub(crate) devices: &'a [Device],
    /// HID devices the driver saw, as (vendor, product).
    pub(crate) hid_seen: &'a [(u16, u16)],
    /// Devices the [`VirtualPolicy`](crate::VirtualPolicy) blocks.
    pub(crate) blocked: &'a [DeviceId],
    /// Why the driver last failed to start, while it is retrying.
    pub(crate) driver_error: Option<&'a str>,
    pub(crate) host: Host,
    /// What the game's window is, as far as the hub has seen.
    pub(crate) window: Window,
}

/// The game's window, as the winit adapter's events show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Window {
    /// Not fed through the winit adapter: could be either.
    #[default]
    Unknown,
    /// A native Wayland window.
    #[cfg_attr(
        not(any(feature = "winit", test)),
        expect(dead_code, reason = "only the winit adapter sees the window")
    )]
    Wayland,
    /// Any other: X11 (`XWayland` too), Windows, macOS.
    Other,
}

/// Every issue found, worst first, with its fixes for the system.
pub(crate) fn diagnose(inputs: &Inputs<'_>) -> Vec<Diagnostic> {
    let mut found: Vec<Diagnostic> = issues(inputs)
        .into_iter()
        .map(|issue| Diagnostic {
            severity: issue.severity(),
            fixes: fixes(&issue, inputs.host.os),
            issue,
        })
        .collect();
    found.sort_by_key(|d| std::cmp::Reverse(d.severity));
    found
}

fn issues(inputs: &Inputs<'_>) -> Vec<Issue> {
    let mut issues = Vec::new();
    if let Some(error) = inputs.driver_error {
        issues.push(Issue::DriverFailed(error.to_owned()));
    }
    if inputs.host.hidraw_blocked && matches!(inputs.host.os, Os::Linux(_)) {
        issues.push(Issue::NoHidAccess);
    }
    if inputs.host.wii_hidraw_blocked && matches!(inputs.host.os, Os::Linux(_)) {
        issues.push(Issue::WiiNeedsUdevRule);
    }
    // Steam, an X11 client, never sees a native Wayland window focused,
    // and sends its virtual pads input only while the game's window is.
    if inputs.host.wayland_session && inputs.window != Window::Other {
        issues.extend(
            inputs
                .devices
                .iter()
                .filter(|d| d.kind == Kind::Gamepad && d.origin == Origin::Steam)
                .map(|d| Issue::SteamInputNeedsX11(d.id)),
        );
    }
    if inputs.host.os == Os::Windows {
        let has_family = |family| inputs.devices.iter().any(|d| d.family == Some(family));
        let seen = |ids| inputs.hid_seen.contains(&ids);
        if seen((nintendo::ID, nintendo::GAMECUBE_ADAPTER)) && !has_family(Family::GameCube) {
            issues.push(Issue::GameCubeAdapterNeedsWinUsb);
        }
        // Without a driver, Windows still lists the pad, but nothing wakes
        // it: it blinks as if charging and sends no input. Only SDL's own
        // PS3 driver (which offers rumble) gets it going.
        let ps3_read = inputs
            .devices
            .iter()
            .any(|d| d.family == Some(Family::Ps3) && d.caps.contains(Caps::RUMBLE));
        // On DsHidMini, only what is sure: an Xbox stand-in, or a PS3 pad
        // open but not through SDL's driver. Right after plugging in, the
        // pad is there before SDL opens it; that is no issue.
        let ps3_unread = inputs
            .devices
            .iter()
            .any(|d| d.family == Some(Family::Ps3) && !d.caps.contains(Caps::RUMBLE));
        let dshidmini = inputs.host.dshidmini;
        if dshidmini.ps3 {
            if !ps3_read && (dshidmini.as_xinput || ps3_unread) {
                issues.push(Issue::Ps3NeedsSxsMode);
            }
        } else if seen((sony::ID, sony::DUALSHOCK_3)) && !ps3_read {
            issues.push(Issue::Ps3NeedsDriver);
        }
    }
    for device in inputs.devices {
        device_issues(device, inputs.blocked, &mut issues);
    }
    issues
}

/// What one device has switched off.
fn device_issues(device: &Device, blocked: &[DeviceId], issues: &mut Vec<Issue>) {
    let limited = |feature, reason| Issue::Limited {
        device: device.id,
        feature,
        reason,
    };
    if blocked.contains(&device.id) {
        issues.push(limited(Feature::Input, Reason::Policy));
        return;
    }
    if let Some(copy) = device.mirror_of {
        issues.push(limited(Feature::Input, Reason::Mirrored(copy)));
        return;
    }
    let (Kind::Gamepad, Some(family), true) =
        (device.kind, device.family, device.origin.is_virtual())
    else {
        return;
    };
    // Only what the real controller has is missing: a NES pad has no
    // rumble, through a remapper or not.
    if device.origin == Origin::Steam
        && family.has_motion()
        && device.lacks(Feature::Gyro).is_some()
        && device.lacks(Feature::Touchpad).is_some()
    {
        issues.push(Issue::SteamInputHidesSensors(device.id));
    }
    let mut check = |feature, hardware_has: bool| {
        if hardware_has
            && let Some(reason) = device.lacks(feature)
            && !(device.origin == Origin::Steam && matches!(feature, Feature::Gyro))
        {
            issues.push(limited(feature, reason));
        }
    };
    check(
        Feature::Rumble,
        !matches!(family, Family::Generic | Family::NintendoClassic),
    );
    check(Feature::Gyro, family.has_motion());
    check(Feature::AdaptiveTriggers, family.has_adaptive_triggers());
    check(Feature::Audio, family.has_audio_settings());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::Controls;
    use crate::diagnostics::platform::DsHidMini;
    use crate::diagnostics::{Distro, Fix, Severity};

    fn pad(id: u64, family: Family, origin: Origin, controls: Controls) -> Device {
        let mut device = Device::new(DeviceId(id), Kind::Gamepad, "pad");
        device.family = Some(family);
        device.origin = origin;
        device.controls = controls;
        device
    }

    fn host(os: Os) -> Host {
        Host {
            os,
            hidraw_blocked: false,
            wii_hidraw_blocked: false,
            dshidmini: DsHidMini::default(),
            wayland_session: false,
        }
    }

    fn issues_of(devices: &[Device], os: Os) -> Vec<Issue> {
        issues(&Inputs {
            devices,
            hid_seen: &[],
            blocked: &[],
            driver_error: None,
            host: host(os),
            window: Window::Unknown,
        })
    }

    #[test]
    fn steam_hiding_the_gyro_is_reported_once_per_pad() {
        let mut ps5 = pad(1, Family::Ps5, Origin::Steam, Controls::FACE);
        ps5.caps = Caps::RUMBLE.with(Caps::ADAPTIVE_TRIGGERS).with(Caps::AUDIO);
        let mut xbox = pad(2, Family::XboxOne, Origin::Steam, Controls::FACE);
        xbox.caps = Caps::RUMBLE;
        let devices = [
            ps5,
            xbox,
            pad(3, Family::Ps5, Origin::Physical, Controls::FACE),
        ];
        assert_eq!(
            issues_of(&devices, Os::Other),
            [Issue::SteamInputHidesSensors(DeviceId(1))]
        );
    }

    #[test]
    fn a_dualsense_through_steam_has_no_audio_settings() {
        let mut ps5 = pad(
            1,
            Family::Ps5,
            Origin::Steam,
            Controls::FACE.with(Controls::GYRO),
        );
        ps5.caps = Caps::RUMBLE.with(Caps::ADAPTIVE_TRIGGERS);
        assert_eq!(
            issues_of(&[ps5], Os::Other),
            [Issue::Limited {
                device: DeviceId(1),
                feature: Feature::Audio,
                reason: Reason::SteamInput,
            }]
        );
    }

    #[test]
    fn a_streaming_tools_pad_without_rumble_says_why() {
        let parsec = pad(1, Family::Xbox360, Origin::Remapper, Controls::FACE);
        assert_eq!(
            issues_of(&[parsec], Os::Windows),
            [Issue::Limited {
                device: DeviceId(1),
                feature: Feature::Rumble,
                reason: Reason::Remapper,
            }]
        );
        let classic = pad(2, Family::NintendoClassic, Origin::Remapper, Controls::FACE);
        assert_eq!(issues_of(&[classic], Os::Windows), [], "never had rumble");
    }

    #[test]
    fn adapters_seen_but_not_read_need_a_driver_on_windows() {
        let seen = [
            (nintendo::ID, nintendo::GAMECUBE_ADAPTER),
            (sony::ID, sony::DUALSHOCK_3),
        ];
        let inputs = |devices, os| Inputs {
            devices,
            hid_seen: &seen,
            blocked: &[],
            driver_error: None,
            host: host(os),
            window: Window::Unknown,
        };
        assert_eq!(
            issues(&inputs(&[], Os::Windows)),
            [Issue::GameCubeAdapterNeedsWinUsb, Issue::Ps3NeedsDriver]
        );
        let mut ps3 = pad(2, Family::Ps3, Origin::Physical, Controls::FACE);
        let asleep = [
            pad(1, Family::GameCube, Origin::Physical, Controls::FACE),
            ps3.clone(),
        ];
        assert_eq!(
            issues(&inputs(&asleep, Os::Windows)),
            [Issue::Ps3NeedsDriver],
            "listed, but never woken"
        );
        let on_dshidmini = |as_xinput, devices| Inputs {
            host: Host {
                dshidmini: DsHidMini {
                    ps3: true,
                    as_xinput,
                },
                ..host(Os::Windows)
            },
            ..inputs(devices, Os::Windows)
        };
        assert_eq!(
            issues(&on_dshidmini(false, &asleep)),
            [Issue::Ps3NeedsSxsMode],
            "open, but not through SDL's driver"
        );
        let adapter_only = [pad(1, Family::GameCube, Origin::Physical, Controls::FACE)];
        assert_eq!(
            issues(&on_dshidmini(true, &adapter_only)),
            [Issue::Ps3NeedsSxsMode],
            "an Xbox stand-in"
        );
        assert_eq!(
            issues(&on_dshidmini(false, &adapter_only)),
            [],
            "plugged in, not opened yet"
        );
        ps3.caps = Caps::RUMBLE;
        let read = [
            pad(1, Family::GameCube, Origin::Physical, Controls::FACE),
            ps3,
        ];
        assert_eq!(issues(&inputs(&read, Os::Windows)), []);
        assert_eq!(issues(&on_dshidmini(false, &read)), [], "in SXS mode");
        assert_eq!(issues(&inputs(&[], Os::MacOs)), []);
    }

    #[test]
    fn blocked_and_mirrored_devices_are_broken_and_listed_first() {
        let mut copy = pad(2, Family::Ps4, Origin::Physical, Controls::FACE);
        copy.mirror_of = Some(DeviceId(3));
        let devices = [
            pad(1, Family::XboxOne, Origin::Remapper, Controls::FACE),
            copy,
        ];
        let found = diagnose(&Inputs {
            devices: &devices,
            hid_seen: &[],
            blocked: &[DeviceId(1)],
            driver_error: None,
            host: Host {
                os: Os::Linux(Distro::Debian),
                hidraw_blocked: true,
                wii_hidraw_blocked: false,
                dshidmini: DsHidMini::default(),
                wayland_session: false,
            },
            window: Window::Unknown,
        });
        let kinds: Vec<(Severity, &Issue)> = found.iter().map(|d| (d.severity, &d.issue)).collect();
        assert_eq!(
            kinds,
            [
                (
                    Severity::Broken,
                    &Issue::Limited {
                        device: DeviceId(1),
                        feature: Feature::Input,
                        reason: Reason::Policy
                    }
                ),
                (
                    Severity::Broken,
                    &Issue::Limited {
                        device: DeviceId(2),
                        feature: Feature::Input,
                        reason: Reason::Mirrored(DeviceId(3))
                    }
                ),
                (Severity::Degraded, &Issue::NoHidAccess),
            ]
        );
        assert!(matches!(found[2].fixes[0], Fix::Install { .. }));
    }

    #[test]
    fn steam_input_under_wayland_needs_an_x11_window() {
        let steam = pad(1, Family::Ps5, Origin::Steam, Controls::FACE);
        let own = pad(2, Family::Ps5, Origin::Physical, Controls::FACE);
        let devices = [steam, own];
        let found = |wayland_session, window| {
            diagnose(&Inputs {
                devices: &devices,
                hid_seen: &[],
                blocked: &[],
                driver_error: None,
                host: Host {
                    wayland_session,
                    ..host(Os::Linux(Distro::Arch))
                },
                window,
            })
            .into_iter()
            .filter(|d| matches!(d.issue, Issue::SteamInputNeedsX11(_)))
            .collect::<Vec<_>>()
        };
        let wayland = found(true, Window::Wayland);
        assert_eq!(wayland.len(), 1, "only the pad behind Steam");
        assert_eq!(wayland[0].issue, Issue::SteamInputNeedsX11(DeviceId(1)));
        assert_eq!(wayland[0].severity, Severity::Broken);
        assert_eq!(wayland[0].fixes.len(), 2);
        assert_eq!(found(true, Window::Unknown).len(), 1, "could be either");
        assert!(
            found(true, Window::Other).is_empty(),
            "an X11 window gets it"
        );
        assert!(
            found(false, Window::Unknown).is_empty(),
            "no Wayland session"
        );
    }

    #[test]
    fn a_failing_driver_is_reported_with_its_words() {
        let found = diagnose(&Inputs {
            devices: &[],
            hid_seen: &[],
            blocked: &[],
            driver_error: Some("no joystick support"),
            host: host(Os::FreeBsd),
            window: Window::Unknown,
        });
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].to_string(),
            "The controller driver does not start: no joystick support"
        );
    }
}
