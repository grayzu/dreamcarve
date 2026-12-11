# Phase 7 addendum: Contour heightmaps — Design Spec

**Status:** written 2026-12-10 against the phase 7 branch at
`a9688c41` (format 33, what `v0.7.0` ships). Not yet reviewed by the
maintainer. A slice amends it in the commit that changes what it
describes.
**Functional spec:** `contour-heightmap.md` (capabilities 171–187,
acceptance 208–219, S31), accepted 2026-12-10. It is the authority;
where this design cannot meet it as written, "Open questions" says so.
**Augments:** `design.md` and `two-sided-design.md`. Slice numbers are
the functional spec's, 37 to 45.
**Decision records:** ADR-0003 is kept without amendment (functional
spec, "ADR-0003"). ADR-0001 is kept: the regions reader flips Y as the
SVG import does. ADR-0002: format 34, with a step from 33 that changes
nothing.

## Overview

A contour heightmap is a model made of an SVG's filled regions, each at
one height. Six ideas carry it.

- **The drawing is stored as the file drew it.** The model keeps every
  filled path of the file (or files) as vectors, in paint order, with
  its fill colour, fill rule, top-level group, id and file. Group by,
  the order, Include, Top, Depth, Invert, Band margin, Rest and custom
  heights are settings beside it, applied each time the model is read,
  as a mesh's Units and Up are. Nothing stored is rewritten by an edit,
  so Group by stays changeable after import (172, 174).
- **One flat map, worked out once.** From the paths, the grouping, the
  order and Include, `dc_geometry::terrace::visible_parts` makes the
  **parts**: each included region's visible part, the band (with any
  undrawn area the drawing encloses) and the footprint. They depend on
  no height, so the model keeps them in a memo beside its drawing and
  Top, Depth, Invert, Rest and custom heights only relabel them
  ("Heights from the vectors", first bullet).
- **Heights are fractions, placed by the instance.** Exactly as a
  picture heightmap: the model's own heights run from 0 (its bottom) to
  1 (its top), and the instance's `z_bottom_mm` and `z_top_mm` place
  them. So Top and Depth are the instance's heights (the decision of
  2026-12-09, `HeightmapChoice::top_mm`, `depth_mm`), Invert is a flag
  on the model, and a custom height is a **place** from 0 at the Top to
  1 at the bottom, which is exactly what 174 says a custom height is
  kept as. A new Top or Depth needs no change to any row.
- **A `Terraces` answers every reader.** `dc_geometry::terrace::Terraces`
  holds the parts' edges with their heights, the Rest beyond the
  footprint, and an index of edges in buckets about 1 mm across. It
  answers the height at a point, the highest over a cell, a section at
  a level and the flats, exactly. `dc-cam`, the simulation's kept
  surface, the top view and the window read the model through it,
  where they read a picture through `HeightSamples`; none of them keeps
  a grid of the model that the model did not ask for.
- **A Surface Rough levels at the terraces.** `rough::flats_mm` takes a
  contour target's terraces as a mesh's level faces, and the section at
  a level is the union of the parts above it, from the vectors (175).
- **The reader is a second walk of the same tree.** `dc-import` gains
  `contour::read_regions`, which walks usvg's tree as `import_svg` does
  and keeps what `import_svg` drops: each path's fill and fill rule, its
  top-level group, and closure checked against the join tolerance. The
  2D import, `import_svg`, is not changed by a byte (182).

Data flow, adding: file bytes → `dc_import::contour::read_regions` →
`ReadRegions` (paths and notes) → `dc_job::model::place_contour` with a
`ContourChoice` → `Model { shape: ModelShape::Contour(..) }`, a
definition whose profiles are the footprint, an instance whose heights
are Top and Depth. Cutting: `dc_cam::surface::boundary::target_of` →
`Model::local_terraces` → `Placed::Contour(Terraces)` placed in project
space → the grids, the sections, the flats. Drawing:
`dc_app::sim::model::model_surface` → `terrace::solid_mesh`.

## PureCutCNC sources

