// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Pictures of heights: a PNG, a JPEG or a TIFF read to 16-bit gray
//! (`docs/specs/phase-7/design.md`, "Data model → dc-import" and
//! "Algorithms → Reading a picture"; functional 132, acceptance 165 and
//! 166).
//!
//! [`read_heights`] gives every format's samples as one [`Gray16`]: rows
//! from the picture's top, 0 black to 65,535 white. What white and black
//! mean in millimetres is the model's to say, not the reader's.
//!
//! - **PNG** (`png`): 16-bit gray as it is, 8-bit gray × 257 (so 255 is
//!   65,535), low bit depths and palettes expanded by the decoder. This
//!   is a 16-bit path beside [`crate::bitmap`], which keeps a sample's
//!   high byte alone.
//! - **JPEG** (`zune-jpeg`): read as a bitmap is ([`crate::bitmap::import`]),
//!   × 257.
//! - **TIFF** (`tiff`, decode only): the first image of the file, in
//!   strips or tiles, uncompressed, LZW, Deflate or PackBits. 8- and
//!   16-bit unsigned gray as a PNG's, and RGB of either depth. Gray of
//!   32-bit float, and of 16- or 32-bit signed integers, which is how
//!   elevation and depth data is published, is spread between its least
//!   and greatest value ([`HeightsFile::value_range`]). Georeferencing
//!   tags are not read: the footprint is the width the user gives. Any
//!   other layout is refused with its name.
//!
//! Colour is read by its brightness: Rec. 601 luminance of the channels
//! at 16 bits, after laying the pixel on white by its alpha, which is
//! [`crate::bitmap`]'s rule at twice the depth, with its two warnings.
//!
//! A picture is untrusted input. Its header is read first, and a side
//! over [`MAX_BITMAP_SIDE_PX`] is refused before any pixel is decoded;
//! each decoder then runs under limits of its own. A TIFF's first
//! directory is walked here before the `tiff` crate sees the file
//! ([`first_directory`]), so the size is known and no entry the decoder
//! reads can claim more values than a picture of that size has use for.
//! Pure: bytes in, values out.

use std::io::Cursor;

use dc_project::MAX_BITMAP_SIDE_PX;
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use super::ModelFormat;
use crate::bitmap::{self, ImageFormat, PNG_DECODER_LIMIT_BYTES};
use crate::{ImportError, ImportWarning};

/// The most the TIFF decoder may hold in one buffer, bytes: what a
/// picture of [`MAX_BITMAP_SIDE_PX`] a side takes at 32 bits a sample,
/// 256 MiB. It bounds the decoded image, a compressed strip or tile, and
/// any one tag's values. A larger picture of 16-bit RGB (six bytes a
/// pixel) is refused by it.
pub const TIFF_DECODER_LIMIT_BYTES: usize = (MAX_BITMAP_SIDE_PX as usize).pow(2) * 4;

/// The most values one entry of a TIFF's first directory may hold, where
/// the entry is one the decoder reads (a baseline or extension tag, or
/// the no-data tag): a strip offset for every row is 8,192, and a tile
/// offset for every 8 × 8 tile of the largest picture is this, 1,048,576.
/// Private tags (32768 and above: colour profiles, georeferencing,
/// metadata) are never read, so they may be any size.
pub const TIFF_MAX_TAG_VALUES: u64 = (MAX_BITMAP_SIDE_PX as u64 / 8).pow(2);

/// The most entries a TIFF's first directory may have: what a classic
/// TIFF's 16-bit count can say, held for a BigTIFF too.
const TIFF_MAX_DIRECTORY_ENTRIES: u64 = 65_535;

/// GDAL's no-data tag (`GDAL_NODATA`, 42113): the value that marks a
/// cell with no data, as ASCII text.
const TAG_GDAL_NODATA: u16 = 42_113;

/// The first private tag: from here on a tag is a program's own.
const FIRST_PRIVATE_TAG: u16 = 32_768;

/// The greatest sample.
const WHITE: u16 = u16::MAX;

/// A picture of heights: 16-bit gray samples, row-major from the
/// picture's top row, 0 black to 65,535 white. `samples` holds `width_px
/// × height_px` of them; the sample of column `i`, row `j` is at `j ×
/// width_px + i`.
///
/// The top row comes first, as in [`dc_project::Grayscale`] and in the
/// PNG a heightmap model stores, whose top row is the model's highest Y.
/// Nothing is flipped here: placing the rows in Y-up space is the
/// model's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gray16 {
    /// Samples per row.
    pub width_px: u32,
    /// Rows.
    pub height_px: u32,
    /// The samples, top row first.
    pub samples: Vec<u16>,
}

/// What [`read_heights`] read.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightsFile {
    /// The picture, whatever the file's format and depth.
    pub picture: Gray16,
    /// The values black (0) and white (65,535) stood for, in the file's
    /// own units, when the file is a TIFF of 32-bit float or signed
    /// samples: its least and greatest value. `None` for every other
    /// file, whose samples are gray levels and stand for nothing.
    pub value_range: Option<(f64, f64)>,
    /// What was converted on the way; the picture is still usable. In
    /// this order: [`ImportWarning::ImageAlphaFlattened`],
    /// [`ImportWarning::ImageColourConverted`],
    /// [`ImportWarning::HeightsNoData`].
    pub notes: Vec<ImportWarning>,
}

/// Reads a picture of heights in the given format ([`super::sniff`]) to
/// 16-bit gray.
///
/// A TIFF of 32-bit float or of signed samples is spread between its
/// least value `lo` and its greatest `hi`: a sample `v` becomes
/// `round((v − lo) / (hi − lo) × 65535)`, and
/// [`HeightsFile::value_range`] is `(lo, hi)`. A sample that is the
/// file's no-data value (GDAL's tag 42113) or not a finite number takes
/// no part in `lo` and `hi`, becomes 0, and is counted in
/// [`ImportWarning::HeightsNoData`].
///
/// # Errors
///
/// [`ImportError::NotAPicture`] for a mesh format;
/// [`ImportError::ImageTooLarge`] when the header says a side is above
/// [`MAX_BITMAP_SIDE_PX`], before any pixel is decoded;
/// [`ImportError::HeightsFlat`] for a float or signed TIFF whose values
/// are all one number, or that has none; and
/// [`ImportError::ImageDecode`] for anything else that cannot be read:
/// bytes of another format, a truncated or corrupt file, no pixels, a
/// TIFF sample layout that is not read (named in the reason), a decoder
/// limit, or no memory for the picture. A refused file gives nothing.
pub fn read_heights(bytes: &[u8], format: ModelFormat) -> Result<HeightsFile, ImportError> {
    let signatures: &[&[u8]] = match format {
        ModelFormat::Png => &[b"\x89PNG\r\n\x1a\n"],
        ModelFormat::Jpeg => &[b"\xff\xd8\xff"],
        ModelFormat::Tiff => &[b"II*\0", b"MM\0*", b"II+\0", b"MM\0+"],
        ModelFormat::Stl | ModelFormat::Obj | ModelFormat::ThreeMf | ModelFormat::Svg => {
            return Err(ImportError::NotAPicture { format });
        }
    };
    if !signatures.iter().any(|s| bytes.starts_with(s)) {
        return Err(unreadable(format!(
            "it does not start with a {format} signature"
        )));
    }
    match format {
        ModelFormat::Png => png(bytes),
        ModelFormat::Jpeg => jpeg(bytes),
        _ => tiff(bytes),
    }
}

/// [`ImportError::ImageDecode`] with `reason`.
fn unreadable(reason: String) -> ImportError {
    ImportError::ImageDecode { reason }
}

/// A buffer of `count` zeros, reserved first, so a machine that cannot
/// spare them is told so and the process is not aborted.
fn zeros<T: Clone + Default>(count: usize) -> Result<Vec<T>, ImportError> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(count)
        .map_err(|_| unreadable("there is no memory for its pixels".to_owned()))?;
    buffer.resize(count, T::default());
    Ok(buffer)
}

/// How many pixels a picture of checked sides has.
fn pixel_count(width_px: u32, height_px: u32) -> usize {
    // Each side is at most 8192, so the product is at most 2²⁶.
    usize::try_from(u64::from(width_px) * u64::from(height_px)).unwrap_or(usize::MAX)
}

/// An 8-bit sample spread over 16 bits: 0 stays 0 and 255 is 65,535.
fn widen(sample: u8) -> u16 {
    u16::from(sample) * 257
}

/// The denominator of [`Brightness::pixel`]: luminance weights in
/// thousandths, times the 65,535 of an alpha sample.
const DENOMINATOR: u64 = 1000 * 65_535;

/// Converts pixels to gray and remembers what it found, for the
/// warnings, as `bitmap::gray::Converter` does at 8 bits: colour (a
/// pixel that is not wholly transparent and whose channels differ) and
/// transparency (a pixel whose alpha is below 65,535).
#[derive(Debug, Default, Clone, Copy)]
struct Brightness {
    /// Some pixel had colour.
    colour: bool,
    /// Some pixel was not opaque.
    alpha: bool,
}

