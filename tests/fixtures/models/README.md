<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Model fixtures

Mesh files for the readers of `dc_import::model` (phase 7,
`docs/specs/phase-7/design.md`, "Reading a mesh") and for the tests and
chapters that add a model to a project.

Every file here is DreamCarve's own work, under the Apache License,
Version 2.0, like the rest of the repository. None comes from another
project or from a modelling program: each is written by the test named
beside it, which builds the file in memory and holds the committed copy
to the same bytes. Do not edit one by hand. Change its builder and run
the test with `DC_BLESS=1` to write it again:

```sh
DC_BLESS=1 cargo test -p dc-import model::
```

| File | What it is | Built and held by |
| --- | --- | --- |
| `cube.stl` | Binary STL: a 10 × 10 × 10 cube with a corner at the origin, 12 triangles wound counter-clockwise from outside, normals written as zeros, under an 80-byte header that starts `DreamCarve test cube` | `model::stl::tests::binary_and_ascii_cubes_are_the_same_mesh` |
| `cube-ascii.stl` | Text STL: the same 12 triangles, one `solid cube` | the same test |
| `quads.obj` | OBJ: the same cube as eight vertices and six four-cornered faces, two with `v//vn` corners and one with negative indices | `model::obj::tests::a_cube_of_quads_is_twelve_triangles` |

| `two-items-inch.3mf` | 3MF, `unit="inch"`: one 1 × 2 × 3 block named `block`, placed by two build items, the second turned a quarter turn about Z and moved 5 inches along X (`transform="0 1 0 -1 0 0 0 0 1 5 0 0"`) | `model::threemf::tests::units_and_build_items_place_two_bodies` |
| `extension.3mf` | 3MF in millimetres: a 10 mm cube in a file that requires the production extension, uses the materials extension and a made-up one (`https://dreamcarve.example/3mf/test-extension`), and has a base material | `model::threemf::tests::an_extension_is_noted_and_the_mesh_read` |

A 3MF is a zip, and a zip's bytes depend on the version of the library
that writes it, so the two 3MF files are held to what their builders
read as, not to their bytes. Each holds `[Content_Types].xml`,
`_rels/.rels` and `3D/3dmodel.model`, deflated; `unzip -p <file>
3D/3dmodel.model` shows the model.

An STL and an OBJ state no unit; the numbers above are millimetres only
once the user says so.

The cube's triangles come from `dc_geometry::mesh::shapes::cube`, the
exact shape the phase's other tests measure against.

Files written by modelling programs are kept apart, in
`tests/fixtures/modellers/`, each with the program and version that
wrote it (functional 141).
