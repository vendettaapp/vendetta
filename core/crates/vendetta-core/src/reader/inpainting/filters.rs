//! The convolutions of the network.

use super::matrix::{PackedMatrix, add_product, parallel_for_each, multiply};

/// An image with any number of channels, which are stored one after the other.
pub(super) struct Tensor {
    pub count: usize,
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

impl Tensor {
    fn channel(&self, i: usize) -> &[f32] {
        &self.values[i * self.width * self.height..][..self.width * self.height]
    }
    pub fn concat(mut self, other: &Self) -> Self {
        self.values.extend_from_slice(&other.values);
        self.count += other.count;
        self
    }
    pub fn add(mut self, other: &Self) -> Self {
        self.values.iter_mut().zip(&other.values).for_each(|(a, b)| *a += b);
        self
    }
    /// Replaces negative values by 0.
    pub fn relu(mut self) -> Self {
        self.values.iter_mut().for_each(|v| *v = v.max(0.0));
        self
    }
    /// Adds a border of mirrored pixels on every side.
    pub fn reflect_pad(&self, border: usize) -> Self {
        let (width, height) = (self.width + 2 * border, self.height + 2 * border);
        let mirror = |v: usize, size: usize| {
            let v = v.abs_diff(border);
            if v < size { v } else { 2 * (size - 1) - v }
        };
        let mut values = Vec::with_capacity(self.count * width * height);
        for i in 0..self.count {
            let channel = self.channel(i);
            for y in 0..height {
                let row = &channel[mirror(y, self.height) * self.width..][..self.width];
                values.extend((0..border).map(|x| row[border - x]));
                values.extend_from_slice(row);
                values.extend((width - border..width).map(|x| row[mirror(x, self.width)]));
            }
        }
        Self { count: self.count, width, height, values }
    }
}

/// The weights of a convolution from `from` to `to` channels with a kernel of `size`, and the bias of each output channel.
pub(super) struct ConvolutionWeights {
    pub to: usize,
    pub from: usize,
    pub size: usize,
    pub bias: Vec<f32>,
    pub values: WeightValues,
}
pub(super) enum WeightValues {
    /// Full precision, for the first and last layers. Quantized weights would change the colors there.
    Full(Vec<f32>),
    Quantized { values: Vec<i8>, scales: Vec<f32> },
}

impl ConvolutionWeights {
    /// The weights of output channel `i`.
    fn row(&self, i: usize, out: &mut [f32]) {
        let start = i * out.len();
        match &self.values {
            WeightValues::Full(values) => out.copy_from_slice(&values[start..start + out.len()]),
            WeightValues::Quantized { values, scales } => out.iter_mut().zip(&values[start..]).for_each(|(to, v)| *to = f32::from(*v) * scales[i]),
        }
    }
    fn add_bias(&self, tensor: &mut Tensor) {
        let area = tensor.width * tensor.height;
        for (channel, bias) in tensor.values.chunks_exact_mut(area).zip(&self.bias) {
            channel.iter_mut().for_each(|v| *v += bias);
        }
    }

    /// A convolution with a kernel of 1×1.
    pub fn pointwise(&self, cores: usize, input: &Tensor) -> Tensor {
        let matrix = PackedMatrix::new(self.to, self.from, |i, row| self.row(i, row));
        let area = input.width * input.height;
        let values = multiply(cores, &matrix, area, |i, from, line| line.copy_from_slice(&input.channel(i)[from..from + line.len()]));
        let mut out = Tensor { count: self.to, values, ..*input };
        self.add_bias(&mut out);
        out
    }

    /// A convolution with a stride of `step`.
    pub fn convolve(&self, cores: usize, input: &Tensor, step: usize) -> Tensor {
        let border = self.size / 2;
        let padded = input.reflect_pad(border);
        let offsets: Vec<_> = (0..self.size * self.size).map(|i| (i / self.size, i % self.size)).collect();
        let matrix = PackedMatrix::new(self.to, self.from * offsets.len(), |i, row| self.row(i, row));
        let mut out = Tensor { count: self.to, width: input.width / step, height: input.height / step, values: vec![] };
        out.values = convolve_at(cores, &matrix, &padded, &offsets, step, (out.width, out.height));
        self.add_bias(&mut out);
        out
    }

