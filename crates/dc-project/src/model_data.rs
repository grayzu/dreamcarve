// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/importedModelTransform.ts

//! A project's models (format 33; `docs/specs/phase-7/design.md`, "Data
//! model → dc-project (format 33)" and "Algorithms → Reading a mesh"):
//! a mesh or a heightmap, embedded in the project with where it came
//! from, and the two functions everything that draws or cuts one reads it
//! through, [`Model::local_mesh`] and [`Model::local_heights`].
//!
//! A [`Model`] holds its geometry as the file gave it: a mesh's vertices
//! and triangles ([`MeshData`]), a heightmap's picture ([`PictureData`]).
//! Units, Up, the flip, the turns, the curve and the smoothing are
//! settings beside it, applied each time the model is read, so they stay
//! editable and exact and the stored geometry is never rewritten. Each
//! payload is behind an [`Arc`], so the snapshots a [`crate::History`]
//! keeps share it, and carries a memo of what is worked out from it once:
//! its key and whether it can be read.
//!
//! A `.dcv` file is untrusted input. A mesh's buffers are held to
//! [`dc_geometry::MAX_TRIANGLES`] by their length before they are
//! decoded, and a picture to [`crate::MAX_BITMAP_SIDE_PX`] and to 8- or
//! 16-bit grayscale by its header before any image data is.
//!
//! **Y-up (ADR-0001).** Definition space is millimetres, Y-up, Z-up, a
//! right-handed frame. PureCutCNC negates a mesh's Y at import and turns
//! it in that stored frame, so its rotation matrix, the same numbers,
//! turns the model the other way as its user sees it (digest table M,
//! item 4). Nothing is negated here, and every turn is re-derived as a
//! right-handed rotation of the file's own frame: a positive turn about
//! X carries +Y towards +Z, and one about Y carries +Z towards +X
//! ([`Affine3::rotate_x`], [`Affine3::rotate_y`]). Up and the flip are
//! quarter and half turns of the same kind, so no setting mirrors a
//! model and no winding changes. From upstream come the order (X, then
//! Y), the turn about the middle of the box, and quarter turns that are
//! exact. A picture's top row is at the highest Y, as a bitmap's.

use crate::bitmap::{
    BitmapColour, BitmapError, BitmapHeader, check_base64, check_size, decode_gray, png_header,
};
use crate::contour::ContourModel;
use crate::ids::ModelId;
use crate::serialize::LoadError;
use crate::side::Face;
use crate::units_input;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dc_geometry::{Affine3, Digest, EPS_MM, GeometryError, MAX_TRIANGLES, Point, Point3, TriMesh};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

/// Millimetres in an inch.
const MM_PER_INCH: f64 = 25.4;

/// The bytes of one stored position (three little-endian `f32`) and of
/// one stored triangle (three little-endian `u32`).
const TRIPLE_BYTES: usize = 12;

/// The base64 characters that hold one triple: 12 bytes are four groups
/// of three.
const TRIPLE_BASE64_CHARS: usize = 16;

/// How many standard deviations of a smoothing's Gaussian are summed on
/// each side; past three the weights are under half a percent of the
/// middle one.
const SMOOTHING_REACH: f64 = 3.0;

/// The most a heightmap's `smoothing_px` may be, pixels (phase 7
/// functional spec, capability 132). A `.dcv` is untrusted input, and
/// the smoothing's work grows with its radius: this is what bounds it.
pub const MAX_SMOOTHING_PX: f64 = 50.0;

/// The least a heightmap's `gamma` may be. Below a tenth every pixel but
/// pure black is at the top.
pub const MIN_GAMMA: f64 = 0.1;

/// The most a heightmap's `gamma` may be. Above ten every pixel but pure
/// white is at the bottom.
pub const MAX_GAMMA: f64 = 10.0;

/// A model (format 33; phase 7 functional spec, capability 135): a mesh
/// or a heightmap, embedded. It is placed by the instances of the
/// [`crate::FeatureDefinition`] that names it, whose `profiles` are its
/// outline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// This model's id, `m<n>`; unique in the project.
    pub id: ModelId,
    /// Display name; the file's stem by default.
    pub name: String,
    /// Where it came from. `None` for a model whose file was never on
    /// disk.
    #[serde(deserialize_with = "Option::deserialize")]
    pub source: Option<ModelSource>,
    /// What it is, with its settings and its geometry.
    pub shape: ModelShape,
    /// Which way up [`Model::local_mesh`] and [`Model::local_heights`]
    /// give it (two-sided design addendum, "Data model"): the top, in
    /// every project a file holds. Only [`crate::Project::turned`] sets
    /// [`Face::Bottom`], in the same step that mirrors every instance in
    /// plan: the two together are the model turned over, and either
    /// alone would be its mirror image. It is never read from or written
    /// to a file, and [`Model::key`] changes with it.
    #[serde(skip)]
    pub seen_from: Face,
}

/// What a model is. Tagged by `kind` in the file: `mesh`, `heightmap`
/// or (format 34) `contour`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelShape {
    /// Triangles, from an STL, an OBJ or a 3MF.
    Mesh(MeshModel),
    /// A grayscale picture whose brightness is height.
    Heightmap(HeightmapModel),
    /// An SVG's filled regions, each at one height: a contour heightmap
    /// (format 34; contour heightmap addendum, capability 171).
    Contour(ContourModel),
}

