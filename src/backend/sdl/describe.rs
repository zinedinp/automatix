//! What an open pad is and can do, as SDL reports it, in this crate's
//! terms.

use sdl3_sys::gamepad::{
    SDL_GAMEPAD_BINDTYPE_BUTTON, SDL_GAMEPAD_TYPE_GAMECUBE,
    SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT, SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR,
    SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT, SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO,
    SDL_GAMEPAD_TYPE_PS3, SDL_GAMEPAD_TYPE_PS4, SDL_GAMEPAD_TYPE_PS5, SDL_GAMEPAD_TYPE_STANDARD,
    SDL_GAMEPAD_TYPE_STEAM, SDL_GAMEPAD_TYPE_XBOX360, SDL_GAMEPAD_TYPE_XBOXONE, SDL_Gamepad,
    SDL_GamepadAxis, SDL_GamepadButton, SDL_GamepadHasAxis, SDL_GamepadHasButton,
    SDL_GamepadHasSensor, SDL_GamepadType, SDL_GetGamepadBindings, SDL_GetGamepadConnectionState,
    SDL_GetGamepadJoystick, SDL_GetGamepadName, SDL_GetGamepadPath, SDL_GetGamepadPowerInfo,
    SDL_GetGamepadProduct, SDL_GetGamepadProperties, SDL_GetGamepadSerial,
    SDL_GetGamepadSteamHandle, SDL_GetGamepadType, SDL_GetGamepadVendor,
    SDL_GetNumGamepadTouchpads, SDL_PROP_GAMEPAD_CAP_PLAYER_LED_BOOLEAN,
    SDL_PROP_GAMEPAD_CAP_RGB_LED_BOOLEAN, SDL_PROP_GAMEPAD_CAP_RUMBLE_BOOLEAN,
    SDL_PROP_GAMEPAD_CAP_TRIGGER_RUMBLE_BOOLEAN,
};
use sdl3_sys::hidapi::{SDL_hid_enumerate, SDL_hid_free_enumeration};
use sdl3_sys::joystick::{
    SDL_GetJoystickGUID, SDL_GetNumJoystickAxes, SDL_GetNumJoystickButtons, SDL_IsJoystickVirtual,
    SDL_JOYSTICK_CONNECTION_WIRED, SDL_JOYSTICK_CONNECTION_WIRELESS, SDL_JoystickConnectionState,
    SDL_JoystickID,
};
use sdl3_sys::power::{
    SDL_POWERSTATE_CHARGED, SDL_POWERSTATE_CHARGING, SDL_POWERSTATE_NO_BATTERY,
    SDL_POWERSTATE_ON_BATTERY, SDL_PowerState,
};
use sdl3_sys::properties::SDL_GetBooleanProperty;
use sdl3_sys::sensor::{SDL_SENSOR_ACCEL, SDL_SENSOR_GYRO};
use sdl3_sys::stdinc::SDL_free;

use super::text;
use crate::controller::{Axis, Button, Controls, Family, PadType, classify};
use crate::device::{self, Caps, Connection, Device, DeviceId, Kind, Origin, Power};

/// The pad's raw buttons that its mapping leaves out, by their raw index:
/// what comes as [`Event::ExtraButton`](crate::Event::ExtraButton).
///
/// # Safety
/// `pad` is an open gamepad.
pub(super) unsafe fn extra_buttons(pad: *mut SDL_Gamepad) -> Vec<u8> {
    let mut count = 0;
    // SAFETY: `pad` is open (the caller's promise); SDL returns `count`
    // binding pointers in one allocation, or null.
    let (total, bindings) = unsafe {
        (
            SDL_GetNumJoystickButtons(SDL_GetGamepadJoystick(pad)),
            SDL_GetGamepadBindings(pad, &raw mut count),
        )
    };
    let mut bound = Vec::new();
    if !bindings.is_null() {
        let len = usize::try_from(count).unwrap_or(0);
        // SAFETY: SDL returned `len` valid binding pointers at `bindings`,
        // all inside the allocation, which is freed only below.
        for &binding in unsafe { std::slice::from_raw_parts(bindings, len) } {
            // SAFETY: as above.
            let binding = unsafe { &*binding };
            if binding.input_type == SDL_GAMEPAD_BINDTYPE_BUTTON {
                // SAFETY: the input type says the union holds a button.
                bound.push(unsafe { binding.input.button });
            }
        }
        // SAFETY: SDL allocated `bindings` and hands it over to be freed.
        unsafe { SDL_free(bindings.cast()) };
    }
    (0..total.min(64))
        .filter(|raw| !bound.contains(raw))
        .filter_map(|raw| u8::try_from(raw).ok())
        .collect()
}

