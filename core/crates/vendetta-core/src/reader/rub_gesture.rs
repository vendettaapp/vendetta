//! Detects the gesture for erasing: a finger that rubs from side to side, in contrast to scrolling and turning pages.

use std::sync::Mutex;

/// The minimum width of a stroke, as a fraction of the width of the screen.
const MIN_STROKE_WIDTH: f64 = 0.12;
/// The number of strokes that have to happen within `MAX_SECONDS`.
const MIN_STROKES: usize = 4;
const MAX_SECONDS: f64 = 1.6;

/// The area that the finger rubbed over, in the coordinates of its touches.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct EraseArea {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy)]
struct TouchSample {
    x: f64,
    y: f64,
    time: f64,
}

#[derive(Default)]
struct RubState {
    /// The points at which the finger changed its direction, and its current position.
    turns: Vec<TouchSample>,
    is_detected: bool,
}

/// Follows a single touch from its beginning to its end.
#[derive(uniffi::Object)]
pub struct RubTracker {
    width: f64,
    state: Mutex<RubState>,
}

#[uniffi::export]
impl RubTracker {
    /// `width` is that of the screen.
    #[uniffi::constructor]
    pub fn new(width: f64) -> Self {
        Self { width: width.max(1.0), state: Mutex::default() }
    }

    /// Returns the area once, as soon as the gesture is clear. `time` is in seconds.
    pub fn track(&self, x: f64, y: f64, time: f64) -> Option<EraseArea> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.is_detected {
            return None;
        }
        let touch = TouchSample { x, y, time };
        match state.turns[..] {
            [] => state.turns.push(touch),
            [_] => state.turns.push(touch),
            [.., before, last] => {
                let (direction, step) = (last.x - before.x, x - last.x);
                if direction * step >= 0.0 {
                    if let Some(last) = state.turns.last_mut() {
                        *last = touch;
                    }
                } else if step.abs() > self.width * 0.03 {
                    // Smaller movements back are only a trembling finger.
                    state.turns.push(touch);
                }
            }
        }
        let is_stroke = |a: &TouchSample, b: &TouchSample| (a.x - b.x).abs() >= self.width * MIN_STROKE_WIDTH && (a.y - b.y).abs() < (a.x - b.x).abs() * 0.7;
        let start = state.turns.len().checked_sub(MIN_STROKES + 1)?;
        let samples = &state.turns[start..];
        if time - samples[0].time > MAX_SECONDS || !samples.windows(2).all(|w| is_stroke(&w[0], &w[1])) {
            return None;
        }
        let edges = |value: fn(&TouchSample) -> f64| samples.iter().map(value).fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)));
        let ((left, right), (top, bottom)) = (edges(|t| t.x), edges(|t| t.y));
        state.is_detected = true;
        Some(EraseArea { left, top, right, bottom })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Moves in small steps from each point to the next, with the same time for each stroke.
    fn track_path(points: &[(f64, f64)], seconds: f64) -> Option<EraseArea> {
        let tracker = RubTracker::new(400.0);
        let mut at = 0.0;
        points.windows(2).find_map(|w| {
            (0..=10).find_map(|i| {
                at += seconds / 11.0;
                let fraction = f64::from(i) / 10.0;
                tracker.track(w[0].0 + (w[1].0 - w[0].0) * fraction, w[0].1 + (w[1].1 - w[0].1) * fraction, at)
            })
        })
    }

    #[test]
    fn rubbing_is_detected() {
        let area = track_path(&[(100.0, 300.0), (250.0, 310.0), (110.0, 320.0), (260.0, 330.0), (100.0, 340.0)], 0.2).unwrap();
        assert!(area.left <= 101.0 && area.right >= 259.0 && area.top <= 301.0 && area.bottom > 325.0, "{area:?}");
    }
    #[test]
    fn scrolling_and_turning_are_not_rubbing() {
        assert_eq!(track_path(&[(200.0, 700.0), (210.0, 100.0), (200.0, 700.0), (215.0, 100.0), (200.0, 700.0)], 0.2), None, "scrolling up and down");
        assert_eq!(track_path(&[(300.0, 400.0), (60.0, 410.0)], 0.2), None, "turning a page");
        assert_eq!(track_path(&[(300.0, 400.0), (60.0, 410.0), (300.0, 400.0)], 0.2), None, "turning a page and going back");
        assert_eq!(track_path(&[(200.0, 400.0), (215.0, 400.0), (200.0, 400.0), (215.0, 400.0), (200.0, 400.0), (215.0, 400.0)], 0.1), None, "a trembling finger");
        assert_eq!(track_path(&[(100.0, 300.0), (250.0, 310.0), (110.0, 320.0), (260.0, 330.0), (100.0, 340.0)], 0.8), None, "too slow");
    }
}
