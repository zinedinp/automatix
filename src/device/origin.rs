//! Where a device's input comes from: the hardware itself, or software
//! standing in for it.

/// Where its input comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Straight from the hardware.
    #[default]
    Physical,
    /// Steam Input's virtual gamepad wrapping a real one.
    Steam,
    /// A remapper's or streaming tool's virtual device (ViGEm, uinput:
    /// DS4Windows, phone apps, Parsec).
    Remapper,
    /// A virtual joystick an application made through SDL.
    SdlVirtual,
}

impl Origin {
    /// Whether software, not hardware, makes its input.
    #[must_use]
    pub const fn is_virtual(self) -> bool {
        !matches!(self, Self::Physical)
    }
}

/// Where a device's input comes from, judged by what the driver reports.
#[cfg(any(feature = "controller", test))]
pub(crate) fn detect(
    steam_handle: u64,
    sdl_virtual: bool,
    vendor: u16,
    product: u16,
    name: &str,
    path: &str,
) -> Origin {
    use crate::controller::vendor::valve;
    const STEAM_VIRTUAL_GAMEPAD: u16 = 0x11ff;
    if steam_handle != 0 || (vendor == valve::ID && product == STEAM_VIRTUAL_GAMEPAD) {
        return Origin::Steam;
    }
    if sdl_virtual {
        return Origin::SdlVirtual;
    }
    let marked = |text: &str| {
        let text = text.to_ascii_lowercase();
        ["vigem", "virtual", "uinput", "parsec", "ds4windows", "dsx"]
            .iter()
            .any(|mark| text.contains(mark))
    };
    if marked(name) || marked(path) {
        Origin::Remapper
    } else {
        Origin::Physical
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_tells_steam_remappers_and_hardware_apart() {
        assert_eq!(
            detect(7, false, 0x054c, 0x0ce6, "DualSense", ""),
            Origin::Steam
        );
        assert_eq!(
            detect(0, false, 0x28de, 0x11ff, "Steam Virtual Gamepad", ""),
            Origin::Steam
        );
        assert_eq!(detect(0, true, 0, 0, "x", ""), Origin::SdlVirtual);
        assert_eq!(
            detect(
                0,
                false,
                0x045e,
                0x028e,
                "Xbox 360 Controller",
                "\\\\?\\HID#ViGEmBus"
            ),
            Origin::Remapper
        );
        assert_eq!(
            detect(0, false, 0, 0, "Parsec Virtual Gamepad", ""),
            Origin::Remapper
        );
        assert_eq!(
            detect(
                0,
                false,
                0x054c,
                0x0ce6,
                "DualSense Wireless Controller",
                "/dev/hidraw3"
            ),
            Origin::Physical
        );
    }
}