    /// A transposed convolution with a kernel of 3×3 and a stride of 2, which doubles the size. Each output pixel depends on one, two or four values of the kernel.
    pub fn transposed_convolve(&self, cores: usize, input: &Tensor) -> Tensor {
        let (width, height) = (input.width, input.height);
        // An empty pixel is added at the right and the bottom.
        let mut padded = Tensor { count: input.count, width: width + 1, height: height + 1, values: Vec::with_capacity(input.count * (width + 1) * (height + 1)) };
        for i in 0..input.count {
            for row in input.channel(i).chunks_exact(width) {
                padded.values.extend_from_slice(row);
                padded.values.push(0.0);
            }
            padded.values.resize(padded.values.len() + width + 1, 0.0);
        }
        let mut out = Tensor { count: self.to, width: width * 2, height: height * 2, values: vec![0.0; self.to * width * height * 4] };
        for (rows, columns) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            // The value of the kernel for each input pixel.
            let kernel_positions = |odd: usize| if odd == 0 { vec![(1, 0)] } else { vec![(2, 0), (0, 1)] };
            let positions: Vec<_> = kernel_positions(rows).into_iter().flat_map(|(v, y)| kernel_positions(columns).into_iter().map(move |(h, x)| (v * 3 + h, (y, x)))).collect();
            let offsets: Vec<_> = positions.iter().map(|m| m.1).collect();
            let mut weights = vec![0.0; self.from * 9];
            let matrix = PackedMatrix::new(self.to, self.from * offsets.len(), |i, row| {
                self.row(i, &mut weights);
                for (to, filter) in row.chunks_exact_mut(offsets.len()).zip(weights.chunks_exact(9)) {
                    to.iter_mut().zip(&positions).for_each(|(to, (at, _))| *to = filter[*at]);
                }
            });
            let part = convolve_at(cores, &matrix, &padded, &offsets, 1, (width, height));
            for (i, row) in part.chunks_exact(width).enumerate() {
                let (channel, y) = (i / height, i % height);
                let start = (channel * height * 2 + y * 2 + rows) * width * 2 + columns;
                out.values[start..].iter_mut().step_by(2).zip(row).for_each(|(to, v)| *to = *v);
            }
        }
        self.add_bias(&mut out);
        out
    }

    /// The same as `convolve` with a step of 1 for kernels of 3×3, but with the algorithm of Winograd. It computes 4×4 pixels from a tile of 6×6 with a
    /// quarter of the multiplications.
    pub fn winograd_convolve(&self, cores: usize, input: &Tensor) -> Tensor {
        const TILE_VALUES: usize = 36;
        let (width, height) = (input.width, input.height);
        let (columns, rows) = (width.div_ceil(4), height.div_ceil(4));
        let count = columns * rows;
        let padded = input.reflect_pad(1);
        // The transformed input tiles: 36 values for each channel and tile, ordered by value first.
        let mut tiles = vec![0.0f32; TILE_VALUES * self.from * count];
        {
            let mut parts: Vec<_> = tiles.chunks_mut(self.from * count).map(|v| v.chunks_mut(count)).collect();
            let channels = (0..self.from).map(|i| (i, parts.iter_mut().filter_map(Iterator::next).collect::<Vec<_>>())).collect::<Vec<_>>();
            parallel_for_each(cores, channels.into_iter(), |(i, mut to), _| {
                let channel = padded.channel(i);
                for first in (0..count).step_by(LANES) {
                    let mut tile = Tiles::default();
                    let lanes = LANES.min(count - first);
                    for lane in 0..lanes {
                        let (left, top) = ((first + lane) % columns * 4, (first + lane) / columns * 4);
                        for (y, row) in tile.iter_mut().enumerate().take(padded.height - top) {
                            let from = &channel[(top + y) * padded.width + left..(top + y + 1) * padded.width];
                            row.iter_mut().zip(from).for_each(|(to, v)| to[lane] = *v);
                        }
                    }
                    let tile = transposed(winograd_input(&transposed(winograd_input(&tile))));
                    for (to, v) in to.iter_mut().zip(tile.as_flattened()) {
                        to[first..first + lanes].copy_from_slice(&v[..lanes]);
                    }
                }
            });
        }
        let mut sums = vec![0.0f32; TILE_VALUES * self.to * count];
        parallel_for_each(cores, sums.chunks_mut(self.to * count).zip(tiles.chunks(self.from * count)).enumerate(), |(at, (out, tiles)), buffer| {
            let (columns, rows) = (KERNEL_TRANSFORM[at % 6], KERNEL_TRANSFORM[at / 6]);
            let weights: [f32; 9] = std::array::from_fn(|i| rows[i / 3] * columns[i % 3]);
            let mut tile = vec![0.0; self.from * 9];
            let matrix = PackedMatrix::new(self.to, self.from, |i, row| {
                self.row(i, &mut tile);
                for (to, filter) in row.iter_mut().zip(tile.as_chunks::<9>().0) {
                    *to = filter.iter().zip(&weights).map(|(a, b)| a * b).sum();
                }
            });
            add_product(&matrix, count, out, buffer, |i, line| line.copy_from_slice(&tiles[i * count..][..count]));
        });
        let mut out = Tensor { count: self.to, width, height, values: vec![0.0; self.to * width * height] };
        parallel_for_each(cores, out.values.chunks_mut(width * height).enumerate(), |(i, channel), _| {
            for first in (0..count).step_by(LANES) {
                let mut tile = Tiles::default();
                let lanes = LANES.min(count - first);
                for (at, v) in tile.as_flattened_mut().iter_mut().enumerate() {
                    v[..lanes].copy_from_slice(&sums[(at * self.to + i) * count + first..][..lanes]);
                }
                let tile = transposed(winograd_output(&transposed(winograd_output(&tile))));
                for lane in 0..lanes {
                    let (left, top) = ((first + lane) % columns * 4, (first + lane) / columns * 4);
                    for (y, row) in tile.iter().enumerate().take(4.min(height - top)) {
                        let end = (left + 4).min(width);
                        channel[(top + y) * width + left..(top + y) * width + end].iter_mut().zip(row).for_each(|(to, v)| *to = v[lane]);
                    }
                }
            }
        });
        self.add_bias(&mut out);
        out
    }
}