impl Brightness {
    /// The gray of the pixel `(r, g, b)` with alpha `a`, all 16-bit: laid
    /// on white, then weighted by Rec. 601 luminance,
    ///
    /// ```text
    /// c' = (a·c + (65535 − a)·65535) / 65535      for c in R, G, B
    /// Y  = round(0.299 R' + 0.587 G' + 0.114 B')
    /// ```
    ///
    /// in integers as one exact fraction, rounded half up once. An opaque
    /// gray pixel gives its own value.
    fn pixel(&mut self, r: u16, g: u16, b: u16, a: u16) -> u16 {
        if a > 0 && (r != g || g != b) {
            self.colour = true;
        }
        if a < WHITE {
            self.alpha = true;
        }
        let (r, g, b, a) = (u64::from(r), u64::from(g), u64::from(b), u64::from(a));
        let weighted = 299 * r + 587 * g + 114 * b;
        // At most 65,535,000 · 65,535 doubled: far inside a u64.
        let numerator = weighted * a + DENOMINATOR * (u64::from(WHITE) - a);
        let rounded = (2 * numerator + DENOMINATOR) / (2 * DENOMINATOR);
        // `numerator ≤ 65535 · DENOMINATOR`, so `rounded ≤ 65535`.
        u16::try_from(rounded).unwrap_or(WHITE)
    }

    /// Converts a run of 16-bit samples, `channels` a pixel (1 gray, 2
    /// gray and alpha, 3 RGB, 4 RGBA), into `out`, one sample a pixel.
    fn run(&mut self, samples: &[u16], channels: usize, out: &mut [u16]) {
        let pixels = samples.chunks_exact(channels.max(1));
        for (pixel, gray) in pixels.zip(out.iter_mut()) {
            *gray = match *pixel {
                [v] => v,
                [v, a] => self.pixel(v, v, v, a),
                [r, g, b] => self.pixel(r, g, b, WHITE),
                [r, g, b, a] => self.pixel(r, g, b, a),
                _ => 0,
            };
        }
    }

    /// The warnings of what was found, alpha first.
    fn notes(self) -> Vec<ImportWarning> {
        let mut notes = Vec::new();
        if self.alpha {
            notes.push(ImportWarning::ImageAlphaFlattened);
        }
        if self.colour {
            notes.push(ImportWarning::ImageColourConverted);
        }
        notes
    }
}

/// Reads a PNG: the header first, its size checked before any image data
/// is read; then a row at a time, palettes and low bit depths expanded
/// and `tRNS` made alpha by the decoder, 8-bit samples widened, each row
/// converted to gray. The picture is held as bytes, two a sample, while
/// it is read, because that is what the decoder's placing of an
/// interlaced row works on.
fn png(bytes: &[u8]) -> Result<HeightsFile, ImportError> {
    use png::{BitDepth, ColorType, InterlaceInfo, Transformations};

    let decode_error = |err: png::DecodingError| unreadable(format!("PNG: {err}"));
    let row_error = || unreadable("PNG: a row of image data does not fit the picture".to_owned());

    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: PNG_DECODER_LIMIT_BYTES,
        },
    );
    // Nothing of the chunks a PNG compresses beside its image data is
    // needed, so a small one that inflates to gigabytes costs nothing.
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let header = decoder.read_header_info().map_err(decode_error)?;
    let (width_px, height_px) = (header.width, header.height);
    bitmap::check_size(width_px, height_px)?;

    decoder.set_transformations(Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(decode_error)?;
    let (colour, depth) = reader.output_color_type();
    let channels = match colour {
        ColorType::Grayscale => 1,
        ColorType::GrayscaleAlpha => 2,
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        // `EXPAND` turns a palette into RGB or RGBA.
        ColorType::Indexed => {
            return Err(unreadable(
                "PNG: the decoder left its palette unexpanded".to_owned(),
            ));
        }
    };
    let sixteen_bit = depth == BitDepth::Sixteen;
    let width = usize::try_from(width_px).unwrap_or(usize::MAX);
    let pixels = pixel_count(width_px, height_px);
    // The picture as native-endian byte pairs, a row of 16-bit samples
    // as the file has them, and a row of gray.
    let mut picture: Vec<u8> = zeros(pixels.saturating_mul(2))?;
    let mut wide = vec![0_u16; width.saturating_mul(channels)];
    let mut gray = vec![0_u16; width];
    let mut gray_bytes = vec![0_u8; width.saturating_mul(2)];
    let mut seen = Brightness::default();
    let mut next_row = 0_usize;
    while let Some(row) = reader.next_interlaced_row().map_err(decode_error)? {
        let data = row.data();
        let samples_read = if sixteen_bit {
            // Big-endian: the high byte comes first.
            let (pairs, _) = data.as_chunks::<2>();
            for (out, pair) in wide.iter_mut().zip(pairs) {
                *out = u16::from_be_bytes(*pair);
            }
            pairs.len()
        } else {
            for (out, sample) in wide.iter_mut().zip(data) {
                *out = widen(*sample);
            }
            data.len()
        };
        let count = samples_read / channels;
        if count > width {
            return Err(row_error());
        }
        let samples = wide.get(..count * channels).ok_or_else(row_error)?;
        let gray = gray.get_mut(..count).ok_or_else(row_error)?;
        seen.run(samples, channels, gray);
        let gray_bytes = gray_bytes.get_mut(..count * 2).ok_or_else(row_error)?;
        for (pair, sample) in gray_bytes
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(gray.iter())
        {
            *pair = sample.to_ne_bytes();
        }
        match row.interlace() {
            InterlaceInfo::Null(_) => {
                let start = next_row.checked_mul(width * 2).ok_or_else(row_error)?;
                picture
                    .get_mut(start..start + count * 2)
                    .ok_or_else(row_error)?
                    .copy_from_slice(gray_bytes);
                next_row += 1;
            }
            InterlaceInfo::Adam7(info) => {
                png::expand_interlaced_row(&mut picture, width * 2, gray_bytes, info, 16);
            }
        }
    }
    reader.finish().map_err(decode_error)?;
    let mut samples: Vec<u16> = zeros(pixels)?;
    for (sample, pair) in samples.iter_mut().zip(picture.as_chunks::<2>().0) {
        *sample = u16::from_ne_bytes(*pair);
    }
    Ok(HeightsFile {
        picture: Gray16 {
            width_px,
            height_px,
            samples,
        },
        value_range: None,
        notes: seen.notes(),
    })
}

/// Reads a JPEG as a bitmap is read ([`bitmap::import`]: the frame
/// header's size checked first, then `zune-jpeg` in strict mode under
/// its limits, colour to gray by luminance at 8 bits), each sample × 257.
fn jpeg(bytes: &[u8]) -> Result<HeightsFile, ImportError> {
    let (gray, notes) = bitmap::import(bytes, ImageFormat::Jpeg)?;
    let mut samples: Vec<u16> = zeros(gray.bytes.len())?;
    for (out, sample) in samples.iter_mut().zip(&gray.bytes) {
        *out = widen(*sample);
    }
    Ok(HeightsFile {
        picture: Gray16 {
            width_px: gray.width_px,
            height_px: gray.height_px,
            samples,
        },
        value_range: None,
        notes,
    })
}

/// The size of a TIFF's first image, from its first directory, which is
/// walked here and not by the decoder: the byte order, classic TIFF or
/// BigTIFF, the directory's entries. Reads the header and the entries
/// and nothing they point at; no pixel is touched.
///
/// Refuses, beside a file that ends inside its directory, an entry the
/// decoder reads (any tag below 32768, and the no-data tag) that claims
/// more than [`TIFF_MAX_TAG_VALUES`] values: the decoder reserves room
/// for a tag's values by their count before it reads them.
fn first_directory(bytes: &[u8]) -> Result<(u32, u32), ImportError> {
    let truncated = || unreadable("TIFF: the file ends inside its first directory".to_owned());
    let little_endian = bytes.starts_with(b"II");
    let big_tiff = matches!(bytes.get(2..4), Some([43, 0] | [0, 43]));
    let u16_at = |at: u64| -> Result<u16, ImportError> {
        let at = usize::try_from(at).map_err(|_| truncated())?;
        let pair = bytes
            .get(at..)
            .and_then(|rest| rest.first_chunk::<2>())
            .ok_or_else(truncated)?;
        Ok(if little_endian {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        })
    };
    let u32_at = |at: u64| -> Result<u32, ImportError> {
        let (first, second) = (
            u32::from(u16_at(at)?),
            u32::from(u16_at(at.saturating_add(2))?),
        );
        Ok(if little_endian {
            first | (second << 16)
        } else {
            (first << 16) | second
        })
    };
    let u64_at = |at: u64| -> Result<u64, ImportError> {
        let (first, second) = (
            u64::from(u32_at(at)?),
            u64::from(u32_at(at.saturating_add(4))?),
        );
        Ok(if little_endian {
            first | (second << 32)
        } else {
            (first << 32) | second
        })
    };
    // Where the directory is, how many entries it has, where they start,
    // how long each is and where in it the count and the value are.
    let (entries, first_entry, entry_len) = if big_tiff {
        let directory = u64_at(8)?;
        (u64_at(directory)?, directory.saturating_add(8), 20)
    } else {
        let directory = u64::from(u32_at(4)?);
        (
            u64::from(u16_at(directory)?),
            directory.saturating_add(2),
            12,
        )
    };
    if entries > TIFF_MAX_DIRECTORY_ENTRIES {
        return Err(unreadable(format!(
            "TIFF: its first directory claims {entries} entries"
        )));
    }
    let (mut width_px, mut height_px) = (None, None);
    for k in 0..entries {
        let at = first_entry.saturating_add(k * entry_len);
        let (tag, kind) = (u16_at(at)?, u16_at(at.saturating_add(2))?);
        let (count, value_at) = if big_tiff {
            (u64_at(at.saturating_add(4))?, at.saturating_add(12))
        } else {
            (
                u64::from(u32_at(at.saturating_add(4))?),
                at.saturating_add(8),
            )
        };
        if (tag < FIRST_PRIVATE_TAG || tag == TAG_GDAL_NODATA) && count > TIFF_MAX_TAG_VALUES {
            return Err(unreadable(format!(
                "TIFF: tag {tag} claims {count} values, and at most {TIFF_MAX_TAG_VALUES} are read"
            )));
        }
        if tag == 256 || tag == 257 {
            // SHORT, LONG or, in a BigTIFF, LONG8; one value, in the
            // entry itself.
            let side = match kind {
                3 => u64::from(u16_at(value_at)?),
                4 => u64::from(u32_at(value_at)?),
                16 if big_tiff => u64_at(value_at)?,
                _ => {
                    return Err(unreadable(format!(
                        "TIFF: its size (tag {tag}) is of type {kind}, not a whole number"
                    )));
                }
            };
            // A side beyond a u32 is over the limit whatever it is.
            let side = u32::try_from(side).unwrap_or(u32::MAX);
            if tag == 256 {
                width_px = Some(side);
            } else {
                height_px = Some(side);
            }
        }
    }
    width_px
        .zip(height_px)
        .ok_or_else(|| unreadable("TIFF: its first directory gives no width and height".to_owned()))
}

