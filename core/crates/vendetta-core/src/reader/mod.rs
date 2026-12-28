//! What the reader does with pages.

pub(crate) mod chapter_transitions;
pub(crate) mod crop_windows;
pub(crate) mod cropping;
pub(crate) mod downscaling;
pub(crate) mod erasing;
pub(crate) mod favorites;
mod grayscale;
pub(crate) mod hidden_pages;
pub(crate) mod inpainting;
pub(crate) mod inputs;
mod keypoints;
pub(crate) mod long_strips;
pub(crate) mod notices;
pub(crate) mod opening;
pub(crate) mod page_analysis;
pub(crate) mod page_edges;
pub(crate) mod page_marks;
pub(crate) mod page_retries;
pub(crate) mod panels;
mod patterns;
mod repeated_parts;
pub(crate) mod rub_gesture;
pub(crate) mod session;
pub(crate) mod spreads;
pub(crate) mod status_line;
