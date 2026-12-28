//! Matrix multiplication, which takes nearly all of the time of the inpainting.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// The number of rows and columns that the kernel computes at once, limited by the number of registers.
const KERNEL_ROWS: usize = 8;
const KERNEL_COLUMNS: usize = if cfg!(target_arch = "aarch64") { 12 } else { 4 };
/// The part of the inner dimension that fits into the L1 cache.
const CACHE_BLOCK: usize = 256;

/// A matrix in the memory layout that the kernel needs.
pub(super) struct PackedMatrix {
    rows: usize,
    inner: usize,
    /// Blocks of `CACHE_BLOCK` columns, each with panels of `KERNEL_ROWS` rows, stored column by column.
    values: Vec<f32>,
}

impl PackedMatrix {
    /// `row` writes the values of a row.
    pub fn new(rows: usize, inner: usize, mut row: impl FnMut(usize, &mut [f32])) -> Self {
        let padded_rows = rows.div_ceil(KERNEL_ROWS) * KERNEL_ROWS;
        let mut values = vec![0.0; padded_rows * inner];
        let mut current_row = vec![0.0; inner];
        for y in 0..rows {
            row(y, &mut current_row);
            for (block, part) in current_row.chunks(CACHE_BLOCK).enumerate() {
                let start = block * CACHE_BLOCK * padded_rows + y / KERNEL_ROWS * KERNEL_ROWS * part.len() + y % KERNEL_ROWS;
                for (to, value) in values[start..].iter_mut().step_by(KERNEL_ROWS).zip(part) {
                    *to = *value;
                }
            }
        }
        Self { rows, inner, values }
    }

    /// Adds the product with `columns` columns of another matrix to `out`, which has `columns` values for each row of this one.
    /// `fill` writes row `i` of these columns.
    fn add(&self, columns: usize, out: &mut [f32], buffer: &mut Vec<f32>, fill: &impl Fn(usize, &mut [f32])) {
        let padded_rows = self.rows.div_ceil(KERNEL_ROWS) * KERNEL_ROWS;
        let padded_columns = columns.div_ceil(KERNEL_COLUMNS) * KERNEL_COLUMNS;
        buffer.resize(CACHE_BLOCK * padded_columns + columns, 0.0);
        let (packed, line) = buffer.split_at_mut(CACHE_BLOCK * padded_columns);
        for start in (0..self.inner).step_by(CACHE_BLOCK) {
            let depth = CACHE_BLOCK.min(self.inner - start);
            for i in 0..depth {
                fill(start + i, line);
                for (panel, part) in line.chunks(KERNEL_COLUMNS).enumerate() {
                    let offset = (panel * depth + i) * KERNEL_COLUMNS;
                    packed[offset..offset + part.len()].copy_from_slice(part);
                    packed[offset + part.len()..offset + KERNEL_COLUMNS].fill(0.0);
                }
            }
            let left_panel = &self.values[start * padded_rows..(start + depth) * padded_rows];
            for (panel, right_panel) in packed[..depth * padded_columns].chunks_exact(depth * KERNEL_COLUMNS).enumerate() {
                let left = panel * KERNEL_COLUMNS;
                let width = KERNEL_COLUMNS.min(columns - left);
                for (group, left_panel) in left_panel.chunks_exact(depth * KERNEL_ROWS).enumerate() {
                    let sums = kernel(left_panel, right_panel);
                    for y in 0..KERNEL_ROWS.min(self.rows - group * KERNEL_ROWS) {
                        let row = &mut out[(group * KERNEL_ROWS + y) * columns + left..][..width];
                        for (to, sum) in row.iter_mut().zip(&sums) {
                            *to += sum[y];
                        }
                    }
                }
            }
        }
    }
}

/// The kernel: multiplies one panel of each matrix. The compiler turns the loops into vector instructions.
#[inline]
fn kernel(left: &[f32], right: &[f32]) -> [[f32; KERNEL_ROWS]; KERNEL_COLUMNS] {
    let mut sums = [[0.0f32; KERNEL_ROWS]; KERNEL_COLUMNS];
    let (left, right) = (left.as_chunks::<KERNEL_ROWS>().0, right.as_chunks::<KERNEL_COLUMNS>().0);
    for (a, b) in left.iter().zip(right) {
        for (sum, b) in sums.iter_mut().zip(b) {
            for (to, a) in sum.iter_mut().zip(a) {
                *to = multiply_add(*a, *b, *to);
            }
        }
    }
    sums
}
/// `a * b + c`, as a single instruction on processors that always have one.
#[inline(always)]
pub(super) fn multiply_add(a: f32, b: f32, c: f32) -> f32 {
    if cfg!(target_arch = "aarch64") { a.mul_add(b, c) } else { a * b + c }
}

/// Processes the parts on several cores. Each thread takes the next part when it is done, as some cores of a phone are much slower than others.
pub(super) fn parallel_for_each<T: Send>(cores: usize, parts: impl Iterator<Item = T> + Send, work: impl Fn(T, &mut Vec<f32>) + Sync) {
    let parts = Mutex::new(parts);
    let run = || {
        let mut buffer = vec![];
        loop {
            let Some(part) = parts.lock().unwrap_or_else(PoisonError::into_inner).next() else { break };
            work(part, &mut buffer);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..cores {
            scope.spawn(run);
        }
        run();
    });
}

/// The product of `matrix` with a matrix of `columns` columns. `fill` writes a part of row `i` of the latter, starting at the given column.
pub(super) fn multiply(cores: usize, matrix: &PackedMatrix, columns: usize, fill: impl Fn(usize, usize, &mut [f32]) + Sync) -> Vec<f32> {
    // The number of columns per part. A packed part is used often, but still fits into the L2 cache.
    const PART_COLUMNS: usize = 192;
    let mut out = vec![0.0; matrix.rows * columns];
    // Every part writes into every row, so the rows are split first.
    let mut rows: Vec<_> = out.chunks_mut(columns.max(1)).map(|r| r.chunks_mut(PART_COLUMNS)).collect();
    let parts: Vec<Vec<&mut [f32]>> = (0..columns.div_ceil(PART_COLUMNS)).map(|_| rows.iter_mut().filter_map(Iterator::next).collect()).collect();
    let next = AtomicUsize::new(0);
    let parts = parts.into_iter().map(|p| (next.fetch_add(PART_COLUMNS, Ordering::Relaxed), p));
    parallel_for_each(cores, parts, |(from, mut part), buffer| {
        let width = part.first().map_or(0, |r| r.len());
        let mut sums = vec![0.0; matrix.rows * width];
        matrix.add(width, &mut sums, buffer, &|i, line| fill(i, from, line));
        for (to, sums) in part.iter_mut().zip(sums.chunks_exact(width)) {
            to.copy_from_slice(sums);
        }
    });
    out
}

/// Adds the product with a few columns to `out`, on the current core only.
pub(super) fn add_product(matrix: &PackedMatrix, columns: usize, out: &mut [f32], buffer: &mut Vec<f32>, fill: impl Fn(usize, &mut [f32])) {
    matrix.add(columns, out, buffer, &fill);
}
