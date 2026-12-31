//! Finds what the user wants to hide on a page: the part below the finger, or all of the marked area.

use super::grayscale::Gray;
use super::spreads::PageRegion;
use super::page_edges::{GrayscaleImage, PixelRect, rows_without_gaps};
use super::page_analysis::PageProcessing;
use super::rub_gesture::EraseArea;
use super::erasing::is_uniform;

/// Converts an area on the screen to one on the original page, which may be shown cropped, without gaps, rotated or split. Both are fractions from 0 to 1.
#[uniffi::export]
pub fn map_area_to_page(copy: GrayscaleImage, area: EraseArea, region: PageRegion, processing: PageProcessing) -> EraseArea {
    let EraseArea { left, top, right, bottom } = area;
    let mut area = match region {
        PageRegion::Whole => area,
        PageRegion::Left => EraseArea { left: left / 2.0, right: right / 2.0, ..area },
        PageRegion::Right => EraseArea { left: 0.5 + left / 2.0, right: 0.5 + right / 2.0, ..area },
        PageRegion::Rotated => EraseArea { left: top, top: 1.0 - right, right: bottom, bottom: 1.0 - left },
        PageRegion::RotatedLeft => EraseArea { left: 1.0 - bottom, top: left, right: 1.0 - top, bottom: right },
        PageRegion::StackedRightFirst | PageRegion::StackedLeftFirst => {
            let is_below = top + bottom > 1.0;
            let side = if is_below == (region == PageRegion::StackedRightFirst) { 0.0 } else { 0.5 };
            let down = |v: f64| (v * 2.0 - f64::from(u8::from(is_below))).clamp(0.0, 1.0);
            EraseArea { left: side + left / 2.0, top: down(top), right: side + right / 2.0, bottom: down(bottom) }
        }
    };
    let (full_width, full_height) = (copy.original_width, copy.original_height);
    let full_rect = PixelRect { x: 0, y: 0, width: full_width, height: full_height };
    let crop_rect = processing.crop_rect(&copy.cropped(full_rect)).unwrap_or(full_rect);
    if processing.shortens_gaps {
        let rows = rows_without_gaps(&copy.cropped(crop_rect));
        let total: u32 = rows.iter().map(|r| r.end - r.start).sum();
        let with_gaps = |v: f64| {
            let mut left = v * f64::from(total);
            for row in &rows {
                let height = f64::from(row.end - row.start);
                if left <= height {
                    return (f64::from(row.start) + left) / f64::from(crop_rect.height);
                }
                left -= height;
            }
            1.0
        };
        if total > 0 {
            (area.top, area.bottom) = (with_gaps(area.top), with_gaps(area.bottom));
        }
    }
    let to_page_rect = |v: f64, start: u32, size: u32, full: u32| (f64::from(start) + v * f64::from(size)) / f64::from(full.max(1));
    EraseArea {
        left: to_page_rect(area.left, crop_rect.x, crop_rect.width, full_width),
        top: to_page_rect(area.top, crop_rect.y, crop_rect.height, full_height),
        right: to_page_rect(area.right, crop_rect.x, crop_rect.width, full_width),
        bottom: to_page_rect(area.bottom, crop_rect.y, crop_rect.height, full_height),
    }
}

