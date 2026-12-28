//! The two-dimensional Fourier transform of the channels of a tensor, as matrix products.

use super::filters::Tensor;
use super::matrix::{PackedMatrix, add_product, parallel_for_each};

/// The matrices for the transform of one size.
pub(super) struct FourierTables {
    width: usize,
    height: usize,
    /// The number of frequencies along a row. The others are redundant for real input.
    frequencies: usize,
    /// Transforms a row into its real parts, followed by its imaginary parts.
    row_forward: PackedMatrix,
    /// The inverse of `row_forward`.
    row_inverse: PackedMatrix,
    column_forward: PackedMatrix,
    column_inverse: PackedMatrix,
}

impl FourierTables {
    pub fn new(width: usize, height: usize) -> Self {
        let frequencies = width / 2 + 1;
        let angle = |a: usize, b: usize, size: usize| ((a * b % size) as f64 * std::f64::consts::TAU / size as f64).sin_cos();
        let (width_scale, height_scale) = ((width as f64).sqrt(), (height as f64).sqrt());
        // The input is transposed, so the rows of these matrices belong to the output values.
        let row_forward = PackedMatrix::new(frequencies * 2, width, |k, row| {
            for (x, to) in row.iter_mut().enumerate() {
                let (sin, cos) = angle(k % frequencies, x, width);
                *to = (if k < frequencies { cos } else { -sin } / width_scale) as f32;
            }
        });
        let row_inverse = PackedMatrix::new(width, frequencies * 2, |x, row| {
            for (k, to) in row.iter_mut().enumerate() {
                let (sin, cos) = angle(k % frequencies, x, width);
                let symmetry = if k % frequencies == 0 || k % frequencies * 2 == width { 1.0 } else { 2.0 };
                *to = (if k < frequencies { cos } else { -sin } * symmetry / width_scale) as f32;
            }
        });
        // Transforms the real and imaginary parts along a column. `direction` is 1 or -1 for the inverse.
        let column_matrix = |direction: f64| {
            PackedMatrix::new(height * 2, height * 2, move |k, row| {
                for (y, to) in row.iter_mut().enumerate() {
                    let (sin, cos) = angle(k % height, y % height, height);
                    *to = (match (k < height, y < height) {
                        (true, true) | (false, false) => cos,
                        (true, false) => sin * direction,
                        (false, true) => -sin * direction,
                    } / height_scale) as f32;
                }
            })
        };
        let (column_forward, column_inverse) = (column_matrix(1.0), column_matrix(-1.0));
        Self { width, height, frequencies, row_forward, row_inverse, column_forward, column_inverse }
    }

    /// The real parts of all channels, followed by the imaginary ones.
    pub fn forward(&self, cores: usize, input: &Tensor) -> Tensor {
        let (width, height, frequencies) = (self.width, self.height, self.frequencies);
        let mut out = Tensor { count: input.count * 2, width: frequencies, height, values: vec![0.0; input.count * 2 * frequencies * height] };
        let (real, imaginary) = out.values.split_at_mut(input.count * frequencies * height);
        let parts = input.values.chunks(width * height).zip(real.chunks_mut(frequencies * height).zip(imaginary.chunks_mut(frequencies * height)));
        parallel_for_each(cores, parts, |(channel, (real, imaginary)), buffer| {
            let mut transposed = vec![0.0; frequencies * 2 * height];
            add_product(&self.row_forward, height, &mut transposed, buffer, |x, line| line.iter_mut().enumerate().for_each(|(y, to)| *to = channel[y * width + x]));
            let mut spectrum = vec![0.0; height * 2 * frequencies];
            add_product(&self.column_forward, frequencies, &mut spectrum, buffer, |y, line| {
                let from = if y < height { 0 } else { frequencies };
                line.iter_mut().enumerate().for_each(|(k, to)| *to = transposed[(from + k) * height + y % height]);
            });
            real.copy_from_slice(&spectrum[..frequencies * height]);
            imaginary.copy_from_slice(&spectrum[frequencies * height..]);
        });
        out
    }

    pub fn inverse(&self, cores: usize, input: &Tensor) -> Tensor {
        let (width, height, frequencies) = (self.width, self.height, self.frequencies);
        let count = input.count / 2;
        let mut out = Tensor { count, width, height, values: vec![0.0; count * width * height] };
        let (real, imaginary) = input.values.split_at(count * frequencies * height);
        parallel_for_each(cores, out.values.chunks_mut(width * height).zip(real.chunks(frequencies * height).zip(imaginary.chunks(frequencies * height))), |(out, (real, imaginary)), buffer| {
            let mut spectrum = vec![0.0; height * 2 * frequencies];
            add_product(&self.column_inverse, frequencies, &mut spectrum, buffer, |y, line| {
                let from = if y < height { real } else { imaginary };
                line.copy_from_slice(&from[y % height * frequencies..][..frequencies]);
            });
            let mut transposed = vec![0.0; width * height];
            add_product(&self.row_inverse, height, &mut transposed, buffer, |k, line| {
                let from = if k < frequencies { 0 } else { height * frequencies };
                line.iter_mut().enumerate().for_each(|(y, to)| *to = spectrum[from + y * frequencies + k % frequencies]);
            });
            for (y, row) in out.chunks_exact_mut(width).enumerate() {
                row.iter_mut().enumerate().for_each(|(x, to)| *to = transposed[x * height + y]);
            }
        });
        out
    }
}
