# automatix

Input devices for games: gamepads, keyboards, mice and touch screens,
registered with what they are and can do, each owned by one of up to eight
player seats.

- **One hub per process.** How events arrive is fixed when it is built:
  `Poll` (read on the calling thread), `Thread` (its own thread, fixed-size
  queue, optional waker) or `Callback`. `snapshot(seat)` copies a seat's latest
  state without locks.
- **One player or eight.** `Mode::Single`: every claimed device drives one
  player and losing focus pauses. `Mode::Shared`: up to eight seats
  (`SeatId::ALL`), a device per seat, input keeps flowing without focus, and
  only seats with a keyboard or mouse pause.
- **Hotplug.** A new pad announces itself with `UnclaimedActivity` on its
  first real press (not stick drift). The game offers it `free_seat()` and
  claims it; the pad shows its seat on its player lights. Remembered devices
  take their seat without asking.
- **The pad's own settings live here, for every game alike.** Per stick a
  `Deadzone` and a `StickCurve` (linear, exponential, classic S-curve);
  `ButtonLayout::ByLabel` makes Nintendo's A the South button, as Xbox's A
  is; a trigger pulled past `set_trigger_threshold` is also a button
  (`Button::LeftTrigger`, released a quarter below); `set_rumble_scale`
  weakens or silences every rumble; `set_sensors` turns a pad's gyro on
  only while it is needed. Events, `State` and snapshots all see them.
- **Virtual devices are handled safely.** Steam Input, remappers (ViGEm,
  uinput) and SDL virtual pads are marked by `Origin` and held to a
  `VirtualPolicy` (`Block` for online play). A remapper's copy of a pad mutes
  the pad. Values are clamped, non-numbers dropped, and every device is
  rate-limited.
- **Errors that say why, and how to fix it.** `diagnostics()` lists what keeps
  a device from working fully, worst first, with fixes for this system: the
  package to install (`apt`, `dnf`, `zypper`, `winget`, ...), the official
  download page, or the steps to take. Commands a device cannot carry out
  fail with the reason: `rumble()` on a streaming tool's virtual pad returns
  `Unsupported { feature: Rumble, reason: Remapper }`.
- **What it is.** `Family` names the controller for its button glyphs.
  `Requirement` (`FULL_3D`, `CLASSIC_2D`, `POINTER` or your own) says whether
  a pad has what a game needs.

## Layout

```
src/
  controller/          gamepads
    component/         by function, in generic terms: buttons, axis, dpad,
                       stick, shoulder (+ adaptive triggers), touchpad,
                       motion, rumble, audio (TODO: sound streams)
    vendor/            by vendor: product ids and own protocols
                       (microsoft, sony, nintendo, valve, others)
    family.rs          one row per controller family (a macro builds Family)
    controls.rs        Controls sets and Requirement
    state.rs           a pad's state, lock-free
  keyboard/            keyboards and mice
  touch/               touch screens (TODO: state, screen size, pens)
  device/              what any device is: id, kind, origin, caps
  seat/                eight seats: who owns which device
  diagnostics/         issues, reasons, fixes per system
  backend/             drivers: sdl/ (gamepads), winit_feed.rs (keyboard,
                       mouse, touch)
  hub/                 the one hub: builder, queue, producer, guard, commands
```

A controller is not a type of its own: pads are found at run time and SDL
already maps them to one layout. Adding one is a row in `family.rs` and its
ids in its vendor's file.

## Features

| Feature | Contents |
|---|---|
| `controller` | gamepads through SDL3 (joystick, HIDAPI, sensor), built from source with cmake and linked statically |
| `keyboard` | keyboards and mice by device |
| `touch` | touch screens |
| `winit` | feeds `keyboard` and `touch` from winit (raw input on Windows, XInput 2 on X11) |
| `x11`, `wayland` | winit's backends on Linux and the BSDs, one or both; `winit` alone takes none, so the game's own winit must bring one |

`cargo run --example pads --features controller -- --sensors` prints every
pad and its input, gives each a seat on its first press, and tests rumble
(South), light bar (East), adaptive trigger (West) and trigger rumble (North).
On a DualSense the mute button turns the microphone off and on, d-pad left
steps the sound between headphones, speaker and both, and d-pad up/down set
the volume.

`cargo run --example keys --features x11,wayland,keyboard,touch` opens a
window and prints the keys, mouse buttons, wheel, motion and touches that
reach the hub through winit, and which backend winit chose. On a Wayland
session, `env -u WAYLAND_DISPLAY` in front of it tries X11 (XWayland).

