//! A black window that draws, in white, where fingers touch the first
//! controller's touchpad, fading as they move on; the title says how many
//! fingers are down. Clicking the touchpad frames the window.
//!
//! The touchpad is scaled onto the window with [`TouchMap`], whatever size
//! the window is dragged to:
//! - `1` stretch, `2` contain, `3` cover (see [`Fit`]);
//! - `H` uses only the touchpad's left half;
//! - Esc ends it.

use automatix::{
    Automatix, Button, Controls, Delivery, Device, Family, Finger, Fit, Kind, Rect, TouchMap,
};
use minifb::{Key, KeyRepeat, Window, WindowOptions};
use miraculix::cast::Cast;

/// The window's first size.
const START: (usize, usize) = (480, 216);
/// A finger's dot, in pixels.
const RADIUS: i32 = 9;
/// The frame shown while the touchpad is clicked.
const FRAME: usize = 3;
const WHITE: u32 = 0x00ff_ffff;
/// Where the touchpad cannot reach, under Contain.
const OUT_OF_REACH: u32 = 0x0018_1818;

fn main() {
    let mut hub = Automatix::builder()
        .delivery(Delivery::Poll)
        .build()
        .expect("one hub per process");
    let options = WindowOptions {
        resize: true,
        ..WindowOptions::default()
    };
    let mut window = Window::new("touchpad", START.0, START.1, options).expect("a window");
    window.set_target_fps(60);
    let mut canvas = Canvas::new(START.0, START.1);
    let mut fit = Fit::Contain;
    let mut left_half = false;
    let mut title = String::new();
    while window.is_open() && !window.is_key_down(Key::Escape) {
        for key in window.get_keys_pressed(KeyRepeat::No) {
            match key {
                Key::Key1 => fit = Fit::Stretch,
                Key::Key2 => fit = Fit::Contain,
                Key::Key3 => fit = Fit::Cover,
                Key::H => left_half = !left_half,
                _ => {}
            }
        }
        let (width, height) = window.get_size();
        if (width, height) != (canvas.width, canvas.height) {
            canvas = Canvas::new(width, height);
        }

        // The pad's state is kept current whether or not anyone reads the
        // events; draining reads the driver.
        hub.drain().for_each(drop);
        let pad = touchpad(&hub);
        let state = pad
            .as_ref()
            .and_then(|d| hub.state(d.id))
            .unwrap_or_default();
        let aspect = pad
            .as_ref()
            .and_then(|d| d.family)
            .and_then(Family::touchpad_aspect)
            .unwrap_or(1.0);
        let mut map = TouchMap::new(Rect::new(0.0, 0.0, canvas.width_f(), canvas.height_f()))
            .fit(fit, aspect);
        if left_half {
            map = map.region(Rect::new(0.0, 0.0, 0.5, 1.0));
        }

        canvas.fade();
        canvas.shade_out_of_reach(&map);
        let down: Vec<&Finger> = state.fingers.iter().filter(|f| f.down).collect();
        for finger in &down {
            if let Some([x, y]) = map.map(**finger) {
                canvas.dot(x, y);
            }
        }
        if state.held(Button::Touchpad) {
            canvas.frame();
        }

        let now = match &pad {
            None => "touchpad: connect a controller with a touchpad".to_owned(),
            Some(pad) => format!(
                "touchpad: {} finger{}, {fit:?}{} ({}, 1/2/3 fit, H half)",
                down.len(),
                if down.len() == 1 { "" } else { "s" },
                if left_half { ", left half" } else { "" },
                pad.name,
            ),
        };
        if now != title {
            window.set_title(&now);
            title = now;
        }
        window
            .update_with_buffer(&canvas.pixels, canvas.width, canvas.height)
            .expect("the window takes the picture");
    }
}

/// The first connected controller with a touchpad.
fn touchpad(hub: &Automatix) -> Option<Device> {
    hub.devices()
        .into_iter()
        .find(|d| d.kind == Kind::Gamepad && d.controls.contains(Controls::TOUCHPAD))
}

/// The window's pixels.
struct Canvas {
    pixels: Vec<u32>,
    width: usize,
    height: usize,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            pixels: vec![0; width * height],
            width,
            height,
        }
    }

    fn width_f(&self) -> f32 {
        self.width.nearest_as()
    }

    fn height_f(&self) -> f32 {
        self.height.nearest_as()
    }

    /// Darkens every pixel a little, so old touches fade into a trail.
    fn fade(&mut self) {
        for pixel in &mut self.pixels {
            let grey = (*pixel & 0xff) * 7 / 8;
            *pixel = grey * 0x0001_0101;
        }
    }

    /// Greys what the touchpad cannot reach: its corners mapped show where.
    fn shade_out_of_reach(&mut self, map: &TouchMap) {
        let (Some([left, top]), Some([right, bottom])) = (
            map.map_point(map.source.x, map.source.y),
            map.map_point(
                map.source.x + map.source.width,
                map.source.y + map.source.height,
            ),
        ) else {
            return;
        };
        for y in 0..self.height {
            for x in 0..self.width {
                let (fx, fy): (f32, f32) = (x.nearest_as(), y.nearest_as());
                if (fx < left || fx > right || fy < top || fy > bottom)
                    && self.pixels[y * self.width + x] & 0xff <= OUT_OF_REACH & 0xff
                {
                    self.pixels[y * self.width + x] = OUT_OF_REACH;
                }
            }
        }
    }

    /// A white dot at `x`, `y` in pixels.
    fn dot(&mut self, x: f32, y: f32) {
        let cx: i32 = x.round().saturating_as();
        let cy: i32 = y.round().saturating_as();
        for dy in -RADIUS..=RADIUS {
            for dx in -RADIUS..=RADIUS {
                if dx * dx + dy * dy <= RADIUS * RADIUS
                    && let Some(at) = self.index(cx + dx, cy + dy)
                {
                    self.pixels[at] = WHITE;
                }
            }
        }
    }

    /// A white frame around the window.
    fn frame(&mut self) {
        let (width, height) = (self.width, self.height);
        for y in 0..height {
            for x in 0..width {
                if x < FRAME || y < FRAME || x + FRAME >= width || y + FRAME >= height {
                    self.pixels[y * width + x] = WHITE;
                }
            }
        }
    }

    /// The pixel at `x`, `y`, if inside the window.
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let x = usize::try_from(x).ok().filter(|&x| x < self.width)?;
        let y = usize::try_from(y).ok().filter(|&y| y < self.height)?;
        Some(y * self.width + x)
    }
}
