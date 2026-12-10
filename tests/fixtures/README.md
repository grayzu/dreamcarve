<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Test fixtures

Drawings and projects the CLI tests and the quick start chapters use. The
V-Carve text fixtures have their own README in `vcarve/`.

## `sign.svg` and `sign.dcv`

The phase 3 sign test part (`docs/specs/phase-3/functional.md`, "Sign";
#411), drawn by `tools/parity/sign-fixture.ts`. Do not edit it by hand;
re-run the tool. `sign.dcv` is the project the quick start "A V-carved
sign from SVG outlines" builds from it.

| Shape | Size, mm | Where (SVG, Y-down) |
| --- | --- | --- |
| `outline` | 200 × 80 rectangle | the page |
| `background` | 190 × 70 rectangle | 5 mm inside the outline |
| `oval` | 150 × 46 ellipse | centred at (100, 40) |
| `hole-left`, `hole-right` | 3.175 circles | (15, 15) and (185, 15), the background's top corners |
| `letter-D` … `letter-e-2` | "DreamCarve", 14 mm cap height | inside the oval, centred on it |

The lettering is set on an arc of radius 500 mm bulging upward, the
"gentle curve" of the functional spec's scenario, each glyph turned to
the arc's tangent at its middle. The word runs 125.7 mm along the arc,
with the font's own advance widths and no kerning. Glyph curves are
written as the font's quadratic curves (`Q`), so DreamCarve fits them
with tangent arcs on import as it would an Inkscape drawing (flattened to
short lines before 2026-12-01).

**Strokes and the cone.** The face is bold, and the sign carves it with
no flat depth with a 90° 6.35 mm V-bit, whose cone is 3.175 mm tall: any
part of a letter wider than 6.35 mm would need more. At 14 mm cap height
the widest part of any letter (a junction of stem and bowl) is about
3.3 mm, so the deepest cut is 1.658 mm; no scaling or change of face was
needed. `cli::sign_lettering_is_within_the_cone` holds it to 3 mm.

**The hanging holes** are in the background, which is carved 2.5 mm deep,
not in the 5 mm border (too narrow for a hole and the 6 mm countersink
the finished sign has) or the oval (the lettering fills it).

## `relief.dcv`

The start screen's example with a model (phase 7 functional spec,
capability 154): a 60 × 60 mm tile, a 2 mm plate with a pillow rising
6 mm above it and a three-by-three of rounded rises pressed into the
pillow, as a closed mesh of 2,432 triangles, on the stock *New from
model…* sizes round it (80 × 80 × 8 mm). One operation cuts round it,
the one phase 7 has for a model before its surface operations: an
Outside Profile through the stock on the model's outline, with four
tabs. Its tool and its settings are the plaque's own *1/4 end mill*
and *Cut out*, read from `plaque.dcv`, with the depth set to this
stock's thickness; no feed is made up for it.

It is DreamCarve's own work, under the Apache License, Version 2.0,
like the rest of the repository: no file from a modelling program or
from anyone else is behind it, and it is sized to nothing but itself.
The mesh is built from polynomials alone by
`crates/dc-job/tests/relief_example.rs`, which holds the committed file
to the same bytes. Do not edit it by hand; change the builder and write
it again:

```sh
DC_BLESS=1 cargo test -p dc-job --test relief_example
```

## `book/`

The model files of phase 7's three quick starts (a relief as STL, a
lake's depth chart as PNG, two exports of a tray), DreamCarve's own and
built from code; see `book/README.md`.

## `dc-inlay.svg` and `dc.dcv`

