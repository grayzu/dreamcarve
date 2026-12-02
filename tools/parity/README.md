<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Parity capture

Dev-only tool. Captures PureCutCNC's output for a case into `tests/golden/`,
where `cargo test` compares DreamCarve against it. Contributors without Node
never need this: the golden files are committed.

## Requirements

- Node 20 or newer.
- A PureCutCNC checkout with its dependencies installed (`npm install`),
  by default at `../purecutcnc` relative to this repository.

## Usage

```sh
cd tools/parity
npx tsx capture.ts --purecutcnc ../../../purecutcnc --case smoke
```

Writes `tests/golden/smoke/program.nc`, `toolpath.json`, and `README.md`.
Run it twice: the output must be byte-identical, which is the phase 0
acceptance test for this tool.

## Adding a case

1. Save a PureCutCNC project as `cases/<name>.camj`. Keep it small and
   freeze `meta.created` and `meta.modified` so re-captures are stable.
2. Optionally write `cases/<name>.notes.md`: README bullets the script
   cannot derive, such as the tolerance, the equivalent DreamCarve project,
   and any intentional difference from PureCutCNC. The capture copies them
   into the case's README as written.
3. Run the capture.
4. Write the equivalent DreamCarve project as
   `tests/golden/<name>/dreamcarve.dcv` and its test in
   `crates/dc-gcode/tests/golden.rs`. The capture never writes that file.
   See the Golden corpus chapter (`docs/book/src/contributing/golden-corpus.md`).
5. Commit the case and the golden files together, with a message that says
   what the case covers.

A golden file changes only in a commit whose message says why.

## V-Carve text fixtures

`vcarve-fixtures.ts` writes the outline-text regions the ported medial-axis
tests read (#402): PureCutCNC's resolved polygons for "Rag", "g" and the
`gA` noise-regression project, in DreamCarve's millimetre, Y-up frame,
with PureCutCNC's own medial-axis counts on each region, and their
README with the font notice.

```sh
cd tools/parity
npx tsx vcarve-fixtures.ts --purecutcnc ../../../purecutcnc
```

Writes `tests/fixtures/vcarve/{rag,g,ga-small,ga-large}.json` and
`README.md`. The output is byte-identical run to run. PureCutCNC's own
`node_modules/.bin/tsx` runs it too, when this directory has no
`node_modules`.

## Model meshes for the surface cases

`mesh-export.ts` writes the model of a PureCutCNC project as a binary STL
in DreamCarve's frame, for the surface parity cases (phase 7, slices 10
and 11): a Surface Rough or Surface Finish case needs the same model in
both programs, and the model is not something a `.dcv` can be typed out
with.

```sh
cd tools/parity
npx tsx mesh-export.ts --purecutcnc ../../../purecutcnc \
  --project ../../../purecutcnc/src/engine/test-fixtures/3d-imported-block-test3.camj \
  --out ../../tests/fixtures/models/block-test3.stl
```

It asks PureCutCNC for the mesh its own generators cut
(`loadSTLTransformedGeometry`: the model as its feature places it, with
its orientation, scale, instance transform and the fit to the feature's Z
range) and writes each corner as

```
x_mm = (x − origin.x) · scale
y_mm = (origin.y − y) · scale
z_mm = z · scale
```

with `scale` 25.4 for an inch project and 1 for a millimetre one.
PureCutCNC's project frame is Y-down and its post-processor writes
`origin.y − y`, so this is its machine frame in plan: Y-up, with the work
origin at (0, 0). Z stays measured from the stock's bottom, as DreamCarve
measures it, whatever the origin's Z. For a fixture whose origin is a
corner of its stock (the three with models are: origin (0, 3) on 4 × 3 in
stock) that is DreamCarve's project space, and the model imports with its
plan transform the identity, Z up, millimetres, its bottom and top at the
mesh's lowest and highest Z.

Negating Y mirrors the mesh, so the script exchanges two corners of every
triangle and the faces stay counter-clockwise seen from outside (the
survey's M16, `docs/research/purecutcnc-surface-digest.md`). The same
flip applies to everything else of the case that is typed into the
`.dcv` by hand: shapes, the stock and the angle of a raster, which is
negated (M11).

A Surface Finish case (`surface-*-parallel`) places that model mirrored
in Y, with the instance transform `[1, 0, 0, −1, 0, height]`, so that its
project space is PureCutCNC's own frame in millimetres and not the
machine frame: a parallel finish starts at its lowest Y in both programs,
which on PureCutCNC's machine is the far edge (the survey's M12), and in
the machine frame the two programs' passes would not fall on the same
lines. Its notes give the mapping of `toolpath.json` and the shape the
operation cuts within, which is PureCutCNC's stored outline of the model
grown by the cutter's radius.

