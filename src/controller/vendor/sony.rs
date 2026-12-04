//! Sony: DualShock 3 and 4, DualSense and DualSense Edge, and the
//! DualSense's effect reports for its triggers and its audio.
//!
//! Both are SDL's `DS5EffectsState_t`, which SDL sends to the pad as it
//! gets it. The audio fields follow Linux's `hid-playstation` driver.

use super::Products;
#[cfg(any(feature = "controller", test))]
use crate::controller::{AudioControl, AudioRoute, MicLight, Side, TriggerEffect, Volume};
use crate::controller::{AudioFormat, AudioLink, Channel, Codec, Family};

pub(crate) const ID: u16 = 0x054c;
/// The DualShock 3, which needs a driver on Windows.
pub(crate) const DUALSHOCK_3: u16 = 0x0268;

pub(super) const PRODUCTS: Products = &[
    (DUALSHOCK_3, Family::Ps3),
    (0x05c4, Family::Ps4),
    (0x05c5, Family::Ps4),
    (0x09cc, Family::Ps4),
    (0x0ba0, Family::Ps4),
    (0x0ce6, Family::Ps5),
    (0x0df2, Family::Ps5),
];

/// The DualSense's sound over USB, as Windows reports its sound card.
/// The speaker or headphones are the first two channels (see
/// [`AudioRoute`](crate::AudioRoute)) and the grips' haptics the last two. The two
/// microphones are built in, and a headset's replaces them. Windows
/// mixes for it in 32-bit float and converts; a sound card that offers
/// only stereo never reaches the haptics. Tested with headphones: routes,
/// mute light and both grips.
pub(crate) const DUALSENSE_USB: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[48_000],
        bits: Some(16),
        channels: &[
            Channel::Left,
            Channel::Right,
            Channel::HapticLeft,
            Channel::HapticRight,
        ],
        needs_headset: false,
    }],
    inputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[48_000],
        bits: Some(16),
        channels: &[Channel::Left, Channel::Right],
        needs_headset: false,
    }],
    sound_card: true,
    measured: true,
};

/// The DualSense's sound over Bluetooth, which only Sony's own reports
/// carry: haptics as 8-bit samples at 3 kHz (report 0x32) and the
/// microphone as Opus (in report 0x31). The speaker and headphones also
/// take Opus (report 0x36), in a format not yet pinned down, so they are
/// not listed here. All of it was found by reverse engineering, not
/// measured here.
pub(crate) const DUALSENSE_BLUETOOTH: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[3_000],
        bits: Some(8),
        channels: &[Channel::HapticLeft, Channel::HapticRight],
        needs_headset: false,
    }],
    inputs: &[AudioFormat {
        codec: Codec::Opus,
        rates: &[48_000],
        bits: None,
        channels: &[Channel::Mono],
        needs_headset: false,
    }],
    sound_card: false,
    measured: false,
};

/// The DualShock 4's sound over USB, as its USB descriptor lists it. On a
/// PC it reaches only the headphone jack, not the speaker, and it has no
/// microphone of its own.
pub(crate) const DUALSHOCK_4_USB: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[32_000],
        bits: Some(16),
        channels: &[Channel::Left, Channel::Right],
        needs_headset: true,
    }],
    inputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[16_000],
        bits: Some(16),
        channels: &[Channel::Mono],
        needs_headset: true,
    }],
    sound_card: true,
    measured: false,
};

/// The DualShock 4's sound over Bluetooth: SBC in Sony's own reports, at
/// 32 kHz (a PS4 drops to 16 kHz with three pads or more).
pub(crate) const DUALSHOCK_4_BLUETOOTH: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Sbc,
        rates: &[16_000, 32_000],
        bits: None,
        channels: &[Channel::Left, Channel::Right],
        needs_headset: false,
    }],
    inputs: &[],
    sound_card: false,
    measured: false,
};

