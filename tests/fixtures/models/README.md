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

An STL and an OBJ state no unit; the numbers above are millimetres only
once the user says so.

The cube's triangles come from `dc_geometry::mesh::shapes::cube`, the
exact shape the phase's other tests measure against.

Files written by modelling programs are kept apart, in
`tests/fixtures/modellers/`, each with the program and version that
wrote it (functional 141).
