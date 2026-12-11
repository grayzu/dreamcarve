# Phase 7 addendum: Both ways, and an inlay in a carved surface — Design Spec

**Status:** written 2026-12-10 against the contour heightmap line at
`6861849c` (format 34, gate green). Not yet reviewed by the maintainer.
A slice amends it in the commit that changes what it describes.
**Functional spec:** `both-ways-and-carved-inlay.md` (capabilities
200–214, acceptance 230–239, S34–S35, slices 52–58), accepted
2026-12-11 with every recommended answer. It is the authority; where
this design cannot meet it as written, "Open questions" says so.
**Augments:** `design.md` ("The safety pass", `Surface`, the drop,
S23–S27), `two-sided-design.md` ("Programs per side", the side view)
and `contour-heightmap-design.md` (format 34), and the phase 3 Inlay
(`docs/specs/phase-3/design.md`, "Algorithms → Inlay").
**Decision records:** ADR-0001 (Y-up, millimetres) and ADR-0003
(heightfields only) are kept: the carved surface, the floor `C − D`,
the plug's face `K − C∘W⁻¹` and the solid footprint after the glue-up
are each one height over each point of the plan. ADR-0002: no new
format; the additions join format 34 and its one step `v33_to_v34`.

## Overview

Two features share a format and nothing else.

**Feature 3, both ways** is three small things on code that exists.

