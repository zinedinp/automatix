//! Nintendo: Switch and Switch 2 pads, Joy-Cons, GameCube adapters, Wii
//! and the Switch Online classics.

use super::Products;
use crate::controller::Family;

pub(crate) const ID: u16 = 0x057e;
/// The Wii U GameCube adapter, which needs WinUSB on Windows.
pub(crate) const GAMECUBE_ADAPTER: u16 = 0x0337;
/// The Wii Remote.
pub(crate) const WII_REMOTE: u16 = 0x0306;
/// The Wii Remote Plus and the Wii U Pro Controller share this id.
///
/// WARNING: on Linux the pad's name depends on who reads it. With access to
/// its HID node that is SDL's Wii driver, without it the kernel's
/// `hid-wiimote`; so [`WII_U_PRO_NAMES`] must know both.
pub(crate) const WII_SHARED: u16 = 0x0330;
/// What the Wii U Pro Controller is called, in lower case: by SDL, by
/// Linux's `hid-wiimote`, and by itself over Bluetooth.
const WII_U_PRO_NAMES: [&str; 3] = ["wii u pro", "wii remote pro controller", "rvl-cnt-01-uc"];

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
    (WII_REMOTE, Family::WiiRemote),
];

/// The family of Nintendo's `product`; the name settles the shared Wii id.
pub(super) fn family(product: u16, name: &str) -> Option<Family> {
    if product == WII_SHARED {
        let name = name.to_ascii_lowercase();
        return Some(if WII_U_PRO_NAMES.iter().any(|n| name.contains(n)) {
            Family::WiiUPro
        } else {
            Family::WiiRemote
        });
    }
    super::find(PRODUCTS, product)
}
