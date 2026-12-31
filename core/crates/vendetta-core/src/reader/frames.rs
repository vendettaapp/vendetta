//! The window that the reader has for its pages: whether it is the large screen of a phone that folds, and what its camera would cover.

/// The part of the screen that the fold takes up, from the left edge of the window. Both are the same where the screen bends.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ScreenHinge {
    pub left: f64,
    pub right: f64,
}

/// The size of the window for the pages.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ReaderFrame {
    pub width: f64,
    pub height: f64,
    /// The size of a point in the unit of `width` and `height`.
    pub point_size: f64,
    /// A fold from the top to the bottom of the window. None if there is none, or if the device doesn't say where it is.
    pub hinge: Option<ScreenHinge>,
}

/// The shortest side of a window with room for two pages, in points. The outer screen of a phone is smaller, even in landscape.
const MIN_UNFOLDED_SIDE: f64 = 500.0;
/// Two pages next to each other would be smaller than one page on a screen that is narrower than this, compared to its height.
const MIN_UNFOLDED_ASPECT_RATIO: f64 = 0.8;

impl ReaderFrame {
    pub(crate) fn is_landscape(&self) -> bool {
        self.width > self.height
    }
    pub(crate) fn is_unfolded(&self) -> bool {
        self.hinge.is_some() || self.width.min(self.height) >= MIN_UNFOLDED_SIDE * self.point_size && self.width >= self.height * MIN_UNFOLDED_ASPECT_RATIO
    }
}

/// Whether a phone with a screen of this size folds. Its screens are far wider than those of other phones, folded and unfolded.
#[uniffi::export]
pub fn has_folding_shape(width: f64, height: f64) -> bool {
    width.max(height) < width.min(height) * 1.6
}

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ScreenRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// What stays free at the edges of the window.
#[derive(Debug, Clone, Copy, Default, PartialEq, uniffi::Record)]
pub struct ScreenInsets {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// How far a picture has to give way to the cameras in the screen: nothing if they don't cover it, and otherwise only on the side of the camera.
/// The window is `width` by `height`.
#[uniffi::export]
pub fn camera_insets(picture: ScreenRect, cameras: Vec<ScreenRect>, width: f64, height: f64) -> ScreenInsets {
    let mut insets = ScreenInsets::default();
    for camera in cameras {
        let is_covered = camera.right.min(picture.right) - camera.left.max(picture.left) > 0.5 && camera.bottom.min(picture.bottom) - camera.top.max(picture.top) > 0.5;
        if !is_covered || width <= 0.0 || height <= 0.0 {
            continue;
        }
        // The side that costs the smallest part of the window. A camera in a corner touches two of them.
        let sides = [camera.bottom / height, (height - camera.top) / height, camera.right / width, (width - camera.left) / width];
        let smallest = sides.iter().copied().fold(f64::MAX, f64::min);
        match sides.iter().position(|side| *side == smallest) {
            Some(0) => insets.top = insets.top.max(camera.bottom),
            Some(1) => insets.bottom = insets.bottom.max(height - camera.top),
            Some(2) => insets.left = insets.left.max(camera.right),
            _ => insets.right = insets.right.max(width - camera.left),
        }
    }
    insets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_screen_that_is_nearly_square_is_unfolded() {
        let is_unfolded = |width: f64, height: f64, point_size: f64| ReaderFrame { width, height, point_size, hinge: None }.is_unfolded();
        assert!(is_unfolded(1812.0, 2176.0, 2.625) && is_unfolded(2176.0, 1812.0, 2.625) && is_unfolded(904.0, 640.0, 1.0));
        assert!(!is_unfolded(904.0, 2316.0, 2.625) && !is_unfolded(2316.0, 904.0, 2.625), "the outer screen");
        assert!(!is_unfolded(906.0, 1812.0, 2.625), "half of the screen next to another app");
        assert!(!is_unfolded(820.0, 1180.0, 1.0), "an upright tablet");
        assert!(ReaderFrame { width: 700.0, height: 1000.0, point_size: 1.0, hinge: Some(ScreenHinge { left: 350.0, right: 350.0 }) }.is_unfolded());
        assert_eq!([(2796.0, 1290.0), (1334.0, 750.0), (1422.0, 2088.0), (2713.0, 1920.0)].map(|(w, h)| has_folding_shape(w, h)), [false, false, true, true]);
    }

    #[test]
    fn pages_only_give_way_where_the_camera_covers_them() {
        let picture = |left, top, right, bottom| ScreenRect { left, top, right, bottom };
        let hole = picture(500.0, 30.0, 580.0, 110.0);
        let upright = |shown| camera_insets(shown, vec![hole], 1080.0, 2400.0);
        assert_eq!(upright(picture(0.0, 430.0, 1080.0, 1970.0)), ScreenInsets::default(), "the page is far below it");
        assert_eq!(upright(picture(0.0, 0.0, 1080.0, 2400.0)), ScreenInsets { top: 110.0, ..Default::default() });
        // The same hole after the device was turned to the left.
        let side = |shown| camera_insets(shown, vec![picture(30.0, 500.0, 110.0, 580.0)], 2400.0, 1080.0);
        assert_eq!(side(picture(0.0, 0.0, 2400.0, 1080.0)), ScreenInsets { left: 110.0, ..Default::default() }, "the other side stays as it is");
        assert_eq!(side(picture(800.0, 0.0, 1600.0, 1080.0)), ScreenInsets::default());
        let corner = camera_insets(picture(0.0, 0.0, 1080.0, 2400.0), vec![picture(20.0, 20.0, 120.0, 120.0)], 1080.0, 2400.0);
        assert_eq!(corner, ScreenInsets { top: 120.0, ..Default::default() });
    }
}
