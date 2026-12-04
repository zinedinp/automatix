//! What any device is, whatever its kind: its id, what it can do, how it
//! is connected and where its input comes from.

mod origin;

pub use origin::Origin;
#[cfg(feature = "controller")]
pub(crate) use origin::detect as detect_origin;

use crate::controller::{AudioSupport, Controls, Family, Requirement, Transport};
use crate::diagnostics::{Feature, Reason};

/// A device, unique for the life of the [`Automatix`](crate::Automatix);
/// never reused after removal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub(crate) u64);

impl DeviceId {
    /// The raw number, for logs and maps.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The id [`Self::get`] gave, e.g. back from a UI that carried it.
    #[must_use]
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

/// What kind of device it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Gamepad,
    Keyboard,
    Mouse,
    Touch,
}

/// How it is connected, as far as the driver knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Connection {
    #[default]
    Unknown,
    /// USB or another cable.
    Wired,
    /// Bluetooth or a dongle; drivers do not tell the two apart.
    Wireless,
}

/// Its battery.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Power {
    #[default]
    Unknown,
    /// No battery: powered by its cable.
    Wired,
    /// Running on its battery, with the charge in percent if known.
    Battery(Option<u8>),
    Charging(Option<u8>),
    Charged,
}

/// What a device can do beyond its controls.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Caps(u16);

impl std::fmt::Debug for Caps {
    /// The names of what it has: `Caps(RUMBLE | RGB_LED)`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        const NAMES: [(Caps, &str); 6] = [
            (Caps::RUMBLE, "RUMBLE"),
            (Caps::TRIGGER_RUMBLE, "TRIGGER_RUMBLE"),
            (Caps::RGB_LED, "RGB_LED"),
            (Caps::PLAYER_LED, "PLAYER_LED"),
            (Caps::ADAPTIVE_TRIGGERS, "ADAPTIVE_TRIGGERS"),
            (Caps::AUDIO, "AUDIO"),
        ];
        let names: Vec<&str> = NAMES
            .iter()
            .filter(|(cap, _)| self.contains(*cap))
            .map(|&(_, name)| name)
            .collect();
        write!(f, "Caps({})", names.join(" | "))
    }
}

impl Caps {
    pub const RUMBLE: Self = Self(1);
    pub const TRIGGER_RUMBLE: Self = Self(1 << 1);
    pub const RGB_LED: Self = Self(1 << 2);
    pub const PLAYER_LED: Self = Self(1 << 3);
    /// Triggers that push back ([`TriggerEffect`](crate::TriggerEffect)).
    pub const ADAPTIVE_TRIGGERS: Self = Self(1 << 4);
    /// Settings for its headphone jack, speaker and microphone
    /// ([`AudioRoute`](crate::AudioRoute), [`Volume`](crate::Volume)).
    pub const AUDIO: Self = Self(1 << 5);

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// A registered device.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: DeviceId,
    pub kind: Kind,
    pub name: String,
    /// USB vendor and product id, 0 when unknown.
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
    /// The OS device path.
    pub path: Option<String>,
    /// Which controller it is; gamepads only.
    pub family: Option<Family>,
    /// Its buttons, axes, touchpad and sensors; gamepads only.
    pub controls: Controls,
    /// How many buttons it reports beyond its mapping, which come as
    /// [`Event::ExtraButton`](crate::Event::ExtraButton); gamepads only. An
    /// upper bound: some pads declare buttons they never press (the PDP
    /// Faceoff Deluxe+ declares four).
    pub extra_buttons: u8,
    pub caps: Caps,
    pub connection: Connection,
    pub power: Power,
    pub origin: Origin,
    /// The device this one only mirrors: its input is dropped.
    pub mirror_of: Option<DeviceId>,
}

impl Device {
    /// A device of `kind` with nothing else known.
    #[must_use]
    pub fn new(id: DeviceId, kind: Kind, name: impl Into<String>) -> Self {
        Self {
            id,
            kind,
            name: name.into(),
            vendor: 0,
            product: 0,
            serial: None,
            path: None,
            family: None,
            controls: Controls::EMPTY,
            extra_buttons: 0,
            caps: Caps::default(),
            connection: Connection::Unknown,
            power: Power::Unknown,
            origin: Origin::Physical,
            mirror_of: None,
        }
    }

    /// Whether its controls satisfy `requirement`.
    #[must_use]
    pub const fn meets(&self, requirement: Requirement) -> bool {
        requirement.met_by(self.controls)
    }

    /// What identifies it across connections, for remembering it: its serial,
    /// else vendor, product and path. The part of a serial a model changes
    /// between connections (as the PDP Faceoff Deluxe+ Audio does when a
    /// headset is plugged in) is left out.
    #[must_use]
    pub fn key(&self) -> String {
        match &self.serial {
            Some(serial) if !serial.is_empty() => {
                let serial = crate::controller::vendor::others::stable_serial(
                    self.vendor,
                    self.product,
                    serial,
                );
                format!("{:04x}:{:04x}:{serial}", self.vendor, self.product)
            }
            _ => format!(
                "{:04x}:{:04x}:{}",
                self.vendor,
                self.product,
                self.path.as_deref().unwrap_or(&self.name)
            ),
        }
    }

