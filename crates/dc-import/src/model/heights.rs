// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Pictures of heights: a PNG, a JPEG or a TIFF read to 16-bit gray
//! (`docs/specs/phase-7/design.md`, "Data model → dc-import" and
//! "Algorithms → Reading a picture"; functional 132).

use dc_project::MAX_BITMAP_SIDE_PX;

use super::ModelFormat;
use crate::{ImportError, ImportWarning};

/// The most the TIFF decoder may hold in one buffer: what a picture of
/// [`MAX_BITMAP_SIDE_PX`] a side takes at 32 bits a sample.
pub const TIFF_DECODER_LIMIT_BYTES: usize = (MAX_BITMAP_SIDE_PX as usize).pow(2) * 4;

/// A picture of heights: 16-bit gray samples, row-major from the
/// picture's top row, 0 black to 65,535 white.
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
    /// The picture.
    pub picture: Gray16,
    /// The values black and white stood for in a TIFF of 32-bit float or
    /// signed samples.
    pub value_range: Option<(f64, f64)>,
    /// What was converted on the way.
    pub notes: Vec<ImportWarning>,
}

/// Reads a picture of heights.
pub fn read_heights(bytes: &[u8], format: ModelFormat) -> Result<HeightsFile, ImportError> {
    let _ = bytes;
    Err(ImportError::ImageDecode {
        reason: format!("{format} pictures of heights are not read yet"),
    })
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