/// Finds the area that the user means by rubbing over `area`, which is in fractions of the page. The whole page if no part is separated from the rest.
#[uniffi::export]
pub fn find_erase_target(copy: GrayscaleImage, area: EraseArea) -> PixelRect {
    let full_rect = PixelRect { x: 0, y: 0, width: copy.original_width, height: copy.original_height };
    let (full_width, full_height) = (copy.original_width, copy.original_height);
    let Some(page) = copy.to_gray().filter(|p| p.width >= 8 && p.height >= 8) else { return full_rect };
    let (height, width) = (page.height, page.width);
    let uniform_rows: Vec<bool> = (0..height).map(|y| is_uniform(page.row(y))).collect();
    let row = |v: f64| ((v * height as f64) as usize).min(height - 1);
    let (first, last) = (row(area.top.min(area.bottom)), row(area.top.max(area.bottom)));
    let scale = f64::from(full_width) / width as f64;
    let to_rect = |(left, top, right, bottom): (usize, usize, usize, usize)| {
        let x = (left as f64 * scale) as u32;
        let y = ((top as f64 * scale) as u32).min(full_height.saturating_sub(1));
        PixelRect { x, y, width: ((right as f64 * scale).ceil() as u32).min(full_width) - x, height: ((bottom as f64 * scale).ceil() as u32).min(full_height) - y }
    };
    let column = |v: f64| ((v * width as f64) as usize).min(width - 1);
    let (left, right) = (column(area.left.min(area.right)), column(area.left.max(area.right)));
    if let Some(overlay) = bordered_overlay(&page, (left, first, right, last)) {
        return to_rect(overlay);
    }
    // The closest content counts if the finger was next to it.
    let closest_content = |y: usize| (0..height).filter(|o| !uniform_rows[*o]).min_by_key(|o| o.abs_diff(y));
    let (Some(first), Some(last)) = (closest_content(first), closest_content(last)) else { return full_rect };

    // At the edge of a box most pixels of a row differ from the next one. Compression blurs the edge, so it may be spread over two rows.
    let row_difference = |y: usize| -> (u32, usize) {
        let (above, below) = (page.row(y - 1), page.row((y + 1).min(height - 1)));
        above.iter().zip(below).fold((0, 0), |(sum, changed_pixels), (a, b)| (sum + u32::from(a.abs_diff(*b)), changed_pixels + usize::from(a.abs_diff(*b) > 14)))
    };
    let differences: Vec<(u32, usize)> = (0..height).map(|y| if y == 0 { (0, 0) } else { row_difference(y) }).collect();
    let is_seam = |y: usize| {
        let (sum, changed_pixels) = differences[y];
        let mut nearby: Vec<u32> = (y.saturating_sub(12)..(y + 13).min(height)).filter(|o| o.abs_diff(y) > 2).map(|o| differences[o].0).collect();
        nearby.sort_unstable();
        let typical = nearby.get(nearby.len() * 3 / 4).copied().unwrap_or(0);
        changed_pixels * 100 > width * 60 && sum > typical * 5 / 2 && sum >= differences[y - 1].0
    };
    let gap = (width / 18).max(8);
    let up_seam = (1..=first).rev().take(width * 3 / 2).find(|y| is_seam(*y));
    let down_seam = (last + 1..height).take(width * 3 / 2).find(|y| is_seam(*y));
    let up_gap = (0..first).rev().find(|y| uniform_rows[y.saturating_sub(gap - 1)..=*y].iter().all(|p| *p)).map(|y| y + 1);
    let down_gap = (last..height).find(|y| uniform_rows[*y..(*y + gap).min(height)].iter().all(|p| *p));
    let edge = |y: usize| page.row(y)[width / 40 + 1];
    // A box has a uniform background up to its edges, so gaps between its lines of text don't end it.
    let box_rows = match (up_seam.unwrap_or(0), down_seam.unwrap_or(height)) {
        (a, b) if (up_seam.is_some() || down_seam.is_some()) && b > a + 4 && edge(a + 2).abs_diff(edge(b - 3)) < 16 && b - a < width * 3 / 2 => Some((a, b)),
        _ => None,
    };
    // If there is something next to the box, it isn't a banner, and the user probably means an isolated logo.
    let is_banner = box_rows.is_some_and(|(a, b)| page.row(a + 2)[width - width / 40 - 2].abs_diff(edge(a + 2)) < 16 && page.row(b - 3)[width - width / 40 - 2].abs_diff(edge(b - 3)) < 16);
    let isolated = if is_banner { None } else { isolated_shape(&page, (left, first, right, last)) };
    let (top, bottom) = box_rows.unwrap_or_else(|| {
        let top = up_gap.unwrap_or(0).max(up_seam.unwrap_or(0));
        let bottom = down_gap.unwrap_or(height).min(down_seam.unwrap_or(height));
        (top, bottom)
    });
    if bottom <= top || (bottom - top) * 10 > height * 9 {
        return isolated.map_or(full_rect, to_rect);
    }
    let is_blank = |x: usize| is_uniform(&(top..bottom).map(|y| page.row(y)[x]).collect::<Vec<_>>());
    let (mut left, mut right) = (0, width);
    if box_rows.is_none() {
        let margin = width / 60 + 1;
        left = (0..width).find(|x| !is_blank(*x)).unwrap_or(0).saturating_sub(margin);
        right = ((0..width).rfind(|x| !is_blank(*x)).unwrap_or(width - 1) + 1 + margin).min(width);
        if (right - left) * 100 > width * 85 {
            (left, right) = (0, width);
        }
    }
    if (left, right) == (0, width)
        && let Some(isolated) = isolated
    {
        return to_rect(isolated);
    }
    to_rect((left, top, right, bottom))
}

