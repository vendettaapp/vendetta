//! Shrinks images without the wavy patterns that dotted grays get when some of their pixels are skipped.

/// A drawing of the whole image, a fraction of a screen pixel off its position.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ImagePass {
    pub x: f64,
    pub y: f64,
    pub opacity: f64,
}

/// How often to draw an image that is `scale` times as wide as its place on the screen, one drawing over the other. The result is their average.
/// A single drawing only mixes the four image pixels around each screen pixel, which skips others.
#[uniffi::export]
pub fn image_passes(scale: f64) -> Vec<ImagePass> {
    if scale <= 1.0 {
        return vec![ImagePass { x: 0.0, y: 0.0, opacity: 1.0 }];
    }
    // Larger offsets blur the lines, which isn't needed as long as the size is almost the same.
    let offset = ((scale - 1.0) / 2.0).min(0.25);
    let corners = [(-offset, -offset), (offset, -offset), (-offset, offset), (offset, offset)];
    corners.iter().zip(1..).map(|(&(x, y), count)| ImagePass { x, y, opacity: 1.0 / f64::from(count) }).collect()
}

/// Whether to draw a page only once in the size of the screen and to move the result. Otherwise every frame of a page turn would shrink it again.
/// A page that is much taller than the screen would need too much memory. The sizes are in pixels.
#[uniffi::export]
pub fn should_draw_ahead(image_width: f64, width: f64, height: f64) -> bool {
    image_width > width && height < width * 2.5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws a fine gray pattern at `scale` and returns how much its brightness varies from place to place.
    fn waves(scale: f64, passes: &[ImagePass]) -> f64 {
        let image_pixel = |i: f64| 127.5 + 127.5 * (std::f64::consts::TAU * i / 2.6).cos();
        let sample = |x: f64| {
            let (left, part) = ((x * scale - 0.5).floor(), (x * scale - 0.5).rem_euclid(1.0));
            image_pixel(left) * (1.0 - part) + image_pixel(left + 1.0) * part
        };
        let pixel = |x: u32| passes.iter().fold(0.0, |below, p| below * (1.0 - p.opacity) + sample(f64::from(x) + 0.5 - p.x) * p.opacity);
        let row: Vec<f64> = (0..1000).map(pixel).collect();
        let areas: Vec<f64> = row.windows(6).map(|area| area.iter().sum::<f64>() / 6.0).collect();
        let average = areas.iter().sum::<f64>() / areas.len() as f64;
        (areas.iter().map(|a| (a - average).powi(2)).sum::<f64>() / areas.len() as f64).sqrt()
    }

    #[test]
    fn fine_grays_stay_even_when_shrunk() {
        for scale in [1.4, 1.5, 1.6, 1.9] {
            let (once, all) = (waves(scale, &image_passes(1.0)), waves(scale, &image_passes(scale)));
            assert!(all < once * 0.7, "scale {scale}: {once:.1} with one drawing, {all:.1} with all");
        }
    }
    #[test]
    fn every_drawing_counts_the_same() {
        let passes = image_passes(1.5);
        let weights: Vec<f64> = (0..passes.len()).map(|i| passes[i].opacity * passes[i + 1..].iter().map(|p| 1.0 - p.opacity).product::<f64>()).collect();
        assert!(weights.iter().all(|w| (w - 0.25).abs() < 1e-9), "{weights:?}");
    }
    #[test]
    fn only_shrunk_pages_of_about_a_screen_are_drawn_ahead() {
        let draws = |(image, width, height)| should_draw_ahead(image, width, height);
        assert_eq!([(1600.0, 1080.0, 1620.0), (1080.0, 1080.0, 1620.0), (1600.0, 1080.0, 9000.0)].map(draws), [true, false, false]);
    }
    #[test]
    fn lines_stay_sharp_unless_the_image_shrinks_a_lot() {
        assert_eq!([0.5, 1.0].map(|scale| image_passes(scale).len()), [1, 1]);
        assert!(image_passes(1.02).iter().all(|p| p.x.abs() < 0.02));
        assert!(image_passes(3.0).iter().all(|p| p.x.abs() == 0.25 && p.y.abs() == 0.25));
    }
}