PureCutCNC has no model from vectors (functional spec, "Where this
comes from"). Its `src/import/svg.ts` `hasFill` resolves a fill through
CSS inheritance; usvg already does that resolution for DreamCarve, so
nothing is ported and every new file takes the DreamCarve header. Its
nesting classifier is not ported (the functional spec says why).

## What this does not change

A project without a contour heightmap is cut, drawn and saved exactly
as before, apart from its `version` line, which a save now writes as
34. Proved by:

- every committed `.dcv` stays byte-identical in the repository; each
  of the 22 at format 33 loads through the 33 → 34 step and saves to
  its own bytes with only `"version": 33` changed to `34`
  (`dc_project::contour::tests::format::every_v33_file_saves_its_bytes_at_34`,
  and the existing `every_committed_project_file_saves_what_it_saved`,
  which compares with the version line normalised);
- every golden case, every committed program and the surface programs
  of `dc_job` `tests/surface_programs.rs` unchanged (the existing
  tests, untouched);
- `import_svg` unchanged: its tests, untouched, and
  `contour::tests::the_2d_import_reads_the_pond_as_before` (the pond's
  SVG through `import_svg` gives the definitions it gave at `a9688c41`,
  compared by digest).

## Data model

### dc-geometry: `terrace` (new)

Pure geometry: no project, no colour, no file. Heights are plain
`f64`; `dc-project` uses fractions of 0 to 1 and `dc-cam` millimetres.

```rust
/// A stack of regions in paint order, bottom first, clipped to a page.
pub struct Stack<'a> {
    pub page: Rect,
    pub regions: &'a [Vec<Region>],   // each a height region's area, its paths' fills united
    pub margin_mm: f64,
}

/// What `visible_parts` makes: disjoint areas that together are the
/// footprint.
pub struct Parts {
    /// `visible[k]`: region `k`'s area clipped to the page, less every
    /// region painted after it. Empty when it is hidden.
    pub visible: Vec<Vec<Region>>,
    /// The band: the drawing's outer edge offset by the margin less the
    /// drawing (`surround`), with every area the drawing encloses but
    /// does not cover.
    pub band: Vec<Region>,
    /// The drawing and its band: outers only (holes filled).
    pub footprint: Vec<Region>,
    /// Whether some of the page is beyond the footprint (the Rest
    /// shows on the page), and whether the band has any area.
    pub page_uncovered: bool,
    pub band_shows: bool,
}

pub fn visible_parts(stack: &Stack<'_>, tolerance_mm: f64) -> Parts;

/// The flat map every reader asks: parts each at one height, the rest
/// beyond the footprint at one height, and an index of the edges.
pub struct Terraces { /* edges, heights, rest, footprint edges, buckets, row memo */ }

impl Terraces {
    pub fn new(parts: Vec<(Vec<Region>, f64)>, footprint: &[Region], rest: f64) -> Result<Self, GeometryError>;
    pub fn placed(&self, plan: Transform, z: impl Fn(f64) -> f64) -> Result<Self, GeometryError>;
    pub fn height_at(&self, p: Point) -> f64;               // Rest beyond the footprint
    pub fn on_footprint(&self, p: Point) -> bool;
    pub fn highest_over(&self, cell: Rect) -> f64;
    pub fn levels(&self) -> Vec<(f64, f64)>;                 // (height, visible area mm²), highest first
    pub fn section_above(&self, z: f64, area: Rect, tolerance_mm: f64) -> Vec<Region>;
    pub fn solid(&self, bottom: f64) -> Option<TriMesh>;      // the drawn solid (slice 41)
    pub fn footprint(&self) -> &[Region];
    pub fn bounds(&self) -> Option<Rect>;
}
```

Parts are polygonal (every boolean result is), so placing a `Terraces`
by an instance's transform maps its vertices and rebuilds the index;
a mirror changes no answer, because nothing reads a winding (a point is
in a part by the parity of the crossings of its edges).

### dc-project (format 34)

`ModelShape` gains a third variant, tagged `contour`:

```rust
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelShape { Mesh(MeshModel), Heightmap(HeightmapModel), Contour(ContourModel) }

#[serde(deny_unknown_fields)]
pub struct ContourModel {
    /// The page as placed in definition space, mm, above 0: Width and
    /// Height (177). The drawing is scaled from its own page to this.
    pub width_mm: f64,
    pub height_mm: f64,
    pub group_by: GroupBy,            // "colour" | "layer" | "path" | "file"
    /// On: each region painted over another stands deeper (174).
    pub inverted: bool,
    /// Band margin, mm, 0 or more.
    pub margin_mm: f64,
    /// The Rest: `null` follows Invert (bottom going up, top going down).
    pub rest: Option<RestLevel>,      // "bottom" | "top"
    /// Custom heights on (the rows' places are read), or even spacing.
    pub custom: bool,
    /// The height regions in stacking order, bottom first.
    pub rows: Vec<HeightRow>,
    /// The Rest's place under custom heights, 0 at the Top to 1 at the bottom.
    pub rest_place: Option<f64>,
    /// The files after the first, in their order (one file per region);
    /// the first is the model's `source`. Empty for one file.
    pub more_sources: Vec<ModelSource>,
    pub drawing: Arc<ContourDrawing>,
}

#[serde(deny_unknown_fields)]
pub struct HeightRow {
    /// The grouping key: `#rrggbb`, a group's id, a path's id, or a file name.
    pub key: String,
    pub include: bool,
    /// Its custom place, 0 at the Top to 1 at the bottom; kept while it is
    /// left out, so it comes back at its own height (174).
    pub place: Option<f64>,
}