/// The file a model was read from (phase 7 functional spec, capability
/// 136). Nothing in `dc-project` reads the file: the shells do, and
/// compare what they find with this.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSource {
    /// Relative to the project file, with `/`, when the file is beside
    /// or below it; absolute otherwise.
    pub path: String,
    /// The file's length, bytes.
    pub bytes: u64,
    /// The FNV-1a 64-bit hash of the file's bytes, 16 hex digits.
    pub fnv1a_64: String,
    /// Which body of the file: a 3MF build item's index, or the body's
    /// order in an STL or an OBJ.
    pub body: u32,
    /// Update the model without asking when the file changes
    /// (capability 139).
    pub follow: bool,
}

/// What a mesh's stored numbers are (capability 129). Saved as `"mm"`,
/// `"cm"`, `"m"`, `"inch"` or `"ft"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshUnits {
    /// Millimetres.
    Mm,
    /// Centimetres: every number is multiplied by 10.
    Cm,
    /// Metres: every number is multiplied by 1000.
    M,
    /// Inches: every number is multiplied by 25.4.
    Inch,
    /// Feet: every number is multiplied by 304.8.
    Ft,
}

impl MeshUnits {
    /// Every unit a mesh's numbers may be in, in the order they are
    /// offered: the metric ones, then the imperial.
    pub const ALL: [Self; 5] = [Self::Mm, Self::Cm, Self::M, Self::Inch, Self::Ft];

    /// How many millimetres one of the unit is, exactly: 1, 10, 1000,
    /// 25.4 and 304.8. The one place a mesh's numbers become
    /// millimetres by.
    #[must_use]
    pub const fn mm_per_unit(self) -> f64 {
        match self {
            Self::Mm => 1.0,
            Self::Cm => 10.0,
            Self::M => 1000.0,
            Self::Inch => MM_PER_INCH,
            Self::Ft => 304.8,
        }
    }

    /// The unit as a file and the command line write it: `mm`, `cm`,
    /// `m`, `inch` or `ft`.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::Inch => "inch",
            Self::Ft => "ft",
        }
    }

    /// True for the imperial units, inches and feet: a project made
    /// round a mesh in them is shown in inches.
    #[must_use]
    pub const fn is_imperial(self) -> bool {
        matches!(self, Self::Inch | Self::Ft)
    }
}

/// Which of a mesh file's axes points out of the stock (capability
/// 129). Saved as `"z"`, `"y"` or `"x"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpAxis {
    /// The file's Z is up, as DreamCarve's is: nothing is turned.
    Z,
    /// The file's Y is up: `(x, y, z)` becomes `(x, −z, y)`, a quarter
    /// turn about X.
    Y,
    /// The file's X is up: `(x, y, z)` becomes `(−z, y, x)`, a quarter
    /// turn about Y.
    X,
}

/// A mesh model: the file's triangles and how to stand them on the
/// stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshModel {
    /// What the stored numbers are.
    pub units: MeshUnits,
    /// Which of the file's axes is up.
    pub up: UpAxis,
    /// Upside down: a half turn about X after `up`, `(x, −y, −z)`.
    pub flipped: bool,
    /// A turn about X through the middle of the model's box, degrees:
    /// positive carries +Y towards +Z. Applied after `up` and `flipped`.
    pub turn_x_deg: f64,
    /// A turn about Y through the same point, degrees, after
    /// `turn_x_deg`: positive carries +Z towards +X.
    pub turn_y_deg: f64,
    /// The file's vertices and triangles as read. An STL's and an OBJ's
    /// are untouched; a 3MF's are already in millimetres and placed by
    /// their build item, and its `units` is [`MeshUnits::Mm`].
    pub data: Arc<MeshData>,
}

/// A mesh's stored geometry: positions as little-endian `f32` triples
/// and triangles as little-endian `u32` triples, each in base64 with the
/// standard alphabet and padding, on one line of the file. `f32` is the
/// files' own precision.
///
/// The fields are private because the payload carries a memo of its
/// [`key`](Self::key) and of whether it can be read
/// ([`counts`](Self::counts)), worked out once: what is behind an
/// [`Arc`] in many snapshots must not change under them.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshData {
    vertices_base64: String,
    triangles_base64: String,
    #[serde(skip)]
    memo: Memo<MeshCounts>,
}

/// How much a readable [`MeshData`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshCounts {
    /// How many positions.
    pub positions: usize,
    /// How many triangles.
    pub triangles: usize,
}

/// A heightmap model: a picture and what its brightness means.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeightmapModel {
    /// The footprint's width in definition space, millimetres, above 0:
    /// the picture covers `[0, width_mm] × [0, height_mm]`.
    #[serde(deserialize_with = "units_input::mm")]
    pub width_mm: f64,
    /// The footprint's height, millimetres, above 0.
    #[serde(deserialize_with = "units_input::mm")]
    pub height_mm: f64,
    /// Whether white is the model's top; `false` makes black the top.
    pub white_is_high: bool,
    /// The curve: a height is the brightness, 0 to 1, raised to this
    /// power before `white_is_high` is applied. From [`MIN_GAMMA`] to
    /// [`MAX_GAMMA`]; 1 is linear.
    pub gamma: f64,
    /// The standard deviation of a Gaussian the brightness is smoothed
    /// by on the picture's own grid, pixels, from 0 to
    /// [`MAX_SMOOTHING_PX`]; 0 is none.
    pub smoothing_px: f64,
    /// The values black and white stood for in a 32-bit source, for the
    /// Inspector to show; they change no height.
    #[serde(deserialize_with = "Option::deserialize")]
    pub value_range: Option<(f64, f64)>,
    /// The picture, whatever the source's format.
    pub picture: Arc<PictureData>,
}