- *Direction is pinned and said* (slice 52): tests of what every
  Direction does today (the functional spec's table), and the help of
  Surface Rough's and Pocket's Direction says that raster lines go back
  and forth whatever it is; Surface Rough shows that as a note under
  its Direction row (F3-6).
- *The lifting hint* (slice 53): `dc_job::lifting` splits an
  operation's toolpath into its lifts and the rest and times both with
  the export estimator's arithmetic, moved into one function both
  call. The Surface Finish panel shows the line under Direction.
- *Alternate direction on a Profile* (slice 54): `ProfileOp` gains
  `alternate_direction`; open paths cut their passes back and forth,
  arranged so the last pass runs in Direction; the sequencer's
  existing stay-down rule (the tool is where the next block starts)
  removes the lift, as it does for Engrave.

**Feature 4, an inlay in a carved surface**, is built on one idea:
**a carve on a surface is the flat carve, re-heighted point by
point.** The flat V-Carve machinery (medial lines, floor rings,
clearing passes, sequencing) is run exactly as today, from the flat
start plane at the stock top `T`. Every move of the result is then
taken through a **surface map** `Σ` that keeps its plan position and
replaces its Z, so the walls start at the carved surface and the floor
follows it. Nothing in the medial or floor code learns about surfaces.
The map is exact on a level surface (`Σ` is the identity there, move
for move and byte for byte), and on a slope it errs only inward, never
out of the design (S35), within the slope rule.

- *The carved surface* `C` is a height grid made by the `Surface` of
  the last enabled Surface Finish before the carve that names the
  carve's models, over the design grown by the widest cut, at
  `FINE_CELL_MM` (0.04 mm), raised by that finish's `leave_mm`.
- *Σ for a cutter of tip `τ` at flat depth `d = T − z`* (algorithm
  below): the higher of "the highest surface over the circle the bit
  cuts at depth `d`, less `d`" and "the bit dropped onto the floor
  surface `C − D`".
- *The male* is the same thing on the plug's face: the face is a
  heightmap model made from `C` through the one transform `W`, placed
  on a copy of the male board, cut by copies of the relief's own rough
  and finish bounded by the area, and the male carve is re-heighted on
  it.
- *The glue-up* is a program boundary inside the female board's
  programs: the `before` part, the male board, the `after` part. The
  after part's material model (safety pass, simulation, hold analysis)
  starts from the stock solid to the stock top over the plug's
  footprint.

## PureCutCNC sources

Cut direction: `src/components/cam/operationFields.ts` (`cutDirection`)
and `finishSurfaceParallel.ts`, both already ported (`surface/
parallel.rs`). PureCutCNC has no inlay; feature 4 has no PureCutCNC
source. The Inlay method is Corbin's Workshop's, as phase 3 records.

## What this does not change

- Any toolpath of an operation with the new fields at their defaults
  (`alternate_direction: false`, `surface: null`,
  `surface_models: []`): byte-equal programs, every golden and every
  committed program unchanged.
- The flat Inlay and V-Carve, the V-bit rules, S17 as it applies to a
  flat carve, `male_mirror`, `MaleBand`, `MaleBoard`.
- `FinishDirection` and the Parallel finish's linking (`Cut::link`):
  the lifting hint reads its output.

## Data model

### dc-project (format 34)

```rust
pub struct ProfileOp {
    // … after `direction`:
    /// Cut an open path's passes back and forth, the last in
    /// `direction` (format 34; capability 203). Closed outlines ignore
    /// it. `init`, *Add* and migration: false.
    pub alternate_direction: bool,
    // …
}

pub struct VCarveOp {
    // … after `start_plane_cleared_externally`:
    /// The models whose carved surface the carve's depths are measured
    /// from (format 34; capability 205). Empty: a flat carve, as
    /// before. With any, `start_depth_mm` must be 0.
    pub surface_models: Vec<InstanceId>,
    // …
}

pub struct InlayOp {
    // … after `safe_z_mm`, before `cut_out` (so a line of it can be
    // left out of a file without touching another's comma):
    /// On the model's surface (format 34; capabilities 205–213).
    /// `None` (init and migration): the flat Inlay.
    #[serde(deserialize_with = "Option::deserialize")]
    pub surface: Option<InlaySurface>,
}

#[serde(deny_unknown_fields)]
pub struct InlaySurface {
    /// The models the female follows; not empty.
    pub models: Vec<InstanceId>,
    /// The board left under the male's deepest floor, mm (default 6).
    #[serde(deserialize_with = "units_input::mm")]
    pub raise_mm: f64,
    /// How far past the band the plug's face is finished, mm; `None`
    /// is the male finish cutter's diameter.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub margin_mm: Option<f64>,
    /// The male's clean-up pass, mm below its floor; `None` is off.
    #[serde(deserialize_with = "units_input::opt_mm")]
    pub clean_up_mm: Option<f64>,
    /// Cut the flush-up after the glue-up (default true).
    pub flush_up: bool,
}
```

`v33_to_v34` (one step, shared with the contour heightmap) adds
`"alternate_direction": false` after every Profile's `direction`,
`"surface_models": []` after every V-Carve's
`start_plane_cleared_externally` and `"surface": null` after every
Inlay's `cut_out`, failing if any is already there, as the earlier
steps do. A version 33 file then saves with those three keys and the
version, and its programs are byte-equal. The version 34 fixtures
(`tests/fixtures/dcv/v34/`, written by this line and not yet released)
are rewritten with the keys; version 33 fixtures are untouched.

Validation (`dc-project`, `Problem`):

| Code | Tier | When |
| --- | --- | --- |
| `alternate_direction_unused` | warning | a Profile with `alternate_direction` and no open path among its targets (an empty target list is not warned) |
| `inlay_surface_models` | error | `surface.models` or `surface_models` empty, naming an unknown instance, or one that is not a model |
| `inlay_surface_start_depth` | error | a V-Carve with `surface_models` and `start_depth_mm` above 0 |
| `inlay_surface_twice` | error | a second enabled Inlay with a surface (F4-9) |
| `inlay_surface_raise` | error | `raise_mm` below 0, a `margin_mm` or `clean_up_mm` not above 0 |

The rest of 214 needs generation (the surface, the tools) and is a
`CamError` raised by the generator and reported by `check` as every
generation error is: `inlay_surface_off_model`,
`inlay_surface_too_steep`, `inlay_surface_not_carved`,
`inlay_male_board_too_thin`, `inlay_male_board_small`,
`inlay_floor_through`; warnings `inlay_surface_steep`,
`inlay_floor_stepped`, `inlay_glue_gap_small`, `inlay_seat_lift`,
`glue_up_nothing_after`.

### dc-cam

- `profile.rs`: the alternation (algorithm below), and
  `entries::PathEntry::along_reversed` for a ramp on a reversed pass.
- `carved/` (new module, `pub mod carved`): `CarvedSurface` (the grid
  `C`, its area, `T`, the leave), `Sigma` (the map for one tip), the
  slope rule, the off-model and carved-first checks, and
  `reheight(toolpath, &Sigma) -> Toolpath`. `vcarve.rs` and `inlay.rs`
  call it after `finish` and after each clearing run.
- `inlay.rs`: the male's face (`plug_face`), `W`, the board size, the
  male's surface runs, the clean-up run; `RunLabel::Surface(OperationId)`
  for a relief operation's run on the male board and in the flush-up.
- `surface/mod.rs`: `Surface::model_grid_over(area, cell)`, the
  existing `models_over` made public within the crate, so the carved
  grid is made over the design's area and not the finish's whole area.

### dc-gcode

- `estimate.rs`: `estimate_moves(&[Move]) -> Estimate`, the arithmetic
  of `estimate` over toolpath moves (feed moves timed by length and
  feed, arcs by their length, rapids measured); `estimate` and it share
  `arc_length` and `straight_length`.
- `material/surface.rs`: `Material::CarvedSurface` (S35), made from
  the project through `dc_cam::carved` as `Material::Surface` is made
  through `dc_cam::surface`. This widens the crate-boundary rule of
  `docs/rust-guidelines.md` from "`dc_cam::surface`" to
  "`dc_cam::surface` and `dc_cam::carved`", in the same file.
- `Material::Surface` with a **solid footprint** (S34): a region over
  which the material is the stock top whatever earlier programs cut.
- The after programs' header line, through `comment_text`.

### dc-job, dc-sim, dc-app, dreamcarve

- `dc-job::lifting` (slice 53), the glue-up split in `build` and
  program names (slice 57), Program Details and the setup sheet's
  operator step, `export --glue-up before|after`.
- `dc-sim`: an `Event::GlueUp { footprint, top_z_mm }` between setups
  that fills the footprint to the top; the plug's tint.
- `dc-app`: the hint row, the checkbox, the Inlay's surface group, the
  V-Carve toggle, the Glue-up divider (slice 58).

## Algorithms

### Alternate direction on a Profile (203, slice 54)

For each **open** path of a Profile with `alternate_direction` (any
side that cuts open paths: On line, Left, Right), with `n` passes:

1. The forward sense is today's (`open_runs_reversed`), which is the
   Direction. Pass `k` (0-based) runs forward when `n − 1 − k` is even,
   so the last pass is forward and, with an even `n`, the first runs
   back.
2. A backward pass cuts the path reversed (`Polyline::reversed`) with
   its tab layout reversed (`PathTabs::reversed_open`, already used by
   `last_pass.reverse`), so tabs stay where they are measured from the
   first vertex as drawn.
3. Every pass after the first starts where the one before ended, so
   the sequencer's stay-down rule plunges straight from there (the
   block's `descent_from_z_mm` is already the pass above's Z,
   `contour_block`). A ramp entry ramps along the pass's own path:
   `PathEntry::Along` is rebuilt for the reversed layout
   (`clear_from_start_mm` of the reversed spans), so the ramp stops
   short of the first tab in the sense the pass runs.
