// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models: a mesh file read to the bodies it holds
//! (`docs/specs/phase-7/design.md`, "Data model → dc-import" and
//! "Algorithms → Reading a mesh"; functional 128 to 130).
//!
//! [`sniff`] says what a file is, and [`read_mesh`] reads an STL
//! (`stl.rs`), an OBJ (`obj.rs`) or a 3MF (`threemf.rs`) to a [`MeshFile`]: the
//! file's numbers as `f32`, in the file's own frame. Nothing is turned,
//! mirrored or moved here: which axis is up and what the units are is
//! the user's to say for an STL or an OBJ, and belongs to the model
//! (`dc_project`), not to the reader. A 3MF states its unit and places
//! its build items, so its bodies arrive in millimetres, where the file
//! puts them.
//!
//! A mesh file is untrusted input. Every reader checks a count against
//! the bytes that are there before it allocates for it, refuses more than
//! [`MAX_TRIANGLES`] triangles and any number that is not finite, and
//! refuses the file whole, with the line or the element at fault, rather
//! than give back part of it. Pure: bytes in, values out.
//!
//! A picture of heights is read by [`read_heights`] (`heights.rs`: PNG,
//! JPEG and TIFF to 16-bit gray, "Algorithms → Reading a picture",
//! functional 132), and [`outline()`] (`outline.rs`, "The outline") is what
//! a mesh covers seen from above.

mod encode;
mod heights;
mod obj;
mod outline;
mod stl;
mod threemf;

pub use encode::{encode_heights, stored_heights};
pub use heights::{
    Gray16, HeightsFile, TIFF_DECODER_LIMIT_BYTES, TIFF_MAX_TAG_VALUES, read_heights,
};
pub use outline::{
    OUTLINE_GRID_CELLS, OUTLINE_MESH_TRIANGLES, OUTLINE_MIN_RELATIVE_AREA, OUTLINE_TOLERANCE_MM,
    OUTLINE_UNION_BATCH, outline, outline_of_rect,
};

pub(crate) use threemf::extension_name;

/// An extension a 3MF requires: the prefix its `requiredextensions`
/// lists and the namespace the model declares for that prefix
/// ([`ImportError::MeshExtensionRequired`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredExtension {
    /// The prefix, as the file lists it.
    pub prefix: String,
    /// The extension's XML namespace.
    pub namespace: String,
}

/// The required extensions as a message names them: each extension's
/// published name or namespace, with the prefix and the namespace.
pub(crate) fn required_extensions(extensions: &[RequiredExtension]) -> String {
    extensions
        .iter()
        .map(|e| {
            format!(
                "the {} (prefix `{}`, namespace {})",
                extension_name(&e.namespace),
                e.prefix,
                e.namespace
            )
        })
        .collect::<Vec<_>>()
        .join(" and ")
}

use dc_geometry::{Affine3, GeometryError, MAX_BODIES, MAX_TRIANGLES, Point3, TriMesh};

use crate::{ImportError, ImportWarning};

/// The unit a mesh's numbers are in: format 33's, which a model stores
/// ([`dc_project::MeshUnits`]).
pub use dc_project::MeshUnits;

/// What a model file is: a mesh (STL, OBJ, 3MF) or a picture of heights
/// (PNG, JPEG, TIFF).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFormat {
    /// Stereolithography triangles, binary or text. No units.
    Stl,
    /// Wavefront OBJ. No units.
    Obj,
    /// A 3MF package (ISO/IEC 25422). States its unit.
    ThreeMf,
    /// A PNG picture of heights.
    Png,
    /// A JPEG picture of heights.
    Jpeg,
    /// A TIFF picture of heights.
    Tiff,
    /// An SVG's filled regions, read as a contour heightmap by
    /// [`crate::contour::read_regions`] (contour heightmap addendum,
    /// capability 180): known by its name only.
    Svg,
}

impl ModelFormat {
    /// The format's name as messages write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stl => "STL",
            Self::Obj => "OBJ",
            Self::ThreeMf => "3MF",
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Tiff => "TIFF",
            Self::Svg => "SVG",
        }
    }

    /// Whether [`read_mesh`] reads the format; the others are pictures.
    #[must_use]
    pub const fn is_mesh(self) -> bool {
        matches!(self, Self::Stl | Self::Obj | Self::ThreeMf)
    }
}