/// A heightmap's stored picture: an 8- or 16-bit grayscale PNG in
/// base64, standard alphabet, padded, on one line of the file, its top
/// row at the highest Y. Private, with a memo, as a [`MeshData`]'s is.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PictureData {
    png_base64: String,
    #[serde(skip)]
    memo: Memo<BitmapHeader>,
}

/// What is worked out once from a payload and kept beside it: its key,
/// and what reading it found. Not part of the payload's value: two
/// payloads are equal when their text is.
#[derive(Debug, Clone)]
struct Memo<T> {
    key: OnceLock<u64>,
    checked: OnceLock<Result<T, ModelError>>,
}

impl<T> Default for Memo<T> {
    fn default() -> Self {
        Self {
            key: OnceLock::new(),
            checked: OnceLock::new(),
        }
    }
}

impl PartialEq for MeshData {
    fn eq(&self, other: &Self) -> bool {
        self.vertices_base64 == other.vertices_base64
            && self.triangles_base64 == other.triangles_base64
    }
}

// `Eq`, so that two `Arc`s of one payload compare by their pointer and a
// project with a large model is cheap to compare with its last snapshot.
impl Eq for MeshData {}

impl PartialEq for PictureData {
    fn eq(&self, other: &Self) -> bool {
        self.png_base64 == other.png_base64
    }
}

impl Eq for PictureData {}

/// Why a model's stored geometry cannot be read: the `reason` of
/// [`LoadError::Model`] and of [`crate::Problem::ModelUnreadable`].
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ModelError {
    /// A buffer is not base64 in the standard alphabet with padding.
    #[error("its {field} is not padded base64 in the standard alphabet: {message}")]
    Base64 {
        /// The field at fault: `vertices_base64` or `triangles_base64`.
        field: &'static str,
        /// The decoder's description.
        message: String,
    },
    /// A buffer's length is not a whole number of 12-byte triples.
    #[error(
        "its {field} holds {bytes} bytes, which is not a whole number of 12-byte triples of three 4-byte numbers"
    )]
    Triples {
        /// The field at fault.
        field: &'static str,
        /// How many bytes it holds.
        bytes: usize,
    },
    /// The buffers do not make a mesh: no triangle, more than
    /// [`MAX_TRIANGLES`], a position that is not finite, an index out of
    /// range, or a setting that carries a position out of the finite
    /// range.
    #[error("{0}; reduce the mesh in the program that made it and add it again")]
    Mesh(GeometryError),
    /// The picture is not base64, not a PNG, empty, or has a side above
    /// [`crate::MAX_BITMAP_SIDE_PX`].
    #[error("{0}")]
    Picture(BitmapError),
    /// The picture is a PNG, but not 8- or 16-bit grayscale.
    #[error("its PNG is {bit_depth}-bit {colour}, not 8- or 16-bit grayscale")]
    NotGrayscale {
        /// The PNG's colour type.
        colour: BitmapColour,
        /// The PNG's bits per sample.
        bit_depth: u8,
    },
    /// A setting the heights are computed from cannot be used.
    #[error("its {field} is {value}, and it must be {expected}")]
    Setting {
        /// The field at fault.
        field: &'static str,
        /// The value set.
        value: f64,
        /// What it must be.
        expected: &'static str,
    },
}

impl MeshData {
    /// A payload of buffers already in base64. Nothing is checked here:
    /// [`Self::counts`] and validation do.
    #[must_use]
    pub fn new(vertices_base64: String, triangles_base64: String) -> Self {
        Self {
            vertices_base64,
            triangles_base64,
            memo: Memo::default(),
        }
    }