/// Whether one of SDL's own HIDAPI drivers reads the pad, not the
/// system's (`DirectInput`, `XInput`, evdev …): SDL marks those pads with an
/// `h` in the 15th byte of their GUID.
///
/// # Safety
/// `pad` is an open gamepad.
pub(super) unsafe fn by_hidapi(pad: *mut SDL_Gamepad) -> bool {
    // SAFETY: `pad` is open (the caller's promise), so is its joystick.
    let guid = unsafe { SDL_GetJoystickGUID(SDL_GetGamepadJoystick(pad)) };
    guid.data[14] == b'h'
}

/// The first of the pad's raw axes that carry its buttons' pressure, in
/// [`Button::PRESSURE`]'s order, if it has them: both of SDL's PlayStation 3
/// drivers send them after the six axes of the mapping. A pad the system
/// reads instead (such as `DirectInput` when SDL's driver could not start
/// it) has other axes there.
///
/// # Safety
/// `pad` is an open gamepad.
pub(super) unsafe fn pressure_axes(pad: *mut SDL_Gamepad, family: Family) -> Option<u8> {
    const FIRST: u8 = 6;
    // SAFETY: `pad` is open (the caller's promise).
    let axes = unsafe { SDL_GetNumJoystickAxes(SDL_GetGamepadJoystick(pad)) };
    let wanted = i32::from(FIRST) + i32::try_from(Button::PRESSURE.len()).ok()?;
    // SAFETY: as above.
    let ours = unsafe { by_hidapi(pad) };
    (family == Family::Ps3 && ours && axes >= wanted).then_some(FIRST)
}

/// Everything about an open pad.
///
/// # Safety
/// `pad` is an open gamepad.
pub(super) unsafe fn describe(
    pad: *mut SDL_Gamepad,
    which: SDL_JoystickID,
    id: DeviceId,
) -> Device {
    // SAFETY: `pad` is open (the caller's promise) and `which`
    // is its id; SDL's strings are copied at once.
    unsafe {
        let name = text(SDL_GetGamepadName(pad)).unwrap_or_default();
        let path = text(SDL_GetGamepadPath(pad));
        let serial = text(SDL_GetGamepadSerial(pad));
        let vendor = SDL_GetGamepadVendor(pad);
        let product = SDL_GetGamepadProduct(pad);
        let pad_type = pad_type(SDL_GetGamepadType(pad));
        let origin = device::detect_origin(
            SDL_GetGamepadSteamHandle(pad),
            SDL_IsJoystickVirtual(which),
            vendor,
            product,
            &name,
            path.as_deref().unwrap_or(""),
        );

        let mut controls = Controls::EMPTY;
        for (index, &button) in Button::SDL.iter().enumerate() {
            let sdl = SDL_GamepadButton(i32::try_from(index).unwrap_or(-1));
            if SDL_GamepadHasButton(pad, sdl) {
                controls.insert(Controls::button(button));
            }
        }
        for (index, &axis) in Axis::ALL.iter().enumerate() {
            let sdl = SDL_GamepadAxis(i32::try_from(index).unwrap_or(-1));
            if SDL_GamepadHasAxis(pad, sdl) {
                controls.insert(Controls::axis(axis));
                if let Some(side) = axis.trigger_side() {
                    controls.insert(Controls::button(Button::trigger(side)));
                }
            }
        }
        if SDL_GetNumGamepadTouchpads(pad) > 0 {
            controls.insert(Controls::TOUCHPAD);
        }
        if SDL_GamepadHasSensor(pad, SDL_SENSOR_GYRO) {
            controls.insert(Controls::GYRO);
        }
        if SDL_GamepadHasSensor(pad, SDL_SENSOR_ACCEL) {
            controls.insert(Controls::ACCEL);
        }

        let props = SDL_GetGamepadProperties(pad);
        let mut caps = Caps::default();
        for (prop, cap) in [
            (SDL_PROP_GAMEPAD_CAP_RUMBLE_BOOLEAN, Caps::RUMBLE),
            (
                SDL_PROP_GAMEPAD_CAP_TRIGGER_RUMBLE_BOOLEAN,
                Caps::TRIGGER_RUMBLE,
            ),
            (SDL_PROP_GAMEPAD_CAP_RGB_LED_BOOLEAN, Caps::RGB_LED),
            (SDL_PROP_GAMEPAD_CAP_PLAYER_LED_BOOLEAN, Caps::PLAYER_LED),
        ] {
            if SDL_GetBooleanProperty(props, prop, false) {
                caps.insert(cap);
            }
        }

        let mut percent = -1;
        let power = power(SDL_GetGamepadPowerInfo(pad, &raw mut percent), percent);
        let connection = connection(SDL_GetGamepadConnectionState(pad));

        let family = classify(pad_type, vendor, product, &name);
        // SDL has no property for them; only the hardware itself, read by
        // SDL's own PlayStation driver, takes the effect reports.
        if origin == Origin::Physical {
            if family.has_adaptive_triggers() {
                caps.insert(Caps::ADAPTIVE_TRIGGERS);
            }
            if family.has_audio_settings() {
                caps.insert(Caps::AUDIO);
            }
            // Both of SDL's PS3 drivers rumble and set the four lights from
            // the player index, but do not say so; the one for Sony's
            // Windows driver (and DsHidMini's SXS mode) claims nothing at
            // all. Read by the system instead, the lights are out of reach.
            if family == Family::Ps3 && by_hidapi(pad) {
                caps.insert(Caps::RUMBLE);
                caps.insert(Caps::PLAYER_LED);
            }
            // SDL's Wii driver sets the four lights from the player index
            // too, and does not say so either.
            if matches!(family, Family::WiiUPro | Family::WiiRemote) && by_hidapi(pad) {
                caps.insert(Caps::PLAYER_LED);
            }
        }

        let mut device = Device::new(id, Kind::Gamepad, name);
        device.family = Some(family);
        device.vendor = vendor;
        device.product = product;
        device.serial = serial;
        device.path = path;
        device.controls = controls;
        device.caps = caps;
        device.connection = connection;
        device.power = power;
        device.origin = origin;
        device
    }
}