/// How a TIFF's samples are laid out, from its tags.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Layout {
    /// `BitsPerSample`, one for each sample of a pixel.
    bits: Vec<u16>,
    /// `SampleFormat`: 1 unsigned, 2 signed, 3 float.
    sample_format: Vec<u16>,
    /// `SamplesPerPixel`.
    samples: u16,
    /// `PhotometricInterpretation`: 0 white is zero, 1 black is zero, 2
    /// RGB, 3 palette, and so on.
    photometric: u16,
    /// `PlanarConfiguration`: 1 a pixel's samples together, 2 a plane a
    /// sample.
    planar: u16,
}

/// What a TIFF's samples are, of the layouts that are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// 8- or 16-bit unsigned gray.
    Gray,
    /// 8- or 16-bit unsigned RGB.
    Rgb,
    /// Gray of 32-bit float, or 16- or 32-bit signed: values.
    Values,
}

impl Layout {
    /// The layout as a refusal names it: `64-bit float gray`, `8-bit
    /// unsigned RGB with 4 samples a pixel`.
    fn name(&self) -> String {
        let all_alike = |values: &[u16]| values.windows(2).all(|pair| pair.first() == pair.get(1));
        let bits = match self.bits.first() {
            Some(bits) if all_alike(&self.bits) => format!("{bits}-bit"),
            _ => "mixed-depth".to_owned(),
        };
        let format = match self.sample_format.first() {
            _ if !all_alike(&self.sample_format) => "mixed-format",
            Some(1) | None => "unsigned",
            Some(2) => "signed",
            Some(3) => "float",
            Some(_) => "untyped",
        };
        let (kind, usual_samples) = match self.photometric {
            0 | 1 => ("gray".to_owned(), 1),
            2 => ("RGB".to_owned(), 3),
            3 => ("palette colour".to_owned(), 1),
            5 => ("CMYK".to_owned(), 4),
            6 => ("YCbCr".to_owned(), 3),
            8 | 9 => ("Lab".to_owned(), 3),
            other => (format!("samples of photometric interpretation {other}"), 1),
        };
        let mut name = format!("{bits} {format} {kind}");
        if self.samples != usual_samples {
            name.push_str(&format!(" with {} samples a pixel", self.samples));
        }
        if self.planar != 1 && self.samples > 1 {
            name.push_str(" in separate planes");
        }
        if self.photometric == 0 && format != "unsigned" {
            name.push_str(" where white is zero");
        }
        name
    }

    /// Which of the layouts that are read this is, if any.
    fn kind(&self) -> Option<Kind> {
        let format = self.sample_format.first().copied().unwrap_or(1);
        match (
            self.photometric,
            self.samples,
            self.bits.as_slice(),
            self.sample_format.len(),
        ) {
            (0 | 1, 1, [8 | 16], 0 | 1) if format == 1 => Some(Kind::Gray),
            // White is zero turns a gray level; a value has no such turn.
            (1, 1, [32], 1) if format == 3 => Some(Kind::Values),
            (1, 1, [16 | 32], 1) if format == 2 => Some(Kind::Values),
            (2, 3, [8, 8, 8] | [16, 16, 16], 0 | 1 | 3)
                if self.planar == 1 && self.sample_format.iter().all(|f| *f == 1) =>
            {
                Some(Kind::Rgb)
            }
            _ => None,
        }
    }
}

/// Reads a TIFF's first image: the first directory walked for the size
/// ([`first_directory`]), then the `tiff` decoder under
/// [`TIFF_DECODER_LIMIT_BYTES`], the layout checked from its tags before
/// the image is decoded.
fn tiff(bytes: &[u8]) -> Result<HeightsFile, ImportError> {
    let decode_error = |err: tiff::TiffError| unreadable(format!("TIFF: {err}"));
    let (width_px, height_px) = first_directory(bytes)?;
    bitmap::check_size(width_px, height_px)?;

    let mut limits = Limits::default();
    limits.decoding_buffer_size = TIFF_DECODER_LIMIT_BYTES;
    limits.intermediate_buffer_size = TIFF_DECODER_LIMIT_BYTES;
    // Eight bytes a value, the widest a tag's value is.
    limits.ifd_value_size = usize::try_from(TIFF_MAX_TAG_VALUES * 8).unwrap_or(usize::MAX);
    // `new` reads the first directory before limits can be given, under
    // the decoder's defaults, whose buffer limit is this same 256 MiB;
    // what it reads there is bounded by the walk above.
    let mut decoder = Decoder::new(Cursor::new(bytes))
        .map_err(decode_error)?
        .with_limits(limits);
    if decoder.dimensions().map_err(decode_error)? != (width_px, height_px) {
        return Err(unreadable(format!(
            "TIFF: the decoder read an image of another size than the {width_px} × {height_px} px of its directory"
        )));
    }

    let mut shorts = |tag: Tag| -> Result<Option<Vec<u16>>, ImportError> {
        decoder
            .find_tag_unsigned_vec::<u16>(tag)
            .map_err(decode_error)
    };
    let one = |values: Option<Vec<u16>>, default: u16| {
        values.and_then(|v| v.first().copied()).unwrap_or(default)
    };
    let layout = Layout {
        // TIFF 6.0's defaults: one bit, one sample, a pixel's samples
        // together. A file with no photometric interpretation is read as
        // black is zero, as the decoder reads it.
        bits: shorts(Tag::BitsPerSample)?.unwrap_or_else(|| vec![1]),
        sample_format: shorts(Tag::SampleFormat)?.unwrap_or_default(),
        samples: one(shorts(Tag::SamplesPerPixel)?, 1),
        photometric: one(shorts(Tag::PhotometricInterpretation)?, 1),
        planar: one(shorts(Tag::PlanarConfiguration)?, 1),
    };
    let Some(kind) = layout.kind() else {
        return Err(unreadable(format!(
            "TIFF: {} is not read; save it as 8- or 16-bit gray or RGB, or as gray of 32-bit float or 16- or 32-bit signed values",
            layout.name()
        )));
    };
    let no_data = match kind {
        Kind::Values => no_data_value(&mut decoder).map_err(decode_error)?,
        Kind::Gray | Kind::Rgb => None,
    };

    let image = decoder.read_image().map_err(decode_error)?;
    let pixels = pixel_count(width_px, height_px);
    let mismatch = || {
        unreadable(format!(
            "TIFF: the decoder gave other samples than the {width_px} × {height_px} px of {} its directory describes",
            layout.name()
        ))
    };
    let mut samples: Vec<u16> = zeros(pixels)?;
    let mut seen = Brightness::default();
    let mut values_read = None;
    match (kind, &image) {
        (Kind::Gray, DecodingResult::U8(gray)) if gray.len() == pixels => {
            for (out, sample) in samples.iter_mut().zip(gray) {
                *out = widen(*sample);
            }
        }
        (Kind::Gray, DecodingResult::U16(gray)) if gray.len() == pixels => {
            samples.copy_from_slice(gray);
        }
        (Kind::Rgb, DecodingResult::U8(rgb)) if rgb.len() == pixels.saturating_mul(3) => {
            for (out, pixel) in samples.iter_mut().zip(rgb.as_chunks::<3>().0) {
                let [r, g, b] = pixel.map(widen);
                *out = seen.pixel(r, g, b, WHITE);
            }
        }
        (Kind::Rgb, DecodingResult::U16(rgb)) if rgb.len() == pixels.saturating_mul(3) => {
            seen.run(rgb, 3, &mut samples);
        }
        (Kind::Values, DecodingResult::F32(values)) if values.len() == pixels => {
            let read = |k: usize| values.get(k).copied().map(f64::from);
            // The no-data value as the f32 a sample is: GDAL writes it to
            // 17 digits, which name one f32.
            let no_data = no_data.map(|v| f64::from(nearest_f32(v)));
            values_read = Some(spread(read, no_data, &mut samples)?);
        }
        (Kind::Values, DecodingResult::I16(values)) if values.len() == pixels => {
            let read = |k: usize| values.get(k).copied().map(f64::from);
            values_read = Some(spread(read, no_data, &mut samples)?);
        }
        (Kind::Values, DecodingResult::I32(values)) if values.len() == pixels => {
            let read = |k: usize| values.get(k).copied().map(f64::from);
            values_read = Some(spread(read, no_data, &mut samples)?);
        }
        _ => return Err(mismatch()),
    }
    let mut notes = seen.notes();
    let value_range = values_read.map(|(range, cells)| {
        if cells > 0 {
            notes.push(ImportWarning::HeightsNoData { cells });
        }
        range
    });
    Ok(HeightsFile {
        picture: Gray16 {
            width_px,
            height_px,
            samples,
        },
        value_range,
        notes,
    })
}