    /// A payload of a file's numbers: `positions` as the file wrote them
    /// and `triangles`, each three indices into them.
    #[must_use]
    pub fn from_buffers(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Self {
        let mut vertex_bytes = Vec::with_capacity(positions.len() * TRIPLE_BYTES);
        for number in positions.iter().flatten() {
            vertex_bytes.extend_from_slice(&number.to_le_bytes());
        }
        let mut triangle_bytes = Vec::with_capacity(triangles.len() * TRIPLE_BYTES);
        for index in triangles.iter().flatten() {
            triangle_bytes.extend_from_slice(&index.to_le_bytes());
        }
        Self::new(
            STANDARD.encode(vertex_bytes),
            STANDARD.encode(triangle_bytes),
        )
    }

    /// The positions, as the file holds them.
    #[must_use]
    pub fn vertices_base64(&self) -> &str {
        &self.vertices_base64
    }

    /// The triangles, as the file holds them.
    #[must_use]
    pub fn triangles_base64(&self) -> &str {
        &self.triangles_base64
    }

    /// The numbers [`Self::from_buffers`] was given: the positions and
    /// the triangles. Decodes on each call; nothing but the base64 and
    /// the triples is checked.
    pub fn buffers(&self) -> Result<MeshBuffers, ModelError> {
        // The lengths first: a buffer past the limit is never decoded.
        let triangles = self.triangles_base64.len() / TRIPLE_BASE64_CHARS;
        let positions = self.vertices_base64.len() / TRIPLE_BASE64_CHARS;
        // A triangle names three positions, so a mesh within the limit
        // has no use for more than three a triangle.
        let over = if triangles > MAX_TRIANGLES {
            Some(triangles)
        } else if positions > MAX_TRIANGLES.saturating_mul(3) {
            Some(positions / 3)
        } else {
            None
        };
        if let Some(triangles) = over {
            return Err(ModelError::Mesh(GeometryError::MeshTooLarge {
                triangles,
                limit: MAX_TRIANGLES,
            }));
        }
        let positions = triples(&self.vertices_base64, "vertices_base64", f32::from_le_bytes)?;
        let triangles = triples(
            &self.triangles_base64,
            "triangles_base64",
            u32::from_le_bytes,
        )?;
        Ok((positions, triangles))
    }

    /// How much the payload holds, once it is known to be a mesh: its
    /// buffers decode, there is a triangle and no more than
    /// [`MAX_TRIANGLES`], every position is finite and every index names
    /// one. Worked out once for a payload and kept.
    pub fn counts(&self) -> Result<MeshCounts, ModelError> {
        self.memo
            .checked
            .get_or_init(|| {
                let (positions, triangles) = self.buffers()?;
                let counts = MeshCounts {
                    positions: positions.len(),
                    triangles: triangles.len(),
                };
                mesh_of(positions, triangles, Affine3::IDENTITY)?;
                Ok(counts)
            })
            .clone()
    }

    /// A hash of the stored text, worked out once for a payload and
    /// kept. Equal payloads have equal keys.
    #[must_use]
    pub fn key(&self) -> u64 {
        *self.memo.key.get_or_init(|| {
            let mut digest = Digest::new();
            digest.bytes(self.vertices_base64.as_bytes());
            // A byte no base64 holds, so the two buffers cannot run
            // together.
            digest.bytes(b"|");
            digest.bytes(self.triangles_base64.as_bytes());
            digest.finish()
        })
    }
}

/// A mesh's stored numbers: its positions and its triangles.
pub type MeshBuffers = (Vec<[f32; 3]>, Vec<[u32; 3]>);

impl PictureData {
    /// A payload of a PNG already in base64. Nothing is checked here:
    /// [`Self::header`] and validation do.
    #[must_use]
    pub fn new(png_base64: String) -> Self {
        Self {
            png_base64,
            memo: Memo::default(),
        }
    }

    /// A 16-bit grayscale picture `width_px` × `height_px` of `samples`,
    /// top row first, as a heightmap stores it: what the male of an Inlay
    /// on the model's surface makes its plug face from (carved-inlay
    /// addendum, "The plug's face"). `None` when the samples do not fill
    /// the picture or it cannot be written.
    #[must_use]
    pub fn gray16(width_px: u32, height_px: u32, samples: &[u16]) -> Option<Self> {
        let count = usize::try_from(u64::from(width_px) * u64::from(height_px)).ok()?;
        if count == 0 || samples.len() != count {
            return None;
        }
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_be_bytes()).collect();
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, width_px, height_px);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Sixteen);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&bytes).ok()?;
        writer.finish().ok()?;
        Some(Self::new(STANDARD.encode(png)))
    }

    /// The picture, as the file holds it.
    #[must_use]
    pub fn png_base64(&self) -> &str {
        &self.png_base64
    }

    /// The picture's header, once the picture is known to be one a
    /// heightmap can hold: all of the text is base64, it starts with a
    /// PNG header, neither side is 0 or above
    /// [`crate::MAX_BITMAP_SIDE_PX`], and it is 8- or 16-bit grayscale.
    /// No image data is decoded. Worked out once for a payload and kept.
    pub fn header(&self) -> Result<BitmapHeader, ModelError> {
        self.memo
            .checked
            .get_or_init(|| {
                check_base64(&self.png_base64).map_err(ModelError::Picture)?;
                let header = png_header(&self.png_base64).map_err(ModelError::Picture)?;
                check_size(header.width_px, header.height_px).map_err(ModelError::Picture)?;
                let grayscale =
                    header.colour == BitmapColour::Grayscale && matches!(header.bit_depth, 8 | 16);
                if !grayscale {
                    return Err(ModelError::NotGrayscale {
                        colour: header.colour,
                        bit_depth: header.bit_depth,
                    });
                }
                Ok(header)
            })
            .clone()
    }

    /// A hash of the stored text, worked out once for a payload and
    /// kept.
    #[must_use]
    pub fn key(&self) -> u64 {
        *self.memo.key.get_or_init(|| {
            let mut digest = Digest::new();
            digest.bytes(self.png_base64.as_bytes());
            digest.finish()
        })
    }

    /// The brightness of every pixel, 0 black to 1 white, row-major from
    /// the top row, with the picture's size in pixels. Decodes on each
    /// call.
    fn brightness(&self) -> Result<(u32, u32, Vec<f64>), ModelError> {
        let header = self.header()?;
        let bytes = decode_gray(&self.png_base64, header).map_err(ModelError::Picture)?;
        // One `f64` a pixel, at most 8192² of them: reserved first, so a
        // machine that cannot spare them is told so and not aborted.
        let pixels = if header.bit_depth == 16 {
            bytes.len() / 2
        } else {
            bytes.len()
        };
        let mut values: Vec<f64> = Vec::new();
        values.try_reserve_exact(pixels).map_err(|_| {
            ModelError::Picture(BitmapError::Png {
                message: format!(
                    "there is no memory for its {} × {} pixels",
                    header.width_px, header.height_px
                ),
            })
        })?;
        if header.bit_depth == 16 {
            // Two bytes a sample, the high one first.
            values.extend(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| f64::from(u16::from_be_bytes(*pair)) / 65_535.0),
            );
        } else {
            values.extend(bytes.iter().map(|byte| f64::from(*byte) / 255.0));
        }
        Ok((header.width_px, header.height_px, values))
    }
}