fn pad_type(sdl: SDL_GamepadType) -> PadType {
    match sdl {
        SDL_GAMEPAD_TYPE_STANDARD => PadType::Standard,
        SDL_GAMEPAD_TYPE_XBOX360 => PadType::Xbox360,
        SDL_GAMEPAD_TYPE_XBOXONE => PadType::XboxOne,
        SDL_GAMEPAD_TYPE_PS3 => PadType::Ps3,
        SDL_GAMEPAD_TYPE_PS4 => PadType::Ps4,
        SDL_GAMEPAD_TYPE_PS5 => PadType::Ps5,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO => PadType::SwitchPro,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT => PadType::JoyConLeft,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT => PadType::JoyConRight,
        SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR => PadType::JoyConPair,
        SDL_GAMEPAD_TYPE_GAMECUBE => PadType::GameCube,
        SDL_GAMEPAD_TYPE_STEAM => PadType::Steam,
        _ => PadType::Unknown,
    }
}

pub(super) fn power(state: SDL_PowerState, percent: i32) -> Power {
    let percent = u8::try_from(percent).ok().filter(|p| *p <= 100);
    match state {
        SDL_POWERSTATE_ON_BATTERY => Power::Battery(percent),
        SDL_POWERSTATE_NO_BATTERY => Power::Wired,
        SDL_POWERSTATE_CHARGING => Power::Charging(percent),
        SDL_POWERSTATE_CHARGED => Power::Charged,
        _ => Power::Unknown,
    }
}

pub(super) fn connection(state: SDL_JoystickConnectionState) -> Connection {
    match state {
        SDL_JOYSTICK_CONNECTION_WIRED => Connection::Wired,
        SDL_JOYSTICK_CONNECTION_WIRELESS => Connection::Wireless,
        _ => Connection::Unknown,
    }
}

/// The HID devices present, as (vendor, product).
pub(super) fn hid_devices() -> Vec<(u16, u16)> {
    let mut seen = Vec::new();
    // SAFETY: SDL is up; 0, 0 lists every device; the list is walked and
    // then freed once.
    unsafe {
        let list = SDL_hid_enumerate(0, 0);
        let mut at = list;
        while let Some(info) = at.as_ref() {
            let ids = (info.vendor_id, info.product_id);
            if !seen.contains(&ids) {
                seen.push(ids);
            }
            at = info.next;
        }
        if !list.is_null() {
            SDL_hid_free_enumeration(list);
        }
    }
    seen
}
