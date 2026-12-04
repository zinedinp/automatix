//! Controller makers: their USB vendor ids, which of their products is
//! which [`Family`], and their own protocols. A file per vendor with more
//! than a handful of pads; the rest share `others.rs`.
//!
//! Product ids follow SDL's `usb_ids.h` and `controller_list.h`.

pub(crate) mod microsoft;
pub(crate) mod nintendo;
pub(crate) mod others;
pub(crate) mod sony;
pub(crate) mod valve;

use super::Family;

/// A vendor's products: (product id, family).
type Products = &'static [(u16, Family)];

/// Who makes a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Vendor {
    Microsoft,
    Sony,
    Nintendo,
    Valve,
    Google,
    Amazon,
    Nvidia,
    EightBitDo,
    /// Any other maker, or one unknown.
    Other,
}

impl Vendor {
    /// The vendor with USB vendor id `id`.
    #[must_use]
    pub const fn from_usb(id: u16) -> Self {
        match id {
            microsoft::ID => Self::Microsoft,
            sony::ID => Self::Sony,
            nintendo::ID => Self::Nintendo,
            valve::ID => Self::Valve,
            others::GOOGLE => Self::Google,
            others::AMAZON => Self::Amazon,
            others::NVIDIA => Self::Nvidia,
            others::EIGHT_BIT_DO => Self::EightBitDo,
            _ => Self::Other,
        }
    }

    /// Its USB vendor id.
    #[must_use]
    pub const fn usb_id(self) -> Option<u16> {
        Some(match self {
            Self::Microsoft => microsoft::ID,
            Self::Sony => sony::ID,
            Self::Nintendo => nintendo::ID,
            Self::Valve => valve::ID,
            Self::Google => others::GOOGLE,
            Self::Amazon => others::AMAZON,
            Self::Nvidia => others::NVIDIA,
            Self::EightBitDo => others::EIGHT_BIT_DO,
            Self::Other => return None,
        })
    }
}

/// The family the vendor's ids name, if they name one.
pub(super) fn family(vendor: u16, product: u16, name: &str) -> Option<Family> {
    let products = match Vendor::from_usb(vendor) {
        Vendor::Nintendo => return nintendo::family(product, name),
        // Every 8BitDo pad, by any id, gets the 8BitDo glyphs.
        Vendor::EightBitDo => return Some(Family::EightBitDo),
        Vendor::Other => return None,
        Vendor::Microsoft => microsoft::PRODUCTS,
        Vendor::Sony => sony::PRODUCTS,
        Vendor::Valve => valve::PRODUCTS,
        Vendor::Google => others::GOOGLE_PRODUCTS,
        Vendor::Amazon => others::AMAZON_PRODUCTS,
        Vendor::Nvidia => others::NVIDIA_PRODUCTS,
    };
    find(products, product)
}

fn find(products: Products, product: u16) -> Option<Family> {
    products
        .iter()
        .find(|&&(p, _)| p == product)
        .map(|&(_, family)| family)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vendor_ids_go_both_ways() {
        for vendor in [
            Vendor::Microsoft,
            Vendor::Sony,
            Vendor::Nintendo,
            Vendor::Valve,
            Vendor::Google,
            Vendor::Amazon,
            Vendor::Nvidia,
            Vendor::EightBitDo,
        ] {
            let id = vendor.usb_id().unwrap();
            assert_eq!(Vendor::from_usb(id), vendor);
        }
        assert_eq!(Vendor::from_usb(0x1234), Vendor::Other);
        assert_eq!(Vendor::Other.usb_id(), None);
    }

    #[test]
    fn every_listed_product_belongs_to_its_vendor() {
        for (vendor, products) in [
            (Vendor::Microsoft, microsoft::PRODUCTS),
            (Vendor::Sony, sony::PRODUCTS),
            (Vendor::Nintendo, nintendo::PRODUCTS),
            (Vendor::Valve, valve::PRODUCTS),
            (Vendor::Google, others::GOOGLE_PRODUCTS),
            (Vendor::Amazon, others::AMAZON_PRODUCTS),
            (Vendor::Nvidia, others::NVIDIA_PRODUCTS),
        ] {
            for &(product, family) in products {
                assert_eq!(family.vendor(), vendor, "{product:04x}");
            }
        }
    }
}
