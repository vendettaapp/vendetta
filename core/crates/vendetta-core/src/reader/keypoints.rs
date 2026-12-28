//! Finds possible positions of all hidden patterns on a page at any scale by matching keypoints, such as the corners of letters. A page is
//! scanned only once, independent of the number of patterns. The results are hints, which `patterns` verifies.

use super::grayscale::Gray;

/// The scales of the patterns, to find smaller ones, and those of the page, to find larger ones.
const PATTERN_SCALES: [f64; 7] = [1.0, 0.87, 0.76, 0.66, 0.57, 0.5, 0.435];
const PAGE_SCALES: [f64; 3] = [1.0, 0.64, 0.42];
/// The descriptor of a keypoint covers this many pixels in each direction.
const PATCH_RADIUS: usize = 11;
const BORDER: usize = PATCH_RADIUS + 3;
/// Descriptors are only compared if `BUCKET_BITS` bits are equal in one of `HASH_TABLES` tables, each with other bits.
const BUCKET_BITS: usize = 12;
const HASH_TABLES: usize = 21;
/// The maximum number of different bits of matching descriptors.
const MAX_DISTANCE: u32 = 58;

/// A binary descriptor. Each bit says which of two pixels near the keypoint is lighter.
type Descriptor = [u64; 4];

struct Keypoint {
    x: f32,
    y: f32,
    descriptor: Descriptor,
}

struct PatternKeypoint {
    pattern: u32,
    scale_index: u8,
    x: f32,
    y: f32,
    descriptor: Descriptor,
}

/// The keypoints of all patterns in hash tables.
pub(super) struct KeypointIndex {
    keypoints: Vec<PatternKeypoint>,
    /// The number of keypoints of each pattern at each scale.
    counts: Vec<[u32; PATTERN_SCALES.len()]>,
    /// The start of each bucket of each table in `order`.
    starts: Vec<u32>,
    order: Vec<u32>,
}

/// A possible position of a pattern in pixels of the page, and its scale relative to the original size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Hint {
    pub pattern: usize,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub votes: usize,
}

fn bucket(descriptor: &Descriptor, table: usize) -> usize {
    let first_bit = table * BUCKET_BITS;
    let (word, shift) = (first_bit / 64, first_bit % 64);
    let mut value = descriptor[word] >> shift;
    if shift + BUCKET_BITS > 64 {
        value |= descriptor[word + 1] << (64 - shift);
    }
    value as usize & ((1 << BUCKET_BITS) - 1)
}

/// The pairs of offsets that are compared for a descriptor. They are the same every time and mostly close to the keypoint.
fn sampling_pairs() -> Vec<((isize, isize), (isize, isize))> {
    let mut seed = 0x2545_f491_u32;
    let mut next = || {
        // The sum of two random numbers is most often close to the middle.
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 8) as usize % (PATCH_RADIUS + 1)
        };
        (random() + random()) as isize - PATCH_RADIUS as isize
    };
    let mut pairs = vec![];
    while pairs.len() < 256 {
        let (a, b) = ((next(), next()), (next(), next()));
        if (a.0 - b.0).abs() + (a.1 - b.1).abs() > 4 {
            pairs.push((a, b));
        }
    }
    pairs
}

/// The sums of the 5×5 pixels around each pixel.
fn box_blurred(image: &Gray) -> Vec<u16> {
    let (width, height) = (image.width, image.height);
    let mut row_sums = vec![0u16; width * height];
    for y in 0..height {
        let (row, out) = (image.row(y), &mut row_sums[y * width..(y + 1) * width]);
        for (to, five) in out[2..].iter_mut().zip(row.array_windows::<5>()) {
            *to = five.iter().map(|v| u16::from(*v)).sum();
        }
    }
    let mut out = vec![0u16; width * height];
    for y in 2..height.saturating_sub(2) {
        let rows: [&[u16]; 5] = std::array::from_fn(|i| &row_sums[(y + i - 2) * width..][..width]);
        for (x, to) in out[y * width..(y + 1) * width].iter_mut().enumerate() {
            *to = rows[0][x] + rows[1][x] + rows[2][x] + rows[3][x] + rows[4][x];
        }
    }
    out
}