/// The number in the file's GDAL no-data tag, if it has the tag and the
/// tag's text is a number. `nan` is one: a value that is not a number is
/// no data whatever the tag says.
fn no_data_value(decoder: &mut Decoder<Cursor<&[u8]>>) -> Result<Option<f64>, tiff::TiffError> {
    let Some(value) = decoder.find_tag(Tag::GdalNodata)? else {
        return Ok(None);
    };
    Ok(value.into_string().ok().and_then(|text| {
        text.trim_matches(|c: char| c.is_whitespace() || c == '\0')
            .parse()
            .ok()
    }))
}

/// `value` as the nearest `f32`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "rounding to the nearest f32 is the point; out of range becomes infinite, which no finite sample equals"
)]
fn nearest_f32(value: f64) -> f32 {
    value as f32
}

/// Whether `value` is the file's no-data value: the very number, which
/// is a marker and not a measurement.
#[allow(
    clippy::float_cmp,
    reason = "a no-data value marks a cell by being exactly that number"
)]
fn is_no_data(value: f64, no_data: Option<f64>) -> bool {
    no_data == Some(value)
}

/// Spreads a picture's values over the 16-bit levels: `samples[k]`
/// becomes `round((v − lo) / (hi − lo) × 65535)` of `read(k)`, where
/// `lo` and `hi` are the least and greatest value that is a finite
/// number and not `no_data`. The others become 0 and are counted in
/// [`ImportWarning::HeightsNoData`]. Gives `(lo, hi)` and that count.
///
/// Fails with [`ImportError::HeightsFlat`] when `hi` is `lo`, or when no
/// value counts at all.
fn spread(
    read: impl Fn(usize) -> Option<f64>,
    no_data: Option<f64>,
    samples: &mut [u16],
) -> Result<((f64, f64), usize), ImportError> {
    let counts = |v: f64| v.is_finite() && !is_no_data(v, no_data);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for value in (0..samples.len()).filter_map(&read).filter(|v| counts(*v)) {
        lo = lo.min(value);
        hi = hi.max(value);
    }
    // Both are finite numbers or still the infinities they started as.
    if hi <= lo {
        // No value at all leaves `lo` infinite: say so as no number.
        let value = if lo.is_finite() { lo } else { f64::NAN };
        return Err(ImportError::HeightsFlat { value });
    }
    let mut cells = 0_usize;
    for (k, sample) in samples.iter_mut().enumerate() {
        *sample = match read(k).filter(|v| counts(*v)) {
            Some(value) => level((value - lo) / (hi - lo)),
            None => {
                cells += 1;
                0
            }
        };
    }
    Ok(((lo, hi), cells))
}

/// The 16-bit level of a share between 0 and 1, rounded to the nearest.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the share is clamped to 0..=1 first, so the level is in 0..=65535"
)]
fn level(share: f64) -> u16 {
    (share.clamp(0.0, 1.0) * f64::from(WHITE)).round() as u16
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::float_cmp,
    reason = "tests fail by panicking, write small numbers as bytes, and compare numbers a file gives exactly"
)]
mod tests {
    use super::*;
    use crate::model::test_support::assert_fixture;

    /// How a test TIFF's first image is compressed.
    #[derive(Debug, Clone, Copy)]
    enum Packing {
        None,
        Lzw,
        Deflate,
        PackBits,
    }

    /// How a test TIFF's first image is cut up.
    #[derive(Debug, Clone, Copy)]
    enum Chunks {
        /// Strips of this many rows.
        Strips(u32),
        /// Square tiles of this side.
        Tiles(u32),
    }

    /// A TIFF the tests write: little-endian, one image.
    #[derive(Debug, Clone)]
    struct Spec {
        width: u32,
        height: u32,
        /// Bits a sample.
        bits: u16,
        /// TIFF's `SampleFormat`: 1 unsigned, 2 signed, 3 float.
        sample_format: u16,
        /// Samples a pixel.
        samples: u16,
        /// TIFF's `PhotometricInterpretation`: 0 white is zero, 1 black is
        /// zero, 2 RGB, 3 palette.
        photometric: u16,
        packing: Packing,
        chunks: Chunks,
        /// The GDAL no-data tag's text.
        no_data: Option<&'static str>,
    }

    impl Spec {
        /// One strip of uncompressed gray samples.
        fn gray(width: u32, height: u32, bits: u16, sample_format: u16) -> Self {
            Self {
                width,
                height,
                bits,
                sample_format,
                samples: 1,
                photometric: 1,
                packing: Packing::None,
                chunks: Chunks::Strips(height),
                no_data: None,
            }
        }

        fn float(width: u32, height: u32) -> Self {
            Self::gray(width, height, 32, 3)
        }
    }