4. Closed paths, leads (never planned on open paths) and last passes
   (Inside and Outside only) are untouched. With the option off, no
   path is reversed and every block is the one built today.
5. Bottom side: the generator runs in the side's view, as Direction
   does; the mirrored program equals the top program of the mirrored
   drawing (S30), as for every Profile.

### The lifting hint (202, slice 53)

`dc_job::lifting::lift_time(toolpath, settings) -> Option<LiftTime>`:

1. A **lift** is a maximal run of moves that starts with a rapid, and
   ends with the feed moves straight down (no plan movement, Z falling)
   that follow its last rapid: the retract, the travel at safe Z, the
   rapid down and the descent at the plunge rate. A stay-down link is
   cutting and not a lift.
2. `lifting = estimate_moves(lift moves)`, `total =
   estimate_moves(all moves)`; each in seconds by
   `summary::estimated_s` with the user's `[estimate]` settings (rapids
   timed only with a rapid rate, as Program Details).
3. Shown when `lifting ≥ max(0.1 · total, 60 s)`, on a Parallel finish
   set to Conventional or Climb: *Lifting between passes: about 18 min
   of 29. Both ways links most passes.* Minutes rounded to the nearest
   whole minute (seconds under 2 minutes).

The app keeps every generated operation's runs (`generation.rs`); the
hint reads them, so nothing is generated twice.

### The carved surface `C` (205, 208, slice 55)

For a carve `op` (a V-Carve with `surface_models`, or an Inlay with a
`surface`) with models `M`, tool `τ`, depth `D`:

1. **The finish.** The last enabled Surface Finish before `op` in the
   list, on `op`'s face, whose targets include every model of `M`.
   None: `inlay_surface_not_carved`. Its `Surface::of_finish` is the
   surface; its `leave_mm` is the raise.
2. **The area.** `A` = the design's regions grown by the widest cut
   `w = max(r_τ(D), r_c)` (the V-bit's half width at `D`, and each
   clearing tool's radius), plus one fine cell. The design grown by
   `w` must be inside the union of `M`'s outlines: else
   `inlay_surface_off_model` at the first design vertex outside. It
   must be inside the finish's domain grown by the finish cutter's
   radius (every point the finish reached): else
   `inlay_surface_not_carved`.
3. **The grid.** `C` = the finish surface's `seen` heights (the higher
   of the models and the floor, never above the stock top) over `A`'s
   box grown by the largest tip radius, cell `FINE_CELL_MM`, plus the
   leave. One grid, built once per generation, read by both boards.

### The slope rule (206, 214, slice 55)