impl std::fmt::Display for ModelFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What the file is, from its first bytes and, where they do not say,
/// its name. `head` is the start of the file: 8 bytes are enough.
///
/// A PNG, a JPEG, a TIFF and a zip package (a 3MF) are known by their
/// signature, whatever the file is called. An STL and an OBJ have none,
/// so they are known by the extension of `name`, without regard to case;
/// so is a picture or a 3MF whose bytes do not start as one should, which
/// its reader then refuses with the reason. `None` when neither says.
#[must_use]
pub fn sniff(name: &str, head: &[u8]) -> Option<ModelFormat> {
    const SIGNATURES: [(&[u8], ModelFormat); 7] = [
        (b"\x89PNG\r\n\x1a\n", ModelFormat::Png),
        (b"\xff\xd8\xff", ModelFormat::Jpeg),
        (b"II*\0", ModelFormat::Tiff),
        (b"MM\0*", ModelFormat::Tiff),
        (b"II+\0", ModelFormat::Tiff),
        (b"MM\0+", ModelFormat::Tiff),
        (b"PK\x03\x04", ModelFormat::ThreeMf),
    ];
    if let Some((_, format)) = SIGNATURES.iter().find(|(s, _)| head.starts_with(s)) {
        return Some(*format);
    }
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "stl" => Some(ModelFormat::Stl),
        "obj" => Some(ModelFormat::Obj),
        "3mf" => Some(ModelFormat::ThreeMf),
        "png" => Some(ModelFormat::Png),
        "jpg" | "jpeg" => Some(ModelFormat::Jpeg),
        "tif" | "tiff" => Some(ModelFormat::Tiff),
        "svg" => Some(ModelFormat::Svg),
        _ => None,
    }
}

/// A mesh as its file gives it: positions as `f32`, which is what a
/// project stores, and triangles as three positions each.
///
/// There is at least one triangle and no more than [`MAX_TRIANGLES`],
/// every position is a finite number, and every triangle names positions
/// the mesh has: [`RawMesh::new`] sees to it, and the fields are private
/// so it stays so.
#[derive(Debug, Clone, PartialEq)]
pub struct RawMesh {
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl RawMesh {
    /// A mesh of `triangles`, each three indices into `positions` (x, y,
    /// z in the file's unit).
    ///
    /// Fails as [`TriMesh::new`] does: [`GeometryError::MeshEmpty`] for no
    /// triangle, [`GeometryError::MeshTooLarge`] over [`MAX_TRIANGLES`],
    /// [`GeometryError::MeshNotFinite`] for a position that is not a
    /// finite number and [`GeometryError::MeshIndexOutOfRange`] for a
    /// triangle that names a position that is not there.
    pub fn new(positions: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>) -> Result<Self, GeometryError> {
        if triangles.is_empty() {
            return Err(GeometryError::MeshEmpty);
        }
        if triangles.len() > MAX_TRIANGLES {
            return Err(GeometryError::MeshTooLarge {
                triangles: triangles.len(),
                limit: MAX_TRIANGLES,
            });
        }
        if let Some(position) = positions
            .iter()
            .position(|p| p.iter().any(|v| !v.is_finite()))
        {
            return Err(GeometryError::MeshNotFinite { position });
        }
        for (triangle, corners) in triangles.iter().enumerate() {
            if let Some(&index) = corners.iter().find(|&&c| c as usize >= positions.len()) {
                return Err(GeometryError::MeshIndexOutOfRange {
                    triangle,
                    index,
                    positions: positions.len(),
                });
            }
        }
        Ok(Self {
            positions,
            triangles,
        })
    }

    /// The positions, x, y and z in the file's unit ([`MeshFile::units`]).
    #[must_use]
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// The triangles, each three indices into [`RawMesh::positions`],
    /// wound as the file winds them.
    #[must_use]
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// The mesh as geometry: the same positions, widened to `f64` (which
    /// holds every `f32` exactly), and the same triangles. The numbers
    /// are still the file's: millimetres only when the file's unit is.
    pub fn tri_mesh(&self) -> Result<TriMesh, GeometryError> {
        let positions = self
            .positions
            .iter()
            .map(|&[x, y, z]| Point3 {
                x: f64::from(x),
                y: f64::from(y),
                z: f64::from(z),
            })
            .collect();
        TriMesh::new(positions, self.triangles.clone())
    }
}

/// Positions and the triangles that index them, as a reader hands them
/// over, before [`RawMesh::new`] has checked them.
type Indexed = (Vec<[f32; 3]>, Vec<[u32; 3]>);

/// One body of a mesh file.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshBody {
    /// The body's name where the file gives one (a 3MF object's `name`);
    /// an STL's and an OBJ's bodies have none.
    pub name: Option<String>,
    /// The body's mesh, in the file's frame and in [`MeshFile::units`].
    pub mesh_f32: RawMesh,
    /// How the file placed the body, for a 3MF: its build item's
    /// transform, lengths in millimetres. It is **already applied** to
    /// [`MeshBody::mesh_f32`], which is where the file puts the body;
    /// this is the record of it, and applying it again is a mistake.
    /// `None` for an STL and an OBJ, which place nothing.
    pub placement: Option<Affine3>,
}

