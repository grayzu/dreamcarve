// Copyright (c) 2026 SolidCraft contributors
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported and modified from SolidCraft:
//   crates/io/src/lib.rs (read_stl), at commit 96f8d1b3be26

//! STL, binary and text (`docs/specs/phase-7/design.md`, "Reading a
//! mesh"; functional 128, acceptance 159).
//!
//! Taken from SolidCraft's reader: a file is binary when its length is
//! the one its triangle count gives, whatever its header says (a binary
//! file may start with `solid`); a text file is read a line at a time by
//! the line's first word; normals are ignored, and winding is the file's.
//!
//! Changed here: SolidCraft drops a facet it cannot read and, when the
//! count does not fit the length, reads the triangles that are there.
//! DreamCarve refuses such a file whole, naming the line of a text file
//! (functional 128), so a damaged file never becomes a part with a face
//! missing. A text file must also close what it opens (`endfacet`,
//! `endsolid`), which is how one cut short is told. Corners are welded
//! by their exact bits into shared positions, in the order they are
//! first met, which SolidCraft leaves to its caller.
//!
//! Nothing is turned for Y-up: an STL's frame is kept as it is, and
//! which of its axes is up is the model's to say.

use std::collections::HashMap;

use dc_geometry::MAX_TRIANGLES;

use super::{Indexed, ModelFormat, plain_zeros};
use crate::ImportError;

/// The header of a binary STL, bytes: 80 of text and a count.
const HEADER_BYTES: usize = 84;
/// One triangle of a binary STL, bytes: a normal, three corners and two
/// spare.
const TRIANGLE_BYTES: usize = 50;
/// How far into a file the word `facet` is looked for, to tell text from
/// a damaged binary file that starts with `solid`.
const FACET_SEARCH_BYTES: usize = 64 * 1024;

/// The positions and triangles of an STL.
pub(super) fn read(bytes: &[u8]) -> Result<Indexed, ImportError> {
    let declared = bytes
        .get(80..HEADER_BYTES)
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map(u32::from_le_bytes);
    // In u64, so a count near 2³² cannot wrap round to the length.
    let binary_bytes = |count: u32| 84 + 50 * u64::from(count);
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    match declared {
        Some(count) if binary_bytes(count) == length => read_binary(bytes, count),
        _ if is_text(bytes) => read_text(bytes),
        Some(count) => Err(unreadable(format!(
            "its header counts {count} triangles, which takes {} bytes, and the file has {length}: it is cut short or damaged",
            binary_bytes(count)
        ))),
        None => Err(unreadable(format!(
            "it has {length} bytes, fewer than the {HEADER_BYTES} a binary STL starts with, and it is not a text STL"
        ))),
    }
}

fn unreadable(reason: String) -> ImportError {
    ImportError::MeshUnreadable {
        format: ModelFormat::Stl,
        reason,
    }
}

fn at_line(line: usize, reason: String) -> ImportError {
    ImportError::MeshLine {
        format: ModelFormat::Stl,
        line,
        reason,
    }
}

/// Corners welded into positions: one position for each distinct corner,
/// in the order the corners are first met.
#[derive(Default)]
struct Weld {
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    /// Private, and read by key alone, so its order decides nothing.
    index_of: HashMap<[u32; 3], u32>,
}

impl Weld {
    /// Adds a triangle. `None` when there are more positions than an
    /// index can name, which [`MAX_TRIANGLES`] rules out.
    fn push(&mut self, corners: [[f32; 3]; 3]) -> Option<()> {
        let mut triangle = [0u32; 3];
        for (slot, corner) in triangle.iter_mut().zip(corners) {
            let corner = plain_zeros(corner);
            let next = u32::try_from(self.positions.len()).ok()?;
            *slot = *self
                .index_of
                .entry(corner.map(f32::to_bits))
                .or_insert_with(|| {
                    self.positions.push(corner);
                    next
                });
        }
        self.triangles.push(triangle);
        Some(())
    }
}

/// A binary STL of `count` triangles, which the length was found to fit.
fn read_binary(bytes: &[u8], count: u32) -> Result<Indexed, ImportError> {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    if count == 0 {
        return Err(unreadable("it has no triangles".to_owned()));
    }
    if count > MAX_TRIANGLES {
        return Err(ImportError::MeshTooLarge {
            limit: MAX_TRIANGLES,
        });
    }
    let mut weld = Weld::default();
    // The count fits the bytes that are there and is within the limit.
    weld.triangles.reserve_exact(count);
    let records = bytes.get(HEADER_BYTES..).unwrap_or_default();
    for (index, record) in records.as_chunks::<TRIANGLE_BYTES>().0.iter().enumerate() {
        // The first 12 bytes are the normal, which is not read: winding
        // says which way a face looks.
        let mut numbers = record
            .get(12..48)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let mut corners = [[0f32; 3]; 3];
        for value in corners.iter_mut().flatten() {
            *value = numbers.next().filter(|v| v.is_finite()).ok_or_else(|| {
                unreadable(format!(
                    "triangle {} has a corner that is not a finite number",
                    index + 1
                ))
            })?;
        }
        weld.push(corners).ok_or(ImportError::MeshTooLarge {
            limit: MAX_TRIANGLES,
        })?;
    }
    Ok((weld.positions, weld.triangles))
}