/// The triples of numbers `text` holds in base64, each number read from
/// its four little-endian bytes by `read`.
fn triples<T: Copy + Default>(
    text: &str,
    field: &'static str,
    read: fn([u8; 4]) -> T,
) -> Result<Vec<[T; 3]>, ModelError> {
    let bytes = STANDARD.decode(text).map_err(|e| ModelError::Base64 {
        field,
        message: e.to_string(),
    })?;
    let (found, rest) = bytes.as_chunks::<TRIPLE_BYTES>();
    if !rest.is_empty() {
        return Err(ModelError::Triples {
            field,
            bytes: bytes.len(),
        });
    }
    Ok(found
        .iter()
        .map(|triple| {
            let mut out = [T::default(); 3];
            for (slot, number) in out.iter_mut().zip(triple.as_chunks::<4>().0) {
                *slot = read(*number);
            }
            out
        })
        .collect())
}

/// The mesh of a file's numbers, each position moved by `first`.
fn mesh_of(
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    first: Affine3,
) -> Result<TriMesh, ModelError> {
    let positions = positions
        .into_iter()
        .map(|[x, y, z]| first.apply(Point3::new(f64::from(x), f64::from(y), f64::from(z))))
        .collect();
    TriMesh::new(positions, triangles).map_err(ModelError::Mesh)
}

/// A heightmap's heights (format 33): one for each pixel of its picture,
/// smoothed, with the curve applied and the top chosen, from 0 at the
/// model's bottom to 1 at its top. An instance's `z_bottom_mm` and
/// `z_top_mm` are where 0 and 1 are on the stock.
///
/// The footprint is `[0, width_mm] × [0, height_mm]` in definition
/// space, Y-up. The picture's top row lies along `y = height_mm`: the
/// pixel of column `i`, row `j` covers `x` from `i·w` to `(i + 1)·w` and
/// `y` from `height_mm − (j + 1)·h` to `height_mm − j·h`, with `w =
/// width_mm / width_px` and `h = height_mm / height_px`, as a
/// [`crate::Bitmap`]'s does.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightSamples {
    /// Samples per row.
    pub width_px: u32,
    /// Rows.
    pub height_px: u32,
    /// The footprint's width, millimetres.
    pub width_mm: f64,
    /// The footprint's height, millimetres.
    pub height_mm: f64,
    /// The heights as fractions of the model's height, 0 to 1, top row
    /// first: `width_px × height_px` of them, the one of column `i`, row
    /// `j` at `j × width_px + i`.
    pub height_fractions: Vec<f64>,
}

impl HeightSamples {
    /// The height at `p`, a point of definition space in millimetres
    /// (Y-up), as a fraction of the model's height: at a pixel's middle
    /// its own, and between middles the blend of the four round it, each
    /// by how near it is. Within half a pixel of the footprint's edge
    /// the nearest middles stand in for the ones beyond it. `None`
    /// outside the footprint.
    #[must_use]
    pub fn at(&self, p: Point) -> Option<f64> {
        let inside = |v: f64, side_mm: f64| v >= -EPS_MM && v <= side_mm + EPS_MM;
        if !inside(p.x, self.width_mm) || !inside(p.y, self.height_mm) {
            return None;
        }
        let last_column = self.width_px.checked_sub(1)?;
        let last_row = self.height_px.checked_sub(1)?;
        // In pixels from the middle of the first column and of the top
        // row.
        let u = p.x / self.width_mm * f64::from(self.width_px) - 0.5;
        let v = (self.height_mm - p.y) / self.height_mm * f64::from(self.height_px) - 0.5;
        let (i0, i1, s) = between(u, last_column);
        let (j0, j1, t) = between(v, last_row);
        let top = self.sample(i0, j0)? * (1.0 - s) + self.sample(i1, j0)? * s;
        let bottom = self.sample(i0, j1)? * (1.0 - s) + self.sample(i1, j1)? * s;
        Some(top * (1.0 - t) + bottom * t)
    }

    /// The point of the footprint nearest `p`, a point of definition
    /// space in millimetres: `p` itself on the footprint, and off it the
    /// nearest point of the footprint's border, a corner beyond a
    /// corner. The one rule for a heightmap's surface outside its
    /// rectangle (the maintainer's decision of 2026-12-02): it
    /// continues flat at the edge's height, each point taking the
    /// height of this point ([`HeightSamples::at_nearest`]).
    #[must_use]
    pub fn nearest(&self, p: Point) -> Point {
        Point {
            x: p.x.clamp(0.0, self.width_mm.max(0.0)),
            y: p.y.clamp(0.0, self.height_mm.max(0.0)),
        }
    }

    /// The height at `p` with the surface continued flat beyond the
    /// footprint: [`HeightSamples::at`] of [`HeightSamples::nearest`].
    /// `None` only for a picture with no pixel.
    #[must_use]
    pub fn at_nearest(&self, p: Point) -> Option<f64> {
        self.at(self.nearest(p))
    }