/// What [`read_mesh`] read.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshFile {
    /// The file's bodies, in the file's order; at least one. An STL's and
    /// an OBJ's are its separate pieces ([`TriMesh::bodies`]), a 3MF's
    /// its build items.
    pub bodies: Vec<MeshBody>,
    /// The unit of every body's numbers: `Some(Mm)` for a 3MF, whose
    /// numbers are converted from the unit it states; `None` for an STL
    /// and an OBJ, which state none, so the user must say.
    pub units: Option<MeshUnits>,
    /// What was skipped or left out; the bodies are still usable.
    pub notes: Vec<ImportWarning>,
}

/// Reads a mesh file of the given format ([`sniff`]).
///
/// Fails with [`ImportError::NotAMesh`] for a picture format, and for a
/// file that cannot be read with [`ImportError::MeshUnreadable`],
/// [`ImportError::MeshLine`] (text STL and OBJ: the line at fault),
/// [`ImportError::MeshElement`] (3MF: the element at fault),
/// [`ImportError::MeshPackageTooLarge`] (a 3MF that unpacks to more than
/// 512 MB) or [`ImportError::MeshTooLarge`] (more than [`MAX_TRIANGLES`]
/// triangles). A refused file gives nothing: there is no partial mesh.
pub fn read_mesh(bytes: &[u8], format: ModelFormat) -> Result<MeshFile, ImportError> {
    let mut notes = Vec::new();
    let (positions, triangles) = match format {
        ModelFormat::Stl => stl::read(bytes)?,
        ModelFormat::Obj => obj::read(bytes, &mut notes)?,
        ModelFormat::ThreeMf => return threemf::read(bytes),
        ModelFormat::Png | ModelFormat::Jpeg | ModelFormat::Tiff | ModelFormat::Svg => {
            return Err(ImportError::NotAMesh { format });
        }
    };
    let bodies = separate_bodies(positions, triangles, &mut notes)?;
    Ok(MeshFile {
        bodies,
        units: None,
        notes,
    })
}

/// The separate pieces of one mesh, each a body with no name and no
/// placement (functional 130): triangles that share a corner are one
/// piece, as [`TriMesh::bodies`] tells them apart. More than
/// [`MAX_BODIES`] pieces stay one body, with a note saying so.
fn separate_bodies(
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    notes: &mut Vec<ImportWarning>,
) -> Result<Vec<MeshBody>, ImportError> {
    let body = |mesh_f32| MeshBody {
        name: None,
        mesh_f32,
        placement: None,
    };
    let whole = RawMesh::new(positions, triangles)?;
    let mesh = whole.tri_mesh()?;
    let count = mesh.body_count();
    if count > MAX_BODIES {
        notes.push(ImportWarning::MeshTooManyBodies {
            bodies: count,
            limit: MAX_BODIES,
        });
    }
    if count <= 1 || count > MAX_BODIES {
        return Ok(vec![body(whole)]);
    }
    mesh.bodies()
        .iter()
        .map(|piece| {
            let positions = piece
                .positions()
                .iter()
                .map(|p| [narrow(p.x), narrow(p.y), narrow(p.z)])
                .collect();
            Ok(body(RawMesh::new(positions, piece.triangles().to_vec())?))
        })
        .collect()
}

