//! Inpainting: a neural network paints what was probably drawn below an erased logo. The model is a separate download, as it is large and optional.
//! The network is LaMa (Suvorov and others, 2021), trained with drawings.

mod filters;
mod matrix;
mod fourier;

use sha2::{Digest, Sha256};

use self::filters::{ConvolutionWeights, Tensor, WeightValues};
use self::fourier::FourierTables;
use super::grayscale::Gray;
use super::page_edges::PixelRect;
use crate::{CoreError, Result};

/// How much smaller the image is in the main part of the network.
const DOWNSAMPLING: usize = 8;
/// The side of the square image that the network was made for.
const MODEL_SIZE: u32 = 512;
const MAX_PIXELS: f64 = (MODEL_SIZE * MODEL_SIZE) as f64;
/// Slow phones inpaint at a lower resolution, so that it takes about this many seconds. The result is a little softer.
const TARGET_SECONDS: f64 = 3.0;
/// The smallest share of `MAX_PIXELS` that slow phones use.
const MIN_PIXEL_SHARE: f64 = 0.25;
/// The first bytes of the model file.
const MAGIC: &[u8] = b"VPAINT1\0";

#[derive(uniffi::Object)]
pub struct Inpainter {
    /// The first layers. Together with `local` and `global`, they halve the size three times.
    downsampling: [ConvolutionWeights; 3],
    /// The last halving has two outputs: channels for local details, and channels that the Fourier units use to see the whole image.
    local: ConvolutionWeights,
    global: ConvolutionWeights,
    blocks: Vec<[FourierUnit; 2]>,
    upsampling: [ConvolutionWeights; 3],
    last: ConvolutionWeights,
    /// The number of pixels that this phone can inpaint in `TARGET_SECONDS`.
    max_pixels: f64,
}

/// A fast Fourier convolution. Its local channels see what is around each pixel, its global channels see the whole image through a Fourier transform.
struct FourierUnit {
    local: ConvolutionWeights,
    local_to_global: ConvolutionWeights,
    global_to_local: ConvolutionWeights,
    before_fourier: ConvolutionWeights,
    fourier: ConvolutionWeights,
    after_fourier: ConvolutionWeights,
}

impl FourierUnit {
    fn apply(&self, cores: usize, tables: &FourierTables, local: &Tensor, global: &Tensor) -> (Tensor, Tensor) {
        let new_local = self.local.winograd_convolve(cores, local).add(&self.global_to_local.winograd_convolve(cores, global)).relu();
        let input = self.before_fourier.pointwise(cores, global).relu();
        let output = tables.inverse(cores, &self.fourier.pointwise(cores, &tables.forward(cores, &input)).relu());
        let new_global = self.local_to_global.winograd_convolve(cores, local).add(&self.after_fourier.pointwise(cores, &input.add(&output))).relu();
        (new_local, new_global)
    }
}

struct ByteReader<'a>(&'a [u8]);

impl<'a> ByteReader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }
    fn f32_values(&mut self, count: usize) -> Option<Vec<f32>> {
        Some(self.take(count.checked_mul(4)?)?.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }
    fn weights(&mut self, to: usize, from: usize, size: usize) -> Option<ConvolutionWeights> {
        let header: Vec<usize> = self.take(16)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b) as usize).collect();
        if header[..3] != [to, from, size] {
            return None;
        }
        let bias = self.f32_values(to)?;
        let count = to * from * size * size;
        let values = if header[3] == 16 {
            WeightValues::Full(self.take(count * 2)?.as_chunks::<2>().0.iter().map(|b| f16_to_f32(u16::from_le_bytes(*b))).collect())
        } else {
            let scales = self.f32_values(to)?;
            WeightValues::Quantized { scales, values: self.take(count)?.iter().map(|b| b.cast_signed()).collect() }
        };
        Some(ConvolutionWeights { to, from, size, bias, values })
    }
}

/// Converts a half-precision number.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits >> 15 == 1 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(bits >> 10 & 31), f32::from(bits & 1023) / 1024.0);
    sign * if exponent == 0 { fraction * 2f32.powi(-14) } else { (1.0 + fraction) * 2f32.powi(exponent - 15) }
}

