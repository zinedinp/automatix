//! The touchpad: its click is [`Button::Touchpad`](crate::Button::Touchpad),
//! its fingers arrive as [`Event::Touchpad`](crate::Event::Touchpad), and
//! the first touchpad's are kept in [`State::fingers`](crate::State::fingers).
//!
//! Fingers come in 0..=1 of the touchpad. [`TouchMap`] scales them onto the
//! area a program needs: a window, a menu, half the touchpad as a virtual
//! stick.

use crate::controller::Controls;

/// Touchpad fingers tracked.
pub const FINGERS: usize = 4;

/// A finger on a touchpad, x and y in 0..=1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finger {
    pub down: bool,
    pub x: f32,
    pub y: f32,
}

impl Controls {
    /// At least one touchpad.
    pub const TOUCHPAD: Self = Self::flag(40);
}

/// A rectangle, y down: in the program's units (pixels, or whatever it
/// draws in) as a target, in 0..=1 of the touchpad as a source.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    /// 0..=1 both ways: the whole touchpad.
    pub const UNIT: Self = Self::new(0.0, 0.0, 1.0, 1.0);

    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Whether it has an area and no number in it is NaN or infinite.
    fn usable(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// How the touchpad's shape fits a target of another shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// Fill the target, each direction scaled on its own: all of the target
    /// is in reach, but a circle drawn on the touchpad comes out an oval.
    #[default]
    Stretch,
    /// Keep the shape and fit inside the target, centred: nothing is
    /// distorted, and a strip of the target along two edges is out of reach.
    Contain,
    /// Keep the shape and fill the target, centred: nothing is distorted,
    /// and a strip of the touchpad along two edges lies outside the target;
    /// touches there land on the target's edge.
    Cover,
}

/// Maps touchpad fingers (0..=1) onto the area a program needs: all of the
/// touchpad or only a region of it, onto a rectangle in the program's
/// units.
///
/// ```
/// use automatix::{Family, Finger, Fit, Rect, TouchMap};
///
/// // The whole DualSense touchpad onto a 1280×720 window, undistorted.
/// let aspect = Family::Ps5.touchpad_aspect().unwrap();
/// let map = TouchMap::new(Rect::new(0.0, 0.0, 1280.0, 720.0)).fit(Fit::Contain, aspect);
/// let centre = Finger { down: true, x: 0.5, y: 0.5 };
/// let [x, y] = map.map(centre).unwrap();
/// assert!((x - 640.0).abs() < 0.01 && (y - 360.0).abs() < 0.01);
///
/// // Only the left half of the touchpad, as a 200×200 virtual stick.
/// let stick = TouchMap::new(Rect::new(-100.0, -100.0, 200.0, 200.0))
///     .region(Rect::new(0.0, 0.0, 0.5, 1.0));
/// assert_eq!(stick.map(Finger { down: true, x: 0.9, y: 0.5 }), None);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchMap {
    /// The part of the touchpad that counts, in 0..=1.
    pub source: Rect,
    /// Where it lands, in the program's units.
    pub target: Rect,
    pub fit: Fit,
    /// The touchpad's width over its height, for [`Fit::Contain`] and
    /// [`Fit::Cover`].
    pub aspect: f32,
}

impl TouchMap {
    /// The whole touchpad stretched over `target`.
    #[must_use]
    pub const fn new(target: Rect) -> Self {
        Self {
            source: Rect::UNIT,
            target,
            fit: Fit::Stretch,
            aspect: 1.0,
        }
    }

    /// Only `source` of the touchpad (in 0..=1) counts; touches elsewhere
    /// map to nothing.
    #[must_use]
    pub const fn region(mut self, source: Rect) -> Self {
        self.source = source;
        self
    }

    /// Fits the touchpad by `fit`, for a touchpad `aspect` times as wide as
    /// it is tall ([`Family::touchpad_aspect`](crate::Family::touchpad_aspect)).
    #[must_use]
    pub const fn fit(mut self, fit: Fit, aspect: f32) -> Self {
        self.fit = fit;
        self.aspect = aspect;
        self
    }