/// `value` as the nearest `f32`: exactly itself when it was widened from
/// one, as a piece's positions were, and infinite when it is beyond what
/// an `f32` holds, which [`RawMesh::new`] then refuses.
#[allow(
    clippy::cast_possible_truncation,
    reason = "rounding to the nearest f32 is the point; out of range becomes infinite and is refused"
)]
fn narrow(value: f64) -> f32 {
    value as f32
}

/// The positions the triangles name, in the order they have, and the
/// triangles renumbered to them: a position no triangle names is left
/// out, so it has no say in the mesh's size. A triangle naming a position
/// that is not there is kept as it is, for [`RawMesh::new`] to refuse.
fn used_positions(positions: &[[f32; 3]], triangles: Vec<[u32; 3]>) -> Indexed {
    let mut used = vec![false; positions.len()];
    for corner in triangles.iter().flatten() {
        if let Some(slot) = used.get_mut(*corner as usize) {
            *slot = true;
        }
    }
    if used.iter().all(|u| *u) {
        return (positions.to_vec(), triangles);
    }
    let mut moved: Vec<Option<u32>> = vec![None; positions.len()];
    let mut kept = Vec::new();
    for ((p, used), slot) in positions.iter().zip(&used).zip(&mut moved) {
        if *used {
            *slot = u32::try_from(kept.len()).ok();
            kept.push(*p);
        }
    }
    let renumbered = triangles
        .into_iter()
        .map(|corners| corners.map(|c| moved.get(c as usize).copied().flatten().unwrap_or(c)))
        .collect();
    (kept, renumbered)
}

/// A position with a negative zero made a plain zero: the same point,
/// under the one bit pattern that corners are welded by.
fn plain_zeros(p: [f32; 3]) -> [f32; 3] {
    p.map(|v| v + 0.0)
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "tests fail by panicking"
)]
pub(crate) mod test_support {
    //! Mesh files built in memory for the readers' tests, and the
    //! committed fixtures they are checked against.

    use super::*;
    use dc_geometry::mesh::shapes;
    use std::fmt::Write as _;

    /// A triangle as three corners.
    pub(crate) type Corners = [[f32; 3]; 3];

    /// The twelve triangles of a cube of `side` with its lowest corner at
    /// `at`, wound counter-clockwise from outside.
    pub(crate) fn cube(at: [f32; 3], side: f32) -> Vec<Corners> {
        shapes::cube(f64::from(side))
            .mesh()
            .corners()
            .map(|corners| {
                corners.map(|p| {
                    [
                        narrow(p.x) + at[0],
                        narrow(p.y) + at[1],
                        narrow(p.z) + at[2],
                    ]
                })
            })
            .collect()
    }

    /// A binary STL of `triangles` under an 80-byte header that starts
    /// with `header`. Normals are written as zeros.
    pub(crate) fn binary_stl(header: &[u8], triangles: &[Corners]) -> Vec<u8> {
        let mut out = vec![0u8; 80];
        out[..header.len()].copy_from_slice(header);
        out.extend(u32::try_from(triangles.len()).unwrap().to_le_bytes());
        for triangle in triangles {
            out.extend([0u8; 12]);
            for value in triangle.iter().flatten() {
                out.extend(value.to_le_bytes());
            }
            out.extend([0u8; 2]);
        }
        out
    }

    /// A text STL of `triangles`, one solid called `name`.
    pub(crate) fn ascii_stl(name: &str, triangles: &[Corners]) -> String {
        let mut out = format!("solid {name}\n");
        for triangle in triangles {
            out.push_str("  facet normal 0 0 0\n    outer loop\n");
            for [x, y, z] in triangle {
                writeln!(out, "      vertex {x} {y} {z}").unwrap();
            }
            out.push_str("    endloop\n  endfacet\n");
        }
        writeln!(out, "endsolid {name}").unwrap();
        out
    }

