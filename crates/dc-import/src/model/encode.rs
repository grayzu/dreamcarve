// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The picture a heightmap model stores (`docs/specs/phase-7/design.md`,
//! "Reading a picture"): whatever format the heights came in, a 16-bit
//! grayscale PNG, so a 16-bit source keeps its 65,536 levels. Beside
//! [`crate::bitmap::encode`], which writes a bitmap's 8-bit one; no I/O,
//! so `dc-job` and both shells reach it.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use png::{BitDepth, ColorType, Encoder};

use super::Gray16;
use crate::ImportError;
use crate::bitmap::{BITMAP_PNG_COMPRESSION, check_size};

/// `picture` as a 16-bit grayscale PNG, its top row first, compressed as
/// a bitmap's is. [`super::read_heights`] reads it back to the same
/// samples.
///
/// # Errors
///
/// [`ImportError::ImageTooLarge`] for a side above
/// [`dc_project::MAX_BITMAP_SIDE_PX`], and [`ImportError::ImageDecode`]
/// when a side is 0, `picture` does not hold `width_px × height_px`
/// samples, or the encoder fails.
pub fn encode_heights(picture: &Gray16) -> Result<Vec<u8>, ImportError> {
    let (width_px, height_px) = (picture.width_px, picture.height_px);
    check_size(width_px, height_px)?;
    let count = usize::try_from(u64::from(width_px) * u64::from(height_px)).ok();
    if count != Some(picture.samples.len()) {
        return Err(ImportError::ImageDecode {
            reason: format!(
                "{} samples do not fill a {width_px} × {height_px} px picture",
                picture.samples.len()
            ),
        });
    }
    let encode_error = |err: png::EncodingError| ImportError::ImageDecode {
        reason: format!("PNG encoder: {err}"),
    };
    // A PNG's 16-bit samples are big-endian.
    let bytes: Vec<u8> = picture
        .samples
        .iter()
        .flat_map(|sample| sample.to_be_bytes())
        .collect();
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, width_px, height_px);
    encoder.set_color(ColorType::Grayscale);
    encoder.set_depth(BitDepth::Sixteen);
    // The level first: `set_compression` also picks a filter, which the
    // next line replaces, as the bitmap's encoder does.
    encoder.set_compression(BITMAP_PNG_COMPRESSION);
    encoder.set_filter(png::Filter::Sub);
    let mut writer = encoder.write_header().map_err(encode_error)?;
    writer.write_image_data(&bytes).map_err(encode_error)?;
    writer.finish().map_err(encode_error)?;
    Ok(out)
}

/// [`encode_heights`] as the text a heightmap model's picture holds
/// ([`dc_project::PictureData`]): base64, standard alphabet, padded, one
/// line.
///
/// # Errors
///
/// As [`encode_heights`].
pub fn stored_heights(picture: &Gray16) -> Result<String, ImportError> {
    Ok(STANDARD.encode(encode_heights(picture)?))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::unwrap_used,
        reason = "test code reports failure by panicking"
    )]

    use super::super::{ModelFormat, read_heights};
    use super::*;

    /// A heightmap keeps its 65,536 levels (functional spec, acceptance
    /// 165): levels an 8-bit picture cannot hold come back from the
    /// stored PNG as they went in, and the PNG says 16 bits.
    #[test]
    fn a_sixteen_bit_picture_keeps_its_levels() {
        let picture = Gray16 {
            width_px: 3,
            height_px: 2,
            samples: vec![0, 1, 255, 256, 43_690, 65_535],
        };
        let png = encode_heights(&picture).expect("encodes");
        let read = read_heights(&png, ModelFormat::Png).expect("reads back");
        assert_eq!(read.picture, picture);
        assert!(read.notes.is_empty(), "{:?}", read.notes);
        let stored = dc_project::PictureData::new(stored_heights(&picture).expect("stores"));
        let header = stored.header().expect("a model's picture");
        assert_eq!((header.width_px, header.height_px), (3, 2));
        assert_eq!(header.bit_depth, 16);
    }

    /// The samples must fill the picture, and its sides are a bitmap's.
    #[test]
    fn a_picture_that_is_not_its_size_is_refused() {
        let short = Gray16 {
            width_px: 2,
            height_px: 2,
            samples: vec![0; 3],
        };
        assert!(matches!(
            encode_heights(&short),
            Err(ImportError::ImageDecode { .. })
        ));
        let empty = Gray16 {
            width_px: 0,
            height_px: 2,
            samples: Vec::new(),
        };
        assert!(matches!(
            encode_heights(&empty),
            Err(ImportError::ImageDecode { .. })
        ));
    }
}
