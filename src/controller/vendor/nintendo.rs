//! Nintendo: Switch and Switch 2 pads, Joy-Cons, GameCube adapters, Wii
//! and the Switch Online classics.

use super::Products;
use crate::controller::Family;

pub(crate) const ID: u16 = 0x057e;
/// The Wii U GameCube adapter, which needs WinUSB on Windows.
pub(crate) const GAMECUBE_ADAPTER: u16 = 0x0337;
/// The Wii Remote Plus and the Wii U Pro Controller share this id.
const WII_SHARED: u16 = 0x0330;

pub(super) const PRODUCTS: Products = &[
    (0x2006, Family::JoyConLeft),
    (0x2007, Family::JoyConRight),
    (0x2008, Family::JoyConPair),
    (0x200e, Family::JoyConPair),
    (0x2009, Family::SwitchPro),
    (0x2017, Family::NintendoClassic),
    (0x2019, Family::NintendoClassic),
    (0x201e, Family::NintendoClassic),
    (0x2066, Family::JoyCon2Pair),
    (0x2067, Family::JoyCon2Pair),
    (0x2068, Family::JoyCon2Pair),
    (0x2069, Family::Switch2Pro),
    (0x2073, Family::GameCube),
    (GAMECUBE_ADAPTER, Family::GameCube),
    (0x0306, Family::WiiRemote),
];

/// The family of Nintendo's `product`; the name settles the shared Wii id.
pub(super) fn family(product: u16, name: &str) -> Option<Family> {
    if product == WII_SHARED {
        return Some(if name.to_ascii_lowercase().contains("wii u pro") {
            Family::WiiUPro
        } else {
            Family::WiiRemote
        });
    }
    super::find(PRODUCTS, product)
}
