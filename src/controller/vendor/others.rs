//! Vendors with a pad or two: Google, Amazon, NVIDIA, and 8BitDo (all of
//! whose pads share one family); and third-party pads that differ from
//! their family, such as PDP's with a headset jack.

use super::Products;
use crate::controller::{AudioFormat, AudioLink, AudioSupport, Channel, Codec, Family, Transport};

pub(crate) const GOOGLE: u16 = 0x18d1;
pub(crate) const AMAZON: u16 = 0x1949;
pub(crate) const NVIDIA: u16 = 0x0955;
pub(crate) const EIGHT_BIT_DO: u16 = 0x2dc8;
/// PDP (Performance Designed Products), third-party pads for every
/// console.
pub(crate) const PDP: u16 = 0x0e6f;
/// PDP Faceoff Deluxe+ Audio Wired Controller for Nintendo Switch.
pub(crate) const PDP_FACEOFF_DELUXE_AUDIO: u16 = 0x0184;

/// The PDP Faceoff Deluxe+ Audio's headset jack, measured on Windows. The
/// pad is a USB sound card only while a headset is plugged in: plugging
/// and unplugging makes it leave and come back as another USB device. Its
/// microphone button mutes in the pad itself (its light on: silent), which
/// neither the system nor automatix sees or sets.
pub(crate) const PDP_FACEOFF_AUDIO: AudioLink = AudioLink {
    outputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[48_000],
        bits: Some(16),
        channels: &[Channel::Left, Channel::Right],
        needs_headset: true,
    }],
    inputs: &[AudioFormat {
        codec: Codec::Pcm,
        rates: &[48_000],
        bits: Some(16),
        channels: &[Channel::Mono],
        needs_headset: true,
    }],
    sound_card: true,
    measured: true,
};

/// The part of a serial that stays the same across reconnections. The PDP
/// Faceoff Deluxe+ Audio counts its mode in the first four digits: `0000`
/// alone, `0001` while a headset makes it a sound card too.
pub(crate) fn stable_serial(vendor: u16, product: u16, serial: &str) -> &str {
    match (vendor, product) {
        (PDP, PDP_FACEOFF_DELUXE_AUDIO) => serial.get(4..).unwrap_or(serial),
        _ => serial,
    }
}

/// The sound of a model whose own differs from its family's, if known.
pub(crate) const fn model_audio(
    vendor: u16,
    product: u16,
    transport: Transport,
) -> Option<AudioSupport> {
    match (vendor, product, transport) {
        (PDP, PDP_FACEOFF_DELUXE_AUDIO, Transport::Usb) => {
            Some(AudioSupport::Known(PDP_FACEOFF_AUDIO))
        }
        (PDP, PDP_FACEOFF_DELUXE_AUDIO, _) => Some(AudioSupport::None),
        _ => None,
    }
}

pub(super) const GOOGLE_PRODUCTS: Products = &[(0x9400, Family::Stadia)];
pub(super) const AMAZON_PRODUCTS: Products = &[(0x0419, Family::Luna)];
pub(super) const NVIDIA_PRODUCTS: Products = &[(0x7210, Family::Shield), (0x7214, Family::Shield)];
