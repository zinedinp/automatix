//! Audio: a pad's headphone jack, built-in speaker and microphone, as on
//! the DualSense.
//!
//! The sound itself does not go through here. Over USB the pad is also a
//! sound card of the operating system's, which plays and records like any
//! other. What goes through here is what the pad does with that sound:
//! where it plays it, how loud, and whether the microphone listens.
//! Over Bluetooth a PC gets no sound to or from the pad, but these
//! settings and the mute light still work.
//!
//! The mute button is [`Button::Misc1`](crate::Button::Misc1). Pressing it
//! changes nothing by itself: a game that wants it to mute calls
//! [`Automatix::set_mic_muted`](crate::Automatix::set_mic_muted).
//!
//! TODO:
//! - the sound itself: an optional `audio` feature (with `cpal`) that finds
//!   the pad's sound card and gives its output, haptics and microphone as
//!   streams. On Windows the DualSense's card mixes 4 channels at 48 kHz in
//!   32-bit float, and only WASAPI reaches the haptics (channels 3 and 4);
//!   the old wave API stops at stereo. Linux builds would need
//!   `libasound2-dev`;
//! - whether headphones are plugged in (input report, status byte 1, bits 0
//!   and 1), which SDL does not pass on;
//! - the DualShock 4's audio settings;
//! - testing that the microphone really goes silent with `set_mic_muted`,
//!   and the volume steps.

/// How a pad is connected, as its sound sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transport {
    Usb,
    Bluetooth,
    /// The vendor's own wireless dongle, such as the Xbox Wireless Adapter.
    Dongle,
}

/// How the sound is coded on its way to or from the pad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codec {
    /// Uncompressed samples.
    Pcm,
    Opus,
    /// Bluetooth's own codec.
    Sbc,
}

/// What a channel of a pad's sound is for, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Left,
    Right,
    Mono,
    /// A grip's haptic actuator, which a sound wave drives like a speaker.
    HapticLeft,
    HapticRight,
}

/// One direction of a pad's sound: its codec, sample rates, sample size
/// and channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioFormat {
    pub codec: Codec,
    /// The sample rates the pad takes, in Hz. With more than one, the
    /// driver and the pad agree on one when the sound starts.
    pub rates: &'static [u32],
    /// Bits per sample, `None` when compressed.
    pub bits: Option<u8>,
    pub channels: &'static [Channel],
    /// Only while a headset is plugged into the pad.
    pub needs_headset: bool,
}

impl AudioFormat {
    /// The bits a second at the highest rate, for uncompressed sound.
    #[must_use]
    pub fn bitrate(&self) -> Option<u32> {
        let bits = u32::from(self.bits?);
        let rate = self.rates.iter().copied().max()?;
        let channels = u32::try_from(self.channels.len()).ok()?;
        Some(rate * bits * channels)
    }
}

/// The sound one connection of a pad carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AudioLink {
    /// The streams to the pad: headphones, speaker, haptics.
    pub outputs: &'static [AudioFormat],
    /// The streams from the pad's microphones.
    pub inputs: &'static [AudioFormat],
    /// Whether the system gets a sound card for it, which plays and records
    /// like any other. Otherwise only the vendor's own reports carry the
    /// sound, which neither the system nor automatix sends.
    pub sound_card: bool,
    /// Measured on the hardware. Otherwise it comes from others' reverse
    /// engineering and drivers.
    pub measured: bool,
}

/// What a pad's sound is over one connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioSupport {
    /// No sound.
    None,
    /// The pad has a jack or a speaker, but what it carries to a PC is not
    /// known.
    Unknown,
    Known(AudioLink),
}

impl AudioSupport {
    /// The link, if known.
    #[must_use]
    pub const fn link(self) -> Option<AudioLink> {
        match self {
            Self::Known(link) => Some(link),
            Self::None | Self::Unknown => None,
        }
    }
}

/// Where the pad plays the sound it gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AudioRoute {
    /// The headphone jack in stereo, with the speaker silent. The pad starts
    /// this way, whether or not headphones are plugged in.
    #[default]
    Headphones,
    /// The built-in speaker, which is mono and plays the right channel.
    /// The headphones stay silent.
    Speaker,
    /// Both. The headphones play the left channel in both ears and the
    /// speaker plays the right, so a game can send each its own sound.
    Both,
}

/// Which of a pad's audio parts a volume is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Volume {
    Headphones,
    Speaker,
    /// The microphone's gain.
    Microphone,
}

/// The microphone mute button's light.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MicLight {
    #[default]
    Off,
    On,
    Pulse,
}

/// One audio change, as the hub queues it for the driver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AudioControl {
    Route(AudioRoute),
    /// A volume, from 0 (silent) to 1.
    Volume(Volume, f32),
    /// The microphone off or on again, with the mute light to match.
    MicMuted(bool),
    MicLight(MicLight),
}