/// How strongly each pixel is a corner.
fn corner_scores(image: &Gray) -> Vec<f32> {
    let (width, height) = (image.width, image.height);
    let mut out = vec![0f32; width * height];
    if width < 8 || height < 8 {
        return out;
    }
    // The structure tensor of each pixel in the last five rows, already summed over five columns.
    let mut rows = vec![[0f32; 3]; width * 5];
    let mut products = vec![[0f32; 3]; width];
    for y in 1..height - 1 {
        let (above, current, below) = (image.row(y - 1), image.row(y), image.row(y + 1));
        for x in 1..width - 1 {
            let (a, b) = (f32::from(current[x + 1]) - f32::from(current[x - 1]), f32::from(below[x]) - f32::from(above[x]));
            products[x] = [a * a, b * b, a * b];
        }
        let sums = &mut rows[y % 5 * width..][..width];
        for (to, five) in sums[2..].iter_mut().zip(products.array_windows::<5>()) {
            *to = std::array::from_fn(|c| five[0][c] + five[1][c] + five[2][c] + five[3][c] + five[4][c]);
        }
        if y < 5 {
            continue;
        }
        let to = &mut out[(y - 2) * width..(y - 1) * width];
        for (x, to) in to.iter_mut().enumerate() {
            let sum = |c: usize| (0..5).map(|r| rows[r * width + x][c]).sum::<f32>();
            let (a, b, xy) = (sum(0), sum(1), sum(2));
            *to = (a + b) - ((a - b) * (a - b) + 4.0 * xy * xy).sqrt();
        }
    }
    out
}

/// Detects the keypoints of an image in sections, as a long image would need too much memory at once.
fn detect(image: &Gray, pairs: &[((isize, isize), (isize, isize))]) -> Vec<Keypoint> {
    const SECTION_HEIGHT: usize = 2400;
    let tops = (0..image.height.saturating_sub(BORDER * 2).max(1)).step_by(SECTION_HEIGHT);
    tops.flat_map(|top| {
        let height = (SECTION_HEIGHT + BORDER * 2).min(image.height - top);
        let section = if height == image.height { None } else { Some(image.cropped(0, top, image.width, height)) };
        let mut keypoints = detect_in_section(section.as_ref().unwrap_or(image), pairs);
        keypoints.iter_mut().for_each(|s| s.y += top as f32);
        keypoints
    })
    .collect()
}

fn detect_in_section(image: &Gray, pairs: &[((isize, isize), (isize, isize))]) -> Vec<Keypoint> {
    /// The number of keypoints per cell is limited, so that a simple logo next to a detailed drawing gets some, too.
    const CELL_SIZE: usize = 24;
    const KEYPOINTS_PER_CELL: usize = 5;
    let (width, height) = (image.width, image.height);
    if width <= BORDER * 2 || height <= BORDER * 2 {
        return vec![];
    }
    let scores = corner_scores(image);
    let blurred = box_blurred(image);
    let mut keypoints = vec![];
    let mut candidates: Vec<(f32, usize, usize)> = vec![];
    for top in (BORDER..height - BORDER).step_by(CELL_SIZE) {
        for left in (BORDER..width - BORDER).step_by(CELL_SIZE) {
            candidates.clear();
            for y in top..(top + CELL_SIZE).min(height - BORDER) {
                for x in left..(left + CELL_SIZE).min(width - BORDER) {
                    let score = scores[y * width + x];
                    if score > 1500.0 && (y - 2..=y + 2).all(|b| scores[b * width + x - 2..=b * width + x + 2].iter().all(|v| *v <= score)) {
                        candidates.push((score, x, y));
                    }
                }
            }
            candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, x, y) in candidates.iter().take(KEYPOINTS_PER_CELL) {
                let pixel = |(dx, dy): (isize, isize)| blurred[y.wrapping_add_signed(dy) * width + x.wrapping_add_signed(dx)];
                let mut descriptor = [0u64; 4];
                for (i, (a, b)) in pairs.iter().enumerate() {
                    descriptor[i / 64] |= u64::from(pixel(*a) > pixel(*b)) << (i % 64);
                }
                keypoints.push(Keypoint { x: *x as f32, y: *y as f32, descriptor });
            }
        }
    }
    keypoints
}

