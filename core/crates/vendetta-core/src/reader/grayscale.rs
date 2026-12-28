//! Small grayscale images and the correlation between parts of them.

/// For each target pixel the first source pixel and the weights of it and the following ones.
type ResampleWeights = Vec<(usize, Vec<f32>)>;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Gray {
    pub fn new(pixels: Vec<u8>, width: usize) -> Option<Self> {
        let height = pixels.len().checked_div(width)?;
        (height > 0 && pixels.len() == width * height).then_some(Self { width, height, pixels })
    }
    pub fn row(&self, y: usize) -> &[u8] {
        &self.pixels[y * self.width..(y + 1) * self.width]
    }
    pub fn cropped(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
        let pixels = (y..y + height).flat_map(|y| &self.row(y)[x..x + width]).copied().collect();
        Self { width, height, pixels }
    }

    /// Scales down by averaging all source pixels, and up by linear interpolation.
    pub fn resized(&self, width: usize, height: usize) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        if (width, height) == (self.width, self.height) {
            return self.clone();
        }
        let weights_x = resample_weights(self.width, width);
        let narrowed: Vec<f32> = (0..self.height)
            .flat_map(|y| {
                let row = self.row(y);
                weights_x.iter().map(move |(first, weights)| weights.iter().zip(&row[*first..]).map(|(weight, v)| weight * f32::from(*v)).sum::<f32>())
            })
            .collect();
        let mut pixels = Vec::with_capacity(width * height);
        let mut sums = vec![0f32; width];
        for (first, weights) in resample_weights(self.height, height) {
            sums.fill(0.0);
            for (weight, row) in weights.iter().zip(narrowed[first * width..].chunks_exact(width)) {
                sums.iter_mut().zip(row).for_each(|(sum, v)| *sum += weight * v);
            }
            pixels.extend(sums.iter().map(|v| v.round() as u8));
        }
        Self { width, height, pixels }
    }

    /// The difference of each pixel to the mean of its surroundings. Lines and letters remain, while light and dark areas, which are similar in many images, disappear.
    pub fn local_contrast(&self) -> Self {
        const RADIUS: usize = 3;
        let mut sums = vec![0u32; (self.width + 1) * (self.height + 1)];
        for y in 0..self.height {
            let mut row = 0;
            for (x, v) in self.row(y).iter().enumerate() {
                // The sums overflow in a very long image, but the differences below are still correct.
                row = u32::from(*v).wrapping_add(row);
                sums[(y + 1) * (self.width + 1) + x + 1] = sums[y * (self.width + 1) + x + 1].wrapping_add(row);
            }
        }
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for y in 0..self.height {
            let (top, bottom) = (y.saturating_sub(RADIUS), (y + RADIUS + 1).min(self.height));
            let (above, below) = (&sums[top * (self.width + 1)..], &sums[bottom * (self.width + 1)..]);
            for (x, v) in self.row(y).iter().enumerate() {
                let (left, right) = (x.saturating_sub(RADIUS), (x + RADIUS + 1).min(self.width));
                let sum = below[right].wrapping_add(above[left]).wrapping_sub(above[right]).wrapping_sub(below[left]);
                let mean = sum / ((bottom - top) * (right - left)) as u32;
                pixels.push((i32::from(*v) - mean as i32 + 128).clamp(0, 255) as u8);
            }
        }
        Self { pixels, ..*self }
    }

    /// The standard deviation of the pixels.
    pub fn contrast(&self) -> f64 {
        let (sum, squares) = self.pixels.iter().fold((0u64, 0u64), |(a, b), v| (a + u64::from(*v), b + u64::from(*v) * u64::from(*v)));
        let count = self.pixels.len() as f64;
        (squares as f64 / count - (sum as f64 / count).powi(2)).max(0.0).sqrt()
    }

    /// How much a part (x, y, width, height) changes in both directions. A straight edge only changes in one, so it can't be told from other edges.
    pub fn corner_strength(&self, (x, y, width, height): (usize, usize, usize, usize)) -> f64 {
        let pixel = |x: usize, y: usize| f64::from(self.pixels[y.min(self.height - 1) * self.width + x.min(self.width - 1)]);
        let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
        for y in y..y + height {
            for x in x..x + width {
                let (a, b) = (pixel(x + 1, y) - pixel(x.saturating_sub(1), y), pixel(x, y + 1) - pixel(x, y.saturating_sub(1)));
                xx += a * a;
                yy += b * b;
                xy += a * b;
            }
        }
        // The eigenvalues of the structure tensor.
        let (mean, half_difference) = (f64::midpoint(xx, yy), (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt());
        let (smaller, larger) = ((mean - half_difference).max(0.0), mean + half_difference);
        // A strong edge that is slightly rough still counts as an edge.
        if smaller < larger * 0.15 { 0.0 } else { (smaller / (width * height * 4) as f64).sqrt() }
    }

    /// The correlation of `pattern` with the area below it when its corner is at `x` and `y`, from -1 to 1 and independent of brightness and
    /// contrast. Only the overlapping area counts. None if they don't overlap or one of them is uniform there.
    pub fn correlation(&self, pattern: &Self, x: isize, y: isize) -> Option<f64> {
        self.correlation_of_part(pattern, (0, 0, pattern.width, pattern.height), x, y)
    }
    /// The correlation of a part (x, y, width, height) of `pattern`.
    pub fn correlation_of_part(&self, pattern: &Self, part: (usize, usize, usize, usize), x: isize, y: isize) -> Option<f64> {
        self.sampled_correlation(pattern, part, (x, y), 1)
    }
    /// The correlation of a part, computed from every `row_step`-th row only.
    pub fn sampled_correlation(&self, pattern: &Self, part: (usize, usize, usize, usize), (x, y): (isize, isize), row_step: usize) -> Option<f64> {
        let left = part.0.max((-x).max(0) as usize);
        let top = part.1.max((-y).max(0) as usize);
        let right = ((part.0 + part.2) as isize).min(self.width as isize - x);
        let bottom = ((part.1 + part.3) as isize).min(self.height as isize - y);
        if right <= left as isize || bottom <= top as isize {
            return None;
        }
        let (right, bottom) = (right as usize, bottom as usize);
        let from = (left as isize + x) as usize;
        let (mut a, mut b, mut aa, mut bb, mut ab) = (0u64, 0u64, 0u64, 0u64, 0u64);
        for line in (top..bottom).step_by(row_step) {
            let own_row = &self.row((line as isize + y) as usize)[from..from + right - left];
            let pattern_row = &pattern.row(line)[left..right];
            let (mut ra, mut rb, mut raa, mut rbb, mut rab) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for (p, q) in own_row.iter().zip(pattern_row) {
                let (p, q) = (u32::from(*p), u32::from(*q));
                ra += p;
                rb += q;
                raa += p * p;
                rbb += q * q;
                rab += p * q;
            }
            a += u64::from(ra);
            b += u64::from(rb);
            aa += u64::from(raa);
            bb += u64::from(rbb);
            ab += u64::from(rab);
        }
        let count = ((right - left) * (bottom - top).div_ceil(row_step)) as f64;
        let mean = |v: u64| v as f64 / count;
        let (variance_a, variance_b) = (mean(aa) - mean(a).powi(2), mean(bb) - mean(b).powi(2));
        // Differences of a few gray values are noise.
        (variance_a > 9.0 && variance_b > 9.0).then(|| (mean(ab) - mean(a) * mean(b)) / (variance_a * variance_b).sqrt())
    }
}

