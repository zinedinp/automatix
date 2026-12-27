//! Which controller a pad is, for its button glyphs: from the type the
//! driver reports, refined by the vendor's product ids (`vendor/`).
//!
//! [`Family`] is one table: a row per family with its vendor, its glyph
//! folder and the family whose glyphs stand in for it. A new controller is
//! a new row here and its ids in its vendor's file.

use super::vendor::{self, Vendor};
use super::{AudioSupport, Transport};

/// The kind of gamepad the driver reports (SDL's `SDL_GamepadType`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PadType {
    #[default]
    Unknown,
    /// A pad with a standard mapping but no known layout.
    Standard,
    Xbox360,
    XboxOne,
    Ps3,
    Ps4,
    Ps5,
    SwitchPro,
    JoyConLeft,
    JoyConRight,
    JoyConPair,
    GameCube,
    Steam,
}

impl PadType {
    /// The family a pad of this type is when its ids say nothing more.
    #[must_use]
    pub const fn family(self) -> Family {
        match self {
            Self::Xbox360 => Family::Xbox360,
            Self::XboxOne => Family::XboxOne,
            Self::Ps3 => Family::Ps3,
            Self::Ps4 => Family::Ps4,
            Self::Ps5 => Family::Ps5,
            Self::SwitchPro => Family::SwitchPro,
            Self::JoyConLeft => Family::JoyConLeft,
            Self::JoyConRight => Family::JoyConRight,
            Self::JoyConPair => Family::JoyConPair,
            Self::GameCube => Family::GameCube,
            Self::Steam => Family::SteamController,
            Self::Standard | Self::Unknown => Family::Generic,
        }
    }
}

/// `Some(Family::$family)`, or `None` without one.
macro_rules! fallback {
    () => {
        None
    };
    ($family:ident) => {
        Some(Family::$family)
    };
}