#[uniffi::export]
impl Inpainter {
    /// Reads the model file. Fails if it is damaged or incomplete.
    #[uniffi::constructor]
    pub fn new(path: String) -> Result<Self> {
        let bytes = std::fs::read(&path).map_err(CoreError::internal)?;
        let inpainter = Self::from_bytes(&bytes).ok_or_else(|| CoreError::internal("not an inpainting model"))?;
        let max_pixels = MAX_PIXELS * (TARGET_SECONDS / inpainter.benchmark_seconds()).clamp(MIN_PIXEL_SHARE, 1.0);
        Ok(Self { max_pixels, ..inpainter })
    }

    /// Paints over the rectangle `inside` of an image. The image should be the part of the page that `inpainting_window` returns. `pixels` has 4 bytes per
    /// pixel (RGBA), and so does the result. This takes seconds.
    pub fn inpaint(&self, pixels: Vec<u8>, width: u32, inside: PixelRect) -> Vec<u8> {
        let (width, height) = (width as usize, pixels.len() / 4 / width.max(1) as usize);
        let Some(_) = pixel_bounds(width, height, &inside).filter(|_| width >= 16 && height >= 16) else { return pixels };
        // Large images are scaled down, because the time grows with the number of pixels.
        let scale = (self.max_pixels / (width * height) as f64).sqrt().min(1.0);
        if scale > 0.95 {
            let inpainted = self.inpaint_scaled(pixels.clone(), width as u32, &inside);
            return blend_inpainted(pixels, inpainted, width as u32, inside);
        }
        let size = |v: usize| ((v as f64 * scale) as usize).max(16);
        let (small_width, small_height) = (size(width), size(height));
        // The sizes are rounded, so the two directions have slightly different scales.
        let scaled = |v: u32, small: usize, full: usize| (v as usize * small / full).min(small - 1) as u32;
        let (x, y) = (scaled(inside.x, small_width, width), scaled(inside.y, small_height, height));
        let (right, bottom) = (scaled(inside.x + inside.width + 1, small_width, width), scaled(inside.y + inside.height + 1, small_height, height));
        let frame = PixelRect { x, y, width: right + 1 - x, height: bottom + 1 - y };
        let inpainted = self.inpaint_scaled(resized(&pixels, width, (small_width, small_height)), small_width as u32, &frame);
        blend_inpainted(pixels, resized(&inpainted, small_width, (width, height)), width as u32, inside)
    }
}

