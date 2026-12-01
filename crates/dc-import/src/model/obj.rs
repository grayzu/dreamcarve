// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/engine/importedMesh.ts (parseObjTriangleMesh and its helpers)
//   src/engine/importedMesh.test.ts (the OBJ cases)

//! Wavefront OBJ (`docs/specs/phase-7/design.md`, "Reading a mesh";
//! functional 128, acceptance 160).
//!
//! PureCutCNC's rules, which its tests hold: only `v` and `f` lines are
//! read; a `#` starts a comment; a line ending in `\` goes on with the
//! next; a face corner is `a`, `a/b`, `a//c` or `a/b/c` and only `a`,
//! the vertex, is used; an index counts from 1, or back from the last
//! vertex read so far when it is negative; a face of more than three
//! corners is a fan from its first; a face with a corner that names no
//! vertex is left out; a `v` line without three finite numbers refuses
//! the file. Names, groups, materials, normals and texture coordinates
//! are ignored.
//!
//! Changed here: upstream reads the file twice, to count and then to
//! fill, and gives no reason when it gives nothing; this reads once, to
//! the triangle limit, names the line of a bad vertex, and counts the
//! faces it leaves out in a note. Numbers are read strictly: `1.5mm` is
//! not a number here, where JavaScript's `parseFloat` reads 1.5 from it.
//! A face of fewer than three corners, which upstream passes over in
//! silence, is counted with the faces left out. Vertices no face names
//! are dropped, so they do not size the model.
//!
//! **Not taken for Y-up:** upstream negates Y as it reads, to its Y-down
//! frame, and swaps axes for its orientation choices. Here the file's
//! frame is kept exactly, so nothing is mirrored and no winding changes;
//! which axis is up is the model's to say (design, table M1 and M2).

use super::{Indexed, ModelFormat};
use crate::{ImportError, ImportWarning};

/// The positions and triangles of an OBJ. Faces left out are counted in
/// one [`ImportWarning::MeshFacesSkipped`].
pub(super) fn read(_bytes: &[u8], _notes: &mut Vec<ImportWarning>) -> Result<Indexed, ImportError> {
    Err(ImportError::MeshUnreadable {
        format: ModelFormat::Obj,
        reason: "OBJ is not read yet".to_owned(),
    })
}