/// The bounds of a small isolated shape, such as a logo next to a drawing or in a speech bubble, as left, top, right, bottom.
fn isolated_shape(page: &Gray, (left, top, right, bottom): (usize, usize, usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = (page.width, page.height);
    // The gaps between the letters of a logo are smaller than this.
    let gap = (width / 50).max(4);
    let max_size = width * 45 / 100;
    let pixel = |x: usize, y: usize| page.pixels[y * width + x];
    let is_drawn = |x: usize, y: usize| pixel(x, y).abs_diff(pixel((x + 1).min(width - 1), y)) > 9 || pixel(x, y).abs_diff(pixel(x, (y + 1).min(height - 1))) > 9;
    let has_content = |across: std::ops::Range<usize>, down: std::ops::Range<usize>| down.clone().any(|y| across.clone().any(|x| is_drawn(x, y)));
    let (inset_x, inset_y) = ((right - left) / 4, (bottom - top) / 4);
    let (mut left, mut top, mut right, mut bottom) = (left + inset_x, top + inset_y, (right - inset_x).max(left + inset_x + 1), (bottom - inset_y).max(top + inset_y + 1));
    loop {
        let before = (left, top, right, bottom);
        // The area grows to the outermost content within the gap, but not into the empty space around it.
        let up = top.saturating_sub(gap);
        top = (up..top).find(|y| has_content(left..right, *y..*y + 1)).unwrap_or(top);
        bottom = (bottom..(bottom + gap).min(height)).rfind(|y| has_content(left..right, *y..*y + 1)).map_or(bottom, |y| y + 1);
        let far = left.saturating_sub(gap);
        left = (far..left).find(|x| has_content(*x..*x + 1, top..bottom)).unwrap_or(left);
        right = (right..(right + gap).min(width)).rfind(|x| has_content(*x..*x + 1, top..bottom)).map_or(right, |x| x + 1);
        if right - left > max_size || bottom - top > max_size {
            return None;
        }
        if before == (left, top, right, bottom) {
            break;
        }
    }
    // The user usually rubs over more than a small shape.
    let columns = |x: &usize| has_content(*x..*x + 1, top..bottom);
    let (left, right) = ((left..right).find(columns)?, (left..right).rfind(columns)? + 1);
    let rows = |y: &usize| has_content(left..right, *y..*y + 1);
    let (top, bottom) = ((top..bottom).find(rows)?, (top..bottom).rfind(rows)? + 1);
    (right - left > width / 20 && bottom - top > width / 40).then(|| (left.saturating_sub(2), top.saturating_sub(2), (right + 3).min(width), (bottom + 3).min(height)))
}

/// The bounds of a shape with its own border that covers a drawing, such as a logo with a box, as left, top, right, bottom.
fn bordered_overlay(page: &Gray, (left, top, right, bottom): (usize, usize, usize, usize)) -> Option<(usize, usize, usize, usize)> {
    let (width, height) = (page.width, page.height);
    if (right - left) * 100 > width * 60 {
        return None;
    }
    // The user usually rubs over more than a small shape.
    let (inset_x, inset_y) = ((right - left) / 4, (bottom - top) / 4);
    let (left, top, right, bottom) = (left + inset_x, top + inset_y, right - inset_x, bottom - inset_y);
    let pixel = |x: usize, y: usize| page.pixels[y * width + x];
    let is_line = |marks: usize, count: usize| marks * 100 >= count.max(1) * 85;
    let is_vertical_edge = |x: usize, (top, bottom): (usize, usize)| is_line((top..bottom).filter(|y| pixel(x, *y).abs_diff(pixel(x - 1, *y)) > 16).count(), bottom - top);
    let is_horizontal_edge = |y: usize, (left, right): (usize, usize)| is_line((left..right).filter(|x| pixel(*x, y).abs_diff(pixel(*x, y - 1)) > 16).count(), right - left);
    let max_distance = width * 2 / 5;
    // Searches from the center to the first line, and to its outer side if the line is thick.
    let edge_before = |from: usize, is_edge: &dyn Fn(usize) -> bool| {
        let first = (1..=from).rev().take(max_distance).find(|v| is_edge(*v))?;
        (first.saturating_sub(5).max(1)..=first).find(|v| is_edge(*v))
    };
    let edge_after = |from: usize, end: usize, is_edge: &dyn Fn(usize) -> bool| {
        let first = (from..end).take(max_distance).find(|v| is_edge(*v))?;
        (first..(first + 6).min(end)).rfind(|v| is_edge(*v))
    };
    // An edge close to the finger can also be a stroke of a letter. So each edge has to span the full distance between the edges next to it.
    let find_box = |middle_x: usize, middle_y: usize| {
        let (mut columns, mut rows) = ((left, right + 1), (0, 0));
        for _ in 0..4 {
            let new_rows = (edge_before(middle_y, &|y| is_horizontal_edge(y, columns))?, edge_after(middle_y + 1, height, &|y| is_horizontal_edge(y, columns))?);
            let new_columns = (edge_before(middle_x, &|x| is_vertical_edge(x, new_rows))?, edge_after(middle_x + 1, width, &|x| is_vertical_edge(x, new_rows))?);
            let is_same = (new_columns, new_rows) == (columns, rows);
            (columns, rows) = (new_columns, new_rows);
            if is_same {
                break;
            }
        }
        let ((left, right), (top, bottom)) = (columns, rows);
        (right - left > width / 20 && bottom - top > width / 40 && (right - left) * 100 < width * 85).then_some((left, top, right, bottom))
    };
    // The finger may be slightly beside its target, so the smallest shape close to it is chosen.
    let (middle_x, middle_y, reach) = ((left + right) / 2, (top + bottom) / 2, width / 40);
    let starts = [middle_y, middle_y.saturating_sub(reach), middle_y + reach, middle_y.saturating_sub(reach * 2), middle_y + reach * 2];
    starts.into_iter().filter(|y| (1..height - 1).contains(y)).filter_map(|y| find_box(middle_x, y)).min_by_key(|(left, top, right, bottom)| (right - left) * (bottom - top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::erasing::tests::{WIDTH, copy, drawing, is_close, stacked, with_gap};

    #[test]
    fn areas_on_the_screen_are_mapped_to_the_page() {
        // A border of 20 on every side, and a gap of 100 in the middle.
        let pixels = (0..300usize).flat_map(|y| (0..120usize).map(move |x| {
            let is_drawn = (20..100).contains(&x) && (20..280).contains(&y) && !(100..200).contains(&y);
            if is_drawn && (x + y) % 2 == 0 { 0 } else { 255 }
        })).collect::<Vec<u8>>();
        let copy = || GrayscaleImage { pixels: pixels.clone(), width: 120, original_width: 240, original_height: 600 };
        let area = |left, top, right, bottom| EraseArea { left, top, right, bottom };
        let is_near = |a: EraseArea, b: EraseArea| [(a.left, b.left), (a.top, b.top), (a.right, b.right), (a.bottom, b.bottom)].iter().all(|(a, b)| (a - b).abs() < 0.02);
        let processing = |crops, shortens_gaps| PageProcessing { crops, shortens_gaps, ..Default::default() };
        let full_area = area(0.0, 0.0, 1.0, 1.0);
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, processing(false, false)), full_area));
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, processing(true, true)), area(20.0 / 120.0, 20.0 / 300.0, 100.0 / 120.0, 280.0 / 300.0)));
        let sides = PageProcessing { crops: true, crops_sides_only: true, ..Default::default() };
        assert!(is_near(map_area_to_page(copy(), full_area, PageRegion::Whole, sides), area(20.0 / 120.0, 0.0, 100.0 / 120.0, 1.0)), "only the sides were cropped");
        // An area below the removed gap.
        let mapped = map_area_to_page(copy(), area(0.0, 0.9, 1.0, 0.95), PageRegion::Whole, processing(true, true));
        assert!(mapped.top > 0.75 && mapped.bottom < 0.94, "{mapped:?}");
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::Right, processing(false, false)), area(0.6, 0.1, 0.7, 0.3)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::Rotated, processing(false, false)), area(0.1, 0.6, 0.3, 0.8)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::RotatedLeft, processing(false, false)), area(0.7, 0.2, 0.9, 0.4)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::StackedRightFirst, processing(false, false)), area(0.6, 0.2, 0.7, 0.6)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.6, 0.4, 0.8), PageRegion::StackedRightFirst, processing(false, false)), area(0.1, 0.2, 0.2, 0.6)));
        assert!(is_near(map_area_to_page(copy(), area(0.2, 0.1, 0.4, 0.3), PageRegion::StackedLeftFirst, processing(false, false)), area(0.1, 0.2, 0.2, 0.6)));
    }

    #[test]
    fn the_erase_target_is_the_separate_part_below_the_finger() {
        let white = |height: usize| Gray::new(vec![255; WIDTH * height], WIDTH).unwrap();
        let rubbed = |top: f64, bottom: f64| EraseArea { left: 0.2, top, right: 0.8, bottom };
        // Between two gaps.
        let page = stacked(&[&drawing(100, 1), &white(30), &drawing(50, 2), &white(30), &drawing(90, 3)]);
        let frame = find_erase_target(copy(&page), rubbed(0.47, 0.52));
        assert!(is_close(frame.y, 650) && is_close(frame.y + frame.height, 900) && frame.width == 1000, "{frame:?}");
        // Between two edges across the full width.
        let dark = Gray::new((0..WIDTH * 50).map(|i| if i % 9 == 0 && (WIDTH * 20..WIDTH * 28).contains(&i) { 250 } else { 10 }).collect(), WIDTH).unwrap();
        let light = |seed| Gray { pixels: drawing(100, seed).pixels.iter().map(|v| 128 + v / 2).collect(), width: WIDTH, height: 100 };
        let page = stacked(&[&light(4), &dark, &light(5)]);
        let frame = find_erase_target(copy(&page), rubbed(0.48, 0.5));
        assert!(is_close(frame.y, 500) && is_close(frame.y + frame.height, 750), "{frame:?}");
        // A box with a border above a drawing, also if the finger was partly below it.
        let mut page = drawing(300, 6);
        for (inset, shade) in [(0, 250), (2, 30)] {
            for y in 200 + inset..240 - inset {
                page.pixels[y * WIDTH + 110 + inset..y * WIDTH + 180 - inset].fill(shade);
            }
        }
        for y in [0.7, 0.75, 0.795] {
            let frame = find_erase_target(copy(&page), EraseArea { left: 0.6, top: y, right: 0.88, bottom: y + 0.01 });
            assert!(is_close(frame.x, 550) && is_close(frame.x + frame.width, 900) && is_close(frame.y, 1000) && is_close(frame.y + frame.height, 1200), "{y} {frame:?}");
        }
        // An isolated logo next to a drawing.
        let mut page = with_gap(9);
        for y in 160..185 {
            for x in 90..150 {
                page.pixels[y * WIDTH + x] = ((x / 3 * 31 + y / 3 * 17) * 2_654_435_761 >> 9) as u8 / 2;
            }
        }
        let frame = find_erase_target(copy(&page), EraseArea { left: 0.5, top: 0.55, right: 0.72, bottom: 0.57 });
        assert!(is_close(frame.x, 445) && is_close(frame.x + frame.width, 755) && is_close(frame.y, 795) && is_close(frame.y + frame.height, 930), "{frame:?}");
        // Nothing separates a part from the rest.
        let even = Gray::new((0..WIDTH * 90).map(|i| (i % WIDTH * 37 % 200) as u8).collect(), WIDTH).unwrap();
        let frame = find_erase_target(copy(&even), rubbed(0.4, 0.6));
        assert_eq!((frame.y, frame.width, frame.height), (0, 1000, 450));
    }
}