Over every cell of `A`, the slope `θ` is the steepest of the cell's
four central differences. The limit is `90° − α/2 − 5°` for a V-bit
(`α` the included angle) and `90° − β − 5°` for a tapered ball nose
(`β` its half angle). A cell over the limit is
`inlay_surface_too_steep { x_mm, y_mm, slope_deg, limit_deg }`, the
steepest cell; one over 45° and within the limit is the warning
`inlay_surface_steep` (the glue gap across it is under 0.71 of its
height). Sampled at the grid, the slope is exact to the grid's own
error; the 5° margin covers it.

### The map Σ (205–207, slice 55)

For a run cut with tip `τ` (`Tip::of(tool)`), the flat carve's start
plane `T` (the stock top), the flat depth `D`, and a move point
`(x, y, z)` with `z < T`, `d = T − z`:

```
H(p, r)   = drop_tip_mm(C, Tip::flat(r), p)          // highest C within r of p
wall(p,d) = H(p, r_τ(d)) − d                         // r_τ(d): half width at height d
floor(p)  = drop_tip_mm(C, τ, p) − D                 // τ resting on C − D
Σ(x,y,z)  = (x, y, max(wall(p,d), floor(p)))         // the V-bit
Σc(x,y,z) = (x, y, drop_tip_mm(C, τc, p) − d)        // a clearing pass at its d
```

