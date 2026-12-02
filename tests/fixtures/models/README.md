<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Model fixtures

Mesh files and pictures of heights for the readers of `dc_import::model`
(phase 7, `docs/specs/phase-7/design.md`, "Reading a mesh" and "Reading a
picture") and for the tests and chapters that add a model to a project.

Every file here is DreamCarve's own work, under the Apache License,
Version 2.0, like the rest of the repository. None comes from another
project or from a modelling program: each is written by the test named
beside it, which builds the file in memory and holds the committed copy
to the same bytes (`gradient.jpg` apart, below). Do not edit one by hand. Change its builder and run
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
| `extension.3mf` | 3MF in millimetres: a 10 mm cube in a file that requires the production extension, uses the materials extension and a made-up one (`https://dreamcarve.example/3mf/test-extension`), and has a base material; refused, since it requires an extension DreamCarve does not read | `model::threemf::tests::a_required_extension_is_refused_naming_it` |
| `extensions-declared.3mf` | `extension.3mf` with nothing required: the same extensions declared and used; imports with a note for each | `model::threemf::tests::a_declared_extension_is_noted_and_the_mesh_read` |
| `gradient.png` | PNG, 8-bit gray, 64 × 16: every row the same, column `x` the level `4x`, black at the left to 252 at the right (acceptance 166) | `model::heights::tests::png_jpeg_and_tiff_agree`, which holds it to what its builder reads as: a PNG's bytes depend on the encoder's version |
| `gradient.jpg` | JPEG, baseline, gray, 64 × 16: the same gradient, made from `gradient.png` | read by the same test, and by `a_truncated_file_is_refused`; not built by a test, see below |
| `depths.tif` | TIFF, little-endian, 3 × 2 of 32-bit float, one 16 × 16 tile, LZW, with GDAL's no-data tag (42113) saying `-9999`: the values −9999, NaN, −14.2 on the top row and 0, +∞, −7.1 on the bottom, so three cells have no data and the rest run from −14.2 to 0 (acceptance 166) | `model::heights::tests::no_data_and_nan_are_the_lowest_and_counted` |

`gradient.jpg` is the one file no test writes, because nothing in the
workspace encodes a JPEG. It was made once, on macOS 27, from the
committed `gradient.png`:

```sh
sips -s format jpeg -s formatOptions 100 gradient.png --out gradient.jpg
```

and its application segments (`APP0` to `APP15`: the JFIF and EXIF
headers and the colour profile `sips` embeds, which is Apple's) were then
cut out, leaving the frame, the tables and the scan: 466 bytes. Make it
again the same way if the gradient changes; the test holds it to the PNG
within two of a JPEG's 256 levels.

`depths.tif` is laid out as a GeoTIFF of elevation data is (float
samples, tiles, LZW, the no-data tag), but it is written byte by byte by
its test and has no georeferencing tags. It is not a file from a data
portal or from GDAL, and no such file has been read by these tests.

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