`--feature <id>` writes one model; without it every model of the project
goes into the one file, in the project's order. The output is
byte-identical run to run. The file's 80-byte header names the project
and the PureCutCNC commit. It needs the checkout's dependencies
(three.js, which PureCutCNC's mesh code imports); PureCutCNC's own
`node_modules/.bin/tsx` runs it when this directory has no `node_modules`.

## The sign fixture

`sign-fixture.ts` writes `tests/fixtures/sign.svg`, the phase 3 sign test
part (#411): the outline, background, oval and hanging holes, and the word
"DreamCarve" as outlines of Droid Serif Bold, read from the three.js typeface
file a PureCutCNC checkout installs. It reads no PureCutCNC code.

```sh
cd tools/parity
npx tsx sign-fixture.ts --purecutcnc ../../../purecutcnc
```

`--font <file>` reads another `typeface.json` instead. The output is
byte-identical run to run. Node 23.6 or newer also runs it directly, as
`node sign-fixture.ts`. After changing it, rebuild
`tests/fixtures/sign.dcv`: the quick start test
(`quick_start::v_carved_sign_chapter_runs`) says how when it differs.

## The inlay fixture

`inlay-fixture.ts` writes `tests/fixtures/dc-inlay.svg`, the phase 3
inlay test part (#446, which replaced #437's star): the monogram "DC" in
Droid Serif Bold, 40 mm cap height, the letters 3 mm apart, centred in
the 90 × 60 mm frame that makes `init`'s stock 110 × 80 mm. It reads the
same typeface file as `sign-fixture.ts`, from a PureCutCNC checkout:

```sh
cd tools/parity
npx tsx inlay-fixture.ts --purecutcnc ../../../purecutcnc
```

The output is byte-identical run to run; `node inlay-fixture.ts` runs it
too, on Node 23.6 or newer. It writes only the drawing; the project
built from it is the quick start's. After changing it, rebuild
`tests/fixtures/dc.dcv`, the one project that cuts both boards (#498):
the quick start test (`quick_start::inlay_pair_chapter_runs`) says how
when it differs. The two-file pair of format 24 it replaced is a
migration fixture in `crates/dreamcarve/tests/fixtures/inlay-migration/`
and is not rebuilt.

## The compass fixture

`compass-fixture.ts` writes `tests/fixtures/prep/compass.svg` and
`tests/fixtures/prep/compass-regions.svg`, the phase 3 line-art inlay test
part (#605): a synthetic 70 mm compass in 2.5 mm line work (a ring and
eight spokes) with a 96 × 84 mm oval round it, and the eight pockets
between the strokes that `image-prep --regions` returns for it. It reads no
font and no other code, so it needs nothing installed:

```sh
cd tools/parity
node compass-fixture.ts
```

The output is byte-identical run to run (Node 23.6 or newer, or
`npx tsx compass-fixture.ts`). It writes only the drawings; the project
built from them is the test's (`cli::compass_inlay_exports_both_boards`).
`tests/fixtures/README.md` lists the shapes.

## The photo fixtures

`photo-fixtures.ts` writes the Photo V-Carve test pictures (#645):
`tests/fixtures/photo/gradient.png`, acceptance 58 and 59's 64 × 32
gradient with a white and a black block; `ramp.png` and `radial.png`,
the RasterCarve golden cases' smooth pictures (#647); and `colour.jpg`
and `colour-progressive.jpg`, a 16 × 16 picture of four flat colour
blocks as a baseline and a progressive JPEG. It encodes both formats itself (the
PNG with Node's `zlib`, the JPEG as flat 8 × 8 blocks of DC coefficients
alone), so it needs nothing installed:

```sh
cd tools/parity
node photo-fixtures.ts
```

The output is byte-identical run to run (Node 23.6 or newer, or
`npx tsx photo-fixtures.ts`). The pictures are synthetic: no photograph
is ever committed. `tests/fixtures/README.md` gives their pixel values.

## The RasterCarve cases

`photo/capture.py` captures RasterCarve's programs for the Photo V-Carve
golden cases (#647). RasterCarve is GPLv2+: the script runs its command
line as an external program and records only its output.
`photo/README.md` has the licence rules, usage and what is compared.
