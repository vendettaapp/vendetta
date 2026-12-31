//! How smoothly the app is drawn, for the display on the Debug page and for the log.

use super::{LogOption, is_recording};

/// A wait that most people notice, in milliseconds.
const NOTICEABLE: f64 = 50.0;
/// The log has seconds in which more than this part of the frames is missing, or in which one wait is noticeable.
const LOGGED_PART: f64 = 0.1;

/// About a second of frames.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FrameReport {
    /// Such as "60 fps", or "41 fps · −19 · 84 ms" with the frames that are missing and the longest wait.
    pub text: String,
    pub is_slow: bool,
    /// For the log, if it is bad enough and the user turned that on. The app adds where the user was.
    pub log_message: Option<String>,
}

/// `waits` are the times between frames in milliseconds.
#[uniffi::export]
pub fn report_frames(waits: Vec<f64>) -> FrameReport {
    let mut report = describe(&waits);
    if !is_recording(LogOption::Frames) {
        report.log_message = None;
    }
    report
}

fn describe(waits: &[f64]) -> FrameReport {
    let mut sorted = waits.to_vec();
    sorted.sort_by(f64::total_cmp);
    // Screens change their own speed, so the usual wait counts and not the shortest one.
    let (Some(usual), Some(longest)) = (sorted.get(sorted.len() / 2).copied().filter(|w| *w > 0.0), sorted.last().copied()) else {
        return FrameReport { text: "– fps".into(), is_slow: false, log_message: None }; // not translated
    };
    let shown = waits.len() as f64;
    let seconds = waits.iter().sum::<f64>() / 1000.0;
    let rate = (shown / seconds).round();
    let missing: f64 = waits.iter().map(|w| (w / usual).round() - 1.0).filter(|m| *m > 0.0).sum();
    if missing == 0.0 {
        return FrameReport { text: format!("{rate} fps"), is_slow: false, log_message: None };
    }
    let is_slow = longest >= NOTICEABLE;
    FrameReport {
        text: format!("{rate} fps · −{missing} · {longest:.0} ms"),
        is_slow,
        log_message: (is_slow || missing > (shown + missing) * LOGGED_PART)
            .then(|| format!("Only {rate} of {:.0} frames per second: {missing} were dropped, the longest wait was {longest:.0} ms", 1000.0 / usual)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_missing_frames() {
        assert_eq!(describe(&[16.7; 60]), FrameReport { text: "60 fps".into(), is_slow: false, log_message: None });
        // A little early or late is no missing frame.
        assert_eq!(describe(&[16.0, 17.4, 16.7, 20.0]).log_message, None);

        let mut stalled = [8.33; 80].to_vec();
        stalled.push(83.3);
        let report = describe(&stalled);
        assert_eq!((report.text.as_str(), report.is_slow), ("108 fps · −9 · 83 ms", true));
        assert_eq!(report.log_message.unwrap(), "Only 108 of 120 frames per second: 9 were dropped, the longest wait was 83 ms");
        assert!(!describe(&[]).is_slow && !describe(&[0.0]).is_slow);
    }

    #[test]
    fn logs_only_what_can_be_felt() {
        let with_missing = |count: usize| describe(&[vec![8.33; 100], vec![16.7; count]].concat());
        assert!(with_missing(5).text.contains('−') && with_missing(5).log_message.is_none());
        assert!(with_missing(15).log_message.is_some() && !with_missing(15).is_slow);
        assert_eq!(report_frames([vec![8.33; 100], vec![90.0]].concat()).log_message, None, "it is off");
    }
}