/// The paths as read, paint order. Private fields and a memo, as `MeshData`'s.
pub struct ContourDrawing {
    page_width_mm: f64,
    page_height_mm: f64,
    files: Vec<String>,               // each file's name, for the File key
    paths: Vec<ContourPath>,
    #[serde(skip)] memo: Memo<..> + the parts memo,
}

pub struct ContourPath {
    pub file: u32,                    // index into `files`
    pub id: String,                   // the element's id, or `path-N`
    pub colour: Option<String>,       // `#rrggbb`; `null` for an unfilled shape is never stored
    pub layer: String,                // the top-level group's key, `""` for none
    pub layer_name: String,           // its label, else its id
    pub fill_rule: PathFillRule,      // "nonzero" | "evenodd"
    pub loops: Vec<Polyline>,         // closed, mm, Y-up, the file's own page
}
```

A loop is a `Polyline` as a definition's profile is, with bulges where
the import made arcs, written a vertex a line. `ContourDrawing` is behind
an `Arc` so the snapshots a `History` keeps share it.

**The parts memo.** `ContourDrawing` keeps, beside its key, the last
parts it made and the key of what they were made from (group by, the
included keys in order, the width and height, the margin):
`Mutex<Option<(u64, Arc<Parts>)>>`, behind the `Arc`, never written to
the file. An edit of a height reuses them; an edit of the grouping makes
them again once. A poisoned lock is read as an empty memo.

**Reading it.** `Model::local_terraces() -> Result<Option<Terraces>,
LoadError>`, `None` for a mesh or a picture: the parts in definition
space (the drawing scaled from its page to `width_mm × height_mm`),
each visible part at its level's fraction, the band at the band's, the
Rest beyond. Seen from below (`Face::Bottom`) every part and the Rest
are at 1: the flat underside, as a picture's. `local_heights` stays
`None` for a contour heightmap; `natural_height_mm` is 1, as a
picture's. `Model::key` digests the drawing's key and every setting.

**Levels** (`ContourModel::levels(parts) -> Levels`): a fraction for
each included row, the band's and the Rest's, by 174:

| | Even, going up (`!inverted`) | Even, going down | Custom |
| --- | --- | --- | --- |
| Start level shows | Rest is *bottom* and `page_uncovered` | `band_shows`, or Rest is *top* and `page_uncovered` | — |
| Row `i` of `m` included (0 the first painted), `s` = 1 if the start shows, `n = m + s` | `(i + s) / (n − 1)` | `1 − (i + s) / (n − 1)` | `1 − place` |
| Band | row 0's | 1 | up: the least of the rows'; down: 1 |
| Rest | *bottom* 0, *top* 1 | the same | `1 − rest_place` |

`n = 1` puts the one level at 1 (the Top). The Rest's default is
*bottom* going up and *top* going down; `rest: null` follows Invert.

**Format 34.** `CURRENT_VERSION` 34; `v33_to_v34` checks that no model
is a `contour` (a version 33 file cannot hold one) and changes nothing
else. As built (slice 40), following ADR-0002's rule that the format
before the current one keeps its fixtures: the four v33 fixtures stay
byte-identical on disk and are what the step is tested with
(`migrate::tests::v33_to_v34_changes_nothing`), and the current
version's are `tests/fixtures/dcv/v34/{sample, drawing, relief,
two-sided}.dcv`, the same bytes but the version line, which the tests
that read "the current fixture" now read. A test that compared a saved
v33 file with its own bytes compares it with those bytes at 34
(`at_current`, `at_34`; since the merge with twins and through, both
are `dc_project::test_support::at_current_version`, and `v33_to_v34`
runs twins and through's check and this one, each in its own module
under `migrate/`). The pond's model is saved and loaded by
`dc_job` `tests/contour.rs` (`the_pond_model_saves_and_loads_as_itself`)
rather than committed as a `.dcv`. Another v0.7.1
addendum may add its fields to 34 before `v0.7.1` is tagged; its step
then joins this one, which changes nothing, so the two do not collide.

**Validation** (new `Problem`s, each in `problem_snapshot.txt`):
`ContourNoRegions` (`contour_no_regions`: no row included, or no
path), `ContourTooManyRegions` (`contour_too_many_regions`: over 256
regions or 200,000 loops; the vertex limit is the reader's),
`ContourRowsMismatch` (a row whose key no path has, or a key with no
row: a hand-edited file), `ContourSettingRange` (a place that is not
a finite number, custom on with an included row or the Rest without
one, or a margin below 0; one Problem for the three, as built), and
**S31** `ContourDepthOutOfStock`
(`contour_depth_out_of_stock`): for each instance, each included row's
level, the band's and the Rest's, `z_bottom + f (z_top − z_bottom)`,
above the stock top or below its bottom by more than `EPS_MM`; it names
the model, the row's key (or *the band*, *the rest*) and the height.
An error, never clamped; validation errors already stop export
(`dc_job::build` refuses a project with an error).

### dc-import: `contour` (new)

```rust
pub struct ReadRegions {
    pub page_width_mm: f64, pub page_height_mm: f64, pub units: RootUnits,
    pub paths: Vec<RegionPath>,       // paint order
    pub layers: Vec<(String, String)>,// each top-level group: key, name
}
pub struct RegionPath {
    pub id: String, pub colour: [u8; 3], pub fill_rule: FillRule,
    pub layer: String, pub loops: Vec<Polyline>,
}
pub fn read_regions(bytes: &[u8], options: &SvgImportOptions)
    -> Result<(ReadRegions, Vec<ImportWarning>), ImportError>;