    /// The least and greatest corner of a body.
    pub(crate) fn bounds(mesh: &RawMesh) -> ([f32; 3], [f32; 3]) {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        for p in mesh.positions() {
            for axis in 0..3 {
                low[axis] = low[axis].min(p[axis]);
                high[axis] = high[axis].max(p[axis]);
            }
        }
        (low, high)
    }

    /// Holds a committed fixture of `tests/fixtures/models/` to what its
    /// builder makes, by what the two read as: a zip's bytes depend on
    /// the version of the library that wrote it. With `DC_BLESS=1` writes
    /// the fixture instead.
    pub(crate) fn assert_fixture_reads_alike(name: &str, built: &[u8], format: ModelFormat) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/models")
            .join(name);
        if std::env::var_os("DC_BLESS").is_some() {
            std::fs::write(&path, built).expect("the fixture is written");
        }
        let committed = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{name} cannot be read ({e}); run with DC_BLESS=1"));
        assert_eq!(
            read_mesh(&committed, format).expect("the fixture reads"),
            read_mesh(built, format).expect("what the test builds reads"),
            "tests/fixtures/models/{name} is not what its test builds; run with DC_BLESS=1"
        );
    }

    /// Holds a committed fixture of `tests/fixtures/models/` to the bytes
    /// its builder makes; with `DC_BLESS=1` writes them instead.
    pub(crate) fn assert_fixture(name: &str, built: &[u8]) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/models")
            .join(name);
        if std::env::var_os("DC_BLESS").is_some() {
            std::fs::write(&path, built).expect("the fixture is written");
        }
        let committed = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{name} cannot be read ({e}); run with DC_BLESS=1"));
        assert!(
            committed == built,
            "tests/fixtures/models/{name} is not what its test builds; run with DC_BLESS=1"
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "tests fail by panicking, and compare numbers a file gives exactly"
)]
mod tests {
    use super::test_support::{binary_stl, bounds, cube};
    use super::*;

    #[test]
    fn a_signature_says_what_a_file_is_and_a_name_says_the_rest() {
        let cases: [(&str, &[u8], Option<ModelFormat>); 12] = [
            ("part.stl", b"solid part", Some(ModelFormat::Stl)),
            ("PART.STL", &[0; 8], Some(ModelFormat::Stl)),
            ("part.obj", b"# made by", Some(ModelFormat::Obj)),
            (
                "part.3mf",
                b"PK\x03\x04\x14\0\0\0",
                Some(ModelFormat::ThreeMf),
            ),
            ("part.3mf", b"not a zip", Some(ModelFormat::ThreeMf)),
            ("relief.png", b"\x89PNG\r\n\x1a\n", Some(ModelFormat::Png)),
            ("relief.jpeg", b"\xff\xd8\xff\xe0", Some(ModelFormat::Jpeg)),
            ("relief.tif", b"II*\0\x08\0\0\0", Some(ModelFormat::Tiff)),
            ("relief.tiff", b"MM\0*\0\0\0\x08", Some(ModelFormat::Tiff)),
            // The bytes win over the name.
            ("relief.stl", b"\x89PNG\r\n\x1a\n", Some(ModelFormat::Png)),
            ("part.step", b"ISO-10303-21;", None),
            ("part", b"solid part", None),
        ];
        for (name, head, expected) in cases {
            assert_eq!(sniff(name, head), expected, "{name} starting {head:?}");
        }
    }

    #[test]
    fn a_picture_is_not_a_mesh() {
        for format in [ModelFormat::Png, ModelFormat::Jpeg, ModelFormat::Tiff] {
            assert!(!format.is_mesh());
            assert!(
                matches!(
                    read_mesh(b"\x89PNG\r\n\x1a\n", format),
                    Err(ImportError::NotAMesh { format: f }) if f == format
                ),
                "{format}"
            );
        }
    }