The phase 3 inlay test part (`docs/specs/phase-3/functional.md`,
"Lettered inlay pair"; #446, replacing #437's star), drawn by
`tools/parity/inlay-fixture.ts`. Do not edit it by hand; re-run the tool.
`dc.dcv` is the one project the quick start "An inlay pair" builds from
it (#498): its Inlay cuts the female on the stock and the male, with its
`cut_out`, on its `male_board`. It replaced the two projects
`dc-female.dcv` and `dc-male.dcv` of format 24, which differed only in
the Inlay's `side` and the male's `cut_out`; `dc.dcv` exports their
programs byte for byte, under the board's names. The pair, and the
star pair of format 23 before it, are kept as migration fixtures in
`crates/dreamcarve/tests/fixtures/inlay-migration/`, with their programs
in `crates/dreamcarve/tests/expected/inlay-migration/`.

| Shape | Size, mm | Where (SVG, Y-down) |
| --- | --- | --- |
| `letter-D` | Droid Serif Bold "D", 40 cap height, with its counter | from X 8.3 to 46.6 |
| `letter-C` | "C", 41.1 tall with its overshoot | from X 49.6 to 81.7, 3 mm right of the D |
| `frame` | 90 × 60 rectangle | the page; not cut |

The two letters together are 73.4 × 41.1 mm, centred on the page by
their exact extent (the curves' extremes, not their control points). Both
face right, so the male, mirrored, reads as a reversed "DC". The D's
counter is a design hole: an island in the female's pocket, a hole in the
male's plug. The frame is there only so that `init`, which makes the
stock the drawing plus 10 mm all round, makes the test part's
110 × 80 mm stock with the letters at its centre, (55, 40) in project
space. The male's band, `margin_mm` 8 plus the V wall above the start
plane, keeps more than 8 mm of board at every edge. The project sets the
stock's `thickness_mm` and `male_board.thickness_mm` to 12, the male
board's width and height `null` (the stock's); a user measures each
board and sets its own.

The unit tests (`cli::inlay_exports_and_passes_safety`, the `dc-cam`
inlay tests) still build a four-point star in code: they test geometry,
not the tutorial.

## `dc-boundary.dcv`

`dc.dcv` with the drawn boundary (#449, #605): its `frame` instance
(`i3`, the 90 × 60 mm rectangle that nothing else cuts) is the Inlay's
`boundary`, and `margin_mm` and `outline_rounding_mm` are `null`. Those
are the only three lines that differ; `cli::dc_boundary_fixture_is_the_frame_as_boundary`
holds it to that, so a change to `dc.dcv` must be made here too. It is
what the Inlay chapter's boundary section builds
(`quick_start::inlay_boundary_chapter_runs`). The frame is 8.319 mm from
the letters at its nearest (the band is the frame less the mirrored
letters, so the band's edge is the frame mirrored about X = 55, and the
frame is symmetric); the edge is open, cut by the end mill, and the
finished plug is the frame inset by the end mill's diameter, 3.175 mm.

## `tbn-coupon.svg`, `tbn-coupon.dcv` and `dc-tbn.dcv`

The tapered ball nose test part (`docs/specs/phase-3/functional.md`,
"Tapered ball nose carve and inlay"; #683). Both projects are what the
quick start "Carving and inlaying with a tapered ball nose" builds
(`quick_start::tapered_ball_nose_chapter_runs`): change the chapter, run
the test, and copy the projects it writes over these. `cli::tapered`
exports them (`tapered_carve_exports`, `tapered_inlay_exports_both_boards`,
`tapered_coupon_exports`).

`tbn-coupon.svg` is written by hand: the coupon, a 20 × 20 mm square with
3 mm corner radii (`coupon`), centred in a 40 × 40 mm `frame` that nothing
cuts, so that `init` makes a 60 × 60 mm stock. Both are outlines with no
fill, as in `dc-inlay.svg`.

The bits are the quick start's example pair, entered with every value
set: two tapered ball noses with a 6.35 mm cutting diameter, 6.7° per side
and 19.05 mm of flute, one with a 2.286 mm tip (`t2` in `dc-tbn.dcv`, T1)
and one with a 0.762 mm tip (`t3`, T2; `t2` in the coupon), feed
1524 mm/min, plunge 635 mm/min, 19 000 RPM, as the test part lists the
vendor's settings; and the inlay pair's 3.175 mm end mill (T3). DreamCarve
sets none of them.

| Project | Operation | Values |
| --- | --- | --- |
| `tbn-coupon.dcv` | `op1` Inlay `Coupon` of `i1`, the 0.762 mm tip | `depth_mm` 6, `glue_gap_mm` 0.85 (the tangent height 0.337 + 0.5), `plug_depth_mm` 2, `margin_mm` 8, `outline_rounding_mm` `null`, `step_over_fraction` 0.1, the end mill's clearing pass and cut-out with four tabs; the stock 60 × 60 × 12 mm, the male board its size and 19 mm thick |
| `dc-tbn.dcv` | `op1` V-Carve `DC carve` of the letters, the 2.286 mm tip, **disabled** | `flat_depth_mm` 2, `step_over_fraction` 0.1, no clearing; `tapered_corners_softened` |
| `dc-tbn.dcv` | `op2` Inlay `DC inlay` of the letters, the 0.762 mm tip | as the coupon's, with `outline_rounding_mm` 10; the stock 110 × 80 × 12 mm, the male board its size and 19 mm thick |

The carve and the pair share the letters and the stock, so the carve is
disabled in the committed project: the stock is the pair's female board.
`tapered_carve_exports` enables it and disables the Inlay. The letters
are `dc-inlay.svg`'s at its own size: no part of them is narrower than
the 1.967 mm the 0.762 mm tip needs at `depth_mm − glue_gap_mm` 5.15, so
`inlay_too_narrow_for_bit` refuses nothing and the letters were not
scaled. Their points are rounded to 0.983 mm and their inward corners to
0.378 mm (`inlay_rounded_for_bit`).

## `prep/compass.svg` and `prep/compass-regions.svg`

The phase 3 line-art inlay test part (`docs/specs/phase-3/functional.md`,
"Line-art inlay"; #605), drawn by `tools/parity/compass-fixture.ts`. Do
not edit them by hand; re-run the tool. A synthetic compass in line work,
standing in for the maintainer's own art, which is never committed.

| Shape | Size, mm | Where (SVG, Y-down) |
| --- | --- | --- |
| `ring` | 70 mm tall, strokes 2.5 wide (centre line radius 33.75) | centred on the page, (48, 42) |
| `spokes` | eight lines from the centre to the ring, every 45 degrees, 2.5 wide | the cross and the four diagonals |
| `oval` | 96 × 84 ellipse, the boundary | the page |

`compass.svg` is the line art as strokes: what `image-prep --regions`
takes. `compass-regions.svg` is what that command returns for it, worked
out from the geometry by the same tool: the eight pockets between the
strokes, filled polygons (the ring's inner circle, radius 32.5, as 40
chords each, at most 0.01 mm off it), and the oval unchanged. The ridges
between the pockets are the strokes' 2.5 mm. It stands in for the
preparation until `image-prep` exists: `cli::compass_inlay_exports_both_boards`
imports it with `init`.

The test part's stock and male board are 130 × 100 × 12 mm. `init` makes
the stock the drawing plus 10 mm all round, 116 × 104 mm here, so the
test sets the stock and moves the drawing to its centre, as a user does by
hand. The pockets reach 32.5 mm from the centre, so the oval is 9.5 mm
from them at its nearest (top and bottom) and the cut-out runs 1.5875 mm
inside the oval.

## `photo/gradient.png`, `photo/ramp.png`, `photo/radial.png`, `photo/colour.jpg`, `photo/colour-progressive.jpg`

The Photo V-Carve test pictures (sub-phase 3.5, #645), written by
`tools/parity/photo-fixtures.ts`. Do not edit them by hand; re-run the
tool. They are synthetic: no photograph is committed, and a tutorial uses
the reader's own picture.

`gradient.png` is acceptance 58 and 59's picture: 64 × 32 pixels, 8-bit
grayscale, no interlace. Pixel column `i` (0 at the left) holds
`round(255 · i / 63)`, black at the left edge to white at the right, but
for two 8 × 8 blocks. Rows count from 0 at the top, as the stored pixels
do; on the stock the top row is the highest Y.

| Block | Value | Columns | Rows | At 100 mm wide (`init`'s 10 mm margin added), mm |
| --- | --- | --- | --- | --- |
| white | 255 | 8 to 15 | 12 to 19 | X 22.5 to 35.0, Y 28.75 to 41.25 |
| black | 0 | 48 to 55 | 12 to 19 | X 85.0 to 97.5, Y 28.75 to 41.25 |

Each block sits in the half of the gradient of the opposite tone, so
neither block's depth is the gradient's round it. Columns 31 and 32
straddle the middle: they hold 125 and 130, the 50 % gray between them at
X 50 mm of the footprint (60 mm with the margin). A pixel is 1.5625 mm
square at 100 mm wide.

`ramp.png` and `radial.png` are the RasterCarve golden cases' pictures
(#647; `tools/parity/photo/README.md`), 8-bit grayscale, no interlace,
smooth so that RasterCarve's resampling and DreamCarve's bilinear
sampling agree:

| Picture | Size, px | Pixel `(i, j)` (row 0 at the top) | Case |
| --- | --- | --- | --- |
| `ramp.png` | 64 × 32 | `round(255 · i / 63)`: black at the left edge to white at the right | `photo-raster-inch` |
| `radial.png` | 64 × 64 | `round(255 · (1 + cos(π · min(r / 32, 1))) / 2)`, `r` the distance in pixels from the pixel's centre to the picture's, (32, 32): white at the centre to black at the edges' midpoints and beyond (the corners) | `photo-raster-metric` |

`colour.jpg` (baseline) and `colour-progressive.jpg` (progressive, one DC
scan) are a 16 × 16 picture of four flat 8 × 8 blocks, 4:4:4 YCbCr with a
quantisation table of ones: top left rgb(200, 60, 40), top right
rgb(40, 160, 80), bottom left rgb(50, 70, 200), bottom right
rgb(128, 128, 128). Their Rec. 601 luminances, which `image add` converts
them to within a level or two of the JPEG round trip, are 100, 115, 79
and 128 (`bitmap::jpeg_reads_and_converts`).

## Font notice

The lettering of `sign.svg` and `dc-inlay.svg` is converted outline data
of Droid Serif Bold, from three.js 0.183.2,
`examples/fonts/droid/droid_serif_bold.typeface.json`, the copy a
PureCutCNC checkout installs (the V-Carve text fixtures used the same
files). Its directory's NOTICE and README read:

```text
Copyright (C) 2008 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
```

The Apache License, Version 2.0 is this repository's `LICENSE`. The
outlines are modified: scaled, rotated and moved onto the arc by the tool.
The typeface file's own metadata still carries the original vendor's
end-user licence text (Ascender Corporation); the Android Open Source
Project released the Droid fonts under Apache-2.0, which is the licence
three.js distributes them under and the one used here. The fixtures are
test data and not part of any DreamCarve binary.

## `prep/speckled-dc.svg` and `prep/jagged-dc.svg`

The calibration drawings for the image-prep defaults (#599), drawn by
`tools/parity/prep-fixture.ts`: the "DC" monogram with seeded specks and
pinholes, and the same letters with a trace's jittered edges. The sweep
that fixes `--min-detail` and `--smooth` from them, and how to rerun it,
are in `prep/README.md`.

## `simulate/`

What `dreamcarve simulate` says of the quick-start projects and the
pictures it writes of them (phase 6 functional spec, acceptance 153):
`plaque` and `sign` at the Standard quality, and the lettered inlay's male
board (`dc.dcv --board male`) at Draft. Each `.txt` is the command's
report, less its last line, which names the picture's path; each `.png`
is the finished stock as a 16-bit grayscale heightmap, white at the
board's top and black at its bottom. `crates/dreamcarve/tests/cli/simulate.rs`
compares the report to the place it prints and every pixel to within one
level. They change only in a commit whose message says why; to write
them again:

```sh
cargo run -p dreamcarve -- simulate tests/fixtures/plaque.dcv --out tests/fixtures/simulate/plaque.png
```

`wedge-pocket.txt` is the report of `wedge-pocket.dcv` at the Standard
quality, with no picture (phase 7 functional spec, acceptance 193): it
ends with the gouges of a project that has a model.

## `wedge-pocket.dcv`

A model with a gouge in it, for `simulate --gouge-over` (phase 7
functional spec, capability 153). On a 60 × 50 × 12 mm stock stands a
wedge, the exact shape of `dc_geometry::mesh::shapes::wedge(40, 30,
10)`: 40 mm along X from (10, 10), 30 mm wide, rising from 2 mm above
the stock's bottom to the stock's top, where it ends in a wall. A
Pocket, `Across` (`o1`), 1.5 mm deep with the sample 6.35 mm end mill,
is drawn over a 50 × 30 mm rectangle that covers the wedge, so it cuts
into the ramp wherever the ramp is higher than its floor: 6 mm of it,
up to 1.5 mm deep. `simulate` lists that as a gouge by the Pocket, less
of it as `--gouge-over` rises, and none at 2 mm. It is DreamCarve's own
work, sized to nothing but itself.

## `coaster-bezier.svg` and `coaster-bezier-segments.dcv`

The quick-start coaster drawn as four cubic Béziers with handles 0.55 × r,
as some editors save a circle, which is not the circle's exact arc.
DreamCarve imports it as a few tangent arcs. `coaster-bezier-segments.dcv`
is the project `dreamcarve init coaster-bezier.svg` wrote before curves
were imported as arcs (2026-12-01): the circle as 224 straight edges, the
kind of outline export's arc fitting works on
(`cli::null_arc_fit_tolerance_exports_the_unfitted_program`). Keep it as
it is.

## `contour/`

The layered pond of the contour heightmap addendum
(`docs/specs/phase-7/contour-heightmap.md`, "Test part"): five nested
curves `r(θ) = Rₖ (1 + 0.15 cos 3θ)` and an island on a 200 × 140 mm
page, as stacked sheets and as nested shapes, in one file (in mm and in
inches) and one file a region (`-L1` to `-L6`). DreamCarve's own work,
written by `dc_import::contour::pond` and held to the same bytes by
`crates/dc-import/tests/contour_pond.rs`. Do not edit them by hand;
change the generator and write them again:

```sh
DC_BLESS=1 cargo test -p dc-import --test contour_pond
```