/// The vertex a face corner names, counted from 0, of the `count`
/// vertices read so far.
fn vertex_index(_corner: &str, _count: usize) -> Option<u32> {
    None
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
    use super::super::test_support::{assert_fixture, bounds};
    use super::super::{MeshFile, read_mesh};
    use super::*;

    fn read_obj(text: &str) -> Result<MeshFile, ImportError> {
        read_mesh(text.as_bytes(), ModelFormat::Obj)
    }

    /// Port of `importedMesh.test.ts`, `testObjBounds('none', …)` and
    /// `testArrayBufferModelInput`: the wedge reads with its bounds at
    /// (2, 3, 4).
    ///
    /// Changed for Y-up: upstream negates Y as it reads and then moves
    /// the mesh back to the origin, so its bounds alone do not show the
    /// frame. Here the positions are the file's own numbers, which is the
    /// rule the test now holds (design, table M1).
    #[test]
    fn a_wedge_keeps_the_files_frame() {
        let file = read_obj("# wedge\nv 0 0 0\nv 2 0 0\nv 0 3 4\nf 1 2 3\n").unwrap();
        assert_eq!(file.units, None);
        assert!(file.notes.is_empty());
        let [body] = file.bodies.as_slice() else {
            panic!("one body");
        };
        assert_eq!(
            body.mesh_f32.positions(),
            [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 4.0]]
        );
        assert_eq!(body.mesh_f32.triangles(), [[0, 1, 2]]);
        assert_eq!(bounds(&body.mesh_f32), ([0.0; 3], [2.0, 3.0, 4.0]));
        assert_eq!((body.name.as_ref(), body.placement), (None, None));
    }

    /// Port of `testObjFaceSyntaxAndTriangulation` (acceptance 160): a
    /// five-cornered face with `v/vt/vn` corners is a fan of three
    /// triangles, a face of negative `v//vn` corners is one more, and the
    /// `vt`, `vn`, `o`, `g`, `s` and `usemtl` lines are passed over.
    /// Upstream counts 12 indices and checks the bounds; the triangles
    /// themselves are checked here too.
    #[test]
    fn faces_of_any_corner_count_and_syntax_become_fans() {
        let file = read_obj(
            "
# square with texture and normal indices
v 0 0 0
v 2 0 0
v 2 2 0
v 0 2 0
v 1 3 0
vt 0 0
vn 0 0 1
o part
g main
s off
usemtl ignored
f 1/1/1 2/1/1 3/1/1 4/1/1 5/1/1
f -5//1 -4//1 -3//1
",
        )
        .unwrap();
        let mesh = &file.bodies[0].mesh_f32;
        assert_eq!(
            mesh.triangles(),
            [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 1, 2]]
        );
        let (_, high) = bounds(mesh);
        assert_eq!((high[0], high[1]), (2.0, 3.0));
        assert!(file.notes.is_empty(), "{:?}", file.notes);
    }

    /// Port of `testObjInvalidFaces`: a file whose only face names vertex
    /// 0, which no vertex is, gives no mesh. Here it says why.
    #[test]
    fn a_file_whose_only_face_names_vertex_zero_is_refused() {
        let err = read_obj("\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 0 1 2\n").expect_err("no face");
        let ImportError::MeshUnreadable {
            format: ModelFormat::Obj,
            reason,
        } = &err
        else {
            panic!("{err}");
        };
        assert!(reason.contains("line 5"), "{reason}");
    }

    /// Acceptance 160: a face naming a missing vertex is skipped with a
    /// note, and the faces round it are read. A face may only name
    /// vertices already read, as upstream has it.
    #[test]
    fn a_face_naming_a_missing_vertex_is_skipped_with_a_note() {
        let file = read_obj(
            "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf 1 2 4\nf 1 2\nf 1 2 x\nf -4 1 2\nf 3 2 1\nv 5 5 5\n",
        )
        .unwrap();
        let mesh = &file.bodies[0].mesh_f32;
        assert_eq!(mesh.triangles(), [[0, 1, 2], [2, 1, 0]]);
        // The vertex no face names is not part of the mesh.
        assert_eq!(mesh.positions().len(), 3);
        assert_eq!(
            file.notes,
            [ImportWarning::MeshFacesSkipped {
                count: 4,
                first_line: 5
            }]
        );
        assert_eq!(file.notes[0].code(), "mesh_faces_skipped");
        let message = file.notes[0].to_string();
        assert!(
            message.contains('4') && message.contains("line 5"),
            "{message}"
        );
    }

    /// Acceptance 160: a bad vertex refuses the file, naming its line.
    #[test]
    fn a_bad_vertex_refuses_the_file() {
        for bad in [
            "v 1 2",
            "v 1 2 three",
            "v 1 2 NaN",
            "v 1 2 1e39",
            "v 1.5mm 2 3",
        ] {
            let err =
                read_obj(&format!("# part\nv 0 0 0\nv 1 0 0\n{bad}\nf 1 2 3\n")).expect_err(bad);
            assert!(
                matches!(
                    err,
                    ImportError::MeshLine {
                        format: ModelFormat::Obj,
                        line: 4,
                        ..
                    }
                ),
                "`{bad}`: {err}"
            );
            assert!(err.to_string().contains("line 4"), "{err}");
        }
        // A fourth number (a weight, or colours) is passed over.
        assert!(read_obj("v 0 0 0 1\nv 1 0 0 1\nv 0 1 0 1\nf 1 2 3\n").is_ok());
    }

    /// Acceptance 160: a line ending in `\` goes on with the next, and a
    /// problem in it is named by the line it began on.
    #[test]
    fn a_continued_line_is_one_line() {
        let file = read_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 \\\r\n  1 0\r\nf 1 2 \\\n 3 \\  \n 4")
            .unwrap();
        let mesh = &file.bodies[0].mesh_f32;
        assert_eq!(mesh.positions()[3], [0.0, 1.0, 0.0]);
        assert_eq!(mesh.triangles(), [[0, 1, 2], [0, 2, 3]]);

        let err = read_obj("v 0 0 0\nv 1 \\\n 0 \\\n zero\nf 1 2 3\n").expect_err("bad vertex");
        assert!(
            matches!(err, ImportError::MeshLine { line: 2, .. }),
            "{err}"
        );
        // A file that ends on a continued line still reads it.
        assert!(read_obj("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3 \\").is_ok());
    }

    #[test]
    fn a_file_without_vertices_or_faces_is_refused() {
        for (text, what) in [
            ("", "no vertices"),
            ("# nothing\no part\n", "no vertices"),
            ("v 0 0 0\nv 1 0 0\nv 0 1 0\n", "no faces"),
        ] {
            let err = read_obj(text).expect_err(what);
            assert!(
                matches!(err, ImportError::MeshUnreadable { .. }) && err.to_string().contains(what),
                "`{text}`: {err}"
            );
        }
    }

    /// The cube of `tests/fixtures/models/quads.obj`: eight vertices and
    /// six four-cornered faces, wound counter-clockwise from outside.
    fn quads() -> String {
        let mut text = String::from(
            "# DreamCarve test cube, 10 x 10 x 10, six quads\n# Apache-2.0; see README.md\no cube\n",
        );
        for [x, y, z] in [
            [0, 0, 0],
            [10, 0, 0],
            [10, 10, 0],
            [0, 10, 0],
            [0, 0, 10],
            [10, 0, 10],
            [10, 10, 10],
            [0, 10, 10],
        ] {
            text.push_str(&format!("v {x} {y} {z}\n"));
        }
        text.push_str("vn 0 0 -1\nvn 0 0 1\n");
        text.push_str("f 1//1 4//1 3//1 2//1\nf 5//2 6//2 7//2 8//2\n");
        text.push_str("f 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf -5 -8 -4 -1\n");
        text
    }

    /// Acceptance 160: quads are split. The committed fixture is this
    /// text, and it is a closed cube: twelve triangles on eight corners,
    /// every one looking out, so its volume is the cube's.
    #[test]
    fn a_cube_of_quads_is_twelve_triangles() {
        let text = quads();
        assert_fixture("quads.obj", text.as_bytes());
        let file = read_obj(&text).unwrap();
        let [body] = file.bodies.as_slice() else {
            panic!("one body");
        };
        assert_eq!(body.mesh_f32.triangles().len(), 12);
        assert_eq!(body.mesh_f32.positions().len(), 8);
        assert_eq!(bounds(&body.mesh_f32), ([0.0; 3], [10.0; 3]));
        let mesh = body.mesh_f32.tri_mesh().unwrap();
        let six_volumes: f64 = mesh
            .corners()
            .map(|[a, b, c]| {
                a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                    + a.z * (b.x * c.y - b.y * c.x)
            })
            .sum();
        assert_eq!(six_volumes / 6.0, 1000.0);
    }

    #[test]
    fn a_corner_counts_from_one_or_back_from_the_last() {
        let cases = [
            ("1", 3, Some(0)),
            ("3", 3, Some(2)),
            ("4", 3, None),
            ("0", 3, None),
            ("-1", 3, Some(2)),
            ("-3", 3, Some(0)),
            ("-4", 3, None),
            ("2/7/9", 3, Some(1)),
            ("2//9", 3, Some(1)),
            ("/7", 3, None),
            ("", 3, None),
            ("1.0", 3, None),
            ("99999999999999999999", 3, None),
            ("-9223372036854775808", 3, None),
            ("1", 0, None),
        ];
        for (corner, count, expected) in cases {
            assert_eq!(
                vertex_index(corner, count),
                expected,
                "`{corner}` of {count}"
            );
        }
    }
}