impl Inpainter {
    /// Estimates the seconds for `MAX_PIXELS` on this phone. It measures a small part several times, as processors need some work to reach their full speed.
    fn benchmark_seconds(&self) -> f64 {
        const SIDE: usize = 64;
        /// How much longer the whole network takes than the measured part.
        const TOTAL_FACTOR: f64 = 220.0;
        let input = Tensor { count: self.local.from, width: SIDE, height: SIDE, values: vec![0.5; self.local.from * SIDE * SIDE] };
        let tries = (0..5).map(|_| {
            let start = std::time::Instant::now();
            self.local.convolve(thread_count(), &input, 1);
            start.elapsed().as_secs_f64()
        });
        tries.fold(f64::INFINITY, f64::min) * TOTAL_FACTOR
    }
    fn inpaint_scaled(&self, mut pixels: Vec<u8>, width: u32, inside: &PixelRect) -> Vec<u8> {
        let width = width as usize;
        let height = pixels.len() / 4 / width.max(1);
        let Some((left, top, right, bottom)) = pixel_bounds(width, height, inside) else { return pixels };
        // The sides must still be even after the downsampling, so the image is extended with mirrored pixels.
        let padded = |v: usize| v.next_multiple_of(DOWNSAMPLING * 4);
        let (padded_width, padded_height) = (padded(width), padded(height));
        let mirrored = |v: usize, size: usize| if v < size { v } else { (2 * (size - 1)).saturating_sub(v) };
        let is_inside = |x: usize, y: usize| (left..right).contains(&x) && (top..bottom).contains(&y);
        let mut values = vec![0.0; padded_width * padded_height * 4];
        for y in 0..padded_height {
            for x in 0..padded_width {
                let (from_x, from_y) = (mirrored(x, width), mirrored(y, height));
                if is_inside(from_x, from_y) {
                    values[3 * padded_width * padded_height + y * padded_width + x] = 1.0;
                } else {
                    for c in 0..3 {
                        values[c * padded_width * padded_height + y * padded_width + x] = f32::from(pixels[(from_y * width + from_x) * 4 + c]) / 255.0;
                    }
                }
            }
        }
        let output = self.run_network(thread_count(), &Tensor { count: 4, width: padded_width, height: padded_height, values });
        for y in top..bottom {
            for x in left..right {
                for c in 0..3 {
                    pixels[(y * width + x) * 4 + c] = (output.values[(c * padded_height + y) * padded_width + x].clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
        }
        pixels
    }
}

/// The left, top, right and bottom edge of `inside`, or nothing if it isn't within the image.
fn pixel_bounds(width: usize, height: usize, inside: &PixelRect) -> Option<(usize, usize, usize, usize)> {
    let (left, top) = (inside.x as usize, inside.y as usize);
    let (right, bottom) = (left + inside.width as usize, top + inside.height as usize);
    (right <= width && bottom <= height && left < right && top < bottom).then_some((left, top, right, bottom))
}

fn resized(pixels: &[u8], width: usize, (new_width, new_height): (usize, usize)) -> Vec<u8> {
    let mut out = vec![255; new_width * new_height * 4];
    for c in 0..3 {
        let Some(channel) = Gray::new(pixels.iter().skip(c).step_by(4).copied().collect(), width) else { continue };
        out.iter_mut().skip(c).step_by(4).zip(channel.resized(new_width, new_height).pixels).for_each(|(to, v)| *to = v);
    }
    out
}

/// The part of a page that the network needs to inpaint `part`, which includes enough of its surroundings. `square` is for the iPhone's version of the
/// network, which only takes squares.
#[uniffi::export]
pub fn inpainting_window(area: PixelRect, width: u32, height: u32, square: bool) -> PixelRect {
    let margin = (area.width.max(area.height) / 3).clamp(48, 160);
    let (mut window_width, mut window_height) = (area.width + 2 * margin, area.height + 2 * margin);
    if square {
        let side = window_width.max(window_height).max(MODEL_SIZE);
        (window_width, window_height) = (side, side);
    }
    // At an edge of the page, the window moves inwards instead of getting smaller.
    let fit = |start: u32, size: u32, wanted: u32, page_size: u32| {
        let wanted = wanted.min(page_size);
        ((start + size / 2).saturating_sub(wanted / 2).min(page_size - wanted), wanted)
    };
    let (x, window_width) = fit(area.x, area.width, window_width, width);
    let (y, window_height) = fit(area.y, area.height, window_height, height);
    PixelRect { x, y, width: window_width, height: window_height }
}

/// Copies the rectangle `inside` from `new` into `pixels`, with soft edges.
#[uniffi::export]
pub fn blend_inpainted(mut pixels: Vec<u8>, inpainted: Vec<u8>, width: u32, inside: PixelRect) -> Vec<u8> {
    const SOFT_EDGE: usize = 4;
    let width = width as usize;
    let height = pixels.len() / 4 / width.max(1);
    let Some((left, top, right, bottom)) = pixel_bounds(width, height, &inside).filter(|_| inpainted.len() == pixels.len()) else { return pixels };
    for y in top..bottom {
        for x in left..right {
            // An edge of the image has no neighbors to blend with.
            let distance = |pixels_to_edge: usize, is_edge: bool| if is_edge { SOFT_EDGE } else { pixels_to_edge };
            let edge = distance(x - left, left == 0).min(distance(right - 1 - x, right == width)).min(distance(y - top, top == 0)).min(distance(bottom - 1 - y, bottom == height));
            let opacity = ((edge + 1) as f32 / (SOFT_EDGE + 1) as f32).min(1.0);
            let offset = (y * width + x) * 4;
            for (old, inpainted) in pixels[offset..offset + 3].iter_mut().zip(&inpainted[offset..]) {
                *old = (f32::from(*old) * (1.0 - opacity) + f32::from(*inpainted) * opacity).round() as u8;
            }
        }
    }
    pixels
}

fn thread_count() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).clamp(1, 6))
}