/// Multiplies `matrix` with the input values at the given offsets around each pixel.
fn convolve_at(cores: usize, matrix: &PackedMatrix, input: &Tensor, offsets: &[(usize, usize)], step: usize, (width, height): (usize, usize)) -> Vec<f32> {
    multiply(cores, matrix, width * height, |i, from, output| {
        let channel = input.channel(i / offsets.len());
        let (down, across) = offsets[i % offsets.len()];
        let mut position = from;
        let mut output = output;
        while !output.is_empty() {
            let (x, y) = (position % width, position / width);
            let count = (width - x).min(output.len());
            let (current, rest) = std::mem::take(&mut output).split_at_mut(count);
            let row = &channel[(y * step + down) * input.width + across + x * step..];
            if step == 1 { current.copy_from_slice(&row[..count]) } else { current.iter_mut().zip(row.iter().step_by(step)).for_each(|(to, v)| *to = *v) }
            output = rest;
            position += count;
        }
    })
}

/// The matrix that transforms the kernel along one side.
const KERNEL_TRANSFORM: [[f32; 3]; 6] =
    [[0.25, 0.0, 0.0], [-1.0 / 6.0, -1.0 / 6.0, -1.0 / 6.0], [-1.0 / 6.0, 1.0 / 6.0, -1.0 / 6.0], [1.0 / 24.0, 1.0 / 12.0, 1.0 / 6.0], [1.0 / 24.0, -1.0 / 12.0, 1.0 / 6.0], [0.0, 0.0, 1.0]];
/// The number of tiles that are transformed at once.
const LANES: usize = 8;
type Lane = [f32; LANES];
type Tiles = [[Lane; 6]; 6];

/// Transforms the columns of an input tile.
fn winograd_input([a, b, c, d, e, f]: &Tiles) -> Tiles {
    let mut out = Tiles::default();
    for x in 0..6 {
        for i in 0..LANES {
            let (a, b, c, d, e, f) = (a[x][i], b[x][i], c[x][i], d[x][i], e[x][i], f[x][i]);
            let (even, odd, less, twice) = (e - 4.0 * c, d - 4.0 * b, e - c, 2.0 * (d - b));
            out[0][x][i] = 4.0 * a - 5.0 * c + e;
            out[1][x][i] = even + odd;
            out[2][x][i] = even - odd;
            out[3][x][i] = less + twice;
            out[4][x][i] = less - twice;
            out[5][x][i] = 4.0 * b - 5.0 * d + f;
        }
    }
    out
}
/// Transforms the columns of a product back into four output pixels.
fn winograd_output([a, b, c, d, e, f]: &Tiles) -> Tiles {
    let mut out = Tiles::default();
    for x in 0..6 {
        for i in 0..LANES {
            let (near, off, far, wide) = (b[x][i] + c[x][i], b[x][i] - c[x][i], d[x][i] + e[x][i], d[x][i] - e[x][i]);
            out[0][x][i] = a[x][i] + near + far;
            out[1][x][i] = off + 2.0 * wide;
            out[2][x][i] = near + 4.0 * far;
            out[3][x][i] = off + 8.0 * wide + f[x][i];
        }
    }
    out
}
/// Swaps rows and columns, so that the same transform can be applied in both directions.
fn transposed(tiles: Tiles) -> Tiles {
    std::array::from_fn(|y| std::array::from_fn(|x| tiles[x][y]))
}