    /// The height of the pixel of column `i`, row `j` from the top.
    #[must_use]
    pub fn sample(&self, i: u32, j: u32) -> Option<f64> {
        if i >= self.width_px || j >= self.height_px {
            return None;
        }
        let index = usize::try_from(j)
            .ok()?
            .checked_mul(usize::try_from(self.width_px).ok()?)?
            .checked_add(usize::try_from(i).ok()?)?;
        self.height_fractions.get(index).copied()
    }
}

/// The two samples `at` lies between on an axis of samples `0..=last`,
/// and how far it is from the first to the second, 0 to 1. Past either
/// end both are the end.
fn between(at: f64, last: u32) -> (u32, u32, f64) {
    let at = at.clamp(0.0, f64::from(last));
    let low = at.floor();
    // `at` is within `0..=last`, so its floor is a `u32`; the cast
    // saturates were it not.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=last above"
    )]
    let first = low as u32;
    (first, first.saturating_add(1).min(last), at - low)
}

impl Model {
    /// The model as a mesh in definition space: millimetres, Y-up, Z
    /// from 0 at its lowest point. `None` for a heightmap.
    ///
    /// Applies to the stored positions, in order: the units (× 25.4 for
    /// inches); Up; the flip; the turns about the middle of the box the
    /// model then has, X and then Y; and a move in Z that puts the
    /// lowest point at 0. X and Y are not moved: a mesh keeps the file's
    /// origin in plan. Every step is a rotation, a scale above 0 or a
    /// move, so the mesh is never mirrored and its faces keep their
    /// winding.
    ///
    /// Seen from below ([`Model::seen_from`]), one step more, last: `z`
    /// becomes `h − z`, with `h` the model's height, so its underside is
    /// up, its lowest point is still at 0 and its highest at `h`, to the
    /// last bit. X and Y are left alone. That step alone is a mirror
    /// (the winding is reversed to keep the faces counter-clockwise from
    /// outside, [`TriMesh::map`]); the instance that places a model seen
    /// from below mirrors it in plan ([`crate::Project::turned`]), and
    /// the two are a half turn: the same solid, upside down.
    ///
    /// Fails with [`LoadError::Model`] when the stored buffers are not a
    /// mesh ([`MeshData::counts`]) or a turn is not a finite number.
    pub fn local_mesh(&self) -> Result<Option<TriMesh>, LoadError> {
        let ModelShape::Mesh(mesh) = &self.shape else {
            return Ok(None);
        };
        mesh.local_mesh()
            .and_then(|above| match self.seen_from {
                Face::Top => Ok(above),
                Face::Bottom => upside_down(&above),
            })
            .map(Some)
            .map_err(|reason| self.load_error(reason))
    }

    /// The model as heights over its footprint. `None` for a mesh.
    ///
    /// Applies to the picture's brightness (0 black, 1 white), in order:
    /// the smoothing, a Gaussian of standard deviation `smoothing_px` on
    /// the picture's own grid, the pixels at an edge standing in for
    /// those beyond it; the curve, the brightness raised to `gamma`; and
    /// the top, `1 − height` when white is not high. The stored picture
    /// is read and never changed.
    ///
    /// Seen from below ([`Model::seen_from`]) every height is 1, over
    /// the same footprint and the same pixels: a heightmap is a surface
    /// over a flat base, so its underside is that base, which the
    /// instance's turned heights put at the stock's `T − z_bottom_mm`
    /// (two-sided design addendum, open question 6). The picture is not
    /// decoded for it.
    ///
    /// Fails with [`LoadError::Model`] when the picture cannot be read
    /// ([`PictureData::header`]), or `gamma`, `smoothing_px` or a side
    /// of the footprint is not a number the heights can be made from.
    pub fn local_heights(&self) -> Result<Option<HeightSamples>, LoadError> {
        let ModelShape::Heightmap(heightmap) = &self.shape else {
            return Ok(None);
        };
        match self.seen_from {
            Face::Top => heightmap.local_heights(),
            Face::Bottom => heightmap.flat_underside(),
        }
        .map(Some)
        .map_err(|reason| self.load_error(reason))
    }

    /// The model's own height, millimetres: a mesh's extent in Z once it
    /// stands as [`Self::local_mesh`] stands it; 1 for a heightmap,
    /// whose heights are fractions. An instance whose `z_top_mm −
    /// z_bottom_mm` is this cuts the model at its own size in Z.
    pub fn natural_height_mm(&self) -> Result<f64, LoadError> {
        match &self.shape {
            ModelShape::Mesh(mesh) => mesh
                .local_mesh()
                .map(|mesh| mesh.bounds().height_mm())
                .map_err(|reason| self.load_error(reason)),
            ModelShape::Heightmap(_) | ModelShape::Contour(_) => Ok(1.0),
        }
    }

    /// A contour heightmap as terraces in definition space, its heights
    /// fractions of 0 to 1 (contour heightmap design addendum, "Reading
    /// it"). `None` for a mesh or a picture. Seen from below
    /// ([`Model::seen_from`]) every part, and the Rest, is at 1: its flat
    /// underside, as a picture's.
    ///
    /// Fails with [`LoadError::Model`] when a size, the margin or a
    /// place is not a number the terraces can be made from.
    pub fn local_terraces(&self) -> Result<Option<dc_geometry::terrace::Terraces>, LoadError> {
        let ModelShape::Contour(contour) = &self.shape else {
            return Ok(None);
        };
        let above = contour
            .local_terraces()
            .map_err(|reason| self.load_error(reason))?;
        Ok(Some(match self.seen_from {
            Face::Top => above,
            Face::Bottom => above.flat(1.0),
        }))
    }

