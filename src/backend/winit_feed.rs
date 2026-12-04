//! Keyboards, mice and touch screens from winit, told apart by device:
//! raw input on Windows, XInput 2 on X11. Wayland gives no device ids, so
//! there every keyboard is one and every mouse is one.

use winit::event::{DeviceEvent, ElementState, MouseScrollDelta, TouchPhase, WindowEvent};

use crate::device::{DeviceId, Kind};
use crate::event::Event;
use crate::hub::Automatix;
use crate::keyboard::MouseButton;
use crate::touch::Phase;

impl Automatix {
    /// Feeds one of winit's device events (raw keys, motion, buttons,
    /// wheel); the device is registered on first sight.
    pub fn feed_device_event(&mut self, id: winit::event::DeviceId, event: &DeviceEvent) {
        if matches!(event, DeviceEvent::Removed) {
            if let Some(device) = self.winit_ids.remove(&id) {
                self.feed_removed(device);
            }
            return;
        }
        let Some(kind) = kind_of(event) else {
            return;
        };
        let device = self.winit_device(id, kind);
        let event = match event {
            DeviceEvent::Key(key) => Event::Key {
                device,
                seat: None,
                scancode: scancode(key.physical_key),
                down: key.state == ElementState::Pressed,
            },
            &DeviceEvent::MouseMotion { delta: (dx, dy) } => Event::MouseMotion {
                device,
                seat: None,
                dx,
                dy,
            },
            &DeviceEvent::Button { button, state } => Event::MouseButton {
                device,
                seat: None,
                button: mouse_button(button),
                down: state == ElementState::Pressed,
            },
            &DeviceEvent::MouseWheel { delta } => {
                let (dx, dy, pixels) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y, false),
                    MouseScrollDelta::PixelDelta(p) => {
                        use miraculix::cast::Cast;
                        (p.x.nearest_as(), p.y.nearest_as(), true)
                    }
                };
                Event::MouseWheel {
                    device,
                    seat: None,
                    dx,
                    dy,
                    pixels,
                }
            }
            _ => return,
        };
        self.feed(event);
    }

    /// Feeds one of winit's window events; only touches are taken.
    pub fn feed_window_event(&mut self, event: &WindowEvent) {
        #[cfg(feature = "touch")]
        if let WindowEvent::Touch(touch) = event {
            let device = self.winit_device(touch.device_id, Kind::Touch);
            let phase = match touch.phase {
                TouchPhase::Started => Phase::Down,
                TouchPhase::Moved => Phase::Moved,
                TouchPhase::Ended | TouchPhase::Cancelled => Phase::Up,
            };
            self.feed(Event::Touch {
                device,
                seat: None,
                finger: touch.id,
                phase,
                x: touch.location.x,
                y: touch.location.y,
            });
        }
        #[cfg(not(feature = "touch"))]
        let _ = (event, TouchPhase::Started, Phase::Down);
    }

    /// The device behind winit's `id`, registered as `kind` when new.
    fn winit_device(&mut self, id: winit::event::DeviceId, kind: Kind) -> DeviceId {
        if let Some(&device) = self.winit_ids.get(&id) {
            return device;
        }
        let path = persistent_id(id);
        let (vendor, product) = path.as_deref().map_or((0, 0), usb_ids);
        let name = match kind {
            Kind::Keyboard => "Keyboard",
            Kind::Mouse => "Mouse",
            Kind::Touch => "Touch screen",
            Kind::Gamepad => "Gamepad",
        };
        let device = self.feed_device(kind, name, vendor, product, path);
        self.winit_ids.insert(id, device);
        device
    }
}

/// Which kind of device sends `event`, if this build takes it.
fn kind_of(event: &DeviceEvent) -> Option<Kind> {
    match event {
        DeviceEvent::Key(_) if cfg!(feature = "keyboard") => Some(Kind::Keyboard),
        DeviceEvent::MouseMotion { .. }
        | DeviceEvent::Button { .. }
        | DeviceEvent::MouseWheel { .. }
            if cfg!(feature = "keyboard") =>
        {
            Some(Kind::Mouse)
        }
        _ => None,
    }
}

#[cfg(windows)]
fn persistent_id(id: winit::event::DeviceId) -> Option<String> {
    use winit::platform::windows::DeviceIdExtWindows;
    id.persistent_identifier()
}

#[cfg(not(windows))]
fn persistent_id(_id: winit::event::DeviceId) -> Option<String> {
    None
}

#[cfg(any(
    windows,
    target_os = "macos",
    all(unix, not(target_os = "android"), not(target_os = "ios"))
))]
fn scancode(key: winit::keyboard::PhysicalKey) -> u32 {
    use winit::platform::scancode::PhysicalKeyExtScancode;
    key.to_scancode().unwrap_or(0)
}

#[cfg(not(any(
    windows,
    target_os = "macos",
    all(unix, not(target_os = "android"), not(target_os = "ios"))
)))]
fn scancode(_key: winit::keyboard::PhysicalKey) -> u32 {
    0
}

/// winit's raw mouse button number: Windows and macOS count from 0 (left,
/// right, middle, back, forward), X11 (Linux, BSD) from 1 (left, middle,
/// right, ..., 8 back, 9 forward).
fn mouse_button(button: u32) -> MouseButton {
    let windows = cfg!(any(windows, target_os = "macos"));
    match (windows, button) {
        (true, 0) | (false, 1) => MouseButton::Left,
        (true, 1) | (false, 3) => MouseButton::Right,
        (_, 2) => MouseButton::Middle,
        (true, 3) | (false, 8) => MouseButton::Back,
        (true, 4) | (false, 9) => MouseButton::Forward,
        (_, other) => MouseButton::Other(u16::try_from(other).unwrap_or(u16::MAX)),
    }
}

/// The USB vendor and product id in a Windows device path
/// (`\\?\HID#VID_046D&PID_C52B&MI_01#...`), 0 when absent.
pub(crate) fn usb_ids(path: &str) -> (u16, u16) {
    let upper = path.to_ascii_uppercase();
    let hex = |tag: &str| {
        let at = upper.find(tag)? + tag.len();
        u16::from_str_radix(upper.get(at..at + 4)?, 16).ok()
    };
    (hex("VID_").unwrap_or(0), hex("PID_").unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_ids_come_from_the_device_path() {
        assert_eq!(
            usb_ids(r"\\?\HID#VID_046D&PID_C52B&MI_01&Col01#8&1d2b6d1&0&0000#{...}"),
            (0x046d, 0xc52b)
        );
        assert_eq!(usb_ids(r"\\?\ACPI#PNP0303#4&2f94427b&0#{...}"), (0, 0));
        assert_eq!(usb_ids("vid_12"), (0, 0));
    }

    #[test]
    fn mouse_buttons_follow_the_platform() {
        if cfg!(any(windows, target_os = "macos")) {
            assert_eq!(mouse_button(0), MouseButton::Left);
            assert_eq!(mouse_button(1), MouseButton::Right);
        } else {
            assert_eq!(mouse_button(1), MouseButton::Left);
            assert_eq!(mouse_button(3), MouseButton::Right);
        }
        assert_eq!(mouse_button(2), MouseButton::Middle);
    }
}