*Why the walls stay in.* The flat carve puts a cutting point at flat
depth `d` exactly `r_τ(d)` from the outline (medial lines) or further
(floor rings). Its flank at radius `r_τ(d)` then stands at
`z' + d ≥ H`, at or above every height of `C` within that circle. A
point `q` outside the outline is at least `r_τ(d)` away, and the flank
rises over it at `1 / tan(α/2)` per millimetre while `C` rises at most
`tan θ`; so, while `θ < 90° − α/2`, the flank is above `C(q)` and the
cut's edge is on or inside the outline (S35). The 5° of the slope rule
is the margin. On a level surface `H = C = T`, `floor ≤ T − D ≤ wall`,
and `Σ` returns `z`: the identity, so **a carve on a level surface is
the flat carve byte for byte** (acceptance 237's last sentence).

*Why the floor is the floor.* `floor(p)` is the highest tip height at
which no part of `τ` is below `C − D`. The V-bit's floor rings stand at
least `r_τ(D)` inside the outline, so `wall(p, D) ≥ C(p) − D` and the
max never puts the tip below the floor; on a level floor both are
`T − D`. A clearing pass is a cylinder inside the flat floor's
footprint (the flat machinery keeps it off the V walls), so dropping
it onto `C − d` keeps every part of it at or above the floor and inside
the design.

**Moves.** `reheight` walks the toolpath:

- A rapid whose end is at or above the stock top is kept, and so is
  one the map leaves where it is (a level surface's carve is the flat
  carve). Any other rapid down below the stock top ends at the stock
  top, and a plunge-rate feed move goes on down to the mapped point.
  *As built in slice 56:* the draft let a rapid straight down in one
  column go to its mapped height; the export safety pass refused it on
  the male, where the earlier pass the flat rapid stopped above is
  re-heighted at its own points and need not stand under the column at
  that height. Since the map never raises a point (`H ≤ T`), a rapid
  the map leaves where it is stays above every earlier mapped pass.
- A point above the start plane (the male's surround between its face
  and its walls' start, `d < 0`) keeps its distance under the surface:
  `z' = H − below − d`, the width read at `d = 0`. *As built in slice
  56:* the draft clamped `d` at 0, which put every flat layer above the
  male's start plane at one height, a cut of `D − G` in one pass; the
  export safety pass caught it.
- A straight cut is split into steps of at most `FOLLOW_STEP_MM` in
  plan; each step's end is mapped. A step is then split again at its
  middle while the mapped middle is above the straight line between
  the mapped ends by more than 0.005 mm, to a 0.01 mm step: a straight
  line between mapped points never cuts deeper than the map asks by
  more than that (the S35 slack). The feed is kept; a step that falls
  faster than the plunge rate allows is fed at
  `surface::descent_feed_mm_min` (S26).
- An arc is kept when every mapped Z along it (at the flatten
  tolerance) equals its own Z within `EPS_MM`; otherwise it is
  flattened and cut as straight moves. So a level surface keeps arcs.
- A move above the stock top is kept.

**Clearing passes on a curve (207).** The flat clearing runs are
mapped by `Σc` with their own tip. In this build a clearing pass is an
end mill on a surface too (D-6). It warns `inlay_floor_stepped` with
the step height `h = s · tan θ_max` (its step-over `s`, the steepest
floor slope under the design) when `h > G/2`; a V-Carve has no glue gap
and gives no such warning.

**Why the V-bit needs no floor term.** Under the slope rule the drop of
the V-bit onto `C − D` never binds: a cell `q` at `s > w(d)` from `p`
is at most `tan θ · (s − w)` above the circle's highest cell, and the
flank rises `1 / tan(α/2) > tan θ` per millimetre, so `wall` is never
below `floor`. So `Σ` is the wall term alone, and S35 on the output
(below) is the check.

**Carved first (208).** Step 1 of `C`: no finish, or a finish that
does not cover `A`, is `inlay_surface_not_carved`.

**A V-Carve on the surface** is the same: its `surface_models` give
`M`, its `flat_depth_mm` is `D` (a V-Carve with no flat depth on a
surface has `D` = its deepest medial depth, and the floor term never
binds), `start_depth_mm` is 0.

### S35 on the written program (slice 55)

`Material::Carved` (`surface::Carved`: `dc_cam::carved::OnSurface`, its
`Limits` worked out once, the run's tip) made from the project through
`dc_cam::carved` (the same `C`, the design's
regions; on the male the plug's mirrored outline and its face). Every
cutting move of the carve's runs, sampled at `FOLLOW_STEP_MM` and its
ends, with the run's tool shape: for each grid cell within the tip's
radius and under its reach, `z_tip + τ.height(dist) ≥ C(cell) − 0.01`
outside the design and `≥ C(cell) − D − 0.01` inside (male: inside the
plug's outline, `F − (D − G)`, and above its floor). A cell under the
tool's flank is outside the design when its centre is; the outline
tolerance is half a cell. A fault is
`ExportError::OutsideCarve { op, line, x_mm, y_mm, z_mm, below_mm }`;
the generator holds its own runs to the same check and a fault there is
`CamError::CarveOffSurface`, a defect.
For a carve on a surface this replaces S17's cone check (which reads
a flat start plane) and S9's clearing-run rule; every other rule
(S1–S8, S10) is unchanged.

### The male (209, 210, slice 56)

**The area** `Am` = the male band's outer edge (`male_band`: the
design grown by `margin_mm`, or the drawn boundary), grown by the
surface margin `m` (`surface.margin_mm`, else the diameter of the last
relief finish's tool), on the female side (before `W`).

**One transform `W`.** `W = Move(c_board − c_mirrored) ∘ M`, where
`M = male_mirror(project, targets)` and `c_board` is the centre of the
male board, `c_mirrored` the centre of `M(Am)`'s box. `W` is computed
once per generation from the design and the board and is used for the
design, the band, the face and the cut-out: the male's whole project
is the female's taken through it, so moving the design and the models
together changes nothing on the male, and moving the design alone moves
the face with it.

*Departure, for the maintainer:* today a flat Inlay's male is mirrored
in place (the board shares the stock's bottom-left corner). On a
surface the male is also moved to the board's centre (209's "then the
move that centres the area on the male board"); the flat Inlay is not
changed.

**The plug's face** `F(W(p)) = K − C(p)` over `Am`, read on `C`'s own
cells: a heightmap model of `nx × ny` pixels, one per cell of `C`
over `Am`'s box, mirrored by reversing each row. `K` puts the face's
highest point at the board's top: `K = T_m + min_Am C`. The model is
placed with `z_top = T_m`, `z_bottom = T_m − (max C − min C)` and its
pixels are fractions of that range (16 bits: 0.00012 mm on an 8 mm
relief). The board needed is
`Raise + (D − G) + P + (max C − min C)` over `Am`; a set thickness
below it is `inlay_male_board_too_thin { needed_mm, board_mm }`.

**The board's size.** Unset width or height: `Am`'s box grown by the
cut-out tool's diameter (or the finish cutter's) and 5 mm a side,
rounded up to the millimetre. A set size smaller is
`inlay_male_board_small { needed_x_mm, needed_y_mm }`.

**The male's programs**, on the male project (`on_male_board` with
the face model, an area shape instance, and `W` applied):

1. Each enabled Surface Rough and Surface Finish before the Inlay that
   names a model of `M`, copied with its targets the face model and
   its boundary `Shapes { within: [area], keep_out: [] }`; generated by
   the surface generators unchanged, run label
   `RunLabel::Surface(op)`.
2. The male carve (flat, on the board's top plane), each run mapped by
   `Σ` with `C` replaced by `F − (D − G)` as the start surface: the
   walls start `D − G` below the face, flat `P` below that.
3. The clean-up pass, when set: the clearing runs again at floor
   `P + c` (their `d` increased by `c` before `Σc`), only where the
   plug stands above the female's surface and is flushed off.
4. The cut-out, from the floor's highest point along its path.

**As built (slice 56).**

- The male's project is `dc_cam::carved::male::male_of`: the project on
  the male board (`Project::on_male_board`, which for an Inlay on a
  surface sizes the board, `dc_project::surface_male`, and moves every
  instance by `W`'s move before the male's own mirror), without the
  relief's model instances (the face stands for them, and a model left
  there would be a neighbour the copies keep clear of), with the face
  (`plug-face`, a 16-bit heightmap), the area (`plug-area`) and the
  copies. The generator, the export safety pass (`emit`'s male project)
  and S35 all read it.
- The area is made on the male board from the male's own band edge
  grown by `m`, and taken back through `W⁻¹`: made on the stock, the
  offset's rounding moved with the design and the copies' passes
  changed by a move.
- Every carved surface's grid is on a lattice of `FINE_CELL_MM` from
  the origin (`dc_project::FACE_CELL_MM`), and `W`'s move is rounded so
  the lattice falls on itself: the face's pixel middles are the male's
  cell middles. The female's grid box is taken from `surface_male`'s
  arithmetic, not from the offset outline.
- S35 on the male keeps only the plug: below the face less `D − G`
  the tool may go anywhere round the plug's mirrored outline (the
  band's edge pass cuts the edge upright), down to the floor `P + c`.
- The clean-up pass is `RunLabel::CleanUp(tool)`, after the V-bit; the
  relief's copies are `RunLabel::Surface(op)` and are emitted and
  checked as those operations, the male project's copies.

### The fit (237)

Both boards read one `C`; the male's face is `C` mirrored cell for
cell, so the pocket floor `C − D` and the plug face `K − C` are the
same surface offset; the gap is `G` measured vertically. The panel's
glue-gap bound is `scallop(floor) + scallop(face) + 2 · FINE_CELL_MM ·
tan θ_max`; `G` under it warns `inlay_glue_gap_small`. The seat lift is
`Δ_f · tan(α/2) + Δ_m · tan(α/2)` with `Δ` the rise of `C` across the
widest circle; over half `D − G` warns `inlay_seat_lift`.

### The glue-up and the flush-up (211, 212, slice 57)

- **Split.** In `dc-job::build`, the female board's operations of an
  Inlay with a surface are split at it: `before` = up to and including
  the Inlay's female runs, `after` = every enabled operation after it.
  The setups are emitted in order: before (stock), male board, after
  (stock). No program holds moves from two setups (S34): emission is
  per setup, as per board today.
- **Flush-up.** With `flush_up`, the first after operations are the
  relief's roughs and finishes again (copies, as on the male), with
  boundary the plug's footprint `W⁻¹(band edge)` grown by the finish
  cutter's diameter, run label `RunLabel::FlushUp(op)`. The finish's
  passes lie on the original lines because a Parallel finish's lines
  are laid from its angle and the area box's origin; the flush-up keeps
  the original finish's area box (`Surface` gains the box of the
  original as its line origin).
- **Names.** After programs `<stem>-glued-<k>-T<n>.<ext>`, each with
  the header comment *Plug glued in, back sawn to the stock top*
  through `comment_text`.
- **The material after it (S34).** `Material::Surface` of an after
  program has `solid: Some((footprint, T))`: over the footprint the
  material top is the stock top whatever earlier programs cut, so a
  rapid below safe Z there, or a descent faster than the plunge rate
  into it, is refused as over uncut stock (S2, S26). The simulation
  plays the before setup, then the `GlueUp` event raising every cell
  of the footprint to `T` (tinted as the male board's wood), then the
  after setup.
- **The operator's step** is printed between the setups by Program
  Details, the setup sheet and the Export step.
- **Two-sided (F4-6).** The Inlay's face's programs are split; the
  glue-up falls inside that face's programs.

**As built (slice 57).**

- **The split is the emitter's.** `dc_gcode::glued_flags` reads it from
  the entries alone: on a side's stock, every entry after the last run
  of an enabled Inlay on the surface that is not its flush-up is after
  the glue-up. `Setup` gains `glued`; `written_by_setup` orders a side
  with a glue-up as before, that side's male board, after. A program
  never holds entries of both (`GlueUpMixed`), and a flush-up entry
  before its glue-up is refused (`FlushUpBeforeGlueUp`). `Program`
  gains `glued` and `setup_key()`, which every shell's setup heading
  and count read.
- **The stock after it** is `dc_cam::carved::flush::flush_of`: the
  project with the flush-up's areas as shapes and the relief's copies
  bounded by them, and the footprint (`male::footprint_of`: the male's
  band edge through `W⁻¹`). The emitter checks the after programs
  against it (D-4 widened again, recorded in `rust-guidelines.md`).
- **S34 on the text** (`safety::check_solid`, run before S2 so the
  refusal names it, `RapidIntoPlug`): no rapid passes over the
  footprint, the cutter's radius about its path, below the stock top
  and its entry clearance, but one S2 allows straight down onto a cut
  of its own operation in the program; a retract straight up is not
  one. A Drill's rapids are S15's; descents are S10's. The header line
  is checked as the side lines are (`GlueUpHeader`).
- **The flush-up's rough** is bounded by the finish's area grown by the
  widest rough cutter's diameter (`flush-rough-area`): bounded by the
  finish's area alone, the lens's 1/4 in rough had no room at any level
  and the 1/8 in ball would have cut the plug's whole back. Outside the
  footprint the rough cuts air above the finished relief (its axial
  leave). A rough with no room still writes nothing, as everywhere.
- **The finish's lines** are kept by `surface_finish_lines` and
  `generate_surface_finish_on`: the original finish's range across its
  passes, laid over the copy's smaller domain.
- **Simulation.** The plan holds the glue-up as a run (`RunLabel::GlueUp`)
  of `Motion::Fill` moves round the footprint, with the Inlay's own tool,
  which never cuts; `Heightfield::fill` raises the cells inside to the
  top, in `build` and in playback as the cursor enters the run. A
  footprint that cannot be made is `SimError::GlueUp`.
- **Measured on the lens** (`flush_up_surface_is_the_lens_within_bound`,
  0.1 mm cells): after the flush-up the plug's footprint is the lens as
  its own finish leaves it to 0.0038 mm (star, 84 344 cells) and
  0.0039 mm (circle, 88 540 cells), above and below.

## The window and the CLI (slice 58)

- Profile: *Alternate direction* checkbox in Strategy after Direction,
  `ruled` by "a target has an open path"; the Direction help on
  Profile reads *"… the last pass on open paths"* when it is on.
- Surface Finish: the hint line of slice 53 under Direction, a
  read-only text row ruled by Parallel and not *Both ways*.
- Surface Rough: a note under Direction: *Raster lines are cut back
  and forth whatever the Direction; it sets the walls' rings.*
- V-Carve: *On the model's surface*, a model picker list
  (`surface_models`).
- Inlay: the group *On the model's surface* (the models, Raise,
  Surface margin, Clean-up pass, Flush up) and three read-only lines.
- Operations list: a *Glue-up* divider after an Inlay on a surface.
- CLI: `export --glue-up before|after`; `check` reports the codes.

## Module layout

```
crates/dc-cam/src/carved.rs          the carved surface, Σ, slope, checks
crates/dc-cam/src/carved/tests.rs    slice 55 unit tests
crates/dc-cam/tests/carved_inlay.rs  acceptance 235–237 on the lens
crates/dc-job/src/lifting.rs         slice 53
crates/dc-gcode/src/material/surface.rs   S34 solid footprint, S35
```

## Test plan

The fixture (slice 55): `dc_geometry::mesh::shapes::hemisphere(30.0,
48, 12)` scaled to 8 mm high (the **lens**), its top at the stock top
of a 100 × 100 × 19 mm stock, a 1/4 in end mill Surface Rough and a
1/8 in ball nose Parallel Surface Finish naming it, and a five-point
star 30 mm across centred on it; a 30° V-bit, a 1/8 in tapered ball
nose. Built in `dc_cam::test_support::lens_inlay()`.

### Slice 52 (230)

`parallel_conventional_passes_all_run_plus_u`,
`parallel_climb_passes_all_run_minus_u`,
`parallel_both_ways_passes_alternate`,
`rough_raster_lines_run_both_ways_under_either_direction`,
`pocket_raster_lines_run_both_ways_under_either_direction`,
`waterline_and_scallop_refuse_both_ways`,
`open_path_profile_passes_all_start_at_one_end`; app:
`rough_direction_help_says_raster_alternates`,
`rough_direction_note_is_shown`.

### Slice 53 (231, 232)

`both_ways_on_the_dome_lifts_less_and_takes_less_time` (D-5),
`lift_time_equals_estimate_of_lift_moves`,
`lift_hint_absent_on_both_ways_waterline_scallop`,
`lift_hint_absent_when_lifting_is_small`,
`estimate_moves_equals_estimate_of_the_written_program`.

### Slice 54 (233, 234)

`alternate_profile_open_passes_alternate_last_in_direction` (On line,
Left, Right × 3 and 4 passes: no retract between passes, senses
alternate, last in Direction, depths and feeds unchanged),
`alternate_profile_tabs_stay_put`,
`alternate_profile_closed_outlines_unchanged`,
`alternate_profile_emitted_on_three_posts`,
`alternate_off_programs_byte_equal` (every committed program),
`alternate_bottom_side_mirrors_top`,
`v33_to_v34_adds_the_fields`, `alternate_direction_unused_warns`.

### Slice 55 (235)

`lens_female_floor_is_depth_below_surface` (200 sampled floor points,
the simulated stock `D` below `C` within 0.02 mm + scallop),
`lens_female_walls_meet_surface_inside_outline`,
`lens_female_outside_star_unchanged`,
`lens_female_no_cutter_location_gouges` (S35 on the toolpath),
`vcarve_on_surface_equals_female_move_for_move`,
`flat_surface_carve_is_the_flat_carve_byte_for_byte`,
`star_off_lens_is_off_model`, `tall_lens_is_too_steep_by_name`,
`inlay_before_finish_is_not_carved`,
`end_mill_clearing_warns_floor_stepped`,
`s35_refuses_a_move_under_the_surface_outside_the_star` (sabotage),
`lens_female_emitted_on_six_posts`.

### Slice 56 (236, 237)

`male_face_is_inverse_surface_through_w`, `male_outside_area_uncut`,
`clean_up_lowers_only_the_floor`, `male_board_size_computed`,
`male_board_too_thin_names_both_figures`,
`moving_star_and_lens_together_changes_no_male_byte`,
`moving_star_alone_moves_the_face`, `plug_seats_on_walls_with_gap_g`,
`male_emitted_on_six_posts`.

### Slice 57 (238)

`glue_up_splits_three_setups_in_order`, `after_programs_named_glued`,
`header_line_only_on_after_programs_six_posts`,
`operator_step_in_details_and_setup_sheet`,
`s34_refuses_rapid_under_top_over_footprint` (sabotage),
`flush_up_lies_on_original_finish_lines`,
`flush_up_surface_is_the_lens_within_bound`,
`flush_up_off_writes_none`, `simulation_plug_solid_after_stop`,
`two_sided_inlay_on_bottom_face`.

## Slices

| # | Slice | Files |
| --- | --- | --- |
| 52 | Direction pinned and said | `dc-cam/src/surface/tests.rs`, `dc-cam/src/pocket/…tests`, `dc-cam/src/profile/tests.rs`, `dc-app/strings/en.toml`, `dc-app/src/editor/fields.rs` |
| 53 | Lifting hint | `dc-gcode/src/estimate.rs`, `dc-job/src/lifting.rs`, `dc-app` hint row |
| 54 | Profile Alternate direction, format 34 step | `dc-project/src/model.rs`, `migrate.rs`, `validate.rs`, `dc-cam/src/profile.rs`, `profile/entries.rs`, `dc-app` row |
| 55 | Carve on a surface | `dc-project` (fields, validation), `dc-cam/src/carved.rs`, `vcarve.rs`, `inlay.rs`, `dc-gcode/src/material/surface.rs` |
| 56 | The male follows | `dc-cam/src/inlay.rs`, `carved.rs` |
| 57 | Glue-up and flush-up | `dc-job/src/build.rs`, `names.rs`, `setup_sheet.rs`, `dc-gcode`, `dc-sim` |
| 58 | Window and book | `dc-app`, `dreamcarve-app`, `docs/book/` |

## Open questions

| # | Question | Recommendation |
| --- | --- | --- |
| D-1 | The male on a surface is centred on its board by `W` (209), where the flat male is mirrored in place. | Centre it, as 209 says; the flat Inlay unchanged. |
| D-2 | The clearing passes on a curve are the flat passes' rings and raster dropped onto the floor (Σc), not a Parallel finish laid over the floor's region (207's wording). The rings keep the flat machinery's wall clearance and order; the drop gives the same floor. | Keep the dropped rings; a Parallel option later if the floor shows ring marks. |
| D-3 | The slope is sampled at the grid's cells; a design edge that just reaches a steep cell is refused. | Keep: the 5° margin is the slack. |
| D-5 | Acceptance 231's "fewer than a fifth of the passes lift" and "at least 40 % less" were reasoned from whole passes. Measured (slice 53) on `hemisphere(30.0, 48, 12)` standing on a 30 mm stock: the Parallel finish also breaks each pass where it climbs the dome's steep rim and lifts there whatever the direction (`Cut::link`), so Conventional lifts 341 times in 2,217 s and Both ways 254 times in 1,745 s, 21 % less. 201 says the link rule does not change. | Keep the rule; the test holds the measured shape (a quarter fewer lifts, 15 % less time). A link up a steep rim that follows the surface is a later change to `Cut::link`. |
| D-6 | Clearing passes on a curved floor are end mills in slice 55: the flat machinery's `checked_tools` refuses a ball nose or a tapered ball nose, and loosening it touches the flat Inlay. 207 and acceptance 235 name a tapered ball nose. | Allow both on a surface in a later slice, with the step-over as the scallop; the end mill never gouges (S35 checked) and warns its steps. |
| D-7 | Until slice 56 the male of an Inlay on a surface was refused (`surface_not_built`) once its board's thickness was set. | Lifted in slice 56. |
| D-4 | `dc-gcode` reads `dc_cam::carved` for S35, widening the crate-boundary rule by one module. | Accept, recorded in `rust-guidelines.md` in slice 55. |
