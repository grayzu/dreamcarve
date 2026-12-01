// Copyright (c) 2026 SolidCraft contributors
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported and modified from SolidCraft:
//   crates/io/src/threemf.rs (read_3mf and what it calls), at commit
//   96f8d1b3be26

//! 3MF packages (`docs/specs/phase-7/design.md`, "Reading a mesh";
//! functional 128 and 130, acceptance 161).
//!
//! The format is the 3MF Core Specification, version 1.4.0, of the 3MF
//! Consortium (<https://github.com/3MFConsortium/spec_core>), published
//! as ISO/IEC 25422. Read from it, by section:
//!
//! - **The package** (2.1, appendix C): a zip whose root relationships
//!   (`_rels/.rels`) name the 3D model part by a relationship of the
//!   StartPart type. That part alone is read.
//! - **`<model>`** (3.4): `unit` (micron, millimeter, centimeter, inch,
//!   foot, meter; millimeter when absent) and `requiredextensions`.
//! - **Objects** (chapter 4): `<object>` with a `<mesh>` of `<vertex x y
//!   z>` and `<triangle v1 v2 v3>`, or with `<components>` that place
//!   other objects.
//! - **Build items** (3.4.3): `<item objectid transform>`; only what an
//!   item names is output.
//! - **Transforms** (3.3): twelve numbers `m00 m01 m02 m10 … m32`, the
//!   first three columns of a row-major 4 × 4 matrix whose last column
//!   is 0, 0, 0, 1. A point is a row on the left of it, so
//!   `x′ = x·m00 + y·m10 + z·m20 + m30`, and the last three numbers are
//!   the move, in the model's unit.
//! - **Extensions** (2.3.1, 2.3.3.1): elements and attributes of any
//!   other namespace are passed over.
//!
//! Taken from SolidCraft's reader: the bounded reading of a zip entry,
//! the name a part is looked up by, the transform as twelve numbers with
//! its composition, the walk that flattens components under a triangle
//! budget with a depth bound and a loop check, copying only the vertices
//! an object's triangles name, and reversing a triangle's winding under
//! a transform that mirrors (3.3: the volume must keep its sign).
//!
//! Not taken: the Production extension (objects in other model parts),
//! slicer settings, materials and colours, face tags, and the writer.
//! The XML is read as a tree with `roxmltree`, where SolidCraft reads a
//! stream of events.
//!
//! Where the two differ the specification is followed:
//!
//! - The model part is the one the StartPart relationship names. With no
//!   such relationship the file is not a 3MF package and is refused;
//!   SolidCraft falls back to `3D/3dmodel.model`, and takes any
//!   relationship whose type ends in `/3dmodel`.
//! - Elements are matched in the core namespace, so an extension's
//!   element with a core element's name is not mistaken for it.
//! - Only objects of type `model` are cut (4: supports may be ignored,
//!   and `other` is never output).
//! - A file is refused whole when a build item cannot be placed, where
//!   SolidCraft keeps the items it could place (functional 128).
//!
//! One rule is the design's and not the specification's: a required
//! extension that is not supported means a consumer must not process the
//! file (3.4). DreamCarve reads the core mesh and says so in a note
//! naming the extension, since the mesh is what a cut needs.
//!
//! A package is untrusted. Its entries are counted and a part's stated
//! size is checked before it is inflated, the inflating stops at the
//! allowance whatever the entry states, the XML tree is capped, and a
//! DTD is refused (2.3.2). Vertices are scaled to millimetres and moved
//! by their build item's transform as they are read, so a body is where
//! the file puts it. Nothing is turned for Y-up: 3MF is right-handed
//! with Z up (3.1), as DreamCarve is.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};

use dc_geometry::{Affine3, MAX_COORDINATE_MM, MAX_TRIANGLES};
use roxmltree::{Document, Node, ParsingOptions};

use super::{MeshBody, MeshFile, MeshUnits, ModelFormat, RawMesh, narrow};
use crate::{ImportError, ImportWarning};