    /// Where `finger` lands on the target; `None` when it is up or outside
    /// the source region.
    #[must_use]
    pub fn map(&self, finger: Finger) -> Option<[f32; 2]> {
        if finger.down {
            self.map_point(finger.x, finger.y)
        } else {
            None
        }
    }

    /// Where the touchpad point `x`, `y` (0..=1) lands on the target;
    /// `None` outside the source region, or for an empty source or target.
    #[must_use]
    pub fn map_point(&self, x: f32, y: f32) -> Option<[f32; 2]> {
        let (source, target) = (self.source, self.target);
        if !source.usable() || !target.usable() {
            return None;
        }
        let u = (x - source.x) / source.width;
        let v = (y - source.y) / source.height;
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        // The source's real shape: width over height.
        let shape = source.width * self.aspect / source.height;
        let (width, height) = if self.fit == Fit::Stretch || !(shape.is_finite() && shape > 0.0) {
            (target.width, target.height)
        } else {
            // The height if the width fills the target, and the height that
            // fills it: the smaller fits inside, the larger covers.
            let by_width = target.width / shape;
            let height = if self.fit == Fit::Contain {
                by_width.min(target.height)
            } else {
                by_width.max(target.height)
            };
            (height * shape, height)
        };
        let left = target.x + (target.width - width) / 2.0;
        let top = target.y + (target.height - height) / 2.0;
        Some([
            (left + u * width).clamp(target.x, target.x + target.width),
            (top + v * height).clamp(target.y, target.y + target.height),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Rect = Rect::new(0.0, 0.0, 400.0, 100.0);

    fn at(map: &TouchMap, x: f32, y: f32) -> [f32; 2] {
        map.map_point(x, y).unwrap()
    }

    #[test]
    fn stretch_fills_the_target() {
        let map = TouchMap::new(Rect::new(10.0, 20.0, 400.0, 100.0));
        assert_eq!(at(&map, 0.0, 0.0), [10.0, 20.0]);
        assert_eq!(at(&map, 1.0, 1.0), [410.0, 120.0]);
        assert_eq!(at(&map, 0.5, 0.5), [210.0, 70.0]);
    }

    #[test]
    fn contain_keeps_the_shape_inside() {
        // A square touchpad onto a 4:1 target: 100 wide, centred.
        let map = TouchMap::new(WIDE).fit(Fit::Contain, 1.0);
        assert_eq!(at(&map, 0.0, 0.0), [150.0, 0.0]);
        assert_eq!(at(&map, 1.0, 1.0), [250.0, 100.0]);
    }

    #[test]
    fn cover_keeps_the_shape_and_clamps_what_lies_outside() {
        // A square touchpad covering a 4:1 target: 400 tall, centred, so
        // its top and bottom lie outside and land on the edges.
        let map = TouchMap::new(WIDE).fit(Fit::Cover, 1.0);
        assert_eq!(at(&map, 0.5, 0.5), [200.0, 50.0]);
        assert_eq!(at(&map, 0.0, 0.0), [0.0, 0.0]);
        assert_eq!(at(&map, 1.0, 0.375), [400.0, 0.0]);
    }

    #[test]
    fn a_region_maps_only_its_part() {
        let map = TouchMap::new(WIDE).region(Rect::new(0.5, 0.0, 0.5, 1.0));
        assert_eq!(map.map_point(0.25, 0.5), None);
        assert_eq!(at(&map, 0.5, 0.0), [0.0, 0.0]);
        assert_eq!(at(&map, 0.75, 0.5), [200.0, 50.0]);
    }

    #[test]
    fn up_fingers_and_empty_areas_map_to_nothing() {
        let map = TouchMap::new(WIDE);
        let up = Finger {
            down: false,
            x: 0.5,
            y: 0.5,
        };
        assert_eq!(map.map(up), None);
        let empty = TouchMap::new(Rect::new(0.0, 0.0, 0.0, 10.0));
        assert_eq!(empty.map_point(0.5, 0.5), None);
        let nan = TouchMap::new(Rect::new(f32::NAN, 0.0, 1.0, 1.0));
        assert_eq!(nan.map_point(0.5, 0.5), None);
    }
}