    /// Whether it has `feature`.
    #[must_use]
    pub const fn has(&self, feature: Feature) -> bool {
        match feature {
            Feature::Rumble => self.caps.contains(Caps::RUMBLE),
            Feature::TriggerRumble => self.caps.contains(Caps::TRIGGER_RUMBLE),
            Feature::AdaptiveTriggers => self.caps.contains(Caps::ADAPTIVE_TRIGGERS),
            Feature::Led => self.caps.contains(Caps::RGB_LED),
            Feature::PlayerLed => self.caps.contains(Caps::PLAYER_LED),
            Feature::Audio => self.caps.contains(Caps::AUDIO),
            Feature::Gyro => self.controls.contains(Controls::GYRO),
            Feature::Touchpad => self.controls.contains(Controls::TOUCHPAD),
            Feature::Input => self.mirror_of.is_none(),
        }
    }

    /// The sound it carries over `transport`: its model's where that differs
    /// from its family (a third-party pad with a headset jack), otherwise
    /// [`Family::audio`].
    #[must_use]
    pub const fn audio(&self, transport: Transport) -> AudioSupport {
        if let Some(model) =
            crate::controller::vendor::others::model_audio(self.vendor, self.product, transport)
        {
            return model;
        }
        match self.family {
            Some(family) => family.audio(transport),
            None => AudioSupport::None,
        }
    }

    /// Why it lacks `feature`, `None` if it has it: no such hardware, or
    /// the software in between does not carry it.
    #[must_use]
    pub const fn lacks(&self, feature: Feature) -> Option<Reason> {
        if self.has(feature) {
            return None;
        }
        if let (Feature::Input, Some(copy)) = (feature, self.mirror_of) {
            return Some(Reason::Mirrored(copy));
        }
        Some(match self.origin {
            Origin::Physical => Reason::Hardware,
            Origin::Steam => Reason::SteamInput,
            Origin::Remapper => Reason::Remapper,
            Origin::SdlVirtual => Reason::SdlVirtual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_third_party_pad_with_a_jack_has_sound_its_family_lacks() {
        let mut pdp = Device::new(DeviceId(1), Kind::Gamepad, "PDP Faceoff Deluxe+ Audio");
        pdp.family = Some(Family::SwitchPro);
        (pdp.vendor, pdp.product) = (0x0e6f, 0x0184);
        let link = pdp.audio(Transport::Usb).link().expect("measured");
        assert!(link.sound_card && link.measured);
        assert_eq!(link.inputs[0].bitrate(), Some(48_000 * 16));
        assert_eq!(pdp.audio(Transport::Bluetooth), AudioSupport::None);

        let mut nintendo = pdp.clone();
        (nintendo.vendor, nintendo.product) = (0x057e, 0x2009);
        assert_eq!(nintendo.audio(Transport::Usb), AudioSupport::None);
        nintendo.family = Some(Family::Ps5);
        assert!(
            nintendo.audio(Transport::Usb).link().is_some(),
            "else its family's"
        );
    }

    #[test]
    fn a_pdp_keeps_its_key_when_a_headset_reconnects_it() {
        let mut alone = Device::new(DeviceId(1), Kind::Gamepad, "PDP");
        (alone.vendor, alone.product) = (0x0e6f, 0x0184);
        alone.serial = Some("0000335564230635".to_owned());
        let mut with_headset = alone.clone();
        with_headset.serial = Some("0001335564230635".to_owned());
        assert_eq!(alone.key(), with_headset.key());

        let mut other = alone.clone();
        other.serial = Some("0000999964230635".to_owned());
        assert_ne!(alone.key(), other.key());
    }

    #[test]
    fn the_key_prefers_the_serial() {
        let mut pad = Device::new(DeviceId(1), Kind::Gamepad, "Pad");
        pad.vendor = 0x054c;
        pad.product = 0x0ce6;
        pad.path = Some("/dev/hidraw3".into());
        assert_eq!(pad.key(), "054c:0ce6:/dev/hidraw3");
        pad.serial = Some("a0b1".into());
        assert_eq!(pad.key(), "054c:0ce6:a0b1");
    }

    #[test]
    fn what_a_device_lacks_says_why() {
        let mut pad = Device::new(DeviceId(1), Kind::Gamepad, "Pad");
        assert_eq!(pad.lacks(Feature::Rumble), Some(Reason::Hardware));
        pad.origin = Origin::Remapper;
        assert_eq!(pad.lacks(Feature::Rumble), Some(Reason::Remapper));
        pad.caps.insert(Caps::RUMBLE);
        assert_eq!(pad.lacks(Feature::Rumble), None);
        assert_eq!(pad.lacks(Feature::Input), None);
        pad.mirror_of = Some(DeviceId(2));
        assert_eq!(
            pad.lacks(Feature::Input),
            Some(Reason::Mirrored(DeviceId(2)))
        );
    }
}