/// Whether the file is a text STL: it starts with `solid` and has the
/// word `facet` near its start. A binary file may start with `solid`
/// too, so the first alone does not say.
fn is_text(bytes: &[u8]) -> bool {
    let text = without_mark(bytes).trim_ascii_start();
    let starts = text
        .get(..5)
        .is_some_and(|word| word.eq_ignore_ascii_case(b"solid"));
    let head = text.get(..FACET_SEARCH_BYTES).unwrap_or(text);
    starts
        && head
            .windows(5)
            .any(|word| word.eq_ignore_ascii_case(b"facet"))
}

/// The bytes after a UTF-8 byte-order mark, if there is one.
fn without_mark(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

/// A text STL, a line at a time. Lines are numbered from 1.
fn read_text(bytes: &[u8]) -> Result<Indexed, ImportError> {
    let mut weld = Weld::default();
    // The line a facet opened on and its corners so far.
    let mut facet: Option<(usize, Vec<[f32; 3]>)> = None;
    let mut solid_open = false;
    // The last line with anything on it, which is where a file cut
    // short ends.
    let mut last_line = 0;
    for (index, raw) in without_mark(bytes).split(|b| *b == b'\n').enumerate() {
        let line = index + 1;
        let text = String::from_utf8_lossy(raw);
        let mut words = text.split_ascii_whitespace();
        let Some(keyword) = words.next() else {
            continue;
        };
        last_line = line;
        match keyword.to_ascii_lowercase().as_str() {
            "solid" => solid_open = true,
            "endsolid" => solid_open = false,
            "facet" => {
                if let Some((opened, _)) = facet {
                    return Err(at_line(
                        line,
                        format!("a facet starts before the one on line {opened} ends"),
                    ));
                }
                facet = Some((line, Vec::with_capacity(3)));
            }
            "vertex" => {
                let Some((_, corners)) = facet.as_mut() else {
                    return Err(at_line(line, "a vertex is outside any facet".to_owned()));
                };
                let numbers: Vec<Option<f32>> = words
                    .map(|w| w.parse::<f32>().ok().filter(|v| v.is_finite()))
                    .collect();
                let &[Some(x), Some(y), Some(z)] = numbers.as_slice() else {
                    return Err(at_line(
                        line,
                        format!(
                            "a vertex needs three finite numbers, and this is `{}`",
                            text.trim()
                        ),
                    ));
                };
                if corners.len() == 3 {
                    return Err(at_line(
                        line,
                        "the facet has more than three vertices".to_owned(),
                    ));
                }
                corners.push([x, y, z]);
            }
            "endfacet" => {
                let Some((opened, corners)) = facet.take() else {
                    return Err(at_line(line, "`endfacet` ends no facet".to_owned()));
                };
                let &[a, b, c] = corners.as_slice() else {
                    return Err(at_line(
                        line,
                        format!(
                            "the facet from line {opened} has {} vertices, and a facet has three",
                            corners.len()
                        ),
                    ));
                };
                if weld.triangles.len() >= MAX_TRIANGLES {
                    return Err(ImportError::MeshTooLarge {
                        limit: MAX_TRIANGLES,
                    });
                }
                weld.push([a, b, c]).ok_or(ImportError::MeshTooLarge {
                    limit: MAX_TRIANGLES,
                })?;
            }
            // `outer loop`, `endloop`, and whatever a writer adds.
            _ => {}
        }
    }
    if let Some((opened, _)) = facet {
        return Err(at_line(
            last_line,
            format!("the file ends inside the facet from line {opened}: it is cut short"),
        ));
    }
    if solid_open {
        return Err(at_line(
            last_line,
            "the file ends without `endsolid`: it is cut short".to_owned(),
        ));
    }
    if weld.triangles.is_empty() {
        return Err(unreadable("it has no facets".to_owned()));
    }
    Ok((weld.positions, weld.triangles))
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
    use super::super::test_support::{ascii_stl, assert_fixture, binary_stl, bounds, cube};
    use super::super::{MeshFile, read_mesh};
    use super::*;

    fn read_stl(bytes: &[u8]) -> Result<MeshFile, ImportError> {
        read_mesh(bytes, ModelFormat::Stl)
    }

    /// The 10 mm cube of `tests/fixtures/models/`, as binary and as text.
    fn cube_files() -> (Vec<u8>, String) {
        let triangles = cube([0.0; 3], 10.0);
        (
            binary_stl(b"DreamCarve test cube, 10 x 10 x 10", &triangles),
            ascii_stl("cube", &triangles),
        )
    }

    /// Acceptance 159: a binary and a text STL of one cube are the same
    /// mesh, 12 triangles on 8 welded corners, with no units and one
    /// body. The committed fixtures are these bytes.
    #[test]
    fn binary_and_ascii_cubes_are_the_same_mesh() {
        let (binary, text) = cube_files();
        assert_fixture("cube.stl", &binary);
        assert_fixture("cube-ascii.stl", text.as_bytes());
        let from_binary = read_stl(&binary).unwrap();
        let from_text = read_stl(text.as_bytes()).unwrap();
        assert_eq!(from_binary, from_text);
        assert_eq!(from_binary.units, None);
        assert!(from_binary.notes.is_empty());
        let [body] = from_binary.bodies.as_slice() else {
            panic!("one cube is one body: {}", from_binary.bodies.len());
        };
        assert_eq!(body.mesh_f32.triangles().len(), 12);
        assert_eq!(body.mesh_f32.positions().len(), 8);
        assert_eq!(bounds(&body.mesh_f32), ([0.0; 3], [10.0; 3]));
        assert_eq!((body.name.as_ref(), body.placement), (None, None));
    }

    /// Acceptance 159: a file cut short is refused, and says where: a
    /// binary one by its count and length, a text one by its line.
    #[test]
    fn a_truncated_file_is_refused() {
        let (binary, text) = cube_files();
        for keep in [binary.len() - 1, binary.len() - 50, 200, 84, 83, 10, 0] {
            let err = read_stl(&binary[..keep]).expect_err("a cut file is refused");
            assert!(
                matches!(
                    err,
                    ImportError::MeshUnreadable {
                        format: ModelFormat::Stl,
                        ..
                    }
                ),
                "{keep} bytes: {err}"
            );
        }
        let message = read_stl(&binary[..binary.len() - 50])
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("12 triangles") && message.contains("cut short"),
            "{message}"
        );

        // Cut inside the second facet: lines 1 to 8 are whole, 9 to 11
        // open the second facet and give one vertex.
        let cut: String = text.lines().take(11).map(|l| format!("{l}\n")).collect();
        let err = read_stl(cut.as_bytes()).expect_err("cut inside a facet");
        assert!(
            matches!(err, ImportError::MeshLine { line: 11, .. }),
            "{err}"
        );
        assert!(err.to_string().contains("line 9"), "{err}");

        // Cut between two facets: every facet read is whole, and the
        // missing `endsolid` gives it away.
        let cut: String = text.lines().take(8).map(|l| format!("{l}\n")).collect();
        let err = read_stl(cut.as_bytes()).expect_err("cut between facets");
        assert!(
            matches!(err, ImportError::MeshLine { line: 8, .. }),
            "{err}"
        );
        assert!(err.to_string().contains("endsolid"), "{err}");
    }

    /// Some programs start a binary file's header with `solid`. The
    /// length says it is binary (SolidCraft's rule, and the design's).
    #[test]
    fn solid_at_the_start_can_be_binary() {
        let triangles = cube([0.0; 3], 10.0);
        let plain = read_stl(&binary_stl(b"binary", &triangles)).unwrap();
        let named = read_stl(&binary_stl(b"solid cube\nfacet normal", &triangles)).unwrap();
        assert_eq!(named, plain);
        // And one that is cut short is a damaged binary file, not text.
        let cut = binary_stl(b"solid cube", &triangles);
        let err = read_stl(&cut[..cut.len() - 7]).expect_err("cut");
        assert!(matches!(err, ImportError::MeshUnreadable { .. }), "{err}");
    }

    #[test]
    fn a_text_file_is_read_whatever_its_case_line_ends_and_spacing() {
        let text = "\u{feff}SOLID part\r\n FACET NORMAL 0 0 1\r\n  OUTER LOOP\r\n\
                    \tVERTEX 0 0 0\r\n\tVERTEX 2.5e0 0 0\r\n\tVERTEX 0 +3 -0.0\r\n\
                    ENDLOOP\r\nENDFACET\r\nENDSOLID part";
        let file = read_stl(text.as_bytes()).unwrap();
        assert_eq!(
            file.bodies[0].mesh_f32.positions(),
            [[0.0, 0.0, 0.0], [2.5, 0.0, 0.0], [0.0, 3.0, 0.0]]
        );
        assert_eq!(file.bodies[0].mesh_f32.triangles(), [[0, 1, 2]]);
    }

    #[test]
    fn a_text_file_names_the_line_it_cannot_read() {
        let good = "solid s\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n\
                    vertex 0 1 0\nendloop\nendfacet\nendsolid s\n";
        assert!(read_stl(good.as_bytes()).is_ok());
        let cases = [
            ("vertex 1 0 0", "vertex 1 0", 5, "three finite numbers"),
            ("vertex 1 0 0", "vertex 1 0 zero", 5, "three finite numbers"),
            ("vertex 1 0 0", "vertex 1 0 nan", 5, "three finite numbers"),
            ("vertex 1 0 0", "vertex 1e39 0 0", 5, "three finite numbers"),
            ("vertex 1 0 0", "vertex 1 0 0 0", 5, "three finite numbers"),
            ("vertex 1 0 0\n", "", 7, "2 vertices"),
            (
                "vertex 1 0 0\n",
                "vertex 1 0 0\nvertex 5 5 5\n",
                7,
                "more than three",
            ),
            ("endfacet\n", "", 8, "ends inside the facet from line 2"),
            ("facet normal 0 0 1\n", "", 3, "outside any facet"),
        ];
        for (from, to, line, reason) in cases {
            let text = good.replacen(from, to, 1);
            let err = read_stl(text.as_bytes()).expect_err(to);
            let ImportError::MeshLine {
                format: ModelFormat::Stl,
                line: at,
                reason: said,
            } = &err
            else {
                panic!("`{to}`: {err}");
            };
            assert_eq!(*at, line, "`{to}`: {err}");
            assert!(said.contains(reason), "`{to}`: {err}");
            assert!(err.to_string().contains(&format!("line {line}")), "{err}");
        }
        let empty = read_stl(b"solid s\nfacet\nendfacet extra\nendsolid s\n");
        assert!(
            matches!(empty, Err(ImportError::MeshLine { line: 3, .. })),
            "{empty:?}"
        );
        let none = read_stl(b"solid s\n# facet\nendsolid s\n");
        assert!(
            matches!(none, Err(ImportError::MeshUnreadable { .. })),
            "{none:?}"
        );
    }

    #[test]
    fn a_binary_corner_that_is_not_finite_is_refused() {
        let mut triangles = cube([0.0; 3], 10.0);
        triangles[4][1][2] = f32::INFINITY;
        let err = read_stl(&binary_stl(b"", &triangles)).expect_err("not finite");
        assert!(err.to_string().contains("triangle 5"), "{err}");
    }

    /// The count is checked before anything is read or set aside for it:
    /// a header of one triangle too many, on a file of that length.
    #[test]
    fn more_triangles_than_a_model_may_have_are_refused() {
        let count = MAX_TRIANGLES + 1;
        let mut bytes = vec![0u8; HEADER_BYTES + TRIANGLE_BYTES * count];
        bytes[80..84].copy_from_slice(&u32::try_from(count).unwrap().to_le_bytes());
        let err = read_stl(&bytes).expect_err("too large");
        assert!(
            matches!(err, ImportError::MeshTooLarge { limit } if limit == MAX_TRIANGLES),
            "{err}"
        );
        assert!(err.to_string().contains("reduce"), "{err}");
        // A count that would wrap in 32 bits is not mistaken for a fit.
        let mut bytes = vec![0u8; 84];
        bytes[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(
            read_stl(&bytes),
            Err(ImportError::MeshUnreadable { .. })
        ));
        let empty = read_stl(&[0u8; 84]).expect_err("no triangles");
        assert!(err_says(&empty, "no triangles"), "{empty}");
    }

    fn err_says(err: &ImportError, what: &str) -> bool {
        err.to_string().contains(what)
    }

    /// Corners are one position when their bits are the same, a negative
    /// zero counting as zero; a corner a hair away is another position.
    #[test]
    fn corners_weld_by_their_exact_bits() {
        let near = f32::from_bits(1.0f32.to_bits() + 1);
        let triangles = [
            [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            [[-0.0, 0.0, -0.0], [near, 0.0, 0.0], [0.0, 1.0, 0.0]],
        ];
        let file = read_stl(&binary_stl(b"", &triangles)).unwrap();
        let mesh = &file.bodies[0].mesh_f32;
        assert_eq!(mesh.positions().len(), 4);
        assert_eq!(mesh.triangles(), [[0, 1, 2], [0, 3, 2]]);
        assert!(
            mesh.positions()
                .iter()
                .flatten()
                .all(|v| v.to_bits() != (-0.0f32).to_bits())
        );
    }
}