/// The DualSense's effect report as `SDL_SendGamepadEffect` takes it (SDL's
/// `DS5EffectsState_t`), changing only `side`'s trigger effect.
#[cfg(any(feature = "controller", test))]
pub(crate) fn trigger_report(side: Side, effect: TriggerEffect) -> [u8; 47] {
    /// Byte 0's bits: change the right or the left trigger's effect.
    const RIGHT: u8 = 0x04;
    const LEFT: u8 = 0x08;
    let (enable, at) = match side {
        Side::Right => (RIGHT, 10),
        Side::Left => (LEFT, 21),
    };
    let mut report = [0; 47];
    report[0] = enable;
    report[at..at + 11].copy_from_slice(&effect_block(effect));
    report
}

/// The 11-byte block of one trigger's effect.
#[cfg(any(feature = "controller", test))]
fn effect_block(effect: TriggerEffect) -> [u8; 11] {
    use miraculix::cast::Cast;
    let byte = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round().saturating_as() };
    let mut block = [0; 11];
    match effect {
        TriggerEffect::Off => block[0] = 0x05,
        TriggerEffect::Resistance { start, force } => {
            block[0] = 0x01;
            block[1] = byte(start);
            block[2] = byte(force);
        }
        TriggerEffect::Raw(raw) => block = raw,
    }
    block
}

/// What a DualSense was told about its audio, so that each report can
/// carry all of it: SDL replaces a report still waiting to be sent with
/// the next one, so a report carrying only the newest change could drop
/// the one before. A setting never made stays as the pad has it.
#[cfg(any(feature = "controller", test))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Audio {
    route: Option<AudioRoute>,
    headphones: Option<u8>,
    speaker: Option<u8>,
    mic: Option<u8>,
    muted: Option<bool>,
    light: Option<MicLight>,
}

#[cfg(any(feature = "controller", test))]
impl Audio {
    /// The pad's own speaker volume, as Linux finds it, is too low to hear:
    /// a route to the speaker turns it up unless a volume was set.
    const SPEAKER_LOUDEST: u8 = 0x64;
    /// The quietest speaker volume that still plays.
    const SPEAKER_QUIETEST: u8 = 0x3d;
    const HEADPHONES_LOUDEST: u8 = 0x7f;
    const MIC_LOUDEST: u8 = 0x40;

    pub(crate) fn set(&mut self, control: AudioControl) {
        use miraculix::cast::Cast;
        let level = |value: f32, quietest: u8, loudest: u8| -> u8 {
            let value = value.clamp(0.0, 1.0);
            if value == 0.0 {
                return 0;
            }
            (f32::from(quietest) + value * f32::from(loudest - quietest))
                .round()
                .saturating_as()
        };
        match control {
            AudioControl::Route(route) => {
                self.route = Some(route);
                if route != AudioRoute::Headphones && self.speaker.is_none() {
                    self.speaker = Some(Self::SPEAKER_LOUDEST);
                }
            }
            AudioControl::Volume(Volume::Headphones, value) => {
                self.headphones = Some(level(value, 0, Self::HEADPHONES_LOUDEST));
            }
            AudioControl::Volume(Volume::Speaker, value) => {
                self.speaker = Some(level(value, Self::SPEAKER_QUIETEST, Self::SPEAKER_LOUDEST));
            }
            AudioControl::Volume(Volume::Microphone, value) => {
                self.mic = Some(level(value, 0, Self::MIC_LOUDEST));
            }
            AudioControl::MicMuted(muted) => {
                self.muted = Some(muted);
                self.light = Some(if muted { MicLight::On } else { MicLight::Off });
            }
            AudioControl::MicLight(light) => self.light = Some(light),
        }
    }