impl KeypointIndex {
    /// Takes the image of each pattern with its size on a page at the finest level.
    pub fn new(patterns: &[Option<(&Gray, (usize, usize))>]) -> Self {
        let pairs = sampling_pairs();
        let mut keypoints = vec![];
        let mut counts = vec![[0; PATTERN_SCALES.len()]; patterns.len()];
        for (i, pattern) in patterns.iter().enumerate() {
            let Some((pattern, (width, height))) = pattern else { continue };
            for (size, scale) in PATTERN_SCALES.iter().enumerate() {
                let (width, height) = ((*width as f64 * scale).round() as usize, (*height as f64 * scale).round() as usize);
                // Large patterns are stored at a lower resolution. Scaling them up gives no usable keypoints.
                if width * 10 > pattern.width * 12 {
                    continue;
                }
                let scaled = pattern.resized(width, height);
                let found = detect(&scaled, &pairs);
                counts[i][size] = found.len() as u32;
                keypoints.extend(found.into_iter().map(|s| PatternKeypoint { pattern: i as u32, scale_index: size as u8, x: s.x / *scale as f32, y: s.y / *scale as f32, descriptor: s.descriptor }));
            }
        }
        let mut starts = vec![0u32; HASH_TABLES * (1 << BUCKET_BITS) + 1];
        for k in &keypoints {
            for table in 0..HASH_TABLES {
                starts[(table << BUCKET_BITS) + bucket(&k.descriptor, table) + 1] += 1;
            }
        }
        for i in 1..starts.len() {
            starts[i] += starts[i - 1];
        }
        let mut next = starts.clone();
        let mut order = vec![0u32; keypoints.len() * HASH_TABLES];
        for (i, k) in keypoints.iter().enumerate() {
            for table in 0..HASH_TABLES {
                let to = &mut next[(table << BUCKET_BITS) + bucket(&k.descriptor, table)];
                order[*to as usize] = i as u32;
                *to += 1;
            }
        }
        Self { keypoints, counts, starts, order }
    }

    /// Whether a pattern has enough keypoints to be found with them alone.
    pub fn has_enough_keypoints(&self, pattern: usize) -> bool {
        self.counts[pattern].iter().any(|c| *c >= 14)
    }