```

It runs the same pre-scan (`within_xml_limits`), the same usvg options
and the same `inspect_root`, so every file the 2D import refuses is
refused here with the same message (178). Per `usvg::Path` in document
order:

- **Fill.** `None` (`fill="none"`) is not a region: counted into one
  `ImportWarning::UnfilledShapes { count, first }` note. A solid colour
  is its key. A gradient or pattern is its first stop's colour (a
  pattern has none: black), with the existing `PaintServerIgnored`.
  A path that usvg marks invisible is skipped, as the 2D import skips
  nothing: noted with the unfilled ones.
- **Fill rule** from `usvg::Fill::rule`.
- **Layer**: the child of the root group the path descends from, if
  that child is a group (usvg keeps every `<g>` and `<use>` as a
  group): its id, else `layer-N` by its place among the root's groups.
  Its name is its `inkscape:label` when the raw document has one for
  that id, else the key. A path directly under the root has layer `""`,
  named *No layer*.
- **Loops** by `to_mm_path` and `build_profiles` (arcs kept as bulges,
  the 2D import's own code), then rounded as it rounds. A subpath that
  `build_profiles` leaves open is closed when its ends are within the
  join tolerance, `CONTOUR_JOIN_TOLERANCE_MM` = 0.01 mm (the import's
  flattening tolerance), and is `ImportError::ContourRegionOpen { path,
  gap_mm }` otherwise (178's `contour_region_open`). A closed loop of
  no area is dropped with the existing `ZeroAreaDropped`.
- The vertex limit is the import's (5,000,000), counted as it counts.

**Grouping** is `dc_project`'s (`ContourDrawing::regions(group_by,
rows)`): each row's area is the union of its paths' fills
(`resolve_fill`, each by its own rule, then `union`), in the order of
its first path; *Path* uses the path's key, *Colour* the hex,
*Layer* the layer key, *File* the file. The default group (172) is
`GroupBy::default_for(&paths, files)`.

The regions list's "loops" and "area" are per row, from the same
union. Text and images are counted by `inspect_root` and noted, as
today.

**The DOCTYPE** (183) needs no code: the pre-scan passes a DOCTYPE
with no internal subset. Pinned by tests for both readers.

**EPS and DXF** (187) are refused by name in `dc-job`
(`model_format_refused(path)`), before any byte is read, so the shells
share one message.

### dc-cam

`boundary::Placed` gains `Contour(Terraces)`: the model's terraces
placed by the instance's transform and its heights
(`z_bottom + f (z_top − z_bottom)`), in project space and millimetres.
Each place that matches on `Placed` takes it:

| Where | What a contour target does |
| --- | --- |
| `Surface::models_from` / `beside_over` (`mod.rs:911`, `:951`) | `terraces.highest_over(cell)` over the whole area: the footprint's parts, and the Rest beyond it |
| `Surface::continued_at`, `floor_step_at` (`:794`, `:855`) | the Rest's height off the footprint, `None` on it (as a picture's `beyond_at`) |
| `Surface::sections` (`:1056`) | nothing in the grid: its section is cut from the vectors |
| `Sections::at` (`section.rs:133`) | `terraces.section_above(z + hair)`, its corners counted against the budget like a mesh's |
| `rough::flats_mm` (`rough.rs:205`) | `terraces.levels()` with the area test, as a mesh's level faces |
| `refined.rs` (the fine tiles, `:74`, `:443`) | nothing new: it makes its tiles through `seen_over`, which asks `beside_over` |
| `held.rs`, `rim.rs` | as a picture: no rim, no edge line, no model tabs |

### dc-job, dc-app, dreamcarve

- `dc_job::model`: `ContourChoice { name, group_by, top_mm, depth_mm,
  inverted, margin_mm, rest, order, leave_out, below_top, width_mm,
  height_mm }`, `place_contour(project, &[ReadFile], &choice, sources)`
  (one or several files; pages compared, 173), `check_contour` (what a
  sheet asks while the user types). The definition's profiles are the
  footprint's outers.
- `dc_job::model::view`: the top view of a contour heightmap is its
  terraces sampled at the view's pixels, tinted by height;
  `world_heights`/`world_surface` (`view.rs:330`) ask the placed
  terraces at each cell's middle.
- `ModelEdit` gains `GroupBy`, `Inverted` (with the Rest's following and
  the places turned over, one step), `Margin`, `Rest`, `Order(Vec<String>)`,
  `Include { key, include }`, `BelowTop { key or rest, mm }` (custom on,
  range extended), `SpaceEvenly`, `ReverseOrder`. `Top` and `Depth` are
  the existing edits. Each a new `Project`, one undo step, and the
  definition's profiles remade when the footprint changes.
- The window (`dc_app` `import.rs`, `models.rs`, `command/models.rs`;
  `dreamcarve-app` `panels/model.rs`, `panels/model_properties.rs`):
  the model sheet and Properties of 180; `sim::model::model_surface`
  draws `terraces.solid(0)`.
- The CLI (`dreamcarve` `cli.rs`, `model.rs`): 181's flags.

## Algorithms

### Visible parts (`terrace::visible_parts`)

1. Each region clipped to the page: `intersection(region, page)`.
2. From the top of the stack down, `above` starts empty;
   `visible[k] = difference(clipped[k], above)`, then `above =
   union(above, clipped[k])`. One difference and one union a region.
   The last `above` is the drawing `D`.
3. `F0` = `D`'s outers (holes filled); `enclosed = difference(F0, D)`.
4. With a margin over 0, `band = surround(F0, margin, 0, tol)` (round
   corners, as the Inlay's) united with `enclosed`; else `enclosed`.
   `footprint` = the outers of `F0 ∪ band`.
5. `page_uncovered` = the page less the footprint has a piece whose
   mean width (twice its area over its perimeter) is at least 0.01 mm;
   `band_shows` = the band has one. As built: an area test (10⁻⁶ mm²)
   counted the sliver a page read through `f32` leaves along its edge,
   and gave stacked sheets a seventh level.

All at `BOUNDARY_TOLERANCE_MM` (0.001 mm) for straight edges; arcs are
flattened at the import's 0.01 mm. Cost: 2 booleans a region, measured
by the benchmark.

### The height query (`Terraces`)

- **Edges.** Every part's contours become edges `(a, b, part)`; the
  footprint's outers become edges of the Rest, marked so parity ignores
  them.
- **Buckets.** A uniform grid over the edges' bounds, `ceil(side / 1
  mm)` buckets a side, at most 4,096, each listing the edges that reach
  it (by the edge's bounding box, then by a segment–box test).
- **A point.** In the point's row of buckets, the edges that cross the
  horizontal line through it (half-open in Y, so a vertex is counted
  once) give crossings `(x, part)`, sorted by `x`. Sweeping from the
  left, each part's parity toggles at its crossings; between two
  crossings the highest part with odd parity holds the interval (the
  parts are disjoint, so there is one, but rounding may give two: the
  higher is taken, which keeps the surface never below the drawing).
  No part: the Rest. The row's crossings and intervals are the **row
  memo**, kept for the next point on the same line (`Mutex<Option<Row>>`
  inside the `Terraces`; a point on another line replaces it). So
  points asked along a row, as `HeightGrid::from_fn` asks them, cost a
  binary search after the first.
- **On a drawn line** a point takes the higher side: the query at `p`
  is the highest over a cell of `2 × 10⁻⁹` mm round it when an edge
  passes within that distance, else the interval's.
- **Highest over a cell**: the height at the cell's middle, raised to
  the height of every part with an edge that reaches more than a
  billionth of the cell's size into the cell (a Rest edge raises it to
  the Rest). Exact for a stepped surface: a part that reaches into a
  cell either holds its middle or has an edge in it.

**Stated cost** (the functional spec's large map: 300,000 edges, A3,
300–600 edges a bucket row): the first point of a row, 300–600 edge
tests and a sort; each further point on the row, a binary search; each
cell, that plus the edges in its own buckets (a few for cells under
2 mm). A coarse grid of 4,000,000 cells, ~2,000 rows: tens of
milliseconds. The fine tiles of a whole A3 page, ~7 × 10⁸ steps: under
a second. The benchmark (`dc_import` `contour::tests::bench`) asserts the
answers and prints the times; it runs in the gate at the pond's size,
and on the large map only with `DREAMCARVE_BENCH=1` (open question 10).

**Measured** (slice 40, this machine, the test profile): the pond's
grid of 2,800,000 cells of 0.1 mm, 0.065 s. The large map: read in
0.10 s; visible parts 1.28 s; a coarse grid of 4,075,200 cells 0.30 s;
19,305 fine tiles of 64 × 64 cells of 0.04 mm, the whole A3 page,
7.6 s. The large map's regions overlap so much that its visible parts
have 40,578 edges, not the 300,000 the spec's figures assume; and the
fine tiles are about ten times the "under a second" estimated, a
finding to fix (open question 11), not a failing test.

Memory: an edge is two points and a part index, 40 bytes; 300,000 are
12 MB with the buckets' indices (8 bytes an entry, an edge in about 2
buckets).

### A section at a level

`section_above(z, area)`: the union of the parts higher than `z`, and,
when the Rest is higher, `area` less the footprint. Built from the
highest part down, one union a part. Thinned within the operation's
tolerance by `section.rs`'s `simplify_closed_ring`, as a mesh's.

### The rough's levels (175, slice 43)

`flats_mm` adds, for each contour target, each distinct part height
(within `Z_TOLERANCE_MM`) whose visible area (parts at that height,
summed) is at least `π r²`, and the Rest's height when the Rest shows
within the operation's area (it is the floor when cleared). They merge
with the step-down levels as a mesh's flats do. Each level's protected
section is `section_above(level + hair)`, so a terrace's own floor is
not in its section and the Pocket code clears it flat, keeping the
bit's radius off the section's walls. A terrace too narrow for the bit
is refused by the level's own inset (`surface_floor_collapsed`), as a
mesh's.

### The drawn solid (180, slice 41)

`Terraces::solid(bottom)`: each part's top, triangulated by trapezoids
between the part's own vertices' heights in Y (each slab's crossings
pair into trapezoids; exact, no new dependency, about 4 triangles a
vertex for a ring); a wall down from each edge to the lower of its two
sides (the band's outer edge and the footprint's to `bottom`); the
underside as the footprint's trapezoids at `bottom`. Faces
counter-clockwise from outside.

## The window and the CLI (slice 41)

The model sheet gains the SVG case of 180, built from the picture
heightmap's sheet: the 3D preview (`model_surface`), the plan tinted
by height (the top view) with the footprint dashed, Group by, Top,
Depth, Invert (its caption *Regions go up*/*down*), Band margin, Rest,
the regions list (swatch, name, loops, area, Include, Below top; drag
to reorder, Reverse order), Custom heights folded, Width and Fit to
stock, the facts line. Each control is an in-place field with inline
refusal (memory: modern UI). Properties shows the same under Source.
`App` commands are `ModelEdit`s, one undo step each.

CLI: `model add <dcv> <file>…` takes `.svg` (one or several),
`--group`, `--top`, `--depth`, `--invert`, `--margin`, `--rest`,
`--below-top`, `--leave-out`, `--reverse`, `--width`; `model list`
prints the regions table; `model set` takes the model flags and
`--region n --below-top d | --include | --exclude`,
`--space-evenly`. `.eps`, `.ps` and `.dxf` are refused by name
(`model_format_refused`).

## Module layout

```
crates/dc-geometry/src/terrace.rs, terrace/{index.rs, solid.rs, tests.rs}           (new)
crates/dc-import/src/contour.rs, contour/{pond.rs, tests.rs}                        (new; pond = the generator)
crates/dc-import/src/{lib.rs (ImportError::ContourRegionOpen, ImportWarning::UnfilledShapes), svg.rs (pub(crate) helpers only)}
crates/dc-project/src/contour.rs, contour/tests.rs                                  (new: ContourModel, levels, regions)
crates/dc-project/src/{model_data.rs (the variant, local_terraces, key), migrate.rs (v33_to_v34), validate.rs}
crates/dc-cam/src/surface/{boundary.rs, mod.rs, section.rs, rough.rs}
crates/dc-job/src/{model.rs (place_contour), model/{edit.rs, update.rs, view.rs}}
crates/dc-app/src/{import.rs, models.rs, command/models.rs, sim/model.rs}
crates/dreamcarve-app/src/panels/{model.rs, model_properties.rs}
crates/dreamcarve/src/{cli.rs, model.rs}
crates/dc-import/tests/contour_pond.rs (new: holds tests/fixtures/contour/ to the generator; DC_BLESS=1 writes them)
tests/fixtures/contour/*.svg                                                        (generated)
```

The crate graph does not change; no new dependency.

## Test plan

### The generated pond (slice 37)

`dc_import::contour::pond` (always compiled, no I/O: it returns
strings): `Pond { habit: Stacked | Nested, units: Mm | Inch }`,
`pond_svg(&Pond) -> String`, `pond_layer_svgs(&Pond) -> Vec<(String,
String)>` (file name, text), `large_map_svg(seed) -> String`, and the
oracle `pond_band_at(p) -> usize` (0 outside every curve, `k`
inside the `k`-th and not the next; the island at band 1). Curves:
`r(θ) = Rₖ (1 + 0.15 cos 3θ)`, `Rₖ` = 65, 52.5, 40, 27.5, 15 mm, about
(100, 70) on a 200 × 140 mm page (the largest reaches y = 1.0 and
139.0 and x = 44.75 and 174.75: on the page), each written as 96 cubic
Béziers, the Hermite cubics of the formula with its exact tangents,
within 4 × 10⁻⁵ mm of it (tested at 0.001 mm). The island is a circle
4 mm in radius at (100, 116.25), on the line θ = 90° where curves 2 and
3 are at 52.5 and 40 mm: inside band 2, 2.25 mm clear of both. It is a
hole in curve 2's region (nested) or filled again in band 1's sheet
(stacked), so it stands at band 1's level, which is what the oracle's
"the island's ring excepted" means. Both habits hold the page
rectangle too: six regions, read as six levels 1.5 mm apart for Top 0
and Depth 7.5 mm. Stacked: the page (deepest), then the page less
curve 5, 4, 3, 2 (with the island), 1, `evenodd`, read with Invert
off. Nested: the page, curve 1, curve 2 with the island as a hole,
curves 3 to 5, read with Invert on. In inches the root is `width="7.874015748in"`
over the same `viewBox`. The contour reader fits curves within
0.005 mm (`CONTOUR_FIT_TOLERANCE_MM`, half the 2D import's), and its
unions flatten arcs within 0.001 mm, so a wall is within 0.01 mm of
the formula with room for `usvg`'s `f32`.

- `the_committed_pond_files_are_the_generators_bytes` (with
  `DC_BLESS=1` the test writes them, the repository's convention for
  generated fixtures, so no tool crate is added),
- `every_curve_is_within_a_micrometre_of_its_formula`,
- `a_layer_file_has_the_whole_files_page`, `every_curve_is_on_the_page`,
  `the_oracle_counts_the_curves_round_a_point`,
  `the_island_is_clear_of_curves_two_and_three`,
  `the_large_map_is_the_size_what_it_costs_names` (natural file-name
  order is slice 42's),
- the README line under `tests/fixtures/README.md`.

### SVG regions (slice 38)

`dc_import::contour::tests::` `the_pond_reads_as_its_regions_in_paint_order`
(acc 208: colours, ids, rules), `a_style_block_and_a_doctype_are_read`
(183, both readers), `a_group_transform_is_applied`,
`an_unfilled_shape_is_noted_and_not_a_region`,
`an_open_filled_path_is_refused_naming_its_gap`,
`a_path_within_the_join_tolerance_is_closed`,
`a_gradient_is_read_as_its_first_stop`, `layers_are_the_top_level_groups`,
`an_internal_subset_and_a_compressed_file_are_refused_as_before`,
`the_2d_import_reads_the_pond_as_before`;
`dc_project::contour::tests::` `group_by_colour_layer_path_and_file`,
`the_default_group_follows_172`.

### Heights from the regions (slice 40)

`dc_geometry::terrace::tests::` `a_point_is_the_topmost_regions_height`,
`a_drawn_line_takes_the_higher_side`, `highest_over_a_cell_is_exact`
(10,000 random cells of 0.04 to 2 mm against the oracle and 1,000
points a cell), `a_row_reuses_its_crossings` (answers equal with and
without the memo), `the_section_is_the_union_above`,
`placing_maps_every_answer`, `bench_the_large_map` (prints; asserts
answers). `dc_import::contour::tests::heights::`
`the_pond_heights_match_the_oracle` (10,000 points 0.01 mm from any
edge, within 10⁻⁹ mm; stacked and nested; one file and per-file; mm
and inch), `the_band_and_the_rest`, `walls_stand_on_the_drawn_line`.
`dc_project::contour::tests::` `levels_*` (acc 212's even and custom
rows), `the_v33_step_changes_nothing`, `the_pond_model_round_trips`,
`every_v33_file_saves_its_bytes_at_34`, validation per Problem, and
S31 `a_level_past_the_stock_is_an_error`. `dc_cam` `tests/contour.rs`:
`the_surface_grid_is_the_terraces`, `the_kept_surface_is_the_terraces`.
`dc_gcode` `safety/tests/contour.rs`:
`the_pond_rough_passes_the_safety_pass_on_three_posts` (S23–S27) and
`a_level_past_the_stock_refuses_export` (S31).

### Terraces for the rough (slice 43)

`dc_cam` `tests/contour.rs`: `the_rough_levels_at_every_terrace`,
`each_level_protects_the_union_above`, `an_extruded_mesh_gets_the_same_levels`,
`a_narrow_terrace_is_warned`, `the_whole_stock_clears_the_rest`
(acc 217's worked examples), and in `dc_job` the simulated floors at
their heights within 0.001 mm.

### Model flow (slice 41) and Update (slice 42)

As 219 and 216 list; the test names are fixed when the slice starts.

## Slices

Each test-first; each ends with the gate green.

37. **The pond.** *Files:* `dc-import` `contour/pond.rs`,
    `tests/contour_pond.rs`; `tests/fixtures/contour/`. [—]
38. **SVG regions.** *Files:* `dc-import` `contour.rs`, `lib.rs`,
    `svg.rs` (visibility of helpers); `dc-project` `contour.rs`
    (grouping only). [37]
40. **Heights from the regions.** *Files:* `dc-geometry` `terrace*`;
    `dc-project` `contour.rs`, `model_data.rs`, `migrate.rs`,
    `validate.rs`; `dc-cam` `surface/{boundary, mod}.rs`; `dc-job`
    `model/view.rs`, `model.rs` (`place_contour`); `dc-app`
    `sim/model.rs` (a stand-in solid until 41). [38]
43. **Terraces for the rough.** *Files:* `dc-cam`
    `surface/{rough, section}.rs`; the Surface Rough chapter. [40]
41. **SVG in the model flow.** *Files:* `dc-job` `model/edit.rs`;
    `dc-app` `import.rs`, `models.rs`, `command/models.rs`;
    `dreamcarve-app` `panels/{model, model_properties}.rs`;
    `dreamcarve` `cli.rs`, `model.rs`; the book. [40]
42. **One file per region and Update.** *Files:* `dc-job`
    `model/update.rs`; `dc-app` `models.rs`; `dreamcarve` `model.rs`.
    [41]
44. Slopes (optional). 45. Release.

| Step | Worktree A (this addendum) | Worktree B (another v0.7.1 feature) |
| --- | --- | --- |
| 1 | 37, 38 | its spec's format and data model |
| 2 | 40 | its generators |
| 3 | 43 | its window |
| 4 | 41 | — |
| 5 | 42 | — |

Shared files, kept few: `migrate.rs` (both may add a step to 34 — the
second to merge folds its fields into the one step), `model_data.rs`
(a variant here), `validate.rs` (new Problems append), `cli.rs` and
`dreamcarve-app` `panels/model_properties.rs`. Each is touched in one
slice here (40, 40, 40, 41, 41).

## Open questions

| # | Question | Taken, and why |
| --- | --- | --- |
| 1 | Where do Top and Depth live? | On the instance, `z_top_mm` and `z_bottom_mm`, exactly as a picture's (the decision of 2026-12-09). The model's heights are fractions. So a copy of the model placed twice can stand at two depths, as a picture's can. |
| 2 | How is a custom height stored? | As a place, 0 at the Top to 1 at the bottom, which is how 174 says it is kept. Top and Depth then need no change to a row; Invert maps each place `p` to `1 − p` in its edit. A height typed past an end moves the instance's heights and re-places every other row so their heights stay. |
| 3 | Several files: one `source` or many? | The first in `Model::source`, the rest in `ContourModel::more_sources`, so `Model` and every mesh and picture save what they saved. |
| 4 | Join tolerance for `contour_region_open`. | 0.01 mm, the import's flattening tolerance (the spec names no number). |
| 5 | A path not inside any `<g>` under *Group by Layer*. | One region keyed `""`, named *No layer*. The alternative, refusing Layer, loses the common case of a background rectangle drawn at the root. |
| 6 | When the Rest "shows" for even spacing. | When the page less the footprint has area (going up, with Rest *bottom*); going down, also when the band (with enclosed undrawn areas) has area. Off-page area is not counted, so stacked sheets covering the page get no Rest level, as acceptance 212 says. |
| 7 | Island at the band's level. | Taken as written (174): an area the drawing encloses but does not cover is in the band. In the test pond the island is drawn as a region, so it is not such an area. |
| 8 | Does `Terraces` belong in `dc-geometry`? | Yes: it is geometry with heights and nothing of a project, and the readers are in three crates. |
| 9 | The row memo is state inside a shared value. | A `Mutex` inside the `Terraces`, not global; a poisoned or busy lock is read as no memo (a `try_lock`), so readers on several threads stay correct and only lose the reuse. |
| 10 | Benchmark in the gate? | The large map runs only with `DREAMCARVE_BENCH=1`, as a timing on a busy runner is no test (functional spec, "What it costs"). The gate runs the same code on the pond. |
| 11 | The fine tiles of a whole A3 page take 7.6 s, ten times the estimate. | Open. Each fine cell pays a `try_lock` and walks its bucket's edges with a clipping test; per tile, a list of the edges that reach the tile, made once, would cut most of it. A finish rarely reaches every tile, so it is a finding for slice 45's audit, not a blocker. The generator's large map should also be redrawn so its visible edges are the 300,000 the spec names. |