    /// The effect report setting everything set so far, and nothing else.
    pub(crate) fn report(&self) -> [u8; 47] {
        // Byte 0's bits.
        const HEADPHONE_VOLUME: u8 = 1 << 4;
        const SPEAKER_VOLUME: u8 = 1 << 5;
        const MIC_VOLUME: u8 = 1 << 6;
        const ROUTE: u8 = 1 << 7;
        // Byte 1's bits.
        const MUTE_LIGHT: u8 = 1;
        const MUTE: u8 = 1 << 1;
        const PREAMP: u8 = 1 << 7;
        // Byte 9's bit that turns the microphone off.
        const MIC_OFF: u8 = 1 << 4;
        // The speaker's preamplifier at +6 dB, as Linux sets it.
        const PREAMP_6DB: u8 = 2;

        let mut report = [0; 47];
        if let Some(volume) = self.headphones {
            report[0] |= HEADPHONE_VOLUME;
            report[4] = volume;
        }
        if let Some(volume) = self.speaker {
            report[0] |= SPEAKER_VOLUME;
            report[5] = volume;
        }
        if let Some(volume) = self.mic {
            report[0] |= MIC_VOLUME;
            report[6] = volume;
        }
        if let Some(route) = self.route {
            report[0] |= ROUTE;
            // The output path, bits 4 and 5: 0 headphones in stereo,
            // 2 left to the headphones and right to the speaker, 3 right
            // to the speaker alone.
            report[7] = match route {
                AudioRoute::Headphones => 0,
                AudioRoute::Both => 2,
                AudioRoute::Speaker => 3,
            } << 4;
            if route != AudioRoute::Headphones {
                report[1] |= PREAMP;
                report[37] = PREAMP_6DB;
            }
        }
        if let Some(light) = self.light {
            report[1] |= MUTE_LIGHT;
            report[8] = match light {
                MicLight::Off => 0,
                MicLight::On => 1,
                MicLight::Pulse => 2,
            };
        }
        if let Some(muted) = self.muted {
            report[1] |= MUTE;
            report[9] = if muted { MIC_OFF } else { 0 };
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trigger_report_changes_one_side() {
        let report = trigger_report(
            Side::Right,
            TriggerEffect::Resistance {
                start: 0.0,
                force: 1.0,
            },
        );
        assert_eq!(report[0], 0x04);
        assert_eq!(&report[10..13], &[0x01, 0, 255]);
        assert!(report[21..32].iter().all(|&b| b == 0), "left untouched");

        let report = trigger_report(Side::Left, TriggerEffect::Off);
        assert_eq!(report[0], 0x08);
        assert_eq!(report[21], 0x05);
        assert!(report[10..21].iter().all(|&b| b == 0), "right untouched");
    }

    #[test]
    fn an_audio_report_carries_only_what_was_set() {
        let mut audio = Audio::default();
        assert_eq!(audio.report(), [0; 47]);

        audio.set(AudioControl::MicMuted(true));
        let report = audio.report();
        assert_eq!(report[..2], [0, 0x03]);
        assert_eq!(report[8..10], [1, 0x10]);

        audio.set(AudioControl::Route(AudioRoute::Speaker));
        let report = audio.report();
        assert_eq!(report[0], 0xa0, "route and the speaker turned up");
        assert_eq!(report[1], 0x83, "mute kept, preamp added");
        assert_eq!(report[5], 0x64);
        assert_eq!(report[7], 0x30);
        assert_eq!(report[37], 2);
        assert_eq!(report[8..10], [1, 0x10], "the mute is still in it");
    }

    #[test]
    fn volumes_scale_into_each_range() {
        let mut audio = Audio::default();
        audio.set(AudioControl::Volume(Volume::Headphones, 1.0));
        audio.set(AudioControl::Volume(Volume::Speaker, 0.5));
        audio.set(AudioControl::Volume(Volume::Microphone, 2.0));
        let report = audio.report();
        assert_eq!(report[0], 0x70);
        assert_eq!(report[4..7], [0x7f, 0x51, 0x40]);

        audio.set(AudioControl::Volume(Volume::Speaker, 0.0));
        audio.set(AudioControl::Route(AudioRoute::Both));
        let report = audio.report();
        assert_eq!(report[5], 0, "silent stays silent under a new route");
        assert_eq!(report[7], 0x20);
    }
}