    /// A TIFF LZW stream of `data` (TIFF 6.0, section 13): every byte its
    /// own nine-bit code, most significant bit first, with the table
    /// cleared often enough that the codes never grow to ten bits.
    fn lzw(data: &[u8]) -> Vec<u8> {
        let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0u32);
        let mut put = |code: u32, out: &mut Vec<u8>| {
            held = (held << 9) | code;
            bits += 9;
            while bits >= 8 {
                out.push((held >> (bits - 8)) as u8);
                bits -= 8;
            }
            held &= (1 << bits) - 1;
        };
        put(256, &mut out);
        for (k, byte) in data.iter().enumerate() {
            if k > 0 && k % 200 == 0 {
                put(256, &mut out);
            }
            put(u32::from(*byte), &mut out);
        }
        put(257, &mut out);
        // What is left of the last code, padded with zeros.
        put(0, &mut out);
        out
    }

    /// A zlib stream of `data` in stored blocks (RFC 1950, RFC 1951).
    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
        for (k, block) in blocks.iter().enumerate() {
            let len = u16::try_from(block.len()).unwrap();
            out.push(u8::from(k + 1 == blocks.len()));
            out.extend(len.to_le_bytes());
            out.extend((!len).to_le_bytes());
            out.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for byte in data {
            a = (a + u32::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        out.extend(((b << 16) | a).to_be_bytes());
        out
    }

    /// `data` as PackBits literal runs (TIFF 6.0, section 9).
    fn pack_bits(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for run in data.chunks(128) {
            out.push((run.len() - 1) as u8);
            out.extend_from_slice(run);
        }
        out
    }

    /// One directory entry: the tag, its type, how many values and their
    /// bytes.
    type Entry = (u16, u16, u32, Vec<u8>);

    fn shorts(tag: u16, values: &[u16]) -> Entry {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        (tag, 3, values.len() as u32, bytes)
    }

    fn longs(tag: u16, values: &[u32]) -> Entry {
        let bytes = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        (tag, 4, values.len() as u32, bytes)
    }

    /// A little-endian TIFF of a header, `body` and then one directory of
    /// `entries`, values that do not fit an entry written before it.
    fn tiff_of(body: &[u8], mut entries: Vec<Entry>) -> Vec<u8> {
        entries.sort_by_key(|e| e.0);
        let mut out = b"II*\0\0\0\0\0".to_vec();
        out.extend_from_slice(body);
        let mut fields = Vec::new();
        for (tag, kind, count, mut bytes) in entries {
            if bytes.len() > 4 {
                if out.len() % 2 == 1 {
                    out.push(0);
                }
                let at = out.len() as u32;
                out.extend_from_slice(&bytes);
                bytes = at.to_le_bytes().to_vec();
            }
            bytes.resize(4, 0);
            fields.extend(tag.to_le_bytes());
            fields.extend(kind.to_le_bytes());
            fields.extend(count.to_le_bytes());
            fields.extend(bytes);
        }
        if out.len() % 2 == 1 {
            out.push(0);
        }
        let directory = out.len() as u32;
        out[4..8].copy_from_slice(&directory.to_le_bytes());
        out.extend(((fields.len() / 12) as u16).to_le_bytes());
        out.extend(fields);
        out.extend(0u32.to_le_bytes());
        out
    }

    /// The TIFF of `spec` holding `raw`: the samples' bytes, little-endian,
    /// row by row from the top.
    fn tiff(spec: &Spec, raw: &[u8]) -> Vec<u8> {
        let pixel = usize::from(spec.samples) * usize::from(spec.bits / 8);
        let (width, height) = (spec.width as usize, spec.height as usize);
        assert_eq!(raw.len(), width * height * pixel, "the samples of {spec:?}");
        let row = |y: usize| &raw[y * width * pixel..(y + 1) * width * pixel];
        let mut pieces: Vec<Vec<u8>> = Vec::new();
        match spec.chunks {
            Chunks::Strips(rows) => {
                for top in (0..height).step_by(rows as usize) {
                    let bottom = (top + rows as usize).min(height);
                    pieces.push((top..bottom).flat_map(|y| row(y).to_vec()).collect());
                }
            }
            Chunks::Tiles(side) => {
                let side = side as usize;
                for top in (0..height).step_by(side) {
                    for left in (0..width).step_by(side) {
                        let mut tile = vec![0u8; side * side * pixel];
                        for y in top..(top + side).min(height) {
                            let across = (left + side).min(width) - left;
                            let at = (y - top) * side * pixel;
                            tile[at..at + across * pixel]
                                .copy_from_slice(&row(y)[left * pixel..(left + across) * pixel]);
                        }
                        pieces.push(tile);
                    }
                }
            }
        }
        let (mut body, mut offsets, mut counts) = (Vec::new(), Vec::new(), Vec::new());
        for piece in &pieces {
            let packed = match spec.packing {
                Packing::None => piece.clone(),
                Packing::Lzw => lzw(piece),
                Packing::Deflate => deflate(piece),
                Packing::PackBits => pack_bits(piece),
            };
            offsets.push(8 + body.len() as u32);
            counts.push(packed.len() as u32);
            body.extend(packed);
        }
        let samples = usize::from(spec.samples);
        let mut entries = vec![
            longs(256, &[spec.width]),
            longs(257, &[spec.height]),
            shorts(258, &vec![spec.bits; samples]),
            shorts(
                259,
                &[match spec.packing {
                    Packing::None => 1,
                    Packing::Lzw => 5,
                    Packing::Deflate => 8,
                    Packing::PackBits => 32_773,
                }],
            ),
            shorts(262, &[spec.photometric]),
            shorts(277, &[spec.samples]),
            shorts(339, &vec![spec.sample_format; samples]),
        ];
        match spec.chunks {
            Chunks::Strips(rows) => {
                entries.push(longs(273, &offsets));
                entries.push(longs(278, &[rows]));
                entries.push(longs(279, &counts));
            }
            Chunks::Tiles(side) => {
                entries.push(longs(322, &[side]));
                entries.push(longs(323, &[side]));
                entries.push(longs(324, &offsets));
                entries.push(longs(325, &counts));
            }
        }
        if let Some(text) = spec.no_data {
            let mut bytes = text.as_bytes().to_vec();
            bytes.push(0);
            entries.push((42_113, 2, bytes.len() as u32, bytes));
        }
        tiff_of(&body, entries)
    }

    fn bytes_of_u16(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn bytes_of_f32(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// A PNG of `samples` (16-bit ones big-endian, as PNG has them).
    fn png_of(
        width_px: u32,
        height_px: u32,
        colour: png::ColorType,
        depth: png::BitDepth,
        samples: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width_px, height_px);
        encoder.set_color(colour);
        encoder.set_depth(depth);
        if colour == png::ColorType::Indexed {
            encoder.set_palette(vec![255, 0, 0, 0, 0, 255, 255, 255, 255]);
        }
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(samples).unwrap();
        writer.finish().unwrap();
        out
    }

    fn read(bytes: &[u8], format: ModelFormat) -> HeightsFile {
        read_heights(bytes, format).unwrap_or_else(|e| panic!("the {format} reads: {e}"))
    }

    /// The reason a file was refused with [`ImportError::ImageDecode`].
    fn refusal(bytes: &[u8], format: ModelFormat) -> String {
        match read_heights(bytes, format) {
            Err(ImportError::ImageDecode { reason }) => reason,
            other => panic!("expected the {format} refused as unreadable, got {other:?}"),
        }
    }

    /// The 16-bit gray of a colour by the definition: Rec. 601 luminance
    /// of 16-bit channels, laid on white by its alpha.
    fn brightness(r: u16, g: u16, b: u16, a: u16) -> u16 {
        let on_white =
            |c: u16| (f64::from(a) * f64::from(c) + f64::from(65_535 - a) * 65_535.0) / 65_535.0;
        (0.299 * on_white(r) + 0.587 * on_white(g) + 0.114 * on_white(b)).round() as u16
    }

    /// The gradient of acceptance 166: 64 columns from black to nearly
    /// white, 16 rows alike.
    fn gradient() -> (u32, u32, Vec<u8>) {
        let row: Vec<u8> = (0..64u8).map(|x| x * 4).collect();
        (64, 16, row.repeat(16))
    }

    /// Acceptance 165 at the reader: a 16-bit picture keeps its 65,536
    /// levels, in a PNG and in a TIFF, and an 8-bit one spreads over them
    /// (× 257, so 255 is 65,535).
    #[test]
    fn sixteen_bits_keep_their_levels() {
        let levels = [0u16, 1, 257, 32_768, 65_534, 65_535];
        let big_endian: Vec<u8> = levels.iter().flat_map(|v| v.to_be_bytes()).collect();
        let png = png_of(
            3,
            2,
            png::ColorType::Grayscale,
            png::BitDepth::Sixteen,
            &big_endian,
        );
        let from_png = read(&png, ModelFormat::Png);
        assert_eq!(
            from_png.picture,
            Gray16 {
                width_px: 3,
                height_px: 2,
                samples: levels.to_vec()
            }
        );
        assert_eq!(from_png.value_range, None);
        assert!(from_png.notes.is_empty(), "{:?}", from_png.notes);

        let tif = tiff(&Spec::gray(3, 2, 16, 1), &bytes_of_u16(&levels));
        assert_eq!(read(&tif, ModelFormat::Tiff), from_png);

        let eight = png_of(
            3,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[0, 128, 255],
        );
        assert_eq!(
            read(&eight, ModelFormat::Png).picture.samples,
            [0, 128 * 257, 65_535]
        );
    }

    /// The first sample is the picture's top-left pixel in every format.
    #[test]
    fn the_first_row_is_the_pictures_top() {
        let png = png_of(
            1,
            2,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[255, 0],
        );
        assert_eq!(read(&png, ModelFormat::Png).picture.samples, [65_535, 0]);
        let tif = tiff(&Spec::gray(1, 2, 8, 1), &[255, 0]);
        assert_eq!(read(&tif, ModelFormat::Tiff).picture.samples, [65_535, 0]);
    }

    /// Acceptance 166: PNG, JPEG and TIFF of the same gradient give the
    /// same heights within the JPEG's own error. The PNG and the TIFF are
    /// built here; the JPEG is the committed one, made from the committed
    /// PNG (`tests/fixtures/models/README.md`).
    #[test]
    fn png_jpeg_and_tiff_agree() {
        let (width, height, gray) = gradient();
        let png = png_of(
            width,
            height,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &gray,
        );
        let from_png = read(&png, ModelFormat::Png);
        let expected: Vec<u16> = gray.iter().map(|v| u16::from(*v) * 257).collect();
        assert_eq!(from_png.picture.samples, expected);

        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/models/gradient.png");
        if std::env::var_os("DC_BLESS").is_some() {
            std::fs::write(&path, &png).unwrap();
        }
        let committed = std::fs::read(&path).expect("gradient.png; run with DC_BLESS=1");
        assert_eq!(read(&committed, ModelFormat::Png), from_png);

        let tif = tiff(&Spec::gray(width, height, 8, 1), &gray);
        assert_eq!(read(&tif, ModelFormat::Tiff), from_png);

        let jpeg = include_bytes!("../../../../tests/fixtures/models/gradient.jpg");
        let from_jpeg = read(jpeg, ModelFormat::Jpeg);
        assert_eq!(
            (from_jpeg.picture.width_px, from_jpeg.picture.height_px),
            (width, height)
        );
        assert!(from_jpeg.notes.is_empty(), "{:?}", from_jpeg.notes);
        assert_eq!(from_jpeg.value_range, None);
        for (k, (jpeg, png)) in from_jpeg.picture.samples.iter().zip(&expected).enumerate() {
            // Two of a JPEG's 256 levels, and each a multiple of 257.
            assert!(
                jpeg.abs_diff(*png) <= 2 * 257 && jpeg % 257 == 0,
                "sample {k}: the JPEG's {jpeg} against the PNG's {png}"
            );
        }
    }

    /// Acceptance 166: a colour picture imports by brightness (Rec. 601
    /// luminance, at 16 bits) with the warning, whatever the format, and a
    /// palette is colour.
    #[test]
    fn colour_is_read_by_brightness() {
        let rgb = [255u8, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255];
        let expected = [
            brightness(65_535, 0, 0, 65_535),
            brightness(0, 65_535, 0, 65_535),
            brightness(0, 0, 65_535, 65_535),
            65_535,
        ];
        assert_eq!(expected, [19_595, 38_469, 7_471, 65_535]);
        let png = png_of(2, 2, png::ColorType::Rgb, png::BitDepth::Eight, &rgb);
        let from_png = read(&png, ModelFormat::Png);
        assert_eq!(from_png.picture.samples, expected);
        assert_eq!(from_png.notes, [ImportWarning::ImageColourConverted]);

        let spec = Spec {
            samples: 3,
            photometric: 2,
            ..Spec::gray(2, 2, 8, 1)
        };
        assert_eq!(read(&tiff(&spec, &rgb), ModelFormat::Tiff), from_png);

        // Sixteen bits a channel keep what eight would round away.
        let deep = [40_000u16, 20_000, 10_001];
        let spec = Spec {
            samples: 3,
            photometric: 2,
            ..Spec::gray(1, 1, 16, 1)
        };
        let from_tiff = read(&tiff(&spec, &bytes_of_u16(&deep)), ModelFormat::Tiff);
        assert_eq!(
            from_tiff.picture.samples,
            [brightness(40_000, 20_000, 10_001, 65_535)]
        );

        // Red, blue, white by a palette.
        let palette = png_of(
            3,
            1,
            png::ColorType::Indexed,
            png::BitDepth::Eight,
            &[0, 1, 2],
        );
        let from_palette = read(&palette, ModelFormat::Png);
        assert_eq!(
            from_palette.picture.samples,
            [expected[0], expected[2], 65_535]
        );
        assert_eq!(from_palette.notes, [ImportWarning::ImageColourConverted]);

        // Colour whose channels are equal is gray, and says nothing.
        let gray = png_of(
            1,
            1,
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            &[90, 90, 90],
        );
        let from_gray = read(&gray, ModelFormat::Png);
        assert_eq!(from_gray.picture.samples, [90 * 257]);
        assert!(from_gray.notes.is_empty(), "{:?}", from_gray.notes);

        let jpeg = include_bytes!("../../../../tests/fixtures/photo/colour.jpg");
        assert_eq!(
            read(jpeg, ModelFormat::Jpeg).notes,
            [ImportWarning::ImageColourConverted]
        );
    }

    /// Alpha is laid on white, as a bitmap's is (`bitmap::gray`), with
    /// the same warning: a transparent pixel is white.
    #[test]
    fn transparent_pixels_are_laid_on_white() {
        let png = png_of(
            3,
            1,
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Eight,
            &[0, 0, 0, 255, 0, 128],
        );
        let file = read(&png, ModelFormat::Png);
        assert_eq!(
            file.picture.samples,
            [65_535, 0, brightness(0, 0, 0, 128 * 257)]
        );
        assert_eq!(file.notes, [ImportWarning::ImageAlphaFlattened]);

        // Sixteen bits a channel, colour and alpha both: the two notes,
        // alpha first.
        let pixels = [[40_000u16, 20_000, 10_001, 65_535], [1, 2, 3, 30_000]];
        let big_endian: Vec<u8> = pixels
            .iter()
            .flatten()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        let png = png_of(
            2,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &big_endian,
        );
        let file = read(&png, ModelFormat::Png);
        assert_eq!(
            file.picture.samples,
            [
                brightness(40_000, 20_000, 10_001, 65_535),
                brightness(1, 2, 3, 30_000)
            ]
        );
        assert_eq!(
            file.notes,
            [
                ImportWarning::ImageAlphaFlattened,
                ImportWarning::ImageColourConverted
            ]
        );
    }

    /// Acceptance 166: a 32-bit TIFF of values from −14.2 to 0 puts −14.2
    /// at black and 0 at white and reports the two values; 16- and 32-bit
    /// signed samples spread the same way.
    #[test]
    fn a_float_tiff_spans_its_least_and_greatest_value() {
        // −7.1 is half of −14.2 exactly, as an f32 too, so it is level
        // 32,767.5, which rounds up; −3.55 is 49,151.25.
        let values = [-14.2f32, -7.1, 0.0, -3.55];
        let file = read(
            &tiff(&Spec::float(2, 2), &bytes_of_f32(&values)),
            ModelFormat::Tiff,
        );
        assert_eq!(file.picture.samples, [0, 32_768, 65_535, 49_151]);
        assert_eq!(file.value_range, Some((f64::from(-14.2f32), 0.0)));
        assert!(file.notes.is_empty(), "{:?}", file.notes);

        let signed: Vec<u8> = [-100i16, 0, 100, 50]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let file = read(&tiff(&Spec::gray(2, 2, 16, 2), &signed), ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0, 32_768, 65_535, 49_151]);
        assert_eq!(file.value_range, Some((-100.0, 100.0)));

        let long: Vec<u8> = [-2_000_000i32, 0, 2_000_000, 1_000_000]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let file = read(&tiff(&Spec::gray(2, 2, 32, 2), &long), ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0, 32_768, 65_535, 49_151]);
        assert_eq!(file.value_range, Some((-2_000_000.0, 2_000_000.0)));
    }

    /// The float TIFF of acceptance 166, committed as
    /// `tests/fixtures/models/depths.tif`: a GeoTIFF's layout by hand, 3 ×
    /// 2 values from −14.2 to 0, tiled, LZW, with GDAL's no-data tag.
    fn depths_tiff() -> Vec<u8> {
        let spec = Spec {
            packing: Packing::Lzw,
            chunks: Chunks::Tiles(16),
            no_data: Some("-9999"),
            ..Spec::float(3, 2)
        };
        let values = [-9999.0f32, f32::NAN, -14.2, 0.0, f32::INFINITY, -7.1];
        tiff(&spec, &bytes_of_f32(&values))
    }

    /// Acceptance 166: no-data cells read as the lowest, with the note
    /// that counts them; so does a value that is not a finite number.
    /// Neither takes part in the least and greatest.
    #[test]
    fn no_data_and_nan_are_the_lowest_and_counted() {
        let built = depths_tiff();
        assert_fixture("depths.tif", &built);
        let file = read(&built, ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0, 0, 0, 65_535, 0, 32_768]);
        assert_eq!(file.value_range, Some((f64::from(-14.2f32), 0.0)));
        assert_eq!(file.notes, [ImportWarning::HeightsNoData { cells: 3 }]);
        assert_eq!(file.notes[0].code(), "heights_no_data");
        assert!(file.notes[0].to_string().contains('3'), "{}", file.notes[0]);

        // A signed file's no-data is commonly its least value.
        let spec = Spec {
            no_data: Some("-32768"),
            ..Spec::gray(3, 1, 16, 2)
        };
        let signed: Vec<u8> = [-32_768i16, 10, 30]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let file = read(&tiff(&spec, &signed), ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0, 0, 65_535]);
        assert_eq!(file.value_range, Some((10.0, 30.0)));
        assert_eq!(file.notes, [ImportWarning::HeightsNoData { cells: 1 }]);

        // A no-data value written as a float's least, to 17 digits, as
        // GDAL writes it, names the f32 it rounds to.
        let spec = Spec {
            no_data: Some("-3.4028234663852886e+38"),
            ..Spec::float(3, 1)
        };
        let file = read(
            &tiff(&spec, &bytes_of_f32(&[f32::MIN, 1.0, 2.0])),
            ModelFormat::Tiff,
        );
        assert_eq!(file.picture.samples, [0, 0, 65_535]);
        assert_eq!(file.notes, [ImportWarning::HeightsNoData { cells: 1 }]);

        // A no-data tag that is not a number names no value.
        let spec = Spec {
            no_data: Some("none"),
            ..Spec::float(2, 1)
        };
        let file = read(&tiff(&spec, &bytes_of_f32(&[1.0, 2.0])), ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0, 65_535]);
        assert!(file.notes.is_empty(), "{:?}", file.notes);
    }

    /// Strips and tiles, and each of the four compressions, are the same
    /// picture: 16-bit gray and 32-bit float, 20 × 12, which no tile of 16
    /// divides.
    #[test]
    fn a_tiled_lzw_tiff_reads_as_a_stripped_one() {
        let levels: Vec<u16> = (0..240u16).map(|k| k * 273).collect();
        let values: Vec<f32> = (0..240u16).map(|k| f32::from(k) * 0.25 - 14.0).collect();
        let cases = [
            (Packing::None, Chunks::Strips(5)),
            (Packing::PackBits, Chunks::Strips(12)),
            (Packing::Deflate, Chunks::Strips(4)),
            (Packing::Lzw, Chunks::Strips(1)),
            (Packing::None, Chunks::Tiles(16)),
            (Packing::Lzw, Chunks::Tiles(16)),
            (Packing::Deflate, Chunks::Tiles(32)),
        ];
        let plain = read(
            &tiff(&Spec::gray(20, 12, 16, 1), &bytes_of_u16(&levels)),
            ModelFormat::Tiff,
        );
        assert_eq!(plain.picture.samples, levels);
        let plain_float = read(
            &tiff(&Spec::float(20, 12), &bytes_of_f32(&values)),
            ModelFormat::Tiff,
        );
        assert_eq!(plain_float.picture.samples[0], 0);
        assert_eq!(plain_float.picture.samples[239], 65_535);
        for (packing, chunks) in cases {
            let spec = Spec {
                packing,
                chunks,
                ..Spec::gray(20, 12, 16, 1)
            };
            assert_eq!(
                read(&tiff(&spec, &bytes_of_u16(&levels)), ModelFormat::Tiff),
                plain,
                "{packing:?} {chunks:?}"
            );
            let spec = Spec {
                packing,
                chunks,
                ..Spec::float(20, 12)
            };
            assert_eq!(
                read(&tiff(&spec, &bytes_of_f32(&values)), ModelFormat::Tiff),
                plain_float,
                "float, {packing:?} {chunks:?}"
            );
        }
    }

    /// Acceptance 166: a TIFF whose values are all one number is refused,
    /// and so is one with no value at all. A flat 8-bit picture is a flat
    /// model, and reads.
    #[test]
    fn a_flat_tiff_is_refused() {
        let flat = tiff(&Spec::float(2, 2), &bytes_of_f32(&[3.5; 4]));
        match read_heights(&flat, ModelFormat::Tiff) {
            Err(ImportError::HeightsFlat { value }) => assert_eq!(value, 3.5),
            other => panic!("expected the flat TIFF refused, got {other:?}"),
        }
        let spec = Spec {
            no_data: Some("-9999"),
            ..Spec::float(2, 1)
        };
        let empty = tiff(&spec, &bytes_of_f32(&[-9999.0, f32::NAN]));
        match read_heights(&empty, ModelFormat::Tiff) {
            Err(ImportError::HeightsFlat { value }) => assert!(value.is_nan()),
            other => panic!("expected the TIFF of no values refused, got {other:?}"),
        }
        let one_and_no_data = tiff(&spec, &bytes_of_f32(&[-9999.0, 4.0]));
        assert!(matches!(
            read_heights(&one_and_no_data, ModelFormat::Tiff),
            Err(ImportError::HeightsFlat { .. })
        ));
        let gray = tiff(&Spec::gray(2, 1, 8, 1), &[7, 7]);
        assert_eq!(read(&gray, ModelFormat::Tiff).picture.samples, [1799, 1799]);
    }

    /// The CRC-32 a PNG chunk ends with (ISO 3309), bit by bit.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// A PNG that is a signature and a 16-bit gray header of the given
    /// size, and nothing else.
    fn png_header(width_px: u32, height_px: u32) -> Vec<u8> {
        let mut chunk = b"IHDR".to_vec();
        chunk.extend(width_px.to_be_bytes());
        chunk.extend(height_px.to_be_bytes());
        chunk.extend([16, 0, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(13u32.to_be_bytes());
        png.extend_from_slice(&chunk);
        png.extend(crc32(&chunk).to_be_bytes());
        png
    }

    /// A JPEG that is a start of image and a baseline gray frame header
    /// of the given size, and nothing else.
    fn jpeg_header(width_px: u16, height_px: u16) -> Vec<u8> {
        let mut jpeg = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8];
        jpeg.extend(height_px.to_be_bytes());
        jpeg.extend(width_px.to_be_bytes());
        jpeg.extend([1, 1, 0x11, 0]);
        jpeg
    }

    /// A TIFF that is a header and the directory of a 32-bit float image
    /// of the given size, its one strip said to lie past the file's end.
    fn tiff_header(width_px: u32, height_px: u32) -> Vec<u8> {
        tiff_of(
            &[],
            vec![
                longs(256, &[width_px]),
                longs(257, &[height_px]),
                shorts(258, &[32]),
                shorts(259, &[1]),
                shorts(262, &[1]),
                longs(273, &[1 << 20]),
                shorts(277, &[1]),
                longs(278, &[height_px]),
                longs(279, &[width_px.saturating_mul(height_px).saturating_mul(4)]),
                shorts(339, &[3]),
            ],
        )
    }

    /// Functional 132, security review M4: a side over
    /// `MAX_BITMAP_SIDE_PX` (8192) is refused from the header, in every
    /// format, before any pixel is decoded. These files have a header and
    /// no pixels at all, so nothing else could have refused them so.
    #[test]
    fn an_oversize_picture_is_refused_from_its_header() {
        let limit = dc_project::MAX_BITMAP_SIDE_PX;
        assert_eq!(limit, 8192);
        let cases = [
            (ModelFormat::Png, png_header(8193, 1), (8193, 1)),
            (ModelFormat::Png, png_header(2, 70_000), (2, 70_000)),
            (ModelFormat::Jpeg, jpeg_header(8193, 16), (8193, 16)),
            (ModelFormat::Jpeg, jpeg_header(8, 8193), (8, 8193)),
            (ModelFormat::Tiff, tiff_header(8193, 4), (8193, 4)),
            (ModelFormat::Tiff, tiff_header(4, u32::MAX), (4, u32::MAX)),
        ];
        for (format, bytes, (width, height)) in cases {
            match read_heights(&bytes, format) {
                Err(ImportError::ImageTooLarge {
                    width_px,
                    height_px,
                    limit_px,
                }) => assert_eq!(
                    (width_px, height_px, limit_px),
                    (width, height, limit),
                    "{format}"
                ),
                other => panic!("expected the {width} × {height} {format} refused, got {other:?}"),
            }
        }
        // At the limit the header passes, and the missing pixels are what
        // is wrong.
        for (format, bytes) in [
            (ModelFormat::Png, png_header(8192, 8192)),
            (ModelFormat::Jpeg, jpeg_header(8192, 8192)),
            (ModelFormat::Tiff, tiff_header(8192, 8192)),
        ] {
            refusal(&bytes, format);
        }
        // No pixels is no picture.
        refusal(&tiff_header(0, 4), ModelFormat::Tiff);
        refusal(&png_header(0, 4), ModelFormat::Png);
    }

    /// The TIFF decoder may hold what an 8192 × 8192 picture of 32-bit
    /// samples takes, and no more.
    #[test]
    fn the_tiff_decoders_limit_is_the_largest_pictures_size() {
        assert_eq!(TIFF_DECODER_LIMIT_BYTES, 8192 * 8192 * 4);
    }

    /// A directory entry that claims a billion values is refused before
    /// the decoder is asked to read them, whichever tag it is.
    #[test]
    fn a_tag_of_too_many_values_is_refused() {
        for tag in [258u16, 273, 279, 324, 339, 42_113] {
            let mut entries = vec![
                longs(256, &[4]),
                longs(257, &[4]),
                shorts(258, &[8]),
                shorts(259, &[1]),
                shorts(262, &[1]),
                longs(273, &[8]),
                shorts(277, &[1]),
                longs(278, &[4]),
                longs(279, &[16]),
            ];
            entries.retain(|e| e.0 != tag);
            let kind = if tag == 42_113 { 2 } else { 4 };
            entries.push((tag, kind, 0x4000_0000, 8u32.to_le_bytes().to_vec()));
            let reason = refusal(&tiff_of(&[0; 16], entries), ModelFormat::Tiff);
            assert!(
                reason.contains(&tag.to_string()) && reason.contains("1073741824"),
                "tag {tag}: {reason}"
            );
        }
    }

    /// A file cut short is refused, wherever it is cut, and never read as
    /// a picture or a panic: every length of a PNG, a JPEG and four TIFFs.
    #[test]
    fn a_truncated_file_is_refused() {
        let (width, height, gray) = gradient();
        let png = png_of(
            width,
            height,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &gray,
        );
        let jpeg = include_bytes!("../../../../tests/fixtures/models/gradient.jpg").to_vec();
        let lzw = Spec {
            packing: Packing::Lzw,
            chunks: Chunks::Tiles(16),
            ..Spec::gray(width, height, 8, 1)
        };
        let deflate = Spec {
            packing: Packing::Deflate,
            chunks: Chunks::Strips(4),
            ..Spec::gray(width, height, 8, 1)
        };
        let files = [
            (ModelFormat::Png, png),
            (ModelFormat::Jpeg, jpeg),
            (
                ModelFormat::Tiff,
                tiff(&Spec::gray(width, height, 8, 1), &gray),
            ),
            (ModelFormat::Tiff, tiff(&lzw, &gray)),
            (ModelFormat::Tiff, tiff(&deflate, &gray)),
            (ModelFormat::Tiff, depths_tiff()),
        ];
        for (format, bytes) in &files {
            read(bytes, *format);
            // A JPEG's last two bytes are its end marker, which a decoder
            // can do without.
            let needed = if *format == ModelFormat::Jpeg {
                bytes.len() - 2
            } else {
                bytes.len()
            };
            for len in 0..needed {
                assert!(
                    read_heights(&bytes[..len], *format).is_err(),
                    "{format} cut to {len} of {} bytes read as a picture",
                    bytes.len()
                );
            }
        }
    }

    /// A TIFF whose strip is said to be longer than the file is refused.
    #[test]
    fn a_strip_past_the_files_end_is_refused() {
        let mut file = tiff(&Spec::gray(4, 4, 8, 1), &[9; 16]);
        // The strip is the 16 bytes after the header: say it starts later.
        let at = file
            .windows(4)
            .rposition(|w| w == [0x11, 0x01, 0x04, 0x00])
            .expect("the strip offsets entry");
        file[at + 8..at + 12].copy_from_slice(&4000u32.to_le_bytes());
        refusal(&file, ModelFormat::Tiff);
    }

    /// Any other sample layout is refused by name (design, "Reading a
    /// picture").
    #[test]
    fn another_sample_layout_is_refused_by_name() {
        let double: Vec<u8> = [1.0f64, 2.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let cases: [(Spec, Vec<u8>, &str); 6] = [
            (Spec::gray(2, 1, 64, 3), double, "64-bit float gray"),
            (Spec::gray(1, 1, 32, 1), vec![0; 4], "32-bit unsigned gray"),
            (
                Spec {
                    photometric: 3,
                    ..Spec::gray(1, 1, 8, 1)
                },
                vec![0],
                "palette",
            ),
            (
                Spec {
                    samples: 4,
                    photometric: 2,
                    ..Spec::gray(1, 1, 8, 1)
                },
                vec![0; 4],
                "4 samples",
            ),
            (
                Spec {
                    samples: 3,
                    photometric: 2,
                    ..Spec::float(1, 1)
                },
                vec![0; 12],
                "32-bit float RGB",
            ),
            (
                Spec {
                    photometric: 0,
                    ..Spec::float(2, 1)
                },
                bytes_of_f32(&[1.0, 2.0]),
                "white is zero",
            ),
        ];
        for (spec, raw, name) in cases {
            let file = if spec.photometric == 3 {
                // A palette needs its colour map to be a palette at all.
                with_colour_map(&spec, &raw)
            } else {
                tiff(&spec, &raw)
            };
            let reason = refusal(&file, ModelFormat::Tiff);
            assert!(reason.contains(name), "{name}: {reason}");
        }
    }

    /// `tiff(spec, raw)` for an 8-bit palette image, with a colour map of
    /// zeros.
    fn with_colour_map(spec: &Spec, raw: &[u8]) -> Vec<u8> {
        tiff_of(
            raw,
            vec![
                longs(256, &[spec.width]),
                longs(257, &[spec.height]),
                shorts(258, &[8]),
                shorts(259, &[1]),
                shorts(262, &[3]),
                longs(273, &[8]),
                shorts(277, &[1]),
                longs(278, &[spec.height]),
                longs(279, &[raw.len() as u32]),
                shorts(320, &[0; 768]),
            ],
        )
    }

    /// An 8-bit TIFF that says white is zero is turned to black is zero.
    #[test]
    fn white_is_zero_is_turned() {
        let spec = Spec {
            photometric: 0,
            ..Spec::gray(2, 1, 8, 1)
        };
        let file = read(&tiff(&spec, &[0, 255]), ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [65_535, 0]);
    }

    /// A BigTIFF, and a TIFF in the other byte order, read as the same
    /// picture: the header check knows both.
    #[test]
    fn the_other_byte_order_and_bigtiff_read() {
        // 2 × 1, 16-bit gray, big-endian, the strip after the header.
        let mut classic = b"MM\0*\0\0\0\x0c".to_vec();
        classic.extend([0x12, 0x34, 0xab, 0xcd]);
        let short = |tag: u16, value: u16| {
            let mut e = tag.to_be_bytes().to_vec();
            e.extend([0, 3, 0, 0, 0, 1]);
            e.extend(value.to_be_bytes());
            e.extend([0, 0]);
            e
        };
        let fields = [
            short(256, 2),
            short(257, 1),
            short(258, 16),
            short(259, 1),
            short(262, 1),
            short(273, 8),
            short(277, 1),
            short(278, 1),
            short(279, 4),
        ];
        classic.extend(9u16.to_be_bytes());
        classic.extend(fields.concat());
        classic.extend([0; 4]);
        let file = read(&classic, ModelFormat::Tiff);
        assert_eq!(file.picture.samples, [0x1234, 0xabcd]);

        // The same picture as a little-endian BigTIFF.
        let mut big = b"II+\0\x08\0\0\0".to_vec();
        big.extend(24u64.to_le_bytes());
        big.extend([0x34, 0x12, 0xcd, 0xab, 0, 0, 0, 0]);
        let short = |tag: u16, value: u16| {
            let mut e = tag.to_le_bytes().to_vec();
            e.extend(3u16.to_le_bytes());
            e.extend(1u64.to_le_bytes());
            e.extend(u64::from(value).to_le_bytes());
            e
        };
        let fields = [
            short(256, 2),
            short(257, 1),
            short(258, 16),
            short(259, 1),
            short(262, 1),
            short(273, 16),
            short(277, 1),
            short(278, 1),
            short(279, 4),
        ];
        big.extend(9u64.to_le_bytes());
        big.extend(fields.concat());
        big.extend([0; 8]);
        assert_eq!(read(&big, ModelFormat::Tiff), file);
        for len in 0..big.len() {
            assert!(
                read_heights(&big[..len], ModelFormat::Tiff).is_err(),
                "a BigTIFF cut to {len} bytes"
            );
        }
    }

    /// A file with a byte changed is read or refused, and never a panic:
    /// every byte of a PNG, a JPEG and four TIFFs, each set three ways.
    /// What comes back is not looked at; that it comes back is the test.
    #[test]
    fn a_corrupt_file_is_read_or_refused() {
        let (width, height, gray) = gradient();
        let png = png_of(
            width,
            height,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &gray,
        );
        let jpeg = include_bytes!("../../../../tests/fixtures/models/gradient.jpg").to_vec();
        let packed = |packing, chunks| Spec {
            packing,
            chunks,
            ..Spec::gray(width, height, 8, 1)
        };
        let files = [
            (ModelFormat::Png, png),
            (ModelFormat::Jpeg, jpeg),
            (
                ModelFormat::Tiff,
                tiff(&packed(Packing::None, Chunks::Strips(4)), &gray),
            ),
            (
                ModelFormat::Tiff,
                tiff(&packed(Packing::Lzw, Chunks::Tiles(16)), &gray),
            ),
            (
                ModelFormat::Tiff,
                tiff(&packed(Packing::PackBits, Chunks::Strips(16)), &gray),
            ),
            (ModelFormat::Tiff, depths_tiff()),
        ];
        for (format, bytes) in &files {
            for at in 0..bytes.len() {
                for value in [0x00, 0xff, bytes[at] ^ 0x80] {
                    let mut changed = bytes.clone();
                    changed[at] = value;
                    let _ = read_heights(&changed, *format);
                }
            }
        }
    }

    /// A BigTIFF whose directory is said to be at the end of all
    /// addresses is refused, not read past.
    #[test]
    fn a_directory_past_the_end_is_refused() {
        let mut big = b"II+\0\x08\0\0\0".to_vec();
        big.extend(u64::MAX.to_le_bytes());
        refusal(&big, ModelFormat::Tiff);
        let mut classic = b"II*\0".to_vec();
        classic.extend(u32::MAX.to_le_bytes());
        refusal(&classic, ModelFormat::Tiff);
    }

    #[test]
    fn a_mesh_is_not_a_picture() {
        for format in [ModelFormat::Stl, ModelFormat::Obj, ModelFormat::ThreeMf] {
            assert!(
                matches!(
                    read_heights(b"solid", format),
                    Err(ImportError::NotAPicture { format: f }) if f == format
                ),
                "{format}"
            );
        }
    }

    /// The bytes must be the format's own: a file named for one format
    /// that holds another, or nothing, is refused with the reason.
    #[test]
    fn bytes_of_another_format_are_refused() {
        let png = png_header(1, 1);
        assert!(refusal(&png, ModelFormat::Tiff).contains("TIFF"));
        assert!(refusal(&png, ModelFormat::Jpeg).contains("JPEG"));
        assert!(refusal(b"II*\0", ModelFormat::Png).contains("PNG"));
        for format in [ModelFormat::Png, ModelFormat::Jpeg, ModelFormat::Tiff] {
            refusal(b"", format);
        }
    }

    /// One PNG chunk: length, type, data, CRC.
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(&body);
        out.extend(crc32(&body).to_be_bytes());
        out
    }

    /// An interlaced (Adam7) 16-bit PNG is the picture a plain one is.
    /// The encoder writes none, so the seven passes are laid out here
    /// (PNG, section 8.2), unfiltered, in stored deflate blocks.
    #[test]
    fn an_interlaced_png_reads_as_a_plain_one() {
        let (width, height) = (11usize, 9usize);
        let levels: Vec<u16> = (0..99u16).map(|k| k * 661).collect();
        // Each pass: the first column and row, and the steps between.
        let passes = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        let mut lines = Vec::new();
        for (x0, y0, dx, dy) in passes {
            if x0 >= width {
                continue;
            }
            for y in (y0..height).step_by(dy) {
                lines.push(0);
                for x in (x0..width).step_by(dx) {
                    lines.extend(levels[y * width + x].to_be_bytes());
                }
            }
        }
        let mut header = (width as u32).to_be_bytes().to_vec();
        header.extend((height as u32).to_be_bytes());
        header.extend([16, 0, 0, 0, 1]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend(chunk(b"IHDR", &header));
        png.extend(chunk(b"IDAT", &deflate(&lines)));
        png.extend(chunk(b"IEND", &[]));
        assert_eq!(read(&png, ModelFormat::Png).picture.samples, levels);
    }
}