`cargo run --example button_map --features controller` opens a window that
asks for one control after another on the first pad, in its maker's names,
and writes what arrived for each to `button_map.txt`: a quick check that a
pad's buttons, triggers and sticks land where they should. Next to the
triggers, and to every button that senses pressure (on the PlayStation 3:
face buttons, d-pad, L1 and R1), it shows how far each is in, 0 to 100. F
switches to free input, which shows and writes down every press; Esc ends.

A PlayStation 3 pad needs a driver on Windows:
[DsHidMini](https://github.com/nefarius/DsHidMini/releases) in SXS mode (or
Sony's own). It then has its pressure-sensitive buttons, rumble, and player
lights that show its seat. `Automatix::diagnostics` says when it is missing
or set to another mode.

## Building

The `controller` feature compiles SDL3 from source: it needs CMake and a C
compiler.

| System | Install first |
|---|---|
| Windows | Visual Studio Build Tools (C++), CMake (`winget install Kitware.CMake`) |
| Debian, Ubuntu | `sudo apt install build-essential cmake libudev-dev` |
| Fedora | `sudo dnf install gcc cmake systemd-devel` |
| Arch | `sudo pacman -S base-devel cmake` |
| macOS | Xcode command line tools (`xcode-select --install`), `brew install cmake` |
| FreeBSD | `pkg install cmake pkgconf` |

## Systems

| System | Gamepads | Keyboard, mouse, touch | Checked by |
|---|---|---|---|
| Windows | yes | yes | CI, built and unit-tested here |
| Linux | yes | yes, X11 and Wayland (one keyboard, one mouse on Wayland) | CI, built and run here (KDE Wayland and XWayland, DualSense over USB) |
| macOS | yes | yes | CI |
| FreeBSD | yes | yes | CI (VM) |
| NetBSD, OpenBSD | not yet built | yes | type-checked |
| iOS | experimental build | yes | type-checked |
| Android | experimental build; SDL needs its Java classes at run time | yes, the app picks winit's activity feature | type-checked |

## Limits

- Wayland gives no device ids: all keyboards are one, all mice are one.
  Nor raw keys, buttons or wheel: there they come from the window's events
  (pass them to `feed_window_event`), so only while it has focus.
- Steam Input under a Wayland session sends its virtual pad input only
  while the game's window is an X11 one: Steam, an X11 client, never sees a
  native Wayland window focused, so there the pad does nothing.
  `diagnostics()` reports it (`SteamInputNeedsX11`) with both ways out:
  Steam Input off, or the window through XWayland (Launch Options
  `SDL_VIDEODRIVER=x11 env -u WAYLAND_DISPLAY %command%`). It knows the
  window only from the winit adapter; without it, the report stands on a
  Wayland session either way.
- Behind Steam Input the guide button (PS, Home, Xbox) opens Steam's
  overlay and does not reach the game; while the overlay is open the game
  gets no pad input at all.
- SDL tells wired from wireless, not Bluetooth from a dongle.
- A remapper's pad is only recognised by its name, path or serial, or by
  pressing the same buttons as a hardware pad.
- Adaptive trigger effects (`TriggerEffect`) go only to a DualSense read by
  SDL directly, not through Steam Input or a remapper.
- The same holds for audio settings (`set_audio_route`, `set_volume`,
  `set_mic_muted`, `set_mic_light`). They set what the DualSense does with
  sound, not the sound itself. Sound plays and records through the pad's
  sound card, which the system has only over USB; a PC gets no sound to or
  from the pad over Bluetooth. Headphone plug-in is not reported yet.
- What sound each controller carries, per connection, is in
  `Device::audio(Transport)` (by model) and `Family::audio(Transport)`:

  | Controller | USB | Bluetooth |
  |---|---|---|
  | DualSense | PCM 48 kHz 16-bit: out 4 ch (L, R, haptics L/R), in 2 ch | Sony's own reports only (haptics 3 kHz 8-bit, microphone Opus) |
  | DualShock 4 | PCM 16-bit: out 2 ch 32 kHz, in 1 ch 16 kHz, headset only | SBC in Sony's own reports |
  | Xbox One/Series | PCM 16-bit: out 2 ch 48 kHz, in 1 ch 16/24 kHz, headset only (also over the Wireless Adapter) | none |
  | PDP Faceoff Deluxe+ Audio (Switch) | PCM 48 kHz 16-bit: out 2 ch, in 1 ch, headset only | wired only |

  Measured: the DualSense and the PDP over USB; the rest comes from drivers
  and reverse engineering. The PDP is a sound card only while a headset is
  plugged in, and plugging one in or out makes it reconnect as another USB
  device. Its microphone button mutes inside the pad, unseen by the system.
