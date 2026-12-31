//! The limit for the size of images. A file of a few kilobytes can claim to have a billion pixels.

use crate::Result;
use crate::sources::archives::too_large_error;

/// Decoded, this many pixels take 600 MB. The longest strips have about 100 million.
const MAX_PIXELS: u64 = 150_000_000;

/// Fails if an image is so large that decoding it could end the app, even when it is scaled down meanwhile. For before it is decoded.
#[uniffi::export]
pub fn check_image_size(width: u32, height: u32) -> Result<()> {
    if u64::from(width) * u64::from(height) > MAX_PIXELS { Err(too_large_error()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_strips_are_allowed_and_absurd_sizes_are_not() {
        assert_eq!([(800, 100_000), (10_000, 14_000), (0, 0)].map(|(width, height)| check_image_size(width, height)), [Ok(()), Ok(()), Ok(())]);
        assert_eq!([(50_000, 50_000), (u32::MAX, u32::MAX)].map(|(width, height)| check_image_size(width, height).is_err()), [true, true]);
    }
}