    /// A hash of everything [`Self::local_mesh`] and
    /// [`Self::local_heights`] read: the payload's key, worked out once
    /// for a payload, the settings beside it, and which way up it is
    /// seen ([`Model::seen_from`]), so nothing worked out for one face
    /// is taken for the other's. What generation digests to know a
    /// model has not changed. Not the id, the name or the source, which
    /// change no geometry. A model seen from above has the key it had
    /// before sides existed.
    #[must_use]
    pub fn key(&self) -> u64 {
        let mut digest = Digest::new();
        match &self.shape {
            ModelShape::Mesh(mesh) => {
                digest.bytes(b"mesh");
                digest.u64(mesh.data.key());
                digest.u64(match mesh.units {
                    MeshUnits::Mm => 0,
                    MeshUnits::Inch => 1,
                    MeshUnits::Cm => 2,
                    MeshUnits::M => 3,
                    MeshUnits::Ft => 4,
                });
                digest.u64(match mesh.up {
                    UpAxis::Z => 0,
                    UpAxis::Y => 1,
                    UpAxis::X => 2,
                });
                digest.u64(u64::from(mesh.flipped));
                digest.f64(mesh.turn_x_deg);
                digest.f64(mesh.turn_y_deg);
            }
            ModelShape::Heightmap(heightmap) => {
                digest.bytes(b"heightmap");
                digest.u64(heightmap.picture.key());
                digest.f64(heightmap.width_mm);
                digest.f64(heightmap.height_mm);
                digest.u64(u64::from(heightmap.white_is_high));
                digest.f64(heightmap.gamma);
                digest.f64(heightmap.smoothing_px);
            }
            ModelShape::Contour(contour) => contour.digest(&mut digest),
        }
        // Only for the bottom, so the top's key is what it was.
        if self.seen_from == Face::Bottom {
            digest.bytes(b"seen from below");
        }
        digest.finish()
    }

    /// `reason` as this model's [`LoadError`].
    fn load_error(&self, reason: ModelError) -> LoadError {
        LoadError::Model {
            id: self.id.clone(),
            reason,
        }
    }
}

impl MeshModel {
    /// The map from the file's frame that the units, Up and the flip
    /// make, in that order: a scale and quarter turns, so exact.
    fn stand(&self) -> Affine3 {
        let factor = self.units.mm_per_unit();
        let up = match self.up {
            UpAxis::Z => Affine3::IDENTITY,
            // (x, y, z) → (x, −z, y): +Y to +Z.
            UpAxis::Y => Affine3::rotate_x(90.0),
            // (x, y, z) → (−z, y, x): +X to +Z, which is +Z to −X.
            UpAxis::X => Affine3::rotate_y(-90.0),
        };
        let flip = if self.flipped {
            // (x, y, z) → (x, −y, −z).
            Affine3::rotate_x(180.0)
        } else {
            Affine3::IDENTITY
        };
        Affine3::scale(factor, factor, factor).then(up).then(flip)
    }

    /// [`Model::local_mesh`], with the reason alone.
    fn local_mesh(&self) -> Result<TriMesh, ModelError> {
        // Said here, by its name: a turn that is no number would not
        // always come out of the arithmetic as one.
        for (field, value) in [
            ("turn_x_deg", self.turn_x_deg),
            ("turn_y_deg", self.turn_y_deg),
        ] {
            if !value.is_finite() {
                return Err(ModelError::Setting {
                    field,
                    value,
                    expected: "a finite number of degrees",
                });
            }
        }
        let (positions, triangles) = self.data.buffers()?;
        let stood = mesh_of(positions, triangles, self.stand())?;
        // X, then Y, about the middle of the box as it stands, so the
        // model turns where it is (upstream's
        // `modelOrientationAroundBoundsMatrix4`).
        let turn = Affine3::rotate_x(self.turn_x_deg)
            .then(Affine3::rotate_y(self.turn_y_deg))
            .about(stood.bounds().centre());
        let turned = stood.map(&turn).map_err(ModelError::Mesh)?;
        let rest = Affine3::translate(0.0, 0.0, -turned.bounds().min.z);
        turned.map(&rest).map_err(ModelError::Mesh)
    }
}

/// `mesh`, which stands on Z 0, upside down where it stands: `z` to `h −
/// z`, `h` its highest point, X and Y kept. A mirror, so
/// [`TriMesh::map`] reverses the winding ([`Model::local_mesh`]).
fn upside_down(mesh: &TriMesh) -> Result<TriMesh, ModelError> {
    let top_mm = mesh.bounds().max.z;
    // `0·x + 0·y − z + h`: exactly `h − z`, so the highest point lands
    // on 0 and the lowest, at 0, on `h`.
    let turn = Affine3::from_rows([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, top_mm],
    ]);
    mesh.map(&turn).map_err(ModelError::Mesh)
}

