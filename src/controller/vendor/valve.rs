//! Valve: Steam Controllers and the Steam Deck. Steam Input's own virtual
//! pad is told apart in `device/origin.rs`.

use super::Products;
use crate::controller::Family;

pub(crate) const ID: u16 = 0x28de;

pub(super) const PRODUCTS: Products = &[
    (0x1101, Family::SteamController),
    (0x1102, Family::SteamController),
    (0x1105, Family::SteamController),
    (0x1106, Family::SteamController),
    (0x1142, Family::SteamController),
    (0x1201, Family::SteamController),
    (0x1202, Family::SteamController),
    (0x1302, Family::SteamController),
    (0x1303, Family::SteamController),
    (0x1304, Family::SteamController),
    (0x1305, Family::SteamController),
    (0x1205, Family::SteamDeck),
];