impl Inpainter {
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut file = ByteReader(bytes.strip_prefix(MAGIC)?);
        let inpainter = Self {
            downsampling: [file.weights(64, 4, 7)?, file.weights(128, 64, 3)?, file.weights(256, 128, 3)?],
            local: file.weights(128, 256, 3)?,
            global: file.weights(384, 256, 3)?,
            blocks: (0..18).map(|_| {
                let mut unit = || Some(FourierUnit {
                    local: file.weights(128, 128, 3)?,
                    local_to_global: file.weights(384, 128, 3)?,
                    global_to_local: file.weights(128, 384, 3)?,
                    before_fourier: file.weights(192, 384, 1)?,
                    fourier: file.weights(384, 384, 1)?,
                    after_fourier: file.weights(384, 192, 1)?,
                });
                Some([unit()?, unit()?])
            }).collect::<Option<_>>()?,
            upsampling: [file.weights(256, 512, 3)?, file.weights(128, 256, 3)?, file.weights(64, 128, 3)?],
            last: file.weights(3, 64, 7)?,
            max_pixels: MAX_PIXELS,
        };
        file.0.is_empty().then_some(inpainter)
    }

    /// The channels of `input` are red, green and blue from 0 to 1, which are 0 inside the mask, and the mask. Its sides must be divisible by 32.
    fn run_network(&self, cores: usize, input: &Tensor) -> Tensor {
        let [first, second, third] = &self.downsampling;
        let small = first.convolve(cores, input, 1).relu();
        let small = second.convolve(cores, &small, 2).relu();
        let small = third.convolve(cores, &small, 2).relu();
        let mut local = self.local.convolve(cores, &small, 2).relu();
        let mut global = self.global.convolve(cores, &small, 2).relu();
        drop(small);
        let tables = FourierTables::new(local.width, local.height);
        for [first, second] in &self.blocks {
            let (new_local, new_global) = first.apply(cores, &tables, &local, &global);
            let (new_local, new_global) = second.apply(cores, &tables, &new_local, &new_global);
            (local, global) = (local.add(&new_local), global.add(&new_global));
        }
        let mut output = local.concat(&global);
        for weights in &self.upsampling {
            output = weights.transposed_convolve(cores, &output).relu();
        }
        let mut output = self.last.convolve(cores, &output, 1);
        output.values.iter_mut().for_each(|v| *v = 1.0 / (1.0 + (-*v).exp()));
        output
    }
}

/// The download of the inpainting model.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct InpaintingModel {
    pub url: String,
    pub size: u64,
}

const VERSION: u32 = 1;
/// The iPhone runs the network with Core ML, which needs its own file format.
const FILE: (&str, u64, &str) = if cfg!(target_os = "ios") {
    ("painter-ios.zip", 46_976_631, "8c7aeb7ee59d4259b2f5338cd8f0286c8ed0a9a370c9b0d9773d262c8ebf0b90")
} else {
    ("painter-android.zip", 47_139_207, "81a5bc28a01505898b7b82713588d921d2bdf65bbb841edfe06bb2d77a6538a5")
};

#[uniffi::export]
pub fn inpainting_model() -> InpaintingModel {
    InpaintingModel { url: format!("https://github.com/vendettaapp/vendetta/releases/download/painter-{VERSION}/{}", FILE.0), size: FILE.1 }
}
/// Whether the file at `path` is the complete download.
#[uniffi::export]
pub fn is_inpainting_model(path: String) -> bool {
    let hash = std::fs::File::open(path).and_then(|mut file| {
        let mut hash = Sha256::new();
        let mut part = vec![0; 1 << 16];
        loop {
            match std::io::Read::read(&mut file, &mut part)? {
                0 => return Ok(hash.finalize()),
                length => hash.update(&part[..length]),
            }
        }
    });
    hash.is_ok_and(|s| s.iter().map(|b| format!("{b:02x}")).collect::<String>() == FILE.2)
}
/// Unpacks the downloaded archive.
#[uniffi::export]
pub fn unpack_inpainting_model(path: String, folder: String) -> Result<()> {
    let file = std::fs::File::open(path).map_err(CoreError::internal)?;
    zip::ZipArchive::new(file).and_then(|mut z| z.extract(folder)).map_err(CoreError::internal)
}