/// The most a package's parts may unpack to, bytes, together: 512 MB
/// (design, "Reading a mesh").
pub(super) const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;
/// The most entries a package may have.
const MAX_ENTRIES: usize = 10_000;
/// The most the package's relationships part may unpack to, bytes. One
/// names a handful of parts.
const MAX_RELATIONSHIPS_BYTES: u64 = 1024 * 1024;
/// The most nodes of XML the model part may be. A mesh at the triangle
/// limit that shares no vertex is eight million elements; a tree past
/// this cannot be a mesh within the limit, and each node costs memory.
const MAX_MODEL_NODES: u32 = 9_000_000;
/// How deep components may place components.
const MAX_COMPONENT_DEPTH: usize = 16;

/// The 3D Model namespace (appendix C.3).
const CORE_NS: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
/// The StartPart relationship type (appendix C.2).
const START_PART: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
/// The namespace every XML document has for `xml:` attributes.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// An extension as a note names it.
pub(crate) fn extension_name(namespace: &str) -> String {
    format!("extension `{namespace}`")
}

/// The bodies of a 3MF package: one a build item, in millimetres, where
/// the file puts it.
pub(super) fn read(bytes: &[u8]) -> Result<MeshFile, ImportError> {
    read_within(bytes, MAX_UNPACKED_BYTES)
}

/// [`read`] with the package's allowance given.
fn read_within(_bytes: &[u8], _allowance_bytes: u64) -> Result<MeshFile, ImportError> {
    Err(ImportError::MeshUnreadable {
        format: ModelFormat::ThreeMf,
        reason: "3MF is not read yet".to_owned(),
    })
}

/// The name a part is looked up by.
fn part_key(name: &str) -> String {
    name.to_owned()
}

/// A transform as 3MF writes it: `[m00 m01 m02 m10 … m32]`.
type Xf = [f64; 12];
const IDENTITY: Xf = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

fn parse_xf(_value: Option<&str>) -> Result<Xf, String> {
    Err("transforms are not read yet".to_owned())
}

fn in_mm(xf: Xf, _unit_mm: f64) -> Xf {
    xf
}

fn apply(_m: &Xf, p: [f64; 3]) -> [f64; 3] {
    p
}

fn compose(a: &Xf, _b: &Xf) -> Xf {
    *a
}

fn determinant(_m: &Xf) -> f64 {
    0.0
}