    /// Possible positions of the patterns on a page, the most likely first.
    pub fn find_hints(&self, page: &Gray) -> Vec<Hint> {
        if self.keypoints.is_empty() {
            return vec![];
        }
        let pairs = sampling_pairs();
        let mut hints: Vec<Hint> = vec![];
        for page_scale in PAGE_SCALES {
            let scaled = page.resized((page.width as f64 * page_scale).round() as usize, (page.height as f64 * page_scale).round() as usize);
            // Each pair of matching keypoints votes for a pattern, a scale and a position.
            let mut votes: Vec<(u32, u8, i32, i32, f32, f32, f32, f32)> = vec![];
            let mut last_match = vec![u32::MAX; self.keypoints.len()];
            for (n, keypoint) in detect(&scaled, &pairs).iter().enumerate() {
                let n = n as u32;
                for table in 0..HASH_TABLES {
                    let at = (table << BUCKET_BITS) + bucket(&keypoint.descriptor, table);
                    for i in &self.order[self.starts[at] as usize..self.starts[at + 1] as usize] {
                        if std::mem::replace(&mut last_match[*i as usize], n) == n {
                            continue;
                        }
                        let k = &self.keypoints[*i as usize];
                        if k.descriptor.iter().zip(&keypoint.descriptor).map(|(a, b)| (a ^ b).count_ones()).sum::<u32>() > MAX_DISTANCE {
                            continue;
                        }
                        let (x, y) = (keypoint.x / page_scale as f32, keypoint.y / page_scale as f32);
                        let scale = (PATTERN_SCALES[k.scale_index as usize] / page_scale) as f32;
                        votes.push((k.pattern, k.scale_index, ((x - k.x * scale) / 12.0).floor() as i32, ((y - k.y * scale) / 12.0).floor() as i32, k.x, k.y, x, y));
                    }
                }
            }
            votes.sort_unstable_by_key(|v| (v.0, v.1, v.2, v.3));
            let votes_for = |key: (u32, u8, i32, i32)| {
                let from = votes.partition_point(|v| (v.0, v.1, v.2, v.3) < key);
                votes[from..].iter().take_while(move |v| (v.0, v.1, v.2, v.3) == key)
            };
            let mut keys: Vec<_> = votes.iter().map(|v| (v.0, v.1, v.2, v.3)).collect();
            keys.dedup();
            for key in keys {
                // The neighboring cells are included, as the votes for one position may be split between them.
                let mut cluster: Vec<_> = [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().flat_map(|(a, b)| votes_for((key.0, key.1, key.2 + a, key.3 + b))).collect();
                let min_votes = 4.max(self.counts[key.0 as usize][key.1 as usize] as usize / 14);
                let expected_scale = (PATTERN_SCALES[key.1 as usize] / page_scale) as f32;
                // Similar letters lead to slightly wrong votes. Outliers are removed in several steps, which makes the position more exact.
                let mut position = None;
                for max_error in [6.0, 3.0, 0.0] {
                    let distinct: std::collections::BTreeSet<_> = cluster.iter().map(|v| (v.4 as i32, v.5 as i32)).collect();
                    if distinct.len() < min_votes {
                        break;
                    }
                    let cluster_size = cluster.len() as f32;
                    let mean = |of: &dyn Fn(&(u32, u8, i32, i32, f32, f32, f32, f32)) -> f32| cluster.iter().map(|v| of(v)).sum::<f32>() / cluster_size;
                    let (px, py, qx, qy) = (mean(&|v| v.4), mean(&|v| v.5), mean(&|v| v.6), mean(&|v| v.7));
                    let covariance: f32 = cluster.iter().map(|v| (v.4 - px) * (v.6 - qx) + (v.5 - py) * (v.7 - qy)).sum();
                    let variance: f32 = cluster.iter().map(|v| (v.4 - px).powi(2) + (v.5 - py).powi(2)).sum();
                    // The scale is only exact if the keypoints are far apart.
                    let scale = if variance > 400.0 { (covariance / variance).clamp(expected_scale * 0.88, expected_scale * 1.14) } else { expected_scale };
                    let (x, y) = (qx - px * scale, qy - py * scale);
                    position = Some((scale, x, y, distinct.len()));
                    cluster.retain(|v| (v.6 - v.4 * scale - x).abs().max((v.7 - v.5 * scale - y).abs()) < max_error);
                }
                let Some((scale, x, y, votes)) = position else { continue };
                hints.push(Hint { pattern: key.0 as usize, scale: f64::from(scale), x: f64::from(x), y: f64::from(y), votes });
            }
        }
        hints.sort_by(|a, b| b.votes.cmp(&a.votes));
        let mut best: Vec<Hint> = vec![];
        for hint in hints {
            let is_same_pattern = |h: &&Hint| h.pattern == hint.pattern;
            if best.iter().filter(is_same_pattern).count() < 12 && !best.iter().filter(is_same_pattern).any(|h| (h.x - hint.x).abs() < 6.0 && (h.y - hint.y).abs() < 6.0 && (h.scale / hint.scale - 1.0).abs() < 0.05) {
                best.push(hint);
            }
        }
        best
    }
}