/// Defines [`Family`] from one row per family:
/// `Name = Vendor, "glyph_folder" -> Fallback;`.
macro_rules! families {
    ($($(#[$attr:meta])* $name:ident = $vendor:ident, $glyphs:literal $(-> $fallback:ident)?;)*) => {
        /// A controller family: what the buttons look like.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Family {
            $($(#[$attr])* $name,)*
        }

        impl Family {
            /// Every family.
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// The glyph asset folder.
            #[must_use]
            pub const fn glyph_set(self) -> &'static str {
                match self {
                    $(Self::$name => $glyphs,)*
                }
            }

            /// Who makes it.
            #[must_use]
            pub const fn vendor(self) -> Vendor {
                match self {
                    $(Self::$name => Vendor::$vendor,)*
                }
            }

            /// The family whose glyphs stand in while this one has none of
            /// its own.
            #[must_use]
            pub const fn fallback(self) -> Option<Self> {
                match self {
                    $(Self::$name => fallback!($($fallback)?),)*
                }
            }
        }
    };
}

families! {
    Xbox360 = Microsoft, "xbox360" -> XboxOne;
    /// Xbox One and Series.
    XboxOne = Microsoft, "xbox_one" -> Generic;
    XboxElite = Microsoft, "xbox_elite" -> XboxOne;
    Ps3 = Sony, "ps3" -> Ps4;
    Ps4 = Sony, "ps4" -> Ps5;
    /// DualSense and DualSense Edge.
    Ps5 = Sony, "ps5" -> Generic;
    SwitchPro = Nintendo, "switch_pro" -> Generic;
    Switch2Pro = Nintendo, "switch2_pro" -> SwitchPro;
    JoyConLeft = Nintendo, "joycon_left" -> SwitchPro;
    JoyConRight = Nintendo, "joycon_right" -> SwitchPro;
    JoyConPair = Nintendo, "joycon_pair" -> SwitchPro;
    JoyCon2Pair = Nintendo, "joycon2_pair" -> SwitchPro;
    /// GameCube pads: through the Wii U adapter or the Switch 2's own.
    GameCube = Nintendo, "gamecube" -> SwitchPro;
    /// The Wii U Pro Controller, over Bluetooth only.
    ///
    /// **Warning:** on Linux its player lights and battery level need a udev
    /// rule that `steam-devices` does not have
    /// ([`Issue::WiiNeedsUdevRule`](crate::Issue::WiiNeedsUdevRule)). The
    /// README says how to pair it and what to do when it does not reconnect.
    WiiUPro = Nintendo, "wiiu_pro" -> SwitchPro;
    /// A Wii Remote, alone or with Nunchuk or Classic Controller.
    WiiRemote = Nintendo, "wii_remote" -> SwitchPro;
    /// The Switch Online NES, SNES, N64 and Mega Drive pads.
    NintendoClassic = Nintendo, "nintendo_classic" -> SwitchPro;
    EightBitDo = EightBitDo, "8bitdo" -> SwitchPro;
    SteamController = Valve, "steam_controller" -> XboxOne;
    SteamDeck = Valve, "steam_deck" -> XboxOne;
    Stadia = Google, "stadia" -> XboxOne;
    Luna = Amazon, "luna" -> XboxOne;
    Shield = Nvidia, "shield" -> XboxOne;
    /// Any other pad, by its protocol.
    Generic = Other, "generic";
}

impl Family {
    /// The face buttons read A/B/X/Y in Nintendo's places (A east).
    #[must_use]
    pub const fn nintendo_layout(self) -> bool {
        matches!(self.vendor(), Vendor::Nintendo)
    }

    /// Whether the hardware has a gyro (and, on PlayStation and Steam pads,
    /// a touchpad): what software in between may hide.
    #[must_use]
    pub const fn has_motion(self) -> bool {
        matches!(
            self,
            Self::Ps4
                | Self::Ps5
                | Self::SwitchPro
                | Self::Switch2Pro
                | Self::JoyConPair
                | Self::JoyCon2Pair
                | Self::SteamController
                | Self::SteamDeck
        )
    }

    /// Its touchpad's width over its height, as SDL scales it to 0..=1
    /// (1920×920 on PlayStation 4 pads, 1920×1070 on DualSense), for
    /// [`TouchMap::fit`](crate::TouchMap::fit); `None` without a touchpad.
    #[must_use]
    pub fn touchpad_aspect(self) -> Option<f32> {
        match self {
            Self::Ps4 => Some(1920.0 / 920.0),
            Self::Ps5 => Some(1920.0 / 1070.0),
            Self::SteamController | Self::SteamDeck => Some(1.0),
            _ => None,
        }
    }

    /// Whether the hardware has adaptive triggers.
    #[must_use]
    pub const fn has_adaptive_triggers(self) -> bool {
        matches!(self, Self::Ps5)
    }

    /// The sound the pad carries over `transport`: codec, sample rates,
    /// channels and whether the system gets a sound card for it.
    ///
    /// | Family | USB | Bluetooth | Dongle |
    /// |---|---|---|---|
    /// | DualSense | out 4 ch, in 2 ch, 48 kHz 16-bit (measured) | Sony's own reports only | none |
    /// | DualShock 4 | out 2 ch 32 kHz, in 1 ch 16 kHz, 16-bit, headset | SBC, Sony's own reports only | none |
    /// | Xbox One, Series, Elite | out 2 ch 48 kHz, in 1 ch 16/24 kHz, 16-bit, headset | none | as USB |
    /// | Stadia | unknown | none | none |
    /// | Switch 2 Pro, Luna | unknown | unknown | unknown |
    /// | others | none | none | none |
    ///
    /// The Xbox 360's headset port reaches no PC driver, and the Shield
    /// controller's jack works only with a Shield. Third-party pads may
    /// differ from their family: [`Device::audio`](crate::Device::audio)
    /// knows those (such as the PDP Faceoff Deluxe+ Audio, a Switch pad
    /// with a headset jack).
    #[must_use]
    pub const fn audio(self, transport: Transport) -> AudioSupport {
        use vendor::{microsoft, sony};
        match (self, transport) {
            (Self::Ps5, Transport::Usb) => AudioSupport::Known(sony::DUALSENSE_USB),
            (Self::Ps5, Transport::Bluetooth) => AudioSupport::Known(sony::DUALSENSE_BLUETOOTH),
            (Self::Ps4, Transport::Usb) => AudioSupport::Known(sony::DUALSHOCK_4_USB),
            (Self::Ps4, Transport::Bluetooth) => AudioSupport::Known(sony::DUALSHOCK_4_BLUETOOTH),
            (Self::XboxOne | Self::XboxElite, Transport::Usb | Transport::Dongle) => {
                AudioSupport::Known(microsoft::XBOX_HEADSET)
            }
            (Self::Stadia, Transport::Usb) | (Self::Switch2Pro | Self::Luna, _) => {
                AudioSupport::Unknown
            }
            _ => AudioSupport::None,
        }
    }

    /// Whether automatix can set the pad's audio: where it plays, how loud,
    /// the microphone ([`Caps::AUDIO`](crate::Caps::AUDIO)). For now that
    /// is the DualSense only. A DualShock 4 has a jack and a speaker too,
    /// but its settings are not supported yet.
    #[must_use]
    pub const fn has_audio_settings(self) -> bool {
        matches!(self, Self::Ps5)
    }
}

/// The family of a pad the driver calls `pad_type`, with these ids and name.
#[must_use]
pub fn classify(pad_type: PadType, vendor: u16, product: u16, name: &str) -> Family {
    vendor::family(vendor, product, name).unwrap_or_else(|| pad_type.family())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NINTENDO: u16 = 0x057e;
    const SONY: u16 = 0x054c;
    const MICROSOFT: u16 = 0x045e;
    const VALVE: u16 = 0x28de;
    const EIGHT_BIT_DO: u16 = 0x2dc8;

    #[test]
    fn the_must_have_pads_get_their_family() {
        let cases = [
            (PadType::SwitchPro, NINTENDO, 0x2009, "", Family::SwitchPro),
            (PadType::SwitchPro, NINTENDO, 0x2069, "", Family::Switch2Pro),
            (
                PadType::JoyConPair,
                NINTENDO,
                0x2008,
                "",
                Family::JoyConPair,
            ),
            (
                PadType::JoyConPair,
                NINTENDO,
                0x2068,
                "",
                Family::JoyCon2Pair,
            ),
            (PadType::GameCube, NINTENDO, 0x0337, "", Family::GameCube),
            (
                PadType::SwitchPro,
                NINTENDO,
                0x0330,
                "Nintendo Wii U Pro Controller",
                Family::WiiUPro,
            ),
            (
                PadType::Standard,
                NINTENDO,
                0x0330,
                "Nintendo Wii Remote Pro Controller",
                Family::WiiUPro,
            ),
            (
                PadType::Standard,
                NINTENDO,
                0x0330,
                "Nintendo RVL-CNT-01-UC",
                Family::WiiUPro,
            ),
            (
                PadType::Standard,
                NINTENDO,
                0x0330,
                "Nintendo Wii Remote",
                Family::WiiRemote,
            ),
            (PadType::Ps3, SONY, 0x0268, "", Family::Ps3),
            (PadType::Ps4, SONY, 0x09cc, "", Family::Ps4),
            (PadType::Ps5, SONY, 0x0df2, "", Family::Ps5),
            (PadType::Xbox360, MICROSOFT, 0x028e, "", Family::Xbox360),
            (PadType::XboxOne, MICROSOFT, 0x0b12, "", Family::XboxOne),
            (PadType::XboxOne, MICROSOFT, 0x0b00, "", Family::XboxElite),
            (PadType::Steam, VALVE, 0x1205, "", Family::SteamDeck),
            (PadType::Steam, VALVE, 0x1302, "", Family::SteamController),
            (
                PadType::SwitchPro,
                EIGHT_BIT_DO,
                0x6009,
                "",
                Family::EightBitDo,
            ),
        ];
        for (pad_type, vendor, product, name, family) in cases {
            assert_eq!(
                classify(pad_type, vendor, product, name),
                family,
                "{vendor:04x}:{product:04x}"
            );
        }
    }

    #[test]
    fn unknown_vendors_go_by_protocol() {
        assert_eq!(classify(PadType::XboxOne, 0x1234, 1, ""), Family::XboxOne);
        assert_eq!(
            classify(PadType::SwitchPro, 0x0f0d, 0x00c1, ""),
            Family::SwitchPro
        );
        assert_eq!(classify(PadType::Standard, 0x1234, 1, ""), Family::Generic);
    }

    #[test]
    fn every_fallback_chain_ends_at_generic() {
        for &family in Family::ALL {
            let mut at = family;
            for _ in 0..8 {
                match at.fallback() {
                    Some(next) => at = next,
                    None => break,
                }
            }
            assert_eq!(at, Family::Generic, "{family:?}");
        }
    }

    #[test]
    fn nintendo_pads_have_nintendo_layout() {
        assert!(Family::GameCube.nintendo_layout());
        assert!(Family::JoyConLeft.nintendo_layout());
        assert!(!Family::EightBitDo.nintendo_layout());
        assert!(!Family::Ps5.nintendo_layout());
    }

    #[test]
    fn every_known_audio_format_is_complete() {
        for &family in Family::ALL {
            for transport in [Transport::Usb, Transport::Bluetooth, Transport::Dongle] {
                let Some(link) = family.audio(transport).link() else {
                    continue;
                };
                for format in link.outputs.iter().chain(link.inputs) {
                    assert!(!format.rates.is_empty(), "{family:?} {transport:?}");
                    assert!(!format.channels.is_empty(), "{family:?} {transport:?}");
                    assert_eq!(
                        format.bits.is_some(),
                        format.codec == crate::controller::Codec::Pcm,
                        "{family:?} {transport:?}: only PCM has a sample size"
                    );
                }
            }
        }
    }

    #[test]
    fn a_dualsense_over_usb_is_a_sound_card() {
        let link = Family::Ps5.audio(Transport::Usb).link().expect("known");
        assert!(link.sound_card && link.measured);
        assert_eq!(link.outputs[0].bitrate(), Some(48_000 * 16 * 4));
        assert_eq!(link.inputs[0].bitrate(), Some(48_000 * 16 * 2));
        let bluetooth = Family::Ps5
            .audio(Transport::Bluetooth)
            .link()
            .expect("known");
        assert!(!bluetooth.sound_card, "only Sony's own reports carry it");
        assert_eq!(Family::Ps5.audio(Transport::Dongle), AudioSupport::None);
        assert_eq!(
            Family::XboxOne.audio(Transport::Bluetooth),
            AudioSupport::None
        );
        assert_eq!(Family::SwitchPro.audio(Transport::Usb), AudioSupport::None);
    }
}