fn affine(_m: &Xf) -> Affine3 {
    Affine3::IDENTITY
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
    use super::super::read_mesh;
    use super::super::test_support::{assert_fixture_reads_alike, bounds};
    use super::*;
    use dc_geometry::assert_approx_eq;
    use std::io::Write as _;

    const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

    const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

    /// A zip of `parts`, deflated as a 3MF is.
    fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut bytes);
        for (name, data) in parts {
            writer
                .start_file(
                    *name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .expect("the entry starts");
            writer.write_all(data).expect("the entry is written");
        }
        writer.finish().expect("the zip is finished");
        bytes.into_inner()
    }

    /// A 3MF package whose model part is `model`.
    fn package(model: &str) -> Vec<u8> {
        zip_of(&[
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", RELATIONSHIPS.as_bytes()),
            ("3D/3dmodel.model", model.as_bytes()),
        ])
    }

    /// The `<mesh>` of a box from the origin to (`x`, `y`, `z`): eight
    /// vertices and twelve triangles, wound counter-clockwise from
    /// outside, as `tests/fixtures/models/quads.obj` winds its faces.
    fn box_mesh(x: f64, y: f64, z: f64) -> String {
        let mut out = String::from("<mesh><vertices>");
        for [a, b, c] in [
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ] {
            out.push_str(&format!(r#"<vertex x="{a}" y="{b}" z="{c}"/>"#));
        }
        out.push_str("</vertices><triangles>");
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            out.push_str(&format!(
                r#"<triangle v1="{a}" v2="{b}" v3="{c}"/><triangle v1="{a}" v2="{c}" v3="{d}"/>"#
            ));
        }
        out.push_str("</triangles></mesh>");
        out
    }

    /// A model part: `attributes` on `<model>`, then its resources and
    /// build.
    fn model(attributes: &str, resources: &str, build: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model xmlns="{CORE_NS}" xml:lang="en-US" {attributes}>
 <resources>{resources}</resources>
 <build>{build}</build>
</model>
"#
        )
    }

    fn read_model(text: &str) -> Result<MeshFile, ImportError> {
        read_mesh(&package(text), ModelFormat::ThreeMf)
    }

    /// The volume a body encloses, mm³: positive when its faces look out.
    fn volume(mesh: &RawMesh) -> f64 {
        mesh.tri_mesh()
            .unwrap()
            .corners()
            .map(|[a, b, c]| {
                a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                    + a.z * (b.x * c.y - b.y * c.x)
            })
            .sum::<f64>()
            / 6.0
    }

    fn assert_bounds(mesh: &RawMesh, low: [f64; 3], high: [f64; 3]) {
        let (found_low, found_high) = bounds(mesh);
        for axis in 0..3 {
            assert_approx_eq!(f64::from(found_low[axis]), low[axis], 1e-4);
            assert_approx_eq!(f64::from(found_high[axis]), high[axis], 1e-4);
        }
    }

    /// `tests/fixtures/models/two-items-inch.3mf`: a 1 × 2 × 3 inch block
    /// placed twice, as it is and turned a quarter turn about Z and moved
    /// 5 inches along X.
    fn two_items_inch() -> String {
        model(
            r#"unit="inch""#,
            &format!(
                r#"<object id="1" type="model" name="block">{}</object>"#,
                box_mesh(1.0, 2.0, 3.0)
            ),
            r#"<item objectid="1"/><item objectid="1" transform="0 1 0 -1 0 0 0 0 1 5 0 0"/>"#,
        )
    }

    /// Acceptance 161: a file in inches with two build items, one
    /// rotated, is two bodies at the file's placements, 25.4 times its
    /// numbers.
    ///
    /// The second item's transform takes (x, y, z) to (5 − y, x, z)
    /// (3.3: a point is a row on the left, so x′ = x·m00 + y·m10 + m30 =
    /// 5 − y and y′ = x·m01 = x): a quarter turn counter-clockwise about
    /// Z, then 5 inches along X. The block from the origin to (1, 2, 3)
    /// lands from (3, 0, 0) to (5, 1, 3) inches. Were the twelve numbers
    /// read column by column the turn would be the other way, and the
    /// block would land at negative Y.
    #[test]
    fn units_and_build_items_place_two_bodies() {
        let bytes = package(&two_items_inch());
        assert_fixture_reads_alike("two-items-inch.3mf", &bytes, ModelFormat::ThreeMf);
        let file = read_mesh(&bytes, ModelFormat::ThreeMf).unwrap();
        assert_eq!(file.units, Some(MeshUnits::Mm));
        assert!(file.notes.is_empty(), "{:?}", file.notes);
        let [first, second] = file.bodies.as_slice() else {
            panic!("two build items are two bodies: {}", file.bodies.len());
        };
        for body in [first, second] {
            assert_eq!(body.name.as_deref(), Some("block"));
            assert_eq!(body.mesh_f32.triangles().len(), 12);
            assert_eq!(body.mesh_f32.positions().len(), 8);
            // 6 cubic inches, and the faces still look out.
            assert_approx_eq!(volume(&body.mesh_f32), 6.0 * 25.4 * 25.4 * 25.4, 0.05);
        }
        assert_bounds(&first.mesh_f32, [0.0; 3], [25.4, 50.8, 76.2]);
        assert_eq!(first.placement, Some(Affine3::IDENTITY));
        assert_bounds(&second.mesh_f32, [76.2, 0.0, 0.0], [127.0, 25.4, 76.2]);
        // The block's far corner (1, 2, 3) goes to (3, 1, 3) inches: a
        // turn, not a mirror image.
        let corner = second.mesh_f32.positions()[6].map(f64::from);
        assert_approx_eq!(corner[0], 76.2, 1e-4);
        assert_approx_eq!(corner[1], 25.4, 1e-4);
        assert_approx_eq!(corner[2], 76.2, 1e-4);
        assert_eq!(
            second.placement,
            Some(Affine3::from_rows([
                [0.0, -1.0, 0.0, 127.0],
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ]))
        );
        // The record is the map that was applied: it takes the object's
        // corner, in millimetres, to where the body has it.
        let placed = second
            .placement
            .unwrap()
            .apply(dc_geometry::Point3::new(25.4, 50.8, 76.2));
        assert_approx_eq!(placed.x, corner[0], 1e-4);
        assert_approx_eq!(placed.y, corner[1], 1e-4);
    }

    /// Every unit of 3.4 scales to millimetres, and no unit is
    /// millimetres.
    #[test]
    fn every_unit_is_read_to_millimetres() {
        let cases = [
            (r#"unit="micron""#, 0.001),
            (r#"unit="millimeter""#, 1.0),
            ("", 1.0),
            (r#"unit="centimeter""#, 10.0),
            (r#"unit="inch""#, 25.4),
            (r#"unit="foot""#, 304.8),
            (r#"unit="meter""#, 1000.0),
        ];
        for (unit, scale) in cases {
            let text = model(
                unit,
                &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 2.0, 3.0)),
                r#"<item objectid="1" transform="1 0 0 0 1 0 0 0 1 1 1 1"/>"#,
            );
            let file = read_model(&text).unwrap();
            assert_bounds(
                &file.bodies[0].mesh_f32,
                [scale; 3],
                [2.0 * scale, 3.0 * scale, 4.0 * scale],
            );
            assert_eq!(file.bodies[0].name, None);
        }
        let err = read_model(&model(r#"unit="furlong""#, "", "")).expect_err("no such unit");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "model"),
            "{err}"
        );
        assert!(err.to_string().contains("furlong"), "{err}");
    }

    /// Components are flattened into their build item's body, each
    /// placed in its object and then as the object is (4.2.1).
    ///
    /// Object 2 holds object 1 (a unit cube) twice: moved 10 along X,
    /// and mirrored in X. Object 3 holds object 2 moved 100 along Y. The
    /// item doubles everything and moves it 1 along X, so a point p of
    /// the first cube lands at 2·(p + (10, 100, 0)) + (1, 0, 0): X from
    /// 21 to 23. Were the item's transform applied first, it would be 11
    /// to 13. The mirrored cube lands at X from −1 to 1, with its faces
    /// turned back to look out, so the volume is two cubes of side 2.
    #[test]
    fn components_are_flattened() {
        let text = model(
            "",
            &format!(
                r#"<object id="1" name="cube">{}</object>
<object id="2"><components>
 <component objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>
 <component objectid="1" transform="-1 0 0 0 1 0 0 0 1 0 0 0"/>
</components></object>
<object id="3" name="pair"><components>
 <component objectid="2" transform="1 0 0 0 1 0 0 0 1 0 100 0"/>
</components></object>"#,
                box_mesh(1.0, 1.0, 1.0)
            ),
            r#"<item objectid="3" transform="2 0 0 0 2 0 0 0 2 1 0 0"/>"#,
        );
        let file = read_model(&text).unwrap();
        let [body] = file.bodies.as_slice() else {
            panic!("one build item is one body: {}", file.bodies.len());
        };
        assert_eq!(body.name.as_deref(), Some("pair"));
        assert_eq!(body.mesh_f32.triangles().len(), 24);
        assert_eq!(body.mesh_f32.positions().len(), 16);
        assert_bounds(&body.mesh_f32, [-1.0, 200.0, 0.0], [23.0, 202.0, 2.0]);
        let first: Vec<f32> = body.mesh_f32.positions()[..8]
            .iter()
            .map(|p| p[0])
            .collect();
        assert!(first.iter().all(|x| (21.0..=23.0).contains(x)), "{first:?}");
        assert_approx_eq!(volume(&body.mesh_f32), 16.0, 1e-3);
    }

    #[test]
    fn components_that_cannot_be_placed_refuse_the_file() {
        let cube = box_mesh(1.0, 1.0, 1.0);
        // A loop: 2 places 3 and 3 places 2.
        let looped = model(
            "",
            &format!(
                r#"<object id="1">{cube}</object>
<object id="2"><components><component objectid="3"/></components></object>
<object id="3"><components><component objectid="1"/><component objectid="2"/></components></object>"#
            ),
            r#"<item objectid="2"/>"#,
        );
        let err = read_model(&looped).expect_err("a loop");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "component 2 of object 3"),
            "{err}"
        );

        // Nested past the depth bound: object k places object k − 1.
        let mut chain = format!(r#"<object id="1">{cube}</object>"#);
        for id in 2..=18 {
            chain.push_str(&format!(
                r#"<object id="{id}"><components><component objectid="{}"/></components></object>"#,
                id - 1
            ));
        }
        let deep = read_model(&model("", &chain, r#"<item objectid="18"/>"#)).expect_err("deep");
        assert!(deep.to_string().contains("more than 16 deep"), "{deep}");
        assert!(read_model(&model("", &chain, r#"<item objectid="16"/>"#)).is_ok());

        // An object that is not there, from a build item and a component.
        let missing = read_model(&model(
            "",
            &format!(r#"<object id="1">{cube}</object>"#),
            r#"<item objectid="1"/><item objectid="7"/>"#,
        ))
        .expect_err("no object 7");
        assert!(
            matches!(&missing, ImportError::MeshElement { element, .. } if element == "build item 2"),
            "{missing}"
        );
        assert!(missing.to_string().contains("object 7"), "{missing}");

        // Many placements of a small object are over the triangle limit
        // together, and are refused without being copied out.
        let mut many = format!(r#"<object id="1">{cube}</object><object id="2"><components>"#);
        for _ in 0..500 {
            many.push_str(r#"<component objectid="1"/>"#);
        }
        many.push_str("</components></object><object id=\"3\"><components>");
        for _ in 0..500 {
            many.push_str(r#"<component objectid="2"/>"#);
        }
        many.push_str("</components></object>");
        let err = read_model(&model("", &many, r#"<item objectid="3"/>"#)).expect_err("3M");
        assert!(matches!(err, ImportError::MeshTooLarge { .. }), "{err}");
    }

    /// `tests/fixtures/models/extension.3mf`: a cube in a file that
    /// requires the production extension, uses the materials extension
    /// and a vendor's own, and has base materials.
    fn with_extensions() -> String {
        format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" requiredextensions="p"
 xmlns="{CORE_NS}"
 xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"
 xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02"
 xmlns:v="https://dreamcarve.example/3mf/test-extension">
 <metadata name="Application">DreamCarve test fixture</metadata>
 <resources>
  <basematerials id="5"><base name="Oak" displaycolor="#B08050"/></basematerials>
  <m:colorgroup id="6"><m:color color="#FF0000"/></m:colorgroup>
  <object id="1" type="model" name="cube" pid="5" pindex="0" p:UUID="b0b0c0de-0000-4000-8000-000000000001">
   {}
  </object>
  <v:object id="2"><v:vertex x="nonsense"/></v:object>
 </resources>
 <build p:UUID="b0b0c0de-0000-4000-8000-000000000002">
  <item objectid="1" p:UUID="b0b0c0de-0000-4000-8000-000000000003"/>
  <v:item objectid="99"/>
 </build>
</model>
"##,
            box_mesh(10.0, 10.0, 10.0)
                .replace("<vertices>", r#"<vertices><v:vertex x="1" y="2" z="3"/>"#)
                .replace(
                    "<triangles>",
                    r#"<triangles><v:triangle v1="9" v2="9" v3="9"/>"#
                )
        )
    }

    /// Acceptance 161: a file with extensions DreamCarve does not read
    /// imports, with a note naming each (functional 128). Elements of
    /// other namespaces are passed over even where they have a core
    /// element's name (2.3.3.1).
    #[test]
    fn an_extension_is_noted_and_the_mesh_read() {
        let bytes = package(&with_extensions());
        assert_fixture_reads_alike("extension.3mf", &bytes, ModelFormat::ThreeMf);
        let file = read_mesh(&bytes, ModelFormat::ThreeMf).unwrap();
        let [body] = file.bodies.as_slice() else {
            panic!("one body: {}", file.bodies.len());
        };
        assert_eq!(body.mesh_f32.triangles().len(), 12);
        assert_eq!(body.mesh_f32.positions().len(), 8);
        assert_bounds(&body.mesh_f32, [0.0; 3], [10.0; 3]);
        let extension = |namespace: &str, required| ImportWarning::MeshExtensionIgnored {
            namespace: namespace.to_owned(),
            required,
        };
        assert_eq!(
            file.notes,
            [
                extension(
                    "http://schemas.microsoft.com/3dmanufacturing/production/2015/06",
                    true
                ),
                extension(
                    "http://schemas.microsoft.com/3dmanufacturing/material/2015/02",
                    false
                ),
                extension("https://dreamcarve.example/3mf/test-extension", false),
                ImportWarning::MeshMaterialsIgnored,
            ]
        );
        let messages: Vec<String> = file.notes.iter().map(ToString::to_string).collect();
        assert!(
            messages[0].contains("requires the production extension"),
            "{messages:?}"
        );
        assert!(
            messages[1].contains("uses the materials and properties extension"),
            "{messages:?}"
        );
        assert!(
            messages[2].contains("https://dreamcarve.example/3mf/test-extension"),
            "{messages:?}"
        );
        let codes: Vec<&str> = file.notes.iter().map(ImportWarning::code).collect();
        assert_eq!(
            codes,
            [
                "mesh_extension_ignored",
                "mesh_extension_ignored",
                "mesh_extension_ignored",
                "mesh_materials_ignored"
            ]
        );

        // A required prefix the file never declares is named as it is.
        let undeclared = read_model(&model(
            r#"requiredextensions="s""#,
            &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0)),
            r#"<item objectid="1"/>"#,
        ))
        .unwrap();
        assert_eq!(undeclared.notes, [extension("s", true)]);
    }

    /// Supports and objects of type `other` are not cut (chapter 4), and
    /// an item that places nothing else makes no body, with a note.
    #[test]
    fn supports_are_left_out() {
        let cube = box_mesh(1.0, 1.0, 1.0);
        let resources = format!(
            r#"<object id="1">{cube}</object>
<object id="2" type="support">{cube}</object>
<object id="3" type="other">{cube}</object>
<object id="4"><components><component objectid="1"/><component objectid="2"/></components></object>
<object id="5"/>"#
        );
        let file = read_model(&model(
            "",
            &resources,
            r#"<item objectid="2"/><item objectid="4"/><item objectid="5"/>"#,
        ))
        .unwrap();
        assert_eq!(file.bodies.len(), 1);
        assert_eq!(file.bodies[0].mesh_f32.triangles().len(), 12);
        assert_eq!(
            file.notes,
            [
                ImportWarning::MeshBuildItemEmpty { item: 1 },
                ImportWarning::MeshBuildItemEmpty { item: 3 }
            ]
        );
        assert_eq!(file.notes[0].code(), "mesh_build_item_empty");
        assert!(file.notes[0].to_string().contains("build item 1"));

        let none = read_model(&model("", &resources, r#"<item objectid="3"/>"#))
            .expect_err("nothing to cut");
        assert!(
            matches!(&none, ImportError::MeshElement { element, .. } if element == "build"),
            "{none}"
        );
    }

    /// Acceptance 161: a file that is not a 3MF package is refused, and
    /// says what it lacks.
    #[test]
    fn a_zip_that_is_no_package_is_refused() {
        let good = two_items_inch();
        let cases: [(&str, Vec<u8>, &str); 8] = [
            (
                "no zip",
                b"solid cube\nendsolid cube\n".to_vec(),
                "not a zip package",
            ),
            (
                "a cut zip",
                package(&good)[..200].to_vec(),
                "not a zip package",
            ),
            (
                "another zip",
                zip_of(&[("tools.json", b"{}")]),
                "no `_rels/.rels`",
            ),
            (
                "no start part",
                zip_of(&[
                    (
                        "_rels/.rels",
                        RELATIONSHIPS
                            .replace("2013/01/3dmodel", "2013/01/other")
                            .as_bytes(),
                    ),
                    ("3D/3dmodel.model", good.as_bytes()),
                ]),
                "name no 3D model part",
            ),
            (
                "an external start part",
                zip_of(&[
                    (
                        "_rels/.rels",
                        RELATIONSHIPS
                            .replace("Id=\"rel0\"", "Id=\"rel0\" TargetMode=\"External\"")
                            .as_bytes(),
                    ),
                    ("3D/3dmodel.model", good.as_bytes()),
                ]),
                "name no 3D model part",
            ),
            (
                "a start part that is not there",
                zip_of(&[("_rels/.rels", RELATIONSHIPS.as_bytes())]),
                "`/3D/3dmodel.model`, which is not in the package",
            ),
            (
                "relationships that are not XML",
                zip_of(&[
                    ("_rels/.rels", b"<Relationships"),
                    ("3D/3dmodel.model", b""),
                ]),
                "relationships part",
            ),
            (
                "a model part that is not a model",
                package(r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#),
                "root is `svg`",
            ),
        ];
        for (what, bytes, reason) in cases {
            let err = read_mesh(&bytes, ModelFormat::ThreeMf).expect_err(what);
            assert!(
                matches!(
                    err,
                    ImportError::MeshUnreadable {
                        format: ModelFormat::ThreeMf,
                        ..
                    } | ImportError::MeshElement { .. }
                ),
                "{what}: {err:?}"
            );
            let message = err.to_string();
            assert!(
                message.contains("3MF") && message.contains(reason),
                "{what}: {message}"
            );
        }
    }

    /// A part is found whatever the case of its name, with or without
    /// the leading `/`, and with `%XX` escapes (SolidCraft's `part_key`).
    #[test]
    fn a_part_is_found_by_its_name_without_regard_to_case() {
        let bytes = zip_of(&[
            (
                "_rels/.rels",
                RELATIONSHIPS
                    .replace("/3D/3dmodel.model", "3d/My%20Part.MODEL")
                    .as_bytes(),
            ),
            ("3D/my part.model", two_items_inch().as_bytes()),
        ]);
        assert_eq!(
            read_mesh(&bytes, ModelFormat::ThreeMf)
                .unwrap()
                .bodies
                .len(),
            2
        );
        assert_eq!(part_key("/3D/A%2fb\\C.model"), "3d/a/b/c.model");
        assert_eq!(part_key("100%"), "100%");
    }

    /// A package's parts may unpack to 512 MB and no more. The size an
    /// entry states is checked before anything is inflated, and the
    /// inflating stops at the allowance whatever the entry states.
    #[test]
    fn a_zip_bomb_is_refused() {
        assert_eq!(MAX_UNPACKED_BYTES, 512 * 1024 * 1024);
        const ALLOWANCE: u64 = 1024 * 1024;
        // 3,000,017 bytes of space after a real model: about 3 kB as a
        // zip entry.
        let padded = format!("{}{}", two_items_inch(), " ".repeat(3_000_017));
        let bomb = package(&padded);
        assert!(bomb.len() < 20_000, "{} bytes", bomb.len());
        assert!(read_within(&bomb, 8 * ALLOWANCE).is_ok());
        let err = read_within(&bomb, ALLOWANCE).expect_err("over the allowance");
        assert!(
            matches!(&err, ImportError::MeshPackageTooLarge { part, .. } if part == "/3D/3dmodel.model"),
            "{err}"
        );

        // The same entry stating a size of 1000 bytes, in its own header
        // and in the directory. The stated size passes the first check;
        // `zip` then stops when more than was stated comes out, and the
        // reader's own cap on what it takes stands behind that. Either
        // way no more than the allowance is ever held.
        let stated = u32::try_from(padded.len()).unwrap().to_le_bytes();
        let mut lying = bomb.clone();
        let mut patched = 0;
        for at in 0..lying.len() - 4 {
            if lying[at..at + 4] == stated {
                lying[at..at + 4].copy_from_slice(&1000u32.to_le_bytes());
                patched += 1;
            }
        }
        assert_eq!(patched, 2, "the local header and the directory");
        let err = read_within(&lying, ALLOWANCE).expect_err("a stated size that lies");
        assert!(
            matches!(
                err,
                ImportError::MeshPackageTooLarge { .. } | ImportError::MeshUnreadable { .. }
            ),
            "{err}"
        );
        assert!(err.to_string().contains("/3D/3dmodel.model"), "{err}");

        // The relationships part has an allowance of its own.
        let relationships = format!("{RELATIONSHIPS}{}", " ".repeat(2 * 1024 * 1024));
        let err = read_mesh(
            &zip_of(&[("_rels/.rels", relationships.as_bytes())]),
            ModelFormat::ThreeMf,
        )
        .expect_err("relationships too large");
        assert!(
            matches!(&err, ImportError::MeshPackageTooLarge { part, .. } if part == "_rels/.rels"),
            "{err}"
        );

        // And a package has only so many entries.
        let names: Vec<String> = (0..=MAX_ENTRIES).map(|k| format!("e{k}")).collect();
        let parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        let err = read_mesh(&zip_of(&parts), ModelFormat::ThreeMf).expect_err("too many entries");
        assert!(err.to_string().contains("10001 entries"), "{err}");
    }

    /// A refusal names the element at fault (functional 128).
    #[test]
    fn a_refusal_names_the_element() {
        let good = model(
            "",
            &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 2.0, 3.0)),
            r#"<item objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>"#,
        );
        assert!(read_model(&good).is_ok());
        let cases = [
            (
                r#"<vertex x="1" y="2" z="0"/>"#,
                r#"<vertex x="1" y="2"/>"#,
                "vertex 3 of object 1",
                "`x`, `y` and `z`",
            ),
            (
                r#"<vertex x="1" y="2" z="0"/>"#,
                r#"<vertex x="1" y="NaN" z="0"/>"#,
                "vertex 3 of object 1",
                "finite",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="2" v3="8"/>"#,
                "triangle 2 of object 1",
                "8 vertices",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="2"/>"#,
                "triangle 2 of object 1",
                "`v1`, `v2` and `v3`",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="-2" v3="1"/>"#,
                "triangle 2 of object 1",
                "counted from 0",
            ),
            (r#"<object id="1">"#, r#"<object>"#, "object 1", "`id`"),
            (
                r#"<item objectid="1" "#,
                r#"<item "#,
                "build item 1",
                "`objectid`",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0",
                "build item 1",
                "11 numbers",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0 inf",
                "build item 1",
                "not a finite number",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0 5998",
                "build item 1",
                "beyond 6000 mm",
            ),
            (r#"<build>"#, r#"<build><!--"#, "model part", "XML"),
            (r#"<resources>"#, r#"<resource>"#, "model part", "XML"),
            (
                r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                r#"<!DOCTYPE model [<!ENTITY a "aaaa">]>"#,
                "model part",
                "XML",
            ),
        ];
        for (from, to, element, reason) in cases {
            assert!(good.contains(from), "`{from}` is in the model");
            let err = read_model(&good.replacen(from, to, 1)).expect_err(to);
            let ImportError::MeshElement {
                element: found,
                reason: said,
            } = &err
            else {
                panic!("`{to}`: {err:?}");
            };
            assert_eq!(found, element, "`{to}`: {err}");
            assert!(said.contains(reason), "`{to}`: {err}");
        }
        let twice = read_model(&model(
            "",
            r#"<object id="4"/><object id="4"/>"#,
            r#"<item objectid="4"/>"#,
        ))
        .expect_err("defined twice");
        assert!(
            twice
                .to_string()
                .contains("object 4: the file defines it twice"),
            "{twice}"
        );
        for (resources, build, reason) in [
            ("", "", "no items"),
            (r#"<object id="1"/>"#, "", "no items"),
        ] {
            let err = read_model(&model("", resources, build)).expect_err(reason);
            assert!(err.to_string().contains(reason), "{err}");
        }
        let bare = read_model(&format!(r#"<model xmlns="{CORE_NS}"/>"#)).expect_err("empty");
        assert!(bare.to_string().contains("no `resources`"), "{bare}");
        let not_utf8 = read_mesh(
            &zip_of(&[
                ("_rels/.rels", RELATIONSHIPS.as_bytes()),
                ("3D/3dmodel.model", b"<model>\xff</model>"),
            ]),
            ModelFormat::ThreeMf,
        )
        .expect_err("not UTF-8");
        assert!(not_utf8.to_string().contains("not UTF-8"), "{not_utf8}");
    }

    /// The twelve numbers are a point's map as a row on the left of the
    /// matrix (3.3), `compose` is one map after another, and `affine` is
    /// the same map in DreamCarve's form.
    #[test]
    fn a_transform_is_twelve_numbers_row_by_row() {
        let turn: Xf = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0, 0.0, 0.0];
        let grow: Xf = [2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0];
        let p = [1.0, 2.0, 3.0];
        assert_eq!(apply(&turn, p), [3.0, 1.0, 3.0]);
        assert_eq!(apply(&grow, p), [2.0, 6.0, 19.0]);
        assert_eq!(
            apply(&compose(&turn, &grow), p),
            apply(&grow, apply(&turn, p))
        );
        assert_eq!(
            apply(&compose(&grow, &turn), p),
            apply(&turn, apply(&grow, p))
        );
        assert_eq!(apply(&compose(&IDENTITY, &turn), p), apply(&turn, p));
        let moved = affine(&turn).apply(dc_geometry::Point3::new(1.0, 2.0, 3.0));
        assert_eq!([moved.x, moved.y, moved.z], [3.0, 1.0, 3.0]);
        assert_eq!(determinant(&turn), 1.0);
        assert_eq!(determinant(&grow), 24.0);
        assert_eq!(in_mm(turn, 25.4)[9], 127.0);
        assert_eq!(parse_xf(None), Ok(IDENTITY));
        assert_eq!(parse_xf(Some(" 0 1 0  -1 0 0\n0 0 1 5 0 0 ")), Ok(turn));
        assert!(parse_xf(Some("")).is_err());
    }
}