fn resample_weights(from: usize, to: usize) -> ResampleWeights {
    let step = from as f32 / to as f32;
    (0..to)
        .map(|i| {
            if step <= 1.0 {
                let center = ((i as f32 + 0.5) * step - 0.5).clamp(0.0, (from - 1) as f32);
                let first = (center as usize).min(from.saturating_sub(2));
                let fraction = center - first as f32;
                return (first, if from == 1 { vec![1.0] } else { vec![1.0 - fraction, fraction] });
            }
            let (start, end) = (i as f32 * step, ((i + 1) as f32 * step).min(from as f32));
            let first = start as usize;
            let last = (end.ceil() as usize).clamp(first + 1, from);
            (first, (first..last).map(|p| (end.min((p + 1) as f32) - start.max(p as f32)).max(0.0) / (end - start)).collect())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(width: usize, height: usize, seed: usize) -> Gray {
        Gray::new((0..width * height).map(|i| ((i * 7919 + seed * 104_729) * 2_654_435_761 >> 13) as u8).collect(), width).unwrap()
    }

    #[test]
    fn images_are_scaled_down_and_up() {
        let image = Gray::new(vec![0, 100, 200, 100], 2).unwrap();
        assert_eq!(image.resized(1, 1).pixels, [100]);
        assert_eq!(image.resized(2, 1).pixels, [100, 100]);
        assert_eq!(Gray::new(vec![0, 90], 2).unwrap().resized(3, 1).pixels, [0, 45, 90]);
        assert_eq!(noise(40, 30, 1).resized(17, 16).pixels.len(), 17 * 16);
        assert!(Gray::new(vec![1, 2, 3], 2).is_none());
    }
    #[test]
    fn correlation_is_highest_at_the_right_position() {
        let page = noise(40, 30, 1);
        let pattern = page.cropped(5, 7, 12, 9);
        assert!(page.correlation(&pattern, 5, 7).unwrap() > 0.999);
        assert!(page.correlation(&pattern, 6, 7).unwrap() < 0.4);
        let paler = Gray { pixels: page.pixels.iter().map(|v| v / 2 + 90).collect(), ..page.clone() };
        assert!(paler.correlation(&pattern, 5, 7).unwrap() > 0.99, "brightness doesn't matter");
        assert!(page.cropped(0, 10, 40, 20).correlation(&pattern, 5, -3).unwrap() > 0.999, "a pattern that is partly outside still matches");
        assert_eq!(page.correlation(&pattern, 40, 0), None);
    }
}
