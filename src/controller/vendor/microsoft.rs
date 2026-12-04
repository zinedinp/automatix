//! Microsoft: Xbox 360, Xbox One and Series, Elite. Pads with only a
//! protocol type and no id here are plain Xbox One pads.

use super::Products;
use crate::controller::{AudioFormat, AudioLink, Channel, Codec, Family};

pub(crate) const ID: u16 = 0x045e;

pub(super) const PRODUCTS: Products = &[
    (0x028e, Family::Xbox360),
    (0x0719, Family::Xbox360),
    (0x02e3, Family::XboxElite),
    (0x0b00, Family::XboxElite),
    (0x0b05, Family::XboxElite),
    (0x0b22, Family::XboxElite),
];

/// An Xbox One or Series pad's sound, over USB or the Xbox Wireless
/// Adapter (not Bluetooth): a headset in its jack, in the formats the pad
/// offers. The microphone runs at 16 or 24 kHz, as the pad and driver
/// agree. Windows makes it a sound card itself; Linux needs the `xone`
/// driver. From that driver, not measured here.
pub(crate) const XBOX_HEADSET: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[48_000],
        bits: Some(16),
        channels: &[Channel::Left, Channel::Right],
        needs_headset: true,
    }],
    inputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[16_000, 24_000],
        bits: Some(16),
        channels: &[Channel::Mono],
        needs_headset: true,
    }],
    sound_card: true,
    measured: false,
};