    /// Acceptance 163 at the reader: one, two and three cubes apart are
    /// that many bodies, in the file's order, each with its own size.
    #[test]
    fn separate_cubes_in_a_file_are_separate_bodies() {
        for count in 1..=3u8 {
            let mut triangles = Vec::new();
            for k in 0..count {
                triangles.extend(cube([f32::from(k) * 30.0, 0.0, 0.0], 10.0));
            }
            let file = read_mesh(&binary_stl(b"cubes", &triangles), ModelFormat::Stl).unwrap();
            assert_eq!(file.bodies.len(), usize::from(count));
            assert!(file.notes.is_empty(), "{:?}", file.notes);
            for (k, body) in file.bodies.iter().enumerate() {
                let x = f32::from(u8::try_from(k).unwrap()) * 30.0;
                assert_eq!(
                    bounds(&body.mesh_f32),
                    ([x, 0.0, 0.0], [x + 10.0, 10.0, 10.0]),
                    "body {k} of {count}"
                );
                assert_eq!(body.mesh_f32.triangles().len(), 12);
                assert_eq!(body.mesh_f32.positions().len(), 8);
                assert_eq!((body.name.as_ref(), body.placement), (None, None));
            }
        }
    }

    /// Acceptance 163: two cubes that share an edge are one body.
    #[test]
    fn cubes_sharing_an_edge_are_one_body() {
        let mut triangles = cube([0.0, 0.0, 0.0], 10.0);
        triangles.extend(cube([10.0, 10.0, 0.0], 10.0));
        let file = read_mesh(&binary_stl(b"", &triangles), ModelFormat::Stl).unwrap();
        assert_eq!(file.bodies.len(), 1);
        assert_eq!(file.bodies[0].mesh_f32.triangles().len(), 24);
    }

    /// Acceptance 163: 65 bodies import as one, with the message
    /// (upstream's `MAX_IMPORT_BODIES`, `dc_geometry::MAX_BODIES`).
    #[test]
    fn sixty_five_bodies_are_one_with_a_note() {
        let mut triangles = Vec::new();
        for k in 0..65u8 {
            triangles.extend(cube([f32::from(k) * 3.0, 0.0, 0.0], 1.0));
        }
        let file = read_mesh(&binary_stl(b"", &triangles), ModelFormat::Stl).unwrap();
        assert_eq!(file.bodies.len(), 1);
        assert_eq!(file.bodies[0].mesh_f32.triangles().len(), 65 * 12);
        assert_eq!(
            file.notes,
            [ImportWarning::MeshTooManyBodies {
                bodies: 65,
                limit: 64
            }]
        );
        assert_eq!(file.notes[0].code(), "mesh_too_many_bodies");
        let message = file.notes[0].to_string();
        assert!(
            message.contains("65") && message.contains("64"),
            "{message}"
        );
    }

    #[test]
    fn a_raw_mesh_refuses_what_a_mesh_cannot_be() {
        let corner = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert_eq!(
            RawMesh::new(corner.to_vec(), Vec::new()),
            Err(GeometryError::MeshEmpty)
        );
        assert_eq!(
            RawMesh::new(corner.to_vec(), vec![[0, 1, 3]]),
            Err(GeometryError::MeshIndexOutOfRange {
                triangle: 0,
                index: 3,
                positions: 3
            })
        );
        let mut not_finite = corner.to_vec();
        not_finite[2][1] = f32::NAN;
        assert_eq!(
            RawMesh::new(not_finite, vec![[0, 1, 2]]),
            Err(GeometryError::MeshNotFinite { position: 2 })
        );
        let mesh = RawMesh::new(corner.to_vec(), vec![[0, 1, 2]]).unwrap();
        let geometry = mesh.tri_mesh().unwrap();
        assert_eq!(geometry.triangles(), mesh.triangles());
        assert_eq!(geometry.bounds().max.y, 1.0);
    }

    #[test]
    fn positions_no_triangle_names_are_left_out() {
        let positions = [[9.0, 9.0, 9.0], [0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let (kept, triangles) = used_positions(&positions, vec![[1, 2, 3]]);
        assert_eq!(kept, positions[1..]);
        assert_eq!(triangles, [[0, 1, 2]]);
    }
}