impl HeightmapModel {
    /// The heightmap seen from below ([`Model::local_heights`]): 1 at
    /// every pixel of the picture, over the same footprint. The settings
    /// and the picture's header are held as they are from above, so a
    /// model that cannot be read from above cannot be read from below.
    fn flat_underside(&self) -> Result<HeightSamples, ModelError> {
        self.check_settings()?;
        let header = self.picture.header()?;
        let pixels = usize::try_from(u64::from(header.width_px) * u64::from(header.height_px))
            .unwrap_or(usize::MAX);
        // Reserved first, as the brightness is, so a machine that cannot
        // spare them is told so and not aborted.
        let mut height_fractions: Vec<f64> = Vec::new();
        height_fractions.try_reserve_exact(pixels).map_err(|_| {
            ModelError::Picture(BitmapError::Png {
                message: format!(
                    "there is no memory for its {} × {} pixels",
                    header.width_px, header.height_px
                ),
            })
        })?;
        height_fractions.resize(pixels, 1.0);
        Ok(HeightSamples {
            width_px: header.width_px,
            height_px: header.height_px,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            height_fractions,
        })
    }

    /// The settings the heights are made from, each held to its range.
    fn check_settings(&self) -> Result<(), ModelError> {
        let setting = |field, value: f64, ok: bool, expected| {
            if value.is_finite() && ok {
                Ok(())
            } else {
                Err(ModelError::Setting {
                    field,
                    value,
                    expected,
                })
            }
        };
        setting("width_mm", self.width_mm, self.width_mm > 0.0, "above 0")?;
        setting("height_mm", self.height_mm, self.height_mm > 0.0, "above 0")?;
        // Held here as validation holds them, and before the picture is
        // decoded: this is reached by a file that was never validated
        // too, and the smoothing's work grows with its radius.
        setting(
            "gamma",
            self.gamma,
            (MIN_GAMMA..=MAX_GAMMA).contains(&self.gamma),
            "from 0.1 to 10",
        )?;
        setting(
            "smoothing_px",
            self.smoothing_px,
            (0.0..=MAX_SMOOTHING_PX).contains(&self.smoothing_px),
            "from 0 to 50",
        )
    }

    /// [`Model::local_heights`], with the reason alone.
    fn local_heights(&self) -> Result<HeightSamples, ModelError> {
        self.check_settings()?;
        let (width_px, height_px, mut values) = self.picture.brightness()?;
        if self.smoothing_px > 0.0 {
            values = smoothed(&values, width_px, height_px, self.smoothing_px);
        }
        for value in &mut values {
            let curved = value.clamp(0.0, 1.0).powf(self.gamma);
            *value = if self.white_is_high {
                curved
            } else {
                1.0 - curved
            };
        }
        Ok(HeightSamples {
            width_px,
            height_px,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            height_fractions: values,
        })
    }
}

/// `values`, a `width_px`-wide picture's, smoothed by a Gaussian of
/// standard deviation `sigma_px`: along the rows and then along the
/// columns, which is the same as over the plane. A pixel at an edge
/// stands in for those beyond it, so a flat picture stays flat.
///
/// **The work is bounded.** The caller holds `sigma_px` to
/// [`MAX_SMOOTHING_PX`], and it is clamped to that again here, so the
/// weights reach at most `3 × 50 = 150` pixels each way: 301 taps a
/// pixel a pass, two passes. The largest picture, 8192 × 8192, is then
/// at most `8192² × 2 × 301`, about 4 × 10¹⁰ multiply-adds, whatever a
/// file says, and never pixels × pixels.
fn smoothed(values: &[f64], width_px: u32, height_px: u32, sigma_px: f64) -> Vec<f64> {
    let sigma_px = sigma_px.clamp(f64::MIN_POSITIVE, MAX_SMOOTHING_PX);
    // At most 150, so the cast is of a small whole number.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 1..=150 above"
    )]
    let reach = (SMOOTHING_REACH * sigma_px)
        .ceil()
        .clamp(1.0, SMOOTHING_REACH * MAX_SMOOTHING_PX) as usize;
    let weights: Vec<f64> = (0..=reach)
        .map(|k| {
            #[allow(clippy::cast_precision_loss, reason = "at most 150")]
            let d = k as f64 / sigma_px;
            (-0.5 * d * d).exp()
        })
        .collect();
    let total: f64 = weights.iter().sum::<f64>() * 2.0 - weights.first().copied().unwrap_or(1.0);
    let width = usize::try_from(width_px).unwrap_or(0);
    let height = usize::try_from(height_px).unwrap_or(0);

    // One pass along an axis, each sample the weighted sum of those up
    // to `reach` either side of it on that axis, clamped to the picture.
    let pass = |source: &[f64], along_rows: bool| -> Vec<f64> {
        let last = if along_rows { width } else { height }.saturating_sub(1);
        let mut out = Vec::with_capacity(source.len());
        for row in 0..height {
            for column in 0..width {
                let here = if along_rows { column } else { row };
                let sample = |there: usize| {
                    let index = if along_rows {
                        row * width + there
                    } else {
                        there * width + column
                    };
                    source.get(index).copied().unwrap_or(0.0)
                };
                let mut sum = 0.0;
                for (k, weight) in weights.iter().enumerate() {
                    if k == 0 {
                        sum += weight * sample(here);
                    } else {
                        let before = here.saturating_sub(k);
                        let after = here.saturating_add(k).min(last);
                        sum += weight * (sample(before) + sample(after));
                    }
                }
                out.push(sum / total);
            }
        }
        out
    };
    pass(&pass(values, true), false)
}

#[cfg(test)]
mod tests;
