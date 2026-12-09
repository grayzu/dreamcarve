# Phase 7 addendum: Two-sided machining — Design Spec

**Status:** written 2026-12-06 against the phase 7 branch at
`a264c7ff` (format 33, unreleased); its main decisions agreed by the
maintainer the same day: a side is not a board (the code's name is
`Face`), one mirror applied once through a side view of the project,
the stock as two heightfields, format 33 kept, the never-loose check
from the project alone with the thresholds given here, and slices 23 to
36. "Open questions" says which of its questions are settled; the last
that was open, 7, the edge line of an upright wall, was settled by the
maintainer on 2026-12-07. A slice amends it in the commit that changes
what it describes.
**Functional spec:** `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30), accepted 2026-12-06.
**Augments:** `design.md`. Slice numbers continue from its 22.
**Decision records:** ADR-0003 gains a third amendment in the last slice
(a two-sided stock is two heightfields, one a face). ADR-0001 and
ADR-0002 are unchanged. No new ADR (open question 1).

## Overview

A two-sided project is one stock cut from two faces. Six ideas carry it.

- **One mirror, in `dc-project`.** Turning the stock over is a half turn
  about one of its centre lines. With the stock `W × H × T`
  (`Stock::width_mm`, `height_mm`, `thickness_mm`) in project space:

  | Flip | `Turn::point3` | Axis |
  | --- | --- | --- |
  | Left to right | `(x, y, z) → (W − x, y, T − z)` | the line `x = W/2, z = T/2`, parallel to Y |
  | Front to back | `(x, y, z) → (x, H − y, T − z)` | the line `y = H/2, z = T/2`, parallel to X |

  Each is a rotation in space (determinant +1: the part is the same
  part), a mirror in plan (determinant −1) and its own inverse. `Turn`
  (new) is the only place the two formulas are written.
- **A side view is an ordinary project.** `Project::on_side(Face)`
  (new) returns the project as the machine sees the stock with that face
  up: for the bottom, everything turned by `Turn`, and only that side's
  operations and tabs. The generators, the preview, the safety pass and
  the simulation are given a side view where they were given the
  project, as they are given `Project::on_male_board` for an Inlay's
  male. No generator learns which face is up. The surface code learns
  one thing, that the stock is cut from both faces, for the edge line.
- **A side is not a board.** A board (`Board`) is another piece of
  stock, simulated by itself. A side is the same stock from the other
  face: it has its own programs, as a board has, and shares one
  simulated solid, which a board does not. So `EmitOp`, `ToolRun` and
  `Program` gain a `Face` beside their `Board`, and the simulation of
  the stock gains a second heightfield where a male board gains a second
  plan.
- **The edge line, from one mesh.** Round a model each side cuts down to
  where the model is widest at its outline, less *Past the edge line*:
  from the highest and the lowest the mesh reaches there, that height
  where they are one, and where they are a band (an upright wall) the
  middle of the stock's thickness, held to the band (the band rule,
  open question 7, settled 2026-12-07). The numbers are read from the
  mesh a side view already holds, the middle is the one height the turn
  leaves where it is, and the turn maps one side's edge line onto the
  other's exactly, so the two sides meet without either knowing the
  other.
- **Tabs are a raised floor.** A model tab is a stretch of the outline
  with a thickness. Each side's surface has its floor raised over the
  tab's footprint to half the thickness above the edge line, by the code
  that raises it for a Profile's tab today.
- **Held, from the project.** `dc_cam::surface::holding` (new) walks
  each model's outline and asks every operation of both sides what it
  leaves beside it. A model with nothing left is an error in
  `dc_job::project_checks` and again in `dc_gcode::emit_programs`.

Data flow, cutting: `dc_job::build` → for each enabled operation,
`project.on_side(op.side())` → the existing generator → `EmitOp { side,
… }` → `dc_gcode::emit_programs`, which makes the side view again from
the project, writes each side's programs apart and checks them against
that view. Simulation: `dc_job::simulate::plan` → the stock's
`BoardPlan` with a `turn` → one `Heightfield` a face, each in its own
side's frame → `dc_sim::Solid` (new) for what is left between them.

## PureCutCNC sources

None. PureCutCNC has no two-sided machining (functional spec, "Where
this comes from"), so every module here is designed here and takes the
DreamCarve header. What it builds on that is ported stays ported:
`surface/kept.rs`, `surface/rough.rs`, the three finish strategies and
`dc_gcode::transform` are not changed in what they port.

## What this does not change

A project with one side is cut exactly as before. `Project::on_side`
is not called for it (`dc_job::build` borrows the project itself), the
new fields are absent from its file, `Rim::at` and every floor are as
they are, and its programs, their names and its `.dcv` are byte for
byte what the build at `a264c7ff` writes. Proved by: every golden case
and the 66 committed surface programs unchanged in `dc_job`
`tests/surface_programs.rs` and `tests/golden/`; `dreamcarve`
`tests/gui_equality.rs`; and, new, `dc_job` `tests/sides.rs`
`a_one_sided_project_writes_what_it_wrote` (each fixture under
`crates/dc-project/tests/fixtures/dcv/v33/` and each project of the
book loads, saves and exports to the bytes
committed before this sub-phase, on six post-processors and both
splits).

## Data model

### dc-geometry

```rust
impl Transform {
    /// The mirror about the horizontal line `y = y_mm`: `(x, y) → (x, 2·y_mm − y)`.
    /// As `mirror_x_about`: reverses winding, negates bulges.           (new)
    pub fn mirror_y_about(y_mm: f64) -> Self;
}

// dc_geometry::mesh::shapes (test-support; new shapes)
/// Two spherical caps on a common rim circle of radius `rim_mm` at
/// z = `under_mm`: the upper `over_mm` high, the lower `under_mm` deep.
pub fn lens(rim_mm: f64, over_mm: f64, under_mm: f64, segments: u32, rings: u32) -> TwoFaced;
/// DreamCarve's own spoon: a bowl and a handle, curved on both faces.
pub fn spoon(length_mm: f64, width_mm: f64, thickness_mm: f64, cells: u32) -> TwoFaced;
/// A shape with a closed form for each face.
pub struct TwoFaced { /* mesh: TriMesh */ }
impl TwoFaced {
    pub fn mesh(&self) -> &TriMesh;
    pub fn top_mm(&self, p: Point) -> Option<f64>;        // the highest point over p
    pub fn under_mm(&self, p: Point) -> Option<f64>;      // the lowest
    pub fn edge_mm(&self, p_on_outline: Point) -> f64;    // where the two meet
}
```

`ball` exists; a ball in a block is a `ball` placed in a stock, not a
shape. "The generated shapes" below says how `lens` and `spoon` are
made.

### dc-project (format 33)

```rust
// dc_project::side (new module)
/// A side of a two-sided project (CONTEXT.md: Side, Top Side, Bottom
/// Side). Named `Face` because `Side` is a Profile's.
#[serde(rename_all = "snake_case")]
pub enum Face { #[default] Top, Bottom }
impl Face { pub const fn as_str(self) -> &'static str;    // "top", "bottom": file names, `--side`
            pub const fn other(self) -> Face;
            pub const fn is_top(&self) -> bool; }

/// How the stock is turned over.
#[serde(rename_all = "snake_case")]
pub enum Flip { LeftToRight, FrontToBack }
impl Flip { pub const fn describe(self) -> &'static str; }  // "left to right": headers, messages

/// `"one"`, or `{ "two": { "flip": "left_to_right" } }`.
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Sides { #[default] One, Two { flip: Flip } }
impl Sides { pub const fn is_one(&self) -> bool; pub const fn is_two(self) -> bool;
             pub const fn flip(self) -> Option<Flip>; }

pub struct Stock {
    /* width_mm, height_mm, thickness_mm */
    /// Absent from the file when `One`.
    #[serde(default, skip_serializing_if = "Sides::is_one")]
    pub sides: Sides,
}

/// The half turn that takes project space to the bottom side's machine
/// space, and back: it is its own inverse.
pub struct Turn { /* flip, width_mm, height_mm, thickness_mm */ }
impl Turn {
    /// Errors: one side, no thickness, a stock with no size.
    pub fn of(project: &Project) -> Result<Turn, SideError>;
    pub fn of_stock(stock: &Stock) -> Result<Turn, SideError>;
    pub fn point(&self, p: Point) -> Point;               // the plan half
    pub fn point3(&self, p: Point3) -> Point3;            // the table in "Overview"
    pub fn z_mm(&self, z_mm: f64) -> f64;                 // T − z
    pub fn plan(&self) -> Transform;                      // [−1, 0, 0, 1, W, 0] | [1, 0, 0, −1, 0, H]
    pub fn affine3(&self) -> Affine3;                     // determinant +1
    pub fn polyline(&self, path: &Polyline) -> Result<Polyline, GeometryError>;
    pub fn flip(&self) -> Flip;
}

impl Project {
    /// The project turned over: every placed thing where `Turn` puts it,
    /// every operation's and Profile tab's `face` swapped. Applied twice
    /// it is the project again. Errors: one side, or no thickness.
    pub fn turned(&self) -> Result<Project, SideError>;
    /// The project as the machine sees it with `face` up: `self` for the
    /// top, `turned()` for the bottom, and in either only the operations
    /// and Profile tabs of that face, each on the view's top. Never saved.
    pub fn on_side(&self, face: Face) -> Result<Project, SideError>;
}
pub enum SideError { OneSided, NoThickness, StockSize }
```

*As built (slice 25), in `dc-project` `side/turn.rs`:*

- **`Turn::of` gives the reason**, a `SideError`, where the draft had
  `Option`: every caller reports why there is no bottom side, and
  `turned` and `on_side` pass it on. `StockSize` is a width, a height
  or a thickness that is not a finite length above 0: validation
  reports it, and the mirror does not make numbers from it.
- **The plan mirror is written as its six coefficients**, in `Turn`
  and nowhere else. Left to right they are
  `Transform::mirror_x_about(W/2)`'s, to the bit (a test holds them
  equal); `mirror_y_about` is not needed, and `dc-geometry` is not
  changed by this slice.
- **A view's operations are all on its top.** `turned` swaps every
  face, and `on_side` then keeps the top's for either face, so a
  generator, `cleared_start_plane` and a rest pass read a view as a
  one-sided project's operations, and never one of the other face. The
  view's stock keeps `Sides::Two`. `on_side(Top)` of a one-sided
  project is the project, field for field (held over every committed
  `.dcv`).
- **`Turn::polyline`** maps a path (vertex order kept, bulges
  negated); with `point`, `point3` and `dc_job::sides::to_project` it
  is the way back to project space, and each is its own inverse.
- **How exact twice is.** `turned().turned()` is the project exactly,
  but for the numbers that go through `W − (W − x)`: the translation
  of each instance's transform, its two heights, a bitmap's corner and
  the points inside operations. Each rounds twice by at most half a
  unit in the last place of a number under 12 000 mm, so they come
  back within 2 × 10⁻¹² mm; the tests hold 10⁻⁹. The linear part of a
  transform is exact (`−(−a)`), a model is exact (a flag, below), and
  a project of whole numbers is exact throughout.
- **A Profile tab's `height_mm` is above the bed with its own face
  up**, so it is not mapped: a bottom-side tab 2 mm high stands from
  the bottom view's Z 0, which is `T − 2` to `T` of project space.

Every operation struct gains, after `enabled`:

```rust
    /// The side it cuts from. Absent from the file when `Top`.
    #[serde(default, skip_serializing_if = "Face::is_top")]
    pub face: Face,
```

with `Operation::face()` and `Operation::with_face(self, Face) -> Self`
through `each_kind!`, so a new kind without the field does not compile.
`PlacedTab` gains the same field after `holds_slug`. Both surface
operations gain, after `boundary`:

```rust
    /// How far below the edge line the cut goes round the models, mm
    /// (functional 162). Negative stops short. Read with the boundary
    /// *To the model's edge* in a two-sided project only. Absent when 0.
    #[serde(default, deserialize_with = "units_input::mm", skip_serializing_if = "is_zero_mm")]
    pub past_edge_mm: f64,
```

with `Operation::past_edge_mm() -> Option<f64>`, `None` for the eight
kinds that have none.

*As built (slice 23), and why it departs from the first draft:*

- **The field is `face`, not `side`.** A Profile already has `side`,
  which side of its outline the cutter runs on, and a file may not hold
  two keys of one name. So the field, its key in the file and the
  accessors are `face` everywhere; the user's word stays Side
  (`CONTEXT.md`). Every later mention of a `side` field in this spec
  (`ToolRun`, `EmitOp`, `Program`, `PlannedRun`) is built as `face` too.
- **`with_face` consumes the operation** and returns it, where the
  draft had `set_side(&mut self)`: the engine hands back values and
  takes no `&mut` to a caller's data (`docs/rust-guidelines.md`,
  "Ownership and API shape").
- **0 is told exactly** (`f64::classify`), with no tolerance: any other
  value, however small, is written, so a file reads back as the project
  it was.
- **`Project::tab_ids()`** gives the ids of both lists of tabs, the one
  id space; the two places that number a new tab (`dc_cam::placed_tabs`,
  `dc_app::viewport::tabs`) read it.
- **A male board has one side** (`MaleBoard::stock`), whatever the stock
  has: it is never turned over ("Programs per side").

```rust
/// A tab on a model's outline in a two-sided project (functional 163):
/// a bridge of stock `thickness_mm` thick, centred on the edge line,
/// from the model to the stock standing round it. It belongs to the
/// model, not to a side: both sides' surface operations leave it.
pub struct ModelTab {
    pub id: TabId,                                        // one id space with PlacedTab
    pub instance: InstanceId,                             // an instance of a model
    pub profile: usize,                                   // into the definition's profiles
    pub x_mm: f64, pub y_mm: f64,                         // on the outline, definition space
    pub width_mm: f64,                                    // along the outline; takes a unit
    pub thickness_mm: f64,                                // takes a unit
}
pub const MODEL_TAB_WIDTH_MM: f64 = 10.0;                 // functional open question 6
pub const MODEL_TAB_THICKNESS_MM: f64 = 6.0;

pub struct Project {
    /* … tabs … */
    /// After `tabs`. Absent from the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_tabs: Vec<ModelTab>,
}

pub struct Model {
    /* id, name, source, shape */
    /// Which way up `local_mesh` and `local_heights` give it. Set by
    /// `Project::turned` alone; never read from or written to a file.
    #[serde(skip)]
    pub seen_from: Face,
}
```

- **A model tab is its own type.** It shares a `PlacedTab`'s place (an
  instance, a profile, a point in definition space, so it follows the
  instance as ADR-0005 has it) and the Tab tool. It differs in what
  reads it and how: a `PlacedTab` is read by a Profile, has a height
  above the stock bottom and a shape, is lifted over along the
  Profile's tool path, and belongs to the side its Profile cuts from; a
  `ModelTab` is read by surface operations of both sides, has a
  thickness about a line that is not level, and has no side. One type
  would make every reader of either skip the other's.
- **Its place is a point, as ADR-0005 decided, not a distance.** "By
  distance round the outline" (functional 170) is how an update moves
  it ("Linked models" below), not how it is stored.
- **`Model::seen_from` is the one hidden field.** `Model::local_mesh`
  and `local_heights` are the only readers of a model's geometry, and
  three crates place a model from them (`dc_cam::surface::boundary::
  target_of`, `dc_job::model::world_mesh`, `dc_app::sim::model_place`).
  Turning the model inside those two functions turns it for all three
  and for any written later; a flag on the instance would be right only
  where each placer remembered it. `Model::key` digests it, so nothing
  cached for one face is used for the other. With `Bottom`:
  `local_mesh` maps `z → h − z` last (`h` the model's height, so the
  lowest point is still 0; `TriMesh::map` reverses the winding), and
  `local_heights` gives 1 everywhere, a heightmap's flat underside.
  Slice 23 added the field alone, with a refusal
  (`ModelError::SeenFromBelowNotBuilt`); slice 25 turns the model and
  the refusal is gone. As built: `h − z` is exact, so the turned mesh
  stands on 0 and reaches `h` to the bit, and seen from above again it
  is the very mesh it was (nothing stored is rewritten). A heightmap
  from below has the picture's own pixel counts, every height 1, and
  its picture is not decoded. `key` digests `seen_from` only when it is
  `Bottom`, so a model seen from above has the key it had before sides
  existed. That step alone is a mirror of the model: `seen_from` is set
  by `turned` and by nothing else, in the same call that mirrors every
  instance.
- **What `turned` maps**, and nothing else: each instance's `transform`
  becomes `transform.then(turn.plan())`; an instance's `z_top_mm` and
  `z_bottom_mm` become `T − z_bottom_mm` and `T − z_top_mm`; every
  model's `seen_from` flips (every one, placed or not: a model is one
  thing for all its instances, and all of them are mirrored); a
  bitmap's `x_mm` or `y_mm` so
  its rectangle is the mirrored one; the project points inside
  operations (`StartAt::Near`, `PathPoint::Near`) by `Turn::point`;
  each `face` swaps. Not mapped, on purpose: the stock, `origin`
  (functional 157), `heights` with its park point (places of the
  machine, not of the stock), tools, definitions, both lists of tabs
  (definition space: they follow their instance), angles (below), an
  Inlay's `male_board`.
- **Check of the model.** A mesh point at local height `l` is at `z =
  z_bottom + s·l`. Turned: `z_bottom' + s·(h − l) = (T − z_top) + (z_top
  − z_bottom) − s·l = T − z`. In plan it is `turn.plan()` of where it
  was. The plan mirror and the `z` mirror each reverse the winding, so
  the placed mesh is wound as the file is: a rotation.

**Format.** These join format 33; `CURRENT_VERSION` stays 33 and there
is no migration step. Format 33 is unreleased: `git tag --contains` of
the commit that set it lists nothing, `main` writes 32, and
`"to_model_edge"` joined it the same way on 2026-12-06. Every new field
is absent at its default, so a 33 file written before this sub-phase
reads as one side and a one-sided project saves the bytes it saved
(functional 169). That departs from the guideline that a field is
written even when unset; the functional spec asks for it, and
`FeatureDefinition::model` is the precedent. `relief.dcv` is untouched;
a second fixture, `crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv` (a ball, four
model tabs, a rough and a finish a side, alignment holes), is added.
Its ball is the coarsest there is, six corners (an octahedron of radius
10 mm, `test_support::six_cornered_ball_buffers`): widest half way up
as a ball is, and made of whole numbers, so the file is the same bytes
on every system and `dc-project` needs no shape of `dc-geometry`'s
`test-support`. Checked when slice 23 was built: `git tag --contains`
of the commit that set 33 lists nothing and `origin/main` writes 32; and
every one of the 197 project files the repository commits, loaded and
saved by the build before this sub-phase and by this one, gives the
same bytes. If
`v0.7.0` is tagged before this lands, it becomes format 34 with a step
that changes nothing (open question 2).

**Validation**, new `Problem`s. Errors:

| Code | When |
| --- | --- |
| `bottom_side_in_one_sided` | One side, and an operation or a Profile tab on the bottom, a model tab, or a `past_edge_mm` that is not 0. One finding, which names the first in file order (the operations, then the tabs, then the model tabs) as a `TwoSidedOnly`; with one side the other checks of this table are not made, since each would say the same thing again. These are the file states the switch back to One is refused for (open question 3). |
| `two_sided_needs_thickness` | Two sides and no thickness (beside the existing error, so the Stock step can put it on Sides). |
| `model_outside_stock` | Two sides with a thickness, and an instance of a model with its top above the stock top or its bottom below 0, beyond `EPS_MM` (functional 158). Takes the place of the warnings `model_above_stock` and `model_below_stock`; its message says whether the model is taller than the stock or only out of place. |
| `past_edge_needs_model_edge` | `past_edge_mm` not 0 with a boundary other than *To the model's edge*. |
| `past_edge_out_of_range` | With the boundary *To the model's edge*: `past_edge_mm` above the tool's flute length where the tool records one (a tapered ball nose), above the thickness otherwise, or below `−thickness`, beyond `EPS_MM`. |
| `model_tab_not_on_model` | A model tab on an instance that does not exist or is not a model's, or a `profile` its definition has not (a `NotOnModel` says which). A missing instance is here and not `dangling_instance`, which names an operation and a model tab has none. |
| `model_tab_size` | `width_mm` or `thickness_mm` not above 0, or `thickness_mm` above the stock's. |
| `duplicate_tab_id` | A model tab with the id of another tab of either list. |
| `photo_on_bottom_side` | Two sides, and an enabled Photo V-Carve on the bottom side (open question 6). |

A model tab's point is not held to its outline: the tab stands at the
point of the outline nearest it ("Model tabs"), as a Profile's tab
does, so any point names a place on it.

`non_finite` covers the new numbers as every number.

### Until a side can be cut

Slice 23 holds the data, and nothing after it has the mirror. So that a
two-sided project is never cut as if it had one side, two typed
refusals stand until the slices named take them away. They refuse the
whole of a project with two sides, its top-side operations too: a top
program written now would lack its side's name and header (S28).

*As built (slice 26):* the 2.5D half of both refusals is gone, and what
stands in its place is in "Programs per side", "As built". The surface
half stands until slice 28: `CamError::SidesNotBuilt` from the two
surface generators (a view keeps its stock's two sides, so it holds in
a view too), and `ExportError::SidesNotBuilt` from the emitter for a
surface run of a two-sided project.

*As built (slice 28):* the surface half is gone too. A surface
generator cuts the view it is given, refuses an operation still on the
bottom as every generator does (`CamError::NotASideView`), and the
emitter writes a surface run of either side. One refusal is new, and
slice 29 takes it away: a surface operation of a two-sided project that
cuts round a model with tabs is refused by name
(`CamError::ModelTabsNotBuilt { op, instance }` from
`dc_cam::context::surface_from_above`; `ExportError::ModelTabsNotBuilt`
from the emitter, whatever its caller checked, which asks the project
itself and no generator: S17). Until the surface raises its floor
over a model's tab, the cut would take the tabs away with the stock
round them, and the file says they stand. The two `SidesNotBuilt`
variants are removed. **Nothing yet says a part is loose** (slice 30):
a two-sided model with no tab, cut to its edge line from both sides, is
written, and comes free.

*As built (slice 29):* `ModelTabsNotBuilt` is gone from both crates,
and the committed fixture exports. What a surface generator refuses of
a tab is a tab it cannot leave standing (`CamError::SurfaceModelTab`,
"Model tabs", "As built"). Still nothing says a part is loose.

- `dc_cam::CamError::SidesNotBuilt { op, face, slice }`, from
  `dc_cam::context::one_sided`, the first thing each of the eleven
  generator entries asks (`generate_profile`, `generate_pocket`,
  `generate_drill`, `generate_bore`, `generate_engrave`,
  `generate_vcarve`, `generate_inlay_board` and so `generate_inlay`,
  `generate_photo`: slice 26; `generate_surface_rough`,
  `generate_surface_finish`: slice 28): for a project whose stock has
  two sides, and for an operation on the bottom side. The draft put the
  refusal in `dc_job::build`; a generator's own entry is below every
  caller, the preview and the CLI's among them, and `build` reports it
  as an error finding on the operation as it reports any other.
- `dc_gcode::ExportError::SidesNotBuilt { op, bottom }`, from the safety
  pass on every written program (`safety::check_parsed`), whatever the
  caller checked: for a stock with two sides, and for a span of a
  bottom-side operation. Slice 26 replaces it with the setups and S28.
- `dc_project::ModelError::SeenFromBelowNotBuilt` ("Data model", above):
  taken away by slice 25, which turns the model.

### dc-cam

```rust
pub struct ToolRun { /* label, tool, toolpath, board */ pub side: Face }

// dc_cam::surface
impl Surface {
    /// The edge line beside the models at `p`: from the highest and the
    /// lowest the meshes reach at the nearest point of the outline, by
    /// the band rule (open question 7, as settled). `None` where
    /// `continued_at` has no rim.                                  (new)
    pub fn edge_at(&self, p: Point) -> Option<f64>;
    /// What this operation leaves beside the models at the point of the
    /// outline `at`, looking `outward` (a unit vector).            (new)
    pub fn left_beside(&self, at: Point, outward: Vec2) -> Beside;
}
pub enum Beside { OffStock, Stands, CutTo { z_mm: f64 } }

// dc_cam::surface::holding (new; held.rs grows into it)
/// How each model that operations of both sides cut round is held after
/// each of them, from the project alone (S29, S22).
pub fn holding(project: &Project) -> Result<Vec<Holding>, CamError>;
pub struct Holding {
    pub instance: InstanceId, pub name: String,
    pub perimeter_mm: f64,
    /// The stretches of the outline still joined to the stock after
    /// every operation, mm along it from its first vertex.
    pub held: Vec<(f64, f64)>,
    pub verdict: Held,
    /// The first operation, in cut order, after which nothing is held.
    pub freed_by: Option<OperationId>,
}
pub enum Held { AllRound, Places(usize), OnePlace, Loose }
pub const HOLD_LEAST_MM: f64 = 2.0;
pub const ONE_PLACE_SHARE: f64 = 0.25;
```

`FREE_SKIN_MM` (0.2) and `ASK_EVERY_MM` (0.5) are `held.rs`'s and
keep their values.

New `Warning`s: `part_on_one_tab { instance, instance_name }`
(functional 164), `model_tab_not_cut_round { tab, instance }` (no
enabled surface operation of either side reaches the tab: it holds
nothing because nothing is cut there), `side_order { rough, finish,
instance }` (functional 165), `no_alignment_holes` (a hint,
`Tier::Hint`, functional 159). New `CamError`: `PartLoose { op, name,
instance, instance_name }`, whose message is the functional spec's:
*this cut would leave `spoon` loose: add tabs round it, or leave a
skin*.

### dc-gcode

```rust
pub struct EmitOp { /* op, tool, toolpath, holes, label, board */ pub side: Face }
pub struct Program { /* … board */ pub side: Option<Face> }  // None: one side, or the male board
```

`EmitOp::op` is the operation as its side view has it. New
`ExportError`s: `MixedSides { program, first, other }` (S28),
`SideHeader { program, expected }` (S28: the written file's side line
is missing or names the other side), `PartLoose { op, instance }`
(S29), `SideView(SideError)`.

### dc-sim, dc-job, dc-app

```rust
// dc_sim::solid (new)
/// A stock cut from both faces: the top face's field in project space,
/// the bottom face's in the bottom side's own frame.
pub struct Solid<'a> { /* top: &Heightfield, bottom: &Heightfield, flip, thickness_mm */ }
pub const OPEN_MM: f64 = 0.01;
impl<'a> Solid<'a> {
    pub fn new(top: &'a Heightfield, bottom: &'a Heightfield, flip: SolidFlip) -> Result<Self, SimError>;
    /// The cell of the bottom field under cell (i, j) of the top.
    pub fn under(&self, i: u32, j: u32) -> Option<(u32, u32)>;
    /// The top and the underside of what is left at a cell, project Z;
    /// `None` where the faces meet (the web is under `OPEN_MM`).
    pub fn span_mm(&self, i: u32, j: u32) -> Option<(f64, f64)>;
    pub fn is_open(&self, i: u32, j: u32) -> bool;
    pub fn facts(&self) -> SolidFacts;
    /// The pieces of what is left, joined edge to edge, largest first:
    /// each as its cell count and box.
    pub fn pieces(&self) -> Vec<Piece>;
}
pub enum SolidFlip { LeftToRight, FrontToBack }           // dc-sim reads no project
pub struct SolidFacts { pub open_mm2: f64, pub removed_mm3: f64, pub thinnest_mm: f64 }

// dc_job::simulate
pub struct BoardPlan { /* … runs */
    /// The first run of the bottom side; `None` for a stock with one side
    /// and for the male board. Runs before it are the top's.
    pub turn: Option<usize> }
pub struct PlannedRun { /* … */ pub side: Face }
pub fn face_runs(board: &BoardPlan, face: Face) -> Vec<SimRun>;       // as each face's field is cut
pub fn design(project: &Project, board: &BoardPlan, generated: &[EmitOp], grid: Grid, face: Face) -> Design;

// dc_app
pub enum Command { /* … */
    SetSides(Sides),
    MoveOperationToSide { id: OperationId, side: Face },
    AddModelTab(ModelTab), UpdateModelTabs(Vec<ModelTab>),             // DeleteTabs takes either list's ids
    AddAlignmentHoles { diameter_mm: f64 } }
pub enum ModelEdit { /* … */ CentreInThickness { instance: InstanceId } }  // dc_job::model
pub enum View3 { /* Home, Top, Front, Right */ Bottom }
// dc_app::sides (new): App::face(), App::set_face(Face); session state, never saved
```

`SimPrefs` gains nothing. `dc_app::sim::job::Built` holds one field,
its checkpoints and its comparison for each face of the stock.

*As built (slice 31), and where it departs from the above:*

- **`Solid` takes the `Turn`, not a flip of its own.**
  `Solid::new(top, bottom, &dc_project::Turn)`: the cell under a cell
  is the one that holds `Turn::point` of its centre, so the simulation
  reads the one mirror (S30) and writes no formula. `dc-sim` already
  knew `dc-project` (a tool's shape); `SolidFlip` is not built. Fields
  on different grids or of different thicknesses, and a turn of a
  stock of another size, are `SimError::FacesDiffer`.
  `SimError::TwoSidesNotBuilt` is gone.
- **`Piece`** is a cell count and a `CellRect` on the top face's grid.
  `Solid` also gives its two fields, its turn, its grid and its
  thickness.
- **The field is `face`, and the faces are methods of the plan.**
  `PlannedRun::face`; `BoardPlan::turn` as drafted, `Some` for the
  stock of every two-sided project (the number of top runs, so
  `Some(n)` of `n` runs when the bottom cuts nothing).
  `BoardPlan::face_runs(face)` is the draft's `face_runs`;
  `planned_on(face)` is that side's planned runs, `faces()` the faces
  in cut order, `cut_on(face, runs_cut)` how many of a face's runs a
  stop part-way (`--until`) has cut, and `on_face(face)` the plan of
  one face: the board with that side's runs alone and no turn. A run's
  place in it is the number the face's field knows the run by, so the
  facts, the gouges and the report of a face read it as they read a
  one-sided board's plan, unchanged. `BoardPlan::sim_runs` is still
  every run; for a board with a turn they are of two frames and are
  not for one field.
- **`design` stays, and `design_on` takes the face.**
  `design(project, board, generated, grid)` is the top's (as
  `Scene::build` beside `build_on`), so nothing that calls it changes;
  `design_on(…, face)` is the draft's five-argument `design`.
- **A run's key says its side** when the side is the bottom, so the
  same moves moved to the other side are another cut; a top run's key
  is what it was before sides.
- **`simulate::bounds_turned(&Turn, Rect)`** takes a box of the
  bottom's frame (a `Place`'s bounds) to project space, and back.
- **`face_heightmap_png(field, face)`** is a face's picture; its
  `Comment` says `side=top` or `side=bottom`.
- **The window refused** (`dc_app::sim::job::execute`, for a plan
  with a turn) until slice 32 gave `Built` a field a face.

*As built (slice 32), in `dc-app` `sim/`:*

- **`Built` is the top face, with the bottom beside it.** Its fields
  are the top face's (a one-sided board's, as they were), and its
  `plan` is `BoardPlan::on_face(Top)`, so whatever read a one-sided
  simulation reads the top side of a two-sided one unchanged.
  `Built::bottom: Option<Bottom>` holds the bottom face the same way
  (its plan, runs, checkpoints, finished field, facts, design and
  comparison, in the bottom side's frame), the `Turn`, and the
  `SolidFacts`. Each face reuses the last build's by its own runs'
  keys. A run of the whole job is `Built::run(k)`: the top side's, then
  the bottom's.
- **One clock, in `Transport`.** `Transport::of_two(top, bottom)` is a
  `Playback` a side; `turn_s()` is the top's length. A seek to before
  the turn puts the bottom's playback back at its start (its uncut
  checkpoint, exactly) and seeks the top; one to the turn or after
  finishes the top and seeks the bottom at the time less the turn.
  Playing stops when the top's playback finishes and goes on with
  Play. A step of cutting moves is within the side the clock is in,
  so stepping stops at the turn too, and the next step crosses it.
- **`Underside`** (`sim/under.rs`) is the bottom face on the top
  face's cells, for the renderer: for each top cell, the height (as
  project Z), the run and the check's flag of the bottom cell under
  it, and the shading of that. The cell under a cell is
  `dc_sim::cell_under`, which is `Solid::under` made a function of the
  two grids and the `Turn`; it is asked once a cell and kept as a
  table, both ways, so the cells a playback changed are found without
  a formula.
- **`View3::Bottom(Flip)`** carries the flip, since the layout of the
  screen is the flip's.

## Algorithms

Everything is millimetres, Y-up, Z from the bed (ADR-0001). "Project
space" is the top side's; "the side's frame" is what the machine sees
with that side up. `M` is `Turn::point3`.

### The side view and what the mirror changes

`Project::on_side(Bottom)` is a project in which the stock lies on the
machine as it will: its `(0, 0, 0)` is the table's corner under the
stock, its Z 0 is the bed, its top face is the stock's old bottom. So:

- **Z is measured from the face that is up** without a rule: a depth
  is below the view's stock top, `OriginZ` is the view's top or bed, a
  floor is the view's `Z = 0`. S1–S27 are checked in the view and so
  hold for the face that is up (functional "Safety requirements").
- **Work zero** is `origin.xy.point_mm(&stock)` in both views, which
  `turned` leaves alone: the same point of the table (functional 157).
  A point `p` of project space is written `p − o` by the top's programs
  and `M(p) − o` by the bottom's. With `Centre`, `o = (W/2, H/2)`: left
  to right, `M(p) − o = (−(x − W/2), y − H/2)`, the top's with X
  negated. `Custom` is a point of the table and is not mirrored.
- **Handedness.** A plan mirror reverses, seen in project space: the
  winding of every outline, the sense of every arc, climb and
  conventional, left and right of an open path, and the sign of an
  angle. None of that is re-derived in a generator, because no
  generator works in project space: it works in the view, which is a
  right-handed Y-up project with the spindle turning as it always
  does. What makes the view right is that it is a real rotation of a
  real solid; what has to be right, and is tested, is `turned`:
  - *Outlines.* `Transform::apply_polyline` under a mirroring transform
    reverses the vertex order and negates every bulge, and
    `Contour::new` makes an outer counter-clockwise again. A mirrored
    instance is cut today (the Mirror command); the view adds no case.
  - *Climb and conventional, G2 and G3, lead-in sides* follow from the
    view's own winding, as on any project.
  - *Open paths.* A path's first vertex stays its first, so *Left* is
    the left of the path as the Bottom view draws it. Moved to the
    other side, an operation keeps its setting and so cuts the other
    physical side of the line; the preview shows it.
  - *Angles* (a raster's, a Parallel finish's, a Photo V-Carve's) are
    read in the view: 30° is 30° from the machine's +X on either side.
    The same number therefore lies mirrored in the wood on the other
    side.
  - *Points* inside an operation name a place on a shape and are
    mapped, so the place is kept.
  - *Tabs* are in definition space and are not touched; their instance
    carries them.
- **Back to project space**, for the 3D view only:
  `dc_job::sides::to_project(&Turn, &Toolpath) -> Toolpath` (new) maps
  every point by `M` and swaps `MoveKind::ArcCw` with `ArcCcw`. The 2D
  Viewport does not map anything back: on Bottom it draws the view.
  It is its own inverse, as `M` is, so it also takes a toolpath of
  project space to the bottom's frame; a point goes back by
  `Turn::point` or `point3` and a path by `Turn::polyline`.

**A worked example, for slice 26** (as built, slice 25; the same is in
`side/turn.rs`'s rustdoc, and `dc_project::side::tests::mirror` holds
each line). Stock 100 × 60 × 18 mm.

| | Left to right | Front to back |
| --- | --- | --- |
| `M(x, y, z)` | `(100 − x, y, 18 − z)` | `(x, 60 − y, 18 − z)` |
| The point (10, 20) on the top face, Z 18 | (90, 20) on the bed, Z 0 | (10, 40) on the bed, Z 0 |
| Written with zero at the centre (the top writes X−40 Y−10) | X40 Y−10 | X−40 Y10 |
| Written with zero bottom-left (the top writes X10 Y20) | X90 Y20 | X10 Y40 |
| The corner of the stock at the machine's bottom-left | the project's (100, 0) | the project's (0, 60) |
| A counter-clockwise outline, as placed in the view | clockwise, bulges negated; `Contour::new` reverses it | the same |
| The generator's outline, seen in project space | clockwise | clockwise |
| A climb Profile outside a part | clockwise round it in the view (part on the right), counter-clockwise in project space | the same |
| A G2 of the bottom program | a counter-clockwise arc in project space, centre at `M` | the same |
| A raster at 30° | lines at 150° in project space; a pass towards +X runs towards −X | lines at 150°; a pass towards +Y runs towards −Y |
| *Left* of an open path | the right of the path as project space draws it | the same |
| A placed tab, a model tab | the same place of the stock | the same |
| Tabs a request spaces along the travel, from one start | the other way round the outline in project space | the same |
| Text | reads mirrored on the bottom face | the same, and upside down in the view's frame |

Climb stays climb although the cut runs the other way round in
project space: seen from the top face, a cutter that comes from below
turns counter-clockwise. That is the whole reason no generator changes,
and it is why slice 26's tests compare a bottom operation with the top
operation of the mirrored drawing, not with rules restated.

**Where the view is made.** `dc_job::build::generate_on` (every
generator's caller), `dc_job::project_checks` (once a face, so
`order::check`, `placed_tabs::check` and `finish_outside_rough` read
only the operations of one face), `dc_gcode::emit_programs` (below),
`dc_job::simulate::design`, and `dc_app::scene::Scene::build` for the
Bottom view (as built, slice 27: through `dc_job::sides::view`, for
the side's tab crossings and its male board; "Visual design", "As
built"). Nothing else calls `on_side`.

### Programs per side (S28)

`emit_programs` groups the enabled entries by setup, in this order:
`(Top, Female)`, `(Bottom, Female)`, `(Top, Male)`. For each it makes
the setup's project itself, `project.on_side(side)` and then
`on_male_board` as `board_project` does today, and emits and checks
against that. It does not trust the caller's view.

- **Never mixed.** `emit` refuses entries of two sides as it refuses
  entries of two boards (`MixedSides`). Tool splitting
  (`ProgramSplit`) happens inside a setup, so no split can join sides.
- **The male board has no side.** An Inlay on the bottom side cuts its
  female in the bottom view and its male from that same view, on the
  male board, which is never turned over; `ToolRun::side` of a male run
  is `Top` and its program's `side` is `None` (open question 5).
- **Names** (`dc_job::names`). A two-sided project's programs are
  `<stem>-top-<k>-T<n>.<ext>` and `<stem>-bottom-<k>-T<n>.<ext>`, `<k>`
  from 1 within the side, however many there are. With an Inlay too:
  `-top-female-`, `-bottom-female-` and `-male-`.
- **The header.** After the last comment line of the post-processor's
  header (after the header, if it has none) the emitter writes two
  comment lines with the definition's `comment_prefix` and
  `comment_suffix`, through `comment_text` as every comment goes. They
  are the emitter's, not the definitions': no bundled definition
  changes or gains a version. Checked against the definitions' files:

  | Post-processor | Top | Bottom (left to right) |
  | --- | --- | --- |
  | `generic`, `grblhal`, `linuxcnc`, `mach3`, `uccnc` (`(` … `)`) | `( Side 1 of 2: top )` `( Stock as set up, top face up )` | `( Side 2 of 2: bottom )` `( Stock turned over left to right )` |
  | `grbl` (`;`) | `; Side 1 of 2: top` `; Stock as set up, top face up` | `; Side 2 of 2: bottom` `; Stock turned over left to right` |

  Front to back reads `front to back`. No line holds a parenthesis or a
  character outside ASCII. A one-sided project's header gains nothing.
- **The safety pass** reads the written text: the side line must be
  there and name the side of every span (`SideHeader`), and each span's
  material is made from the setup's project, so S23–S25 hold a bottom
  program to the model as it lies turned over.
- **`export --side top|bottom`** builds everything, checks everything
  (S29 included) and writes that side's files. `--board` composes with
  it. Program Details lists the top's programs, a row *Turn the stock
  over, left to right*, then the bottom's.

*As built (slice 26), and where it departs from the above:*

- **`face`, on the entry and on the program.** `EmitOp::face` is the
  side a run is cut from and `Program::face: Option<Face>` the side a
  program names (`None` with one side, and for a male board).
  `ToolRun` gains nothing: a generator is given a view and does not
  know of sides, so `dc_job::build` tags each run with the side of the
  view it made it in.
- **A setup is a side of a board** (`dc_gcode::Setup`), four in order:
  the stock from the top, the stock turned over, then the male board
  for the top side's Inlays and for the bottom side's.
  `dc_gcode::written_by_setup` is the one division of the runs into
  setups, and the emitter, the summary, the estimates and the names
  all read it. A male run carries its Inlay's side, so the emitter
  makes the male board's project from the view the male was generated
  in; its program still names no side and is still `-male-`. Male runs
  of Inlays on different sides are therefore not joined into one
  program, though they share a tool: each is checked against its own
  view. (The draft gave every male run `Top`, which cannot say which
  view a bottom-side Inlay's male was read from.)
- **The emitter holds each entry to its view.** In a two-sided project
  `EmitOp::op` must equal the operation as the side's view has it, to
  the last number (`ExportError::NotOnSide`): that is what says the
  toolpath was made in the view's frame. A program of two sides is
  `MixedSides { first, other }`; a bottom entry of a one-sided project
  is `SideView { face, reason }`; a Photo V-Carve entry on the bottom
  is `PhotoOnBottom`. The pass's own S28 check (`safety::check_side`)
  reads the written text for the two lines of `emit::side_lines`, once
  each, and for no line of the other side or the other flip
  (`SideHeader { expected }`); through an `N` word where the
  definition numbers its lines.
- **A 2.5D generator refuses an operation still on the bottom**
  (`CamError::NotASideView`): a view's operations are all on its top,
  so one that says bottom was taken from the project as drawn.
- **`dc_job::sides::view` and `views`** make the views: a one-sided
  project is borrowed as its own top view. `build` generates every
  top-side operation in list order, then every bottom-side one, and
  `project_checks` runs a side at a time on its view.
- **Across the faces (open question 15).** `cleared_start_plane`
  counts only floors of the operation's own side, in the project as in
  a view. A rest Pocket whose `rest_of` is on the other side is an
  error on the rest Pocket, raised in `dc_job` before its view is cut.
- **Names and the report.** `summary::by_setup` (an Inlay, or two
  sides) is what `by_board` was to the names, the report, the setup
  sheet and `check`; `by_board` still says whether there is a board to
  choose. A side's heading is *Top side, the stock as set up, W × H ×
  T:* or *Bottom side, the stock turned over left to right, …:*.
  Before the bottom side's heading the report, `check` and the setup
  sheet say `summary::turn_instruction`: *Turn the stock over, left to
  right, and put it back in the same place. Keep X and Y zero; set Z
  zero again.* (in the report a line of its own part,
  `report::Part::Turn`). The bottom side's first program is told to set Z zero
  and keep X and Y (`before_you_start`), where a board's first program
  sets all three. Each operation's line ends *, top side* or *, bottom
  side*.
- **`export --side`** is `dc_job::build_setup(…, face)`: everything
  generated, checked and emitted, then the other side's programs and
  runs left out, so the files are the bytes of the whole export.
- **Back to project space.** `dc_job::sides::in_project_space` maps
  the bottom side's runs by `to_project`, for the 3D view;
  `seen_from_the_top` maps them in plan and leaves each Z as cut, for
  the flat `--preview` picture, whose marks read descents and rises.
  `summary::project_extents` brings a bottom program's extents back by
  `Turn::point`. The app's scene still draws a bottom run in its own
  frame until slice 27 calls these.
- **The simulation refused two sides** (`SimError::TwoSidesNotBuilt`,
  from `simulate::plan`) until slice 31 gave the stock a field a
  face: a bottom run cut into the one field would be shown in the top
  face. Since slice 31 the plan has the turn and the CLI simulates
  both faces; the window refuses until slice 32.
- **A closed outline's start** (left by slice 25): an explicit start
  (`first_vertex`, `near`) is found from the vertex or point as
  placed, so it is the same place of the part from either side, and
  placed tabs, in definition space, are too. An automatic start
  follows the outline's first vertex after `Contour::new` has reversed
  the mirrored outline, so on the bottom it is at another corner, and
  tabs a request spaces from it stand elsewhere: as on any mirrored
  instance of a one-sided project. Held by
  `a_bottom_profiles_start_and_tabs_are_where_the_part_has_them`.
- **No generator changed.** Every kind passed the comparison with the
  hand-mirrored drawing as it was.

### The edge line, from both faces

`surface/rim.rs` stays the one definition. A stretch of the outline
holds today the highest the meshes reach over it (within `REACH_MM`,
widened as now). It gains the lowest, found the same way. Then:

- `Rim::at` and `Rim::highest_over` are unchanged: a one-sided
  project's rule and numbers.
- `Rim::edge_at(p)` (new) is `(highest + lowest) / 2` of the nearest
  stretch, and `Rim::edge_over(cell)` (new) the highest of that over
  the stretches `highest_over` already gathers.
- In a two-sided project (`Stock::sides` is `Two`, which a view keeps)
  with the boundary *To the model's edge*, `Surface::continued_at`
  outside the outline is `edge − past_edge_mm`, never below
  `floor_z_mm` and never above the stock top. Every reader has it from
  `Surface` as now (the grids, the sections, `floor_at`, the safety
  pass's `Material::Surface`).

**Why the sides meet.** Let `hi(s)` and `lo(s)` be what the top view
reads at the stretch at `s`. The bottom view holds the same mesh under
`M`, so it reads `T − lo(s)` and `T − hi(s)` there, and its edge is `T
− (hi + lo)/2`: the top's, turned. In project space the top cuts round
the model down to `e(s) − p_top` and the bottom up to `e(s) + p_bot`.
The web left is `−(p_top + p_bot)` thick: nothing at 0 and 0, an
overlap of 2 mm at 1 and 1, a band of 2 mm at −1 and −1 (acceptance
199). It does not depend on the facets: a rim read 0.05 mm high on a
faceted ball (worklog, 2026-12-06) is read 0.05 mm low from the other
face, and the mean is the equator.

**An upright edge.** A model with a wall at its outline (a slab) has
`hi` at the wall's top and `lo` at its foot. The edge line is then
`clamp(m, lo, hi)`, `m` the middle of the stock's thickness: the
middle itself where the wall crosses it, and the end of the wall
nearest it where the wall is wholly above or below it (the band rule,
the maintainer's decision of 2026-12-07; open question 7). Each side
cuts to that line at 0. That differs from a one-sided project, where
the rim is the top and nothing is cut round the model, and it is what
functional 162 asks: after both sides the stock is cut through. Seen
from the bottom view the band is `T − hi` to `T − lo` and the middle
is `T − m = m`, so that view's line is `T −` this one: the band rule
needs no second formula to meet itself.

**Past the edge line** is the user's number, positive to overlap. The
generator reads it through `Surface` and nowhere else. The model below
the edge line recedes from this side's view, so the cutter goes down
beside it along a wall, as *Around the model* does.

*As built (slice 28), in `dc-cam` `surface/rim.rs` and
`surface/mod.rs`:*

- **The rule.** `stops = clamp(edge − past_edge_mm, floor, stock top)`,
  with `edge = edge_of_band(highest, lowest)` of the nearest stretch
  and `floor` the operation's floor before what a rough leaves above
  it. `Surface::continued_at` and the grids (`beside_over`) have it
  from `Surface::stops_mm`; `Surface::edge_at` (public) is the line
  itself, without *Past the edge line*. Read only when the stock has
  two sides and the boundary is *To the model's edge*: `Rim::of` takes
  a flag, and without it reads no lowest, so a one-sided rim is the
  numbers it was.
- **The band, in one place.** `rim::edge_of_band(highest, lowest)` is
  the only place the band is turned into a line, with open question 7
  named in its rustdoc. Another answer is that function's body. (Built
  as the middle of the band; the band rule of 2026-12-07 replaced that
  body, below.)
- **Where two stretches are as near** (off a corner of the outline)
  `Rim::edge_at` is the middle of their edges, where `Rim::at` is the
  higher. The other side reads each stretch at `T −` this one's, so a
  higher of two would have each side stop short of the other by their
  difference; the middle is the same line from both. `Rim::edge_over`,
  for a cell, is still the highest near it: each side errs towards
  leaving stock, by the line's climb across a cell and a stretch.
- **A pass follows the edge line.** Parallel and Constant scallop
  break a pass where the floor under it changes by 10⁻⁹ mm
  (`FLOOR_CHANGE_MM`: a tab's side). The edge line is in `floor_at`,
  and it is never level to 10⁻⁹ from stretch to stretch, so a pass
  beside a model was left in pieces of one sample, which are not cut.
  `Surface::floor_step_at` is what a pass is broken at: `floor_at`
  with one side, as it was, and the floor without the edge line with
  two. (With one side a rim that is not level breaks a pass the same
  way today; left alone here, since a one-sided project is cut byte
  for byte as it was. For the maintainer.)
- ***Past the edge line* that is not a number** is refused where it is
  read (`CamError::SurfacePastEdge`): read as it stands it would be no
  stop at all. Its range is validation's (slice 23); any finite value
  is held between the floor and the stock top.
- **The other boundaries** read no edge line and no *Past the edge
  line*, with two sides as with one: *Around the model, down to its
  base*, *The whole stock* and *Inside shapes* cut to the operation's
  floor, the model's lowest point as that side sees it, from either
  face. None is refused. With them the two sides overlap by the
  model's whole height; what holds the part is slice 30's to say.
- **What was measured** (`surface::tests::sides`, ball nose 3.175 mm).
  The line is read within 0.0006 mm of the closed form on the lens,
  10⁻⁶ on the ball and 0.054 mm round the spoon's bowl (half the
  difference of the two faces' lean beside the outline); the two views
  agree within 10⁻⁹ everywhere. At 0 and 0 the lens, whose edge is not
  upright, is left a fin of 0.043 mm (the ridges between passes).
  Beside an upright edge a ball leaves a fillet of its tip's radius at
  most: 0.76 mm between the sides on the ball, 0.43 on the spoon, with
  a Waterline. With each side the tip's radius, the ridge and the
  reading past the line (1.62 mm; 1.82 on the spoon) nothing is left.
  A Parallel pass reaches the foot of an upright edge only where its
  centre is a radius out, the edge of where it may be, and on the ball
  leaves up to 1.5 mm whatever is past the line: a Waterline or the
  cleanup's walls finish an upright edge, as with one side.
- **A rough's levels are not moved to the edge line.** Its ring round
  a model stops at the last level above the line, up to a step-down
  short of it; the finish takes the rest.
- **Sanity on a view.** A rough's shadow, kept material and
  `surface_frees_model` read the view as any project: the last says
  what this side's own cut frees as the stock lies, and nothing of the
  two sides together.

*As built (the band rule, the maintainer's decision of 2026-12-07;
open question 7):*

- **The rule.** `edge = clamp(m, lo, hi)` of each stretch, `m` the
  middle of the stock's thickness: `rim::edge_of_band(highest, lowest,
  mid)` is still the one place it is made, written `mid.min(hi).max(lo)`
  (no panic on a band read upside down; a middle that is not a number
  is held to the band's top). `Rim::of` takes the middle in place of a
  flag, `None` for a one-sided rim, which reads no lowest and is the
  numbers it was. Where two stretches are as near, `Rim::edge_at` is
  still the middle of their edges.
- **Where "mid-stock" comes from.** `dc_project::Turn::mid_z_mm`, half
  the thickness: the height the half turn is made about, so the one
  height `Turn::z_mm` leaves where it is, to the bit (held by
  `the_middle_of_the_thickness_is_where_the_turn_leaves_it`).
  `Surface::build` asks it of the view it is given, only where an edge
  line is read (two sides, and *To the model's edge* or a model tab), so
  the top view and the bottom view take the same plane of the stock and
  no second formula is written. Internal Z is from the bed whatever the
  Z zero, so the zero changes nothing (held on the written programs of
  both zeros).
- **Every reader has it from there:** both surface operations and every
  strategy (`continued_at`, the grids' `beside_over`, `floor_at`), *Past
  the edge line*, a model tab's height (`e ± thickness/2` about the line
  read at the tab, so on a walled part a tab sits about mid-stock and is
  not cut short by the stock's faces), the never-loose check and the
  simulation's design (both through `Surface`). The window draws a tab
  in plan only, and reads no edge line. Centre in thickness read the
  band at its own middle until it was changed to the model's height
  ("Linked models and copies", below).
- **Measured** (`surface::tests::sides`, `tabs`, `held`; ball nose
  3.175 mm). On walls (`a_wall_is_cut_to_mid_stock_or_its_nearest_end_
  from_each_side`, `dc_job` `tests/sides/band.rs`): a cube from 3 to
  15 mm in 20 mm stock is cut round to 10 mm from both faces (9 mm
  before), one from 14 to 26 mm in 26 mm to its foot, 14 mm (20 before),
  a mesa whose wall is 4 to 9 mm in 20 mm to 9 mm (6.5 before); on the
  written programs of a block in 26 mm stock, both flips and both Z
  zeros, each side's deepest cut outside the outline is the rule's
  plane within the written rounding, the two views' lines agree within
  10⁻⁹ mm, and the deeper side cuts 13, 15 and 16 mm where it cut 16,
  19.5 and 20 mm. The faceted shapes have small bands at their facets,
  so their lines moved to the end of the band nearer the middle: the
  edge is read within 0.0021 mm of the closed form on the lens (0.0006
  before), 10⁻⁶ on the ball (its equator is its block's middle: no
  change) and 0.108 mm round the spoon's bowl (0.054 before); the tests'
  reading allowance is 0.0025 and 0.12 mm (0.002 and 0.08 before). The
  fin at 0 on the lens is 0.040 and 0.043 mm on the two flips (0.043
  on both), the ball's 0.76 and the
  spoon's 0.43 mm are unchanged; the tabs' thickness left is unchanged
  within 0.0011 mm (the spoon's thickest tab 5.014 of 5 where it was
  5.015); how far a cutter is under the tab body worked out from the
  closed form is 0.0098 mm on the spoon (0.0016) and 0.0021 on the lens
  (0.0006): the body is about the line as read, and that is the
  reading. No gouge moved.

### Model tabs

A model tab's **stretch** is the part of its profile within
`width_mm / 2` along the outline of its point's nearest point (as
`dc_cam::placed_tabs::along_outline_mm` finds it). Its **body**, in
plan, is every point outside the outline whose nearest point of the
outline is on the stretch: a strip that runs outward for as far as
anything is cut. In height it is `e_c ± thickness_mm / 2`, `e_c` the
edge line at the stretch's middle; held to the stock.

- **In a surface.** `boundary::tab_footprints` gains the model tabs of
  the operation's targets as `TabFootprint`s: the stretch, the kerf
  *outside*, a kerf width past the operation's own reach (the domain's
  box), `top_z_mm = min(T, e_c + thickness_mm / 2)` in the view. The
  bottom view computes `T − e_c + thickness/2`, which is `e_c −
  thickness/2` in project space: one body, exactly `thickness_mm`
  thick, seen from each face.
- **How each strategy leaves it** is how it leaves a Profile's tab
  today, since it is the same `TabFootprint`: `floor_at` rises to the
  top over the footprint grown by the cutter's radius; Parallel splits
  a pass where the floor changes and rides over; Waterline's and
  Constant scallop's points are held to `floor_at`; a rough keeps its
  cutter's edge out of `TabFootprint::column` at every level below the
  top; a cleanup's terraces have the tabs in what they keep above.
  The safety pass's S23 (`z ≥ floor_at(p)`) then refuses a written
  move into a tab from either side: S29's second half.
- **A ball leaves a fillet** at a tab's sides; the body above is the
  least that stands.
- **Other operations.** A Profile, a Pocket or anything else that
  crosses a model tab does not know it. `holding` counts what they cut
  (below), so a Profile through a tab frees the part and is refused;
  it is not lifted over.

*As built (slice 29), in `dc-cam` `surface/boundary/model_tab.rs`, and
where it departs from the above:*

- **The body is a straight bar, not the strip of nearest points.**
  With `a` and `b` the points of the outline half the width before and
  after the tab's middle `m` (along the outline, which
  `Contour::new` has made counter-clockwise), `c = (a + b) / 2` and
  `u` the unit normal of `b − a` on its right, the outside:

  ```
  plan:    { p : |(p − c) × u| ≤ width / 2,  (p − c) · u ≥ −back,
                 p outside the targets' outline }
  height:  e ± thickness / 2, never above the stock top
  ```

  `back` is how far behind the chord the stretch reaches (0 on an
  outline that bends outward). It runs outward to the far side of
  everything the operation's cutter can be over and a cutter's
  diameter more. Why not the draft's strip: where the outline bends
  inward the points whose nearest point is on the stretch narrow as
  they go out, so that tab is thinner than asked where it meets the
  stock; and "within a radius of the strip" was told by distance along
  the outline (`KerfStrip::abreast`, right for a Profile's narrow
  kerf), which lets a cutter nearer the strip's side than its radius
  there. A bar is the width asked for all the way out, its distance
  from a point is exact, and it is functional open question 6's
  "rectangular bridge". Where the outline bends outward the bar is
  narrower than the draft's fan, and never narrower than asked.
- **`e` errs towards stock.** It is the highest the edge line is at
  `m` and a stretch of the rim (0.25 mm) either side of it, read a
  hundredth of a millimetre outside the outline. The other view takes
  the highest of `T −` the same readings, so between the two views the
  body is `thickness` plus what the line climbs across half a
  millimetre, never less. Measured: the stock left is the thickness
  within 0.001 mm at its thinnest on the lens, the ball and three of
  the spoon's tabs, and 0.04 mm more at the spoon's neck, where the
  line climbs.
- **The edge line is read for a tab whatever the boundary.** *Around
  the model*, *The whole stock* and *Inside shapes* read no edge line
  for their own cut, and cut far below it from both sides: a `Rim` is
  made for the tabs alone, and the tabs stand at the same heights.
- **One `TabFootprint`, two plans** (`Plan::Kerf`, a Profile's tab,
  unchanged; `Plan::Bridge`). `floor_at`, the grids, `floor_step_at`
  and a rough's `column` read either, so no strategy changed. The
  floor is raised to the tab's top within the cutter's radius of the
  bar (exactly, or wider: a point inside the outline counts only
  within that of the outline), so a cutter whose tip is under the top
  has no part over the body: S23 at the tip is S29's second half for
  the whole cutter, whatever its shape.
- **What is left** (`surface::tests::tabs`, two heightfields cut with
  the cutters' shapes). Thickness, over the whole body: 4.000 to 4.027
  of 4 on the lens (Parallel), 6.000 to 6.061 of 6 on the ball
  (Waterline; 6.000 after the rough alone), 5.000 to 5.056 of 5 on the
  spoon. Width at that thickness: the width and a cutter's diameter,
  within the cells measured in and less where a line across the bar
  leaves the ring (8.0 to 8.4 of 5, 8.25 to 9.4 of 6, 8.75 to 11.1 of
  8, ball nose 3.175 mm): the cutter comes no nearer the bar's sides
  than its radius. One of the spoon's tabs is at its neck, where the
  outline bends inward most: its whole body stands, and no line across
  it is clear of the model to measure more. Away from the tabs the web
  is what slice 28 measured (0.043 mm on the lens, 0.75 on the ball,
  0.43 on the spoon).
- **A tab that cannot stand stops its operations**
  (`CamError::SurfaceModelTab { op, tab, instance, problem }`): a width
  or a thickness that is no size, or a thickness above the stock's
  (validation's `model_tab_size` first); a profile that is not there or
  is no closed outline (`model_tab_not_on_model` first); a tab as wide
  as its whole outline, which has no chord (a skin is a negative *Past
  the edge line*); and a tab where no edge line can be read, which is
  any tab on a heightmap. The last two are not validation's yet. A tab
  is never passed over: the file says it holds the part.
- **One side reads no model tab**, as the data model has it: the
  footprints are made only when the stock has two sides, and a
  one-sided project is cut to the byte as it was.
- **Left for later.** A bar does not stop at another part of the same
  model it meets on its way out (a tab inside the bend of a C): it
  goes on beyond it, and stock is left there too. The safety pass's
  message for a move into a tab is `BelowSurfaceFloor`'s, which does
  not say "tab".

*As fixed after the 7.7 exit audit (S29, two models side by side in
one operation):*

- **A bar ends at the first other model it meets** (`model_tab::meets_mm`):
  the bar's rectangle, run out as above, is cut short where it first
  touches the outline of any model of the project but the tab's own
  (named by the operation or not, so every operation of either side
  has the same bar), the neighbour's arcs read as chords within a
  thousandth and the bar a thousandth shorter still. It was cut short
  by nothing, so a tab aimed at a neighbour ran through it and on to
  the uncut stock beyond, and `holding` counted that far end as
  holding the neighbour. Another arm of the tab's own model still does
  not end it (above).
- **A by-area rough keeps every target's tabs.** With several targets
  cut by area, each is its own part with its own surface
  (`rough::parts_of`), and a part's surface read only its own target's
  tabs: the ring round the second model cleared the first model's bar
  where it crossed it, and since the safety pass holds a rough to the
  same level areas (`surface_rough_areas`), it let those moves through.
  In a stock cut from two sides each part now keeps the tabs of the
  whole operation's surface (`level_areas`, the generator's, the
  safety pass's and the cleanup's one function), which is the surface
  `holding` reads. One side is cut as it was.
- **Found by** `dc-job` `tests/sides/held.rs`
  `a_tab_aimed_at_a_neighbour_holds_neither_and_stands` (two
  six-cornered balls in one operation, the first's tab square at the
  second: before, `holding` said the second was held in one place, the
  top rough crossed the bar four times and the simulated stock had the
  second ball on its own) and
  `side_by_side_models_are_written_only_when_each_is_held` (three
  posts); guarded by `holding_and_the_simulated_stock_agree`, whose
  layouts of two or three balls with tabs anywhere hold every model
  `holding` calls held to the simulated stock. `dc_cam`'s
  `a_tab_between_two_models_holds_neither` had counted that far end as
  a third place holding the neighbour; it now has two, its own tabs.

### The part is never left loose (S29)

`dc_cam::surface::holding(project)`, for a two-sided project. For each
visible or hidden instance of a model that at least one enabled
operation of *each* side cuts round:

1. **Who cuts round it.** A Surface Rough or Finish that names it; a
   Profile whose targets include it; a Pocket whose targets include it
   (it is an island). In cut order: the top's in list order, then the
   bottom's.
2. **Where it is asked.** Along the outer ring of its outline, every
   `ASK_EVERY_MM` (0.5 mm) or less, at `s`, with the outward normal
   there. A point in a notch narrower than the cutter is not asked, as
   `held.rs` has it.
3. **What an operation leaves at `s`,** in its own view, as project Z:
   - a surface operation: `Surface::left_beside` (the body of
     `cut_free`'s loop, made one function): `OffStock` when the point
     the cutter's centre runs at is off the stock; `Stands` where the
     cutter may not be (`domain_holds` fails); else `CutTo` the lowest
     the tip may be there, `floor_at` with a rough's leave. A model
     tab's raised floor is in `floor_at`.
   - a Profile: `T − cut depth` (`cut_depth_mm`, so a through cut is
     below 0), or a Profile tab's `height_mm` where one of its side's
     tabs spans `s`.
   - a Pocket: `T − cut depth`.
   A bottom operation's height `z'` in its view is `T − z'` in project
   space.
4. **The web at `s` after operation `k`** is `w_k(s) = top_k(s) −
   bottom_k(s)`: `top` the lowest any top-side operation up to `k` cuts
   to at `s` (`T` if none does), `bottom` the highest any bottom-side
   one cuts up to (0 if none). Taking the lowest and the highest over
   operations whose cutters run at different distances from the
   outline can only make the web thinner than it is.
5. **Held at `s`** when `w_k(s) ≥ FREE_SKIN_MM` (0.2 mm), no operation
   answered `OffStock`, and the web has somewhere to go: the point
   `ASK_EVERY_MM` beyond the farthest any of the operations reaches
   along the normal is on the stock. An operation whose boundary is
   *The whole stock* reaches to the stock's edge, so beside it a tab
   holds nothing; with *Inside shapes* the reach is found by stepping
   out to the shapes' edge.
6. **Stretches.** Runs of held points, joined round the outline's
   start, each at least `HOLD_LEAST_MM` (2 mm) long. Shorter runs hold
   nothing.
7. **The verdict after the last operation:** `AllRound` when every
   point is held (a skin); `Loose` with no stretch; `OnePlace` with one
   stretch shorter than `ONE_PLACE_SHARE` (a quarter) of the perimeter;
   `Places(n)` otherwise. `freed_by` is the first `k` after which there
   is no stretch.

`Loose` is `CamError::PartLoose` on `freed_by`: `dc_job::project_checks`
raises it as an error finding on that operation, so nothing is written
for either side, with or without `--side`; `emit_programs` calls
`holding` itself and refuses with `ExportError::PartLoose`, whatever
its caller checked. `OnePlace` is the warning `part_on_one_tab`. A tab
and a second tab are told apart by nothing but stretches: two tabs
nearer than 2 mm are one place.

A model only the top side cuts round is not this check's: it is
`surface_frees_model`, a warning, as today. What the check does not
see is in open question 8.

*As built (slice 30), in `dc-cam` `surface/held.rs`, and where it
departs from the above:*

- **Every operation, whatever it names** (open question 8, as the
  coordinator asked on 2026-12-07). Step 1 is replaced: every enabled
  operation of both sides is cut in, in cut order, and every model of
  the project is asked once both sides have an enabled operation (a
  model nothing cuts round is held by the stock round it). Step 3 is
  widened: an operation other than a surface one is what it may sweep,
  in project space, from its targets' placed paths and its tool, with
  no generator read:
  - a Profile: everything within its tool's diameter of its targets'
    outlines, either side, and a lead's `2 × radius + overcut` more, to
    its depth; where one of its own side's placed tabs it rises over
    (`placed_tabs::crossed_by`) spans the whole cell, the tab's top (a
    smooth tab's ramp). A tab request with no placed tab is not
    counted.
  - a Pocket and a Bore: the inside of their closed targets (even-odd,
    so an island is left), to their depth.
  - a Drill: its tool's disc at the middle of each target, to its
    depth.
  - an Engrave: its tool's radius either side of its paths, to its
    depth.
  - a V-Carve, an Inlay's female cut (its targets and boundary, a
    tool's diameter and its margin beyond) and a Photo V-Carve (its
    picture's rectangle, the whole stock if the picture is missing):
    through the stock. How deep a V-bit goes is not read.
  - a surface operation as step 3 has it, asked as below.
- **A grid of cells, not one point per operation.** The stock is cut
  into cells of 0.5 mm seen from above (larger past 16 million cells),
  each keeping one span: from the highest any bottom side operation
  cuts it up to, to the lowest any top side one cuts it down to. A
  surface operation leaves a cell at the lowest of its middle and four
  corners (a corner over a model, in the project's outlines or the
  operation's own, is the part and is not asked): nothing where none
  of its cutter can be over them (its radius and 0.05 mm from where
  its centre may be; a rough 0.5 mm past its domain); a tab's top
  where they are in a tab's own material (`TabFootprint::stands_at`);
  else the floor, or `continued_at` with what a rough leaves above. A
  swept footprint is grown by half a cell's diagonal and a Profile's
  tab shrunk by it. A cell whose middle is in a model's outline, or
  within 0.05 mm of it, is the part, never stock. One point per
  operation, as step 5 has it, counted a Profile's tab at one face as
  a hold although the other side's surfaces cut the stock away beyond
  the kerf.
- **Held at a point after operation `k`** (steps 4 and 5 replaced)
  when the cell of standing stock beside it, the first outward whose
  middle is no model's, is joined to the **remainder**: the cells on
  the stock's outer border that no operation so far may cut, which the
  stock is held by (the clamps, or the board under it). Joined is a
  flood across the sides of cells, through cells in no model, each
  keeping `FREE_SKIN_MM` of web and sharing that much height with the
  one before. So a model is held only through stock that is itself
  held: a web or a model tab that reaches only an island cut free by a
  Profile round a drawn outline holds nothing. A cell any operation
  may touch is no remainder, so a cut of *The whole stock* leaves none
  (step 5's "beside it a tab holds nothing").
- **`freed_by` is the first operation in cut order after which no
  stretch is left**, so the part is held after every operation, not
  only at the end. Material only goes, so a part held after the last
  operation is held after each before it; the check asks nothing of
  the order beyond the cut order itself (the top's operations in list
  order, then the bottom's), and the order only says which operation
  is named. A rough that leaves 0.2 mm or more above the edge line
  leaves a skin that thick, so then the bottom's *finish* is named,
  not its rough (acceptance 201 says the rough, which is true when the
  rough cuts past the line).
- **Stretches** shorter than `HOLD_LEAST_MM` hold nothing; held
  stretches nearer each other than `HOLD_LEAST_MM` are one place
  (two tabs side by side are one), joined round the outline's start.
  `OnePlace` is one place shorter than `ONE_PLACE_SHARE` of the
  perimeter. A model in several pieces is as its worst piece.
- **A Profile's tabs and surfacing from both sides.** A placed tab
  stands at the face its Profile cuts towards; the other side's
  surfaces do not know it and cut the stock round the model to their
  edge line. So after surfacing both sides to the edge line (*Past the
  edge line* 0 or more) a Profile's tabs hold nothing: the ring the
  surfaces cut through is wider than the Profile's kerf, and only a
  model's own tabs, which both sides leave, cross it. Where the
  surfaces leave a skin, a through Profile cuts it away but at its
  tabs, and a tab holds where it reaches at least `FREE_SKIN_MM` into
  the skin (from the bottom on the ball, 26 mm thick with its edge
  line at 13 mm and a skin from 12 to 14 mm: a tab 14 mm high holds,
  3 or 12.1 mm does not). A Profile cut round a model the surfaces do
  not come beside counts with its own tabs as on one side.
- **Fins and fillets** at the edge line (slice 28: 0.04–0.76 mm) are
  never counted: only what no tip may cut is. The simulated stock
  shows the ball joined by its fillet with both sides at the line, and
  `holding` says loose (`a_fin_at_the_edge_line_holds_nothing`).
- **Several models:** each is asked, and has its own error. A model
  tab whose bar runs to another model holds neither: no model is stock
  to pass through, and the bar ends there (slice 29's bar, as fixed
  after the exit audit), so it never holds the other model from the
  stock beyond it.
- **A model with a hole** is asked round its outer edge only (outlines
  are filled, `model_outline`): what is cut in the hole is cut inside
  the part. A model tab on the hole's edge cannot be read
  (`SurfaceModelTab`), which stops export.
- **Where it runs.** `dc_job::project_checks` (so `check`, the
  window's Warnings panel, `build`, `build_setup` with or without a
  side, `build_board` and `finish`): `PartLoose` as an error finding
  on `freed_by`, `part_on_one_tab` and `side_order` as warnings, and an
  `Err` from `holding` as an error finding (a part not known to be held
  is not cut). `finish` emits nothing when the checks have an error
  (before this slice they had none). `dc_gcode::emit_programs` and
  `emit_with` (so `emit`) call `holding` on the project they are given,
  first: `ExportError::PartLoose { op, instance }`, or `HoldUnknown {
  reason }` when it cannot be worked out. Those two are the only
  functions that make a `Program`. A one-sided project is asked
  nothing in either place.
- **Not seen:** parts that are 2D shapes and no model, whichever
  sides cut them (out of scope; the coordinator's note of 2026-12-07);
  a slug in a model's hole; how deep a V-bit goes (taken through); a
  tab's strength beyond 0.2 mm of web and 2 mm of the model's outline;
  a caller that hands the emitter a side's view as the project (no
  caller does: each passes the project).

### Alignment holes

`dc_job::sides::alignment_holes(project, diameter_mm) -> Result<Holes,
JobError>` (new), for `Command::AddAlignmentHoles`. With `d` the
diameter and `c = max(d, 6 mm)` the clearance:

1. **Free.** The stock's rectangle inset by `d/2 + c`, less every
   model's and every closed shape's outline grown by `d/2 + c`
   (construction geometry left out).
2. **Free both ways.** `F = Free ∩ Turn::plan(Free)`: a hole in `F` has
   its mirror image in `F`.
3. **Two pairs.** For a left to right flip, the rows are the lowest and
   the highest `y` that `F` has on a 1 mm lattice; on each, the pair is
   at `(W/2 ∓ a, y)` with `a` the largest that is in `F` and at least
   `d`. Rows nearer than `4d` give one pair. Front to back swaps the
   axes. The pairs are far apart along the flip line and far from it,
   which holds the stock best against turning.
4. **What is added,** as one undo step: the circles, in a group
   *Alignment holes*, and one Drill on the top side that names them,
   `depth_mm` the thickness (a through cut, so it goes the Drill's
   through-cut allowance below the bottom and no more: S2), with the
   tool a new Drill has from the Add menu.

No room is a refusal with its reason at the button. The hint
`no_alignment_holes` (in `dc_job::project_checks`, on the whole
project) is raised when no two circles of one diameter within 0.01 mm,
each targeted by an enabled top-side Drill or Bore, are mirror images
within 0.01 mm.

*As built (slice 33), in `dc-job` `sides/holes.rs` and `dc-app`
`command/holes.rs`:*

- **A pair is a point and its `Turn::point`**, never a second formula:
  the flip only chooses which way the lattice's lines run. On each line
  across the flip line the first lattice point, from the stock's edge
  inward, that is free with its image free, and whose image is two
  diameters or more away, is the pair. The holes map to themselves as a
  set under the turn within 10⁻⁹ mm for both flips and every work zero.
- **The depth is the design's, step 4:** one Drill, on the top side, its
  `depth_mm` the thickness, the Add menu's tool and the Add menu's
  through-cut allowance (0 for a new Drill), so by default it stops at
  the bed, and never goes below it by more than its own allowance (S2):
  nothing new is allowed. It is inserted after the top side's last
  operation. `Command::AddAlignmentHoles` carries the names and the
  Drill (`apply` has no string table): `dc_app::sides::add_alignment_holes`
  makes it, and refuses at the field what `alignment_holes` refuses.
- **The hint** is `dc_job::sides::alignment_hint` (`Tier::Hint`, at
  `stock.sides`), said by the Stock step under the button, and, since
  slice 30 joined, one of `dc_job::project_checks`' findings, so
  `check` and the Warnings drawer list it (`Tier::of_warning_code`
  knows its code).

### The command line (the maintainer's decision of 2026-12-07)

The book's draft found that the CLI could not set the sides, add
alignment holes or move an operation to a side. As built, each window
command of a two-sided job has a CLI command, and both call one
function of `dc_job::sides` (`sides/edits.rs`), moved there from
`dc-app` so the two cannot differ:

| Window | CLI | `dc_job::sides` |
| --- | --- | --- |
| `Command::SetSides` | `sides set <dcv> one\|two [--flip left-to-right\|front-to-back]` | `set_sides`, `keeps_two_sides`, `DEFAULT_FLIP` |
| `Command::MoveOperationToSide` | `sides move <dcv> <op> top\|bottom` | `move_to_side` |
| `Command::AddAlignmentHoles` | `sides holes <dcv> [--diameter] [--tool] [--allowance]` | `add_alignment_holes`, `hole_diameter_mm`, `drill_tool`; the Drill is `project_from::default_drill` |
| `ModelEdit::CentreInThickness` | `model set <dcv> <model> --centre` | (`dc_job::model::edit`, as before) |
| `Command::AddModelTab`, `UpdateModelTabs` | `tabs add <dcv> <shape> --at X,Y [--profile] [--width] [--thickness]` | `add_model_tab`, `check_model_tab`, `next_tab_id` |
| `Command::DeleteTabs` | `tabs clear <dcv> --tab <id>`; `tabs list` lists model tabs | (the CLI's own, as for a Profile's tabs) |

- **One set of words.** `SideEditError` carries the window's refusals
  (`KeepsTwoSides` and `ModelTabRefusal` moved with it and are
  re-exported by `dc-app`), and `dc_app::CommandError` maps each of its
  variants to the one it had, so the window's messages and tests are
  unchanged. The CLI prints the same text and exits 1; a usage error
  (`--flip` with `one`, `--centre` with `--top`) exits 2.
- **The window keeps its behaviour.** `AddAlignmentHoles` gathers the
  groups first, as `new_group` did, then calls `add_alignment_holes`;
  `next_free_id` and `next_tab_id` delegate to `dc_job`. The CLI's Drill
  is named in English (*Drill n*), the window's from its string table,
  which in English is the same.
- **As every CLI command that saves,** each places every enabled
  Profile's tab request first and saves through `dc_project::save`.
- **Tested** (`dreamcarve` `tests/cli/sides.rs`): each command's saved
  project equals the window command applied to the same project;
  refusals in the window's words, with nothing written, on a one-sided
  project and otherwise; and a lens from `init` to both sides' programs
  and a simulation with the CLI alone (the operations added to the file,
  since no command adds one).

### Cut order and the order warning (165)

Cut order is the stable partition of `Project::operations` by side:
the top's in list order, then the bottom's. `dc_job::build` generates
and emits in that order and the simulation plans in it.

Within a side, `order::check` is as today on that side's view. Across
sides `dc_cam::order::sides(project)` (new) warns `side_order` when,
for one model, an enabled bottom-side Surface Rough stands before an
enabled top-side Surface Finish in `Project::operations`. The list
then says an order that is not the one cut, since the top is always
cut first; the warning says so. The app keeps a side's operations
together (a new or moved operation goes after the last of its side),
so the warning is met in a file edited by hand or by the CLI. Open
question 4 is about this.

### The stock from both faces

- **Two fields.** The top face is a `Heightfield` on the stock's
  `Grid`, cut by the top's runs in project space, as today. The bottom
  face is a second `Heightfield` on the same `Grid`, cut by the
  bottom's runs *as they are*, in the bottom view. Cutting from below
  is therefore cutting from above into a second field: `dc_sim::cut`,
  `sweep`, `Checkpoints`, `Timeline` and `Playback` are not changed.
- **The solid.** `Solid::under(i, j)` is the bottom cell that holds
  `Turn::point` of the top cell's centre. A grid's last column or row
  may reach past the stock, so the cells of the two faces can be out of
  step by part of a cell: `Solid` is exact to one cell in plan, the
  simulation's own tolerance. At a cell the solid is from `T − H_b` to
  `H_t`; it is open where `H_t + H_b − T < OPEN_MM`.
- **Facts.** Each face has its `Facts` as now (its deepest cut, from
  its own top). `SolidFacts` adds what only both can say: the open
  area, the volume removed (`T·A` less the solid), the thinnest web
  that is not open. A face's own "cut through" (to its bed) stays in
  its `Facts`.
- **Compare, per face.** `simulate::design(…, face)` builds the face's
  `Design` in its view with the code it has: `keep` of
  `world_heights` (the model seen from that face, since the view's
  model is turned), `lower_to` of each finish's `Surface::grid`. One
  difference: a finish is asked for what it would cut with
  `past_edge_mm` no less than 0, so a side stopped short at −1 has its
  1 mm reported as uncut (acceptance 199). `compare` runs once a face;
  a `Place` is listed with its face, and its bounds are mapped to
  project space for the click that frames it.
- **Playback.** One clock over two `Playback`s: before `t_top` (the
  top's total) the top plays and the bottom is uncut; after, the top
  is finished and the bottom plays at `t − t_top`. Playing stops once
  at `t_top` on the marker *Turn the stock over*; Play goes on. Seek,
  step and run-end work through it. The end of playback is the end of
  the bottom's build, field for field (acceptance 203).
- **The report and the picture.** `dreamcarve simulate` reports the
  top, a line *Turn the stock over, left to right*, the bottom, then
  the solid's facts. `-o part.png` writes `part-top.png` and
  `part-bottom.png`, each face as the machine sees it;
  `--side top|bottom` writes and reports one. `--until` names a run of
  either side.
- **S22.** `holding` reads no simulation, and no generator or
  post-processor reads `Solid`.

*As built (slice 31):*

- **Nothing is mapped to cut.** Each side's runs are the runs
  `dc_job::build` made in that side's view, and are cut as they are
  into that side's field. The one mirror in the simulation is
  `Solid::under`, which is `Turn::point`.
- **The web, and open.** With `H_t` and `H_b` the two fields' heights
  at a cell and the cell under it, the column is the one span from
  `T − H_b` up to `H_t`, and the web is `H_t − (T − H_b)`, worked out
  in that order so that with the bottom uncut it is `H_t` to the bit.
  A cell is open where the web is under `OPEN_MM`, whether the cuts
  stop at each other, pass each other, or one side cuts through alone.
- **The volume is counted once.** A cell gives `T − web` where it
  stands and `T` where it is open, so no cell gives more than its own
  column: `0 ≤ removed ≤ T ×` the board's area, however far the two
  sides' cuts pass each other. The two faces' own `Facts::removed_mm3`
  added up count the overlap twice; `SolidFacts::removed_mm3` does
  not. With the bottom uncut it is the top face's own figure, bit for
  bit. `thinnest_mm` is the whole thickness for uncut stock and 0 when
  nothing stands.
- **A piece is joined in height too.** Two cells are of one piece when
  they share an edge and their spans share at least `OPEN_MM` of
  height: a skin left at the top beside a skin left at the bottom is
  two pieces, as it is in the wood.
- **A cell off the board** (in a last column or row that hangs past it
  by more than half a cell) has nothing under it and is neither open
  nor standing. On a board of a whole number of cells `under` is an
  involution; otherwise it is a shift of part of a cell (open question
  12), and no bottom cell is under two top cells.
- **A face's design** is made in the side's view by `design_on`. An
  operation's number is still its place in the project's list, found
  again by its id, so the report names it from the project. A
  Profile's tabs are read from the runs of that side. *Past the edge
  line* is held to 0 or more in the copy of a finish the design is
  made from; until slice 28 reads the field that changes nothing.
- **Playback** over the two sides is slice 32's clock. Slice 31 holds
  what it needs: two `Playback`s, one a face, played in turn, end
  where the build ends (`playback_through_the_turn_ends_where_the_
  build_ends`).
- **The report**, from `dc_job::simulate`: `describe_stock` (*… cut
  from both sides, as N × M cells of c a face.*), then for each side
  `face_heading` (*Top side, the stock as set up:*, *Bottom side, the
  stock turned over left to right:*) and `describe_face`, the lines a
  one-sided stock has, with that face's uncut material and gouges;
  `summary::turn_instruction` on a line before the bottom's heading;
  and `describe_solid`: *Both sides together:*, *Open through the stock:
  A.* (or *Open nowhere: the two sides do not meet, and neither cuts
  through.*), *Thinnest left between the two sides: t.*, *Removed from
  both sides, counted once: V.* Everything under a side's heading is
  measured from the face that is up; a one-sided project's report is
  byte for byte what it was.
- **The pictures.** `--out part.png` writes `part-top.png` and
  `part-bottom.png` and no `part.png`; each is checked, before anything
  is cut, as the one path is (never over a file that is not a
  heightmap of this command's). `--side` writes its side's picture
  under the same name, with the bytes the whole run writes, and
  reports its side alone, without the turn and without the lines of
  both sides. `--side` on a project with one side is refused in
  `export --side`'s words, and with `--board male` because a male
  board is not turned over.
- **`--until`** counts the runs in cut order through the turn: stopped
  in the top, the bottom is uncut.

### The renderer

`crates/dreamcarve-app/src/sim/renderer.rs` and `stock.wgsl` draw the
stock as one height texture, walls between cells, and, from under the
bed, a quad a cell at Z 0 (`vs_bottom`). For a two-sided stock:

- a second height texture, the bottom face's, sampled at the mirrored
  cell (`Solid::under` as a constant offset and sign);
- the top surface as now, but not where the cell is open;
- the underside (`vs_bottom`) at `T − H_b` in place of 0, with its own
  walls between cells, and none where open;
- a cell's side wall from its top down to the higher of its
  neighbour's top and its own underside, so an opening shows the
  thickness of what is left round it.

Tints (uncut, gouge) are a classes texture a face, each drawn on its
own surface. The picture stays in project space: the top face is up,
the bed is where it was for the top, and during the bottom's playback
the tool comes from below, drawn by `M` of its pose. The view does not
turn by itself (open question 9). `View3::Bottom` looks straight up at
the underside, the screen laid out as the stock would be seen lying
turned over by the project's flip (left to right: +Y up the screen and
+X to the left; front to back: +X to the right and +Y down). `OrbitCamera::orbit_free`
is used for a two-sided stock whether or not a model is shown, and the
bed is not drawn from below, as now. The mesh pass is unchanged: the
Model layer draws the project's models, never a view's.

*As built (slice 32):*

- **The mirror is not in the shader.** The draft had the shader sample
  the bottom face's texture at the mirrored cell, by an offset and a
  sign: a second writing of the turn. Instead the app lays the bottom
  face out on the top face's cells (`dc_app::sim::Underside`, through
  `dc_sim::cell_under`), and the shader reads both faces at one cell.
  Four more textures of the grid's size (the underside's height as
  project Z, its runs, its step classes with the bottom face's check
  flags, its gradients), sent whole with a build and by the changed
  rectangle while the bottom side plays. `mode.w` says a stock has
  two faces; with it 0 every stage works out what it did before, so a
  one-sided stock's picture is the picture it was (held by 40 review
  pictures taken before and after: "Test plan", slice 32).
- **A column and its walls.** A cell stands from its underside to its
  top, and is open where the web is under `OPEN_MM` (`depth.y`): no
  top, no underside. The tops' wall on an edge runs from the lower top
  to the higher, no lower than the higher column's own underside;
  beside an open cell it is the standing column's whole side. The
  undersides have walls of their own (`vs_under_wall_x`,
  `vs_under_wall_y`) between two standing columns, from the lower
  underside up to the higher, no higher than the lower one's top.
  Together they are the surface between stock and air on every edge.
  The underside is drawn whenever the stock has two faces, not only
  from below: its walls show from above through an opening.
- **The underside is lit as if the stock lay turned over** (the rig
  mirrored in the bed), coloured by the bottom side's runs (their
  places in the whole plan, so *By operation* and the run colours are
  one table) and tinted by the bottom face's own check. Depth, for the
  darkening and *By depth*, is from the bed up.
- **The tool from below, the toolpath where it cuts.** The bottom
  side's pose and moves are in the bottom's frame; the window draws
  them at `Turn::point3` of each point, and the tool's mesh the other
  way up (`tip.w` of the overlay's uniform).
- **The read-out reads the top face**, and says nothing while the eye
  is under a two-sided stock. A read-out of the underside is not
  built.

### Linked models and copies

- **An update keeps a model's tabs by fraction round the outline**
  (functional 170). In `dc_job::model::apply_update`, for each model
  tab on a definition whose outline changes: `f = along / length` on
  the old profile, measured from the old outline's first vertex `v`.
  A new outline's first vertex is wherever the outline code starts, so
  the fraction is laid off from an anchor instead: the point of the
  new profile nearest to `v` mapped box to box (the old outline's box
  onto the new one's). The tab's point is the new profile's point `f ·
  length'` along from that anchor. Both outlines are counter-clockwise
  (`dc_import::model::outline`). A profile index the new outline has
  not becomes 0, the largest. A Profile's `PlacedTab` on a model is
  left as it is today.
- **Copies.** `dc_app::command::copies::paste_model` already joins a
  pasted model to the operations that cut its source, which are now of
  both sides. It also copies the source's model tabs, with new ids. A
  paste into a one-sided project leaves the tabs behind.
- **Centre in thickness.** `ModelEdit::CentreInThickness` sets `z_top =
  (T + height) / 2` and `z_bottom` with it, rounded by
  `round_length_mm` as every height an edit sets; Properties reads back `T − z_top` above and `z_bottom`
  below.

*As built (slice 33), and where it departs from the above:*

- **Centred on the edge line, not on the model's middle** (the
  coordinator's brief of 2026-12-07; for the maintainer to confirm). The
  model moves so that its edge line, as one height, is at `T / 2`:
  `dc_cam::surface::model_edge_line_mm`, the mean round the outline of
  each stretch's `edge_of_band`, weighted by length, so open question
  7's band choice is still made in one function. The move is rounded
  once and both heights move by it, so the height is kept and a second
  press is nothing to do. A model whose edge is not half way up (the
  lens; the spoon, whose edge climbs along its handle) is not as much
  above as below itself, as functional 158's example has it; a ball is.
  A model that would stand out of the stock so centred is refused by
  name (`JobError::CentredOutOfStock`), and a heightmap has no edge line
  (`JobError::NoEdgeLine`). Properties reads back the stock above the
  model and below it, under Bottom, in a two-sided project only.

*As built (the maintainer's decision of 2026-12-07), replacing slice
33's:* **Centre in thickness centres the model's overall height**, as
drafted above: `z_bottom = (T − h) / 2`, `z_top = z_bottom + h`, `h`
the model's height as placed, so the stock above and below it are equal
within 10⁻⁹ mm and the height is kept within 10⁻⁹ mm. Not rounded to
six places, a departure from the draft: rounding either height would
leave the two sides unequal by up to 10⁻⁶ mm or change the model's
height, which is its scale. A model already centred within 10⁻⁹ mm is
left as it is, so a second press is nothing to do. It always succeeds
when the model is no taller than the stock (within `EPS_MM`), a mesh or
a heightmap alike, and is refused by name only when the model is taller
(`JobError::ModelTallerThanStock`). `model_edge_line_mm`,
`JobError::CentredOutOfStock` and `JobError::NoEdgeLine` are gone. The
help reads *Moves the model up or down, keeping its height, so that as
much stock is left above it as below it.* Measured (`dc_job`
`tests/sides/centre.rs`): the lens, the ball, the spoon in 25 mm stock
(1.5 mm each way) and the relief's heightmap, both flips, from low and
from high, equal within 10⁻⁹ mm; the lens in stock exactly its height
leaves nothing either way.

*As built (slice 35):* `dc_job::model::reseat_model_tab` is the rule
above, called by `apply_update` for each model tab on a changed outline;
a tab whose place cannot be worked out (no such old profile, a new
outline of no length or none at all) is left where it was, for
validation's `model_tab_not_on_model`, never dropped. A copy (Duplicate,
an array, an Alt-drag, a mirror kept, Paste), linked or not, gets model
tabs of its own under new ids at the same points (definition space), in
a two-sided project only; a clip carries its model tabs into any
two-sided project, since they are the model's and not an operation's.

## Module layout

```
crates/dc-geometry/src/{transform.rs (mirror_y_about), mesh/shapes.rs (lens, spoon, TwoFaced)}
crates/dc-project/src/{side.rs (new: Face, Flip, Sides, Turn, turned, on_side), model.rs (side, past_edge_mm, ModelTab, model_tabs), model_data.rs (seen_from), validate.rs}
crates/dc-cam/src/{run.rs (ToolRun::side), order.rs (sides), surface/rim.rs (the lowest, edge_at), surface/mod.rs (continued_at, edge_at), surface/boundary.rs (model tabs' footprints), surface/held.rs (left_beside, holding), warning.rs, error.rs}
crates/dc-gcode/src/{emit.rs (setups, side lines, MixedSides, holding), safety.rs (the side line), error.rs}
crates/dc-sim/src/{solid.rs (new), lib.rs}
crates/dc-job/src/{sides.rs (new: views, to_project, alignment_holes), build.rs, names.rs, summary.rs, simulate.rs, simulate/{design.rs, report.rs, picture.rs}, model.rs and model/edit.rs (CentreInThickness, tabs on update)}
crates/dc-app/src/{sides.rs (new: the face shown), command.rs and command/{operations.rs, copies.rs, models.rs}, scene.rs (the Bottom view), viewport/tabs.rs (a tab on a model), sim/{job.rs, camera.rs, transport.rs, rows.rs}, steps.rs, strings.rs}
crates/dreamcarve-app/src/{panels/project.rs (Sides), widgets/ (the side switch), panels/operations.rs, panels/export_step.rs, panels/simulate.rs, panels/model_properties.rs, viewport/{mod.rs, tab_tool.rs, models.rs}, sim/{renderer.rs, stock.wgsl, controls.rs}}
crates/dreamcarve/src/{cli.rs (SideArg; export, simulate), sides.rs (sides set, move, holes), tabs.rs (tabs add), model.rs (--centre)}
crates/dc-project/tests/fixtures/dcv/v33/two-sided.dcv
crates/dc-job/tests/{sides.rs, parts/spoon.rs}; crates/dc-gcode/src/safety/tests/sides.rs; crates/dreamcarve-app/tests/sides.rs; crates/dreamcarve/tests/cli/sides.rs   (all new)
```

The crate graph does not change. `dc-gcode` already reads
`dc_cam::surface` for what a surface operation may cut; `holding` is
one more description made from the project there. `dc-sim` still knows
nothing above `dc-project`, and `Solid` takes its own `SolidFlip`. No
new dependency.

## Visual design

`experience.md` is the authority and gains these in the slices that
draw them. Everything is in place: no dialog, no OK and Cancel.

- **Stock step.** Under Thickness, **Sides**: a two-way control, *One*
  and *Two*. With Two, **Turned over**: *Left to right* and *Front to
  back*, each with a small diagram of the stock and its flip line, and
  one line under them for the chosen work zero:
  - centre: *Work zero is on the flip line. Put the stock back on the
    same holes; do not touch X and Y zero.*
  - a corner or an edge: *Work zero stays at the table's bottom-left
    corner. The stock must go back in the same place: use the
    alignment holes. Do not touch X and Y zero.* (the corner named)
  - always: *Set Z zero again after turning.*

  *One* is disabled, with the reason beside it, while anything is on
  the bottom side or a model has tabs (open question 3). **Add
  alignment holes** is a button with a Diameter field beside it; no
  room is said under the field.
- **The side switch** is one widget, a two-way control *Top* and
  *Bottom*, shown only in a two-sided project, at the same place in
  the header of the Operations, Simulate and Export steps and over the
  Viewport whenever a toolpath preview is shown. All four read and set
  `App::face()`. `T` and `B` switch it from the keyboard while the
  Viewport has the focus.
- **Which side, at a glance.** On Bottom the 2D Viewport draws the
  bottom view, and: the stock's fill is `viewport.stock.bottom` (a
  cooler tone of `viewport.stock`); a chip at the Viewport's top left
  reads *Bottom side · turned over left to right* in `status.info`;
  the flip line is drawn dashed across the stock with a turn glyph.
  The origin marker stays at its corner of the screen. A model's
  picture is its view from below (`top_view` of the turned model). A
  bitmap is drawn mirrored. The read-out is the view's coordinates.
- **Operations.** The list is the shown side's, in its order. Add
  adds to the shown side. Each row's menu has *Move to the bottom
  side* (or *top*). A surface operation's Boundary group gains **Past
  the edge line** when the boundary is *To the model's edge*, with its
  help: *0 meets the other side at the model's widest line. More
  overlaps the two sides. Less leaves a ridge to sand.* The
  never-loose error is on the operation that frees the part: the
  row's error glyph, and in the editor an error strip, *This cut would
  leave `spoon` loose: add tabs round it, or leave a skin*, with one
  button, *Place tabs*, which starts the Tab tool on that model.
- **The Tab tool on a model** works as on a Profile's outline: hover
  shows the tab, click places it, drag moves it along the outline,
  *Add evenly* takes a count. Its panel has Width and, for a model in
  a two-sided project, **Thickness**. A model's tab is drawn across
  the cut round it, not along it, on both sides. In a one-sided
  project the tool places Profile tabs on a model, as it does now.
- **Simulate.** The scrubber has a mark at the turn with the label
  *Turn the stock over*; playing stops there and the label takes the
  focus ring until Play. The view presets gain **Bottom**. Result
  lists Gouges and Uncut material under *Top side* and *Bottom side*
  headings; the facts gain *Open* (area) and *Thinnest* (mm).

  *As built (slice 32):* the mark is a heavier line on the scrubber in
  the information tone, and its label a chip over the transport at
  the mark, with the programs' own instruction
  (`summary::turn_instruction`) as its help; a click on it shows the
  stock at the turn. While the clock stands on the turn the chip is
  drawn with the focus ring's colour; the keyboard's focus is not
  moved, so Space still plays. The panel lists the top side's
  operations, the turn as a row with the instruction (Program Details'
  row), then the bottom side's. Result is a side at a time: under *Top
  side* and *Bottom side* the facts (the report's lines for a face),
  then *Both sides together* (open, thinnest, removed counted once);
  Gouges and Uncut material each under the two headings. A click on a
  bottom-side place takes the Bottom view and frames it. **Bottom** is
  offered only in a two-sided project.

  **The side switch and the timeline.** The timeline drives. The
  clock is in the top side's part before the turn and in the bottom
  side's after it; the turn and the job's end are both sides' moments
  (the stock as the top side leaves it, and as the bottom side does)
  and say nothing. While the clock is in a side's part, that side is
  the one `App::face` shows, so the switch follows the playback
  through the turn. A press of the switch on this step is a seek: Top
  to the turn, Bottom to the job's end, and nothing when the clock is
  already in that side's part or on that moment. Opening the step,
  which shows the finished job, moves no switch.

  *The maintainer's decisions of 2026-12-07* (`dc_app::sim::SideView`):
  the timeline driving the switch is agreed. **Bottom** on the switch
  takes the 3D view to the Bottom view, framed, and keeps the view it
  had; **Top** puts that view back, or, with none kept and the eye
  under the stock, takes the Top view; a view from above is left. The
  playback going into a side's part does what the switch does, unless
  the user has moved the view by hand (turned, slid, zoomed, a preset, a
  frame) since the switch was last pressed: then the view is theirs.
  Play does not hand it back: the playback stops at the turn and goes
  on with Play, which would take a view chosen while the top played
  away the moment it mattered. **9** is the Bottom view's key, beside
  7, 1 and 3 (the numeric keypad's convention, whose 9 is the opposite
  view); with one side it does nothing and its menu row is off.
- **Export.** Program Details shows both sides in run order whatever
  the switch says, the turn between them as a row; the switch scrolls
  to its side.
- **Tokens:** `viewport.stock.bottom`, `viewport.flip_line`.

*As built (slice 34), in `dc-app` `command/model_tabs.rs`,
`viewport/tabs.rs`, `sides.rs`, `editor/` and `scene.rs`, and
`dreamcarve-app` `viewport/tab_tool.rs`, `panels/{properties,
editor}.rs`:*

- **The Tab tool on a model** of a two-sided project makes
  `AddModelTab` (`viewport::tabs::add_tab_on`), at the outline point
  clicked, `MODEL_TAB_WIDTH_MM` wide and `MODEL_TAB_THICKNESS_MM` thick,
  not the last-used size (a Profile's tab's `Prefs::tab` has a height
  and a shape and no thickness). The click is read through the camera,
  which is the one mirror on the Bottom view, so the same place of the
  part gives the same tab from either side. On a drawn shape, and on a
  model in a one-sided project, it is a Profile's tab as before.
  **`AddModelTab` refuses by name** (`CommandError::ModelTab`): one side,
  a drawn shape, an outline the model has not, and the edge of a hole
  (`FeatureDefinition::is_hole`: inside an odd number of the
  definition's other closed outlines); an id either list has is
  `DuplicateId`. Sizes are stored as typed and validation says what is
  wrong at the field, as every field of the window does.
- **Dragged, edited, deleted** as a Profile's tab is: a drag is
  `viewport::tabs::drag_point` and, on release, `moved`, which is
  `MoveTab` for a Profile's tab and `UpdateModelTabs` for a model's;
  Width and Thickness in Properties are `TabEdit::Width` and
  `TabEdit::Thickness` (a width over both kinds at once is refused,
  `MixedTabs`); `DeleteTabs` takes either list's ids. Each is one undo
  step. A selection of tabs keeps a model's (`Selection::retain_existing`
  reads `Project::tab_ids`).
- **Drawn across the cut** (`Scene`'s `TabMark` gains `thickness_mm`
  and `outward`): a bar the tab's width wide from the outline outward,
  on both sides, filled; hollow while no enabled surface operation of
  either side cuts round its model (`viewport::tabs::cut_round`), which
  is the condition the design's `model_tab_not_cut_round` warning
  names. That warning is not built.
- **Not built:** *Add evenly* for a model's tabs (each is placed by a
  click); model tabs in the Design Tree (Profile tabs are listed
  there).
  *Closed (the maintainer, 2026-12-09):* both were reported as bugs
  ("How do I add tabs to my two sided 3d model?"; "Tabs placed on
  double sided carves don't show in design panel"). A model's
  Properties in a two-sided project have a **Tabs** group
  (`dc_app::model_tabs`, `dreamcarve-app` `panels/model_tabs.rs`): the
  count, **Place tabs** (`App::place_model_tabs`), **Clear tabs**, and
  **Count** (4) with **Add evenly**, one `Command::SetModelTabs` each
  (`dc_job::sides::{model_tabs_evenly, set_model_tabs}`). Add evenly
  replaces the model's tabs with Count per outer outline (closed, not
  a hole's edge), at `MODEL_TAB_WIDTH_MM` and `MODEL_TAB_THICKNESS_MM`,
  spaced equally by length round the outline as placed, the first at
  `L / 2n` as a Profile's count request lays them; no tab is moved off
  a corner, since `avoid_corners` is measured along a bit's path by its
  diameter and a model tab has neither. A count whose tabs would cover
  more than half the outline (a Profile request's rule) or stand less
  than `HOLD_LEAST_MM` apart is `ModelTabRefusal::TooShort`, with how
  many fit, said at the Count field as it is typed, the button off. A
  heightmap and a one-sided project have no Tabs group. The Design
  Tree lists a model's tabs with a Profile's, on the row of the outline
  they stand on (`tree::Tree::build`; a tab's point is
  `viewport::tabs::tab_point`), so a click there selects them as on
  the Viewport and Delete deletes them. The Tab tool is in the tool
  strip, under *Edit nodes*, in a two-sided project only (a one-sided
  project's Profile request places most tabs, and its strip and
  pictures stay as they were).
- ***Past the edge line*'s row** (`editor::fields`, after Boundary, both
  surface kinds) is shown in a two-sided project with *To the model's
  edge*, and wherever it is not 0 (`editor::surface::absent`), so a
  value that does nothing, `past_edge_needs_model_edge` or
  `bottom_side_in_one_sided`, is shown on the row and can be cleared.
  The editor's record has the key at 0 though the file leaves it out
  (`editor::set::record`).
- **The loose part's error** is found by `sides::loose_part`: the error
  finding on the operation that `project_checks` attaches the model to
  (`Finding::shape`, added for this; `part_on_one_tab` carries it too).
  The editor of that operation shows it at its head as an error strip
  (`row::error_strip`, an alert) with **Place tabs**:
  `App::place_model_tabs` selects the model and arms the Tab tool, and
  the shell opens the Design step.
- **Two refusals made validation's** (slice 29's note): a tab as wide as
  its whole outline is `model_tab_size` at its width
  (`ModelTabSize::outline_mm`), and a tab on a heightmap or on a hole's
  edge is `model_tab_not_on_model` (`NotOnModel::Heightmap`, `Hole`).
  The generator still refuses them (`CamError::SurfaceModelTab`).
- **Found:** `dc_app::generation::digest` did not hold the model tabs,
  so a surface operation's result was kept after a tab was added and
  the export was refused by the safety pass (S24) on the stale cut.
  The digest now holds the model tabs on the targets.
- **The safety pass's words** for a move below a surface's floor
  (`BelowSurfaceFloor`) now name a tab's top among the floors; which
  floor it was is not told apart.

*As built (slice 27), and where it departs from the above:*

- **The mirror is in the camera, not in the Scene.** The draft had
  `Scene::build` make the bottom view with `on_side` and the Viewport
  draw that. Every tool of the Viewport (pick, snap, the handles, the
  node and drawing tools, the Tab tool) reads the project and the Scene
  together and writes commands in project space, so a Scene in another
  frame than the project would have needed every command mapped back.
  Instead `dc_app::Camera` has `turned: Option<Flip>`: on the bottom
  side it draws project space mirrored about the pane's centre (X
  negated left to right, Y not flipped front to back), in `to_screen`,
  `to_world`, `pan`, the fit and the two shaders' camera uniform
  (`mirror`), and nowhere else. `sides::turn_camera` puts the camera's
  centre through `Turn::point` when the side changes, so the stock
  stays on the same rectangle of the pane. The picture is the one this
  section describes; a shape is one thing because it never left
  project space, and moving, drawing, editing nodes and placing tabs
  work on the bottom side with the commands they have. Arrow keys
  nudge the way they point on the screen.
- **What is in the side's frame is brought through `Turn`.** A bottom
  run is generated in the bottom view, so `Scene` holds it as
  `dc_job::sides::to_project` gives it in plan with each move's Z as it
  is cut (what `seen_from_the_top` does for the flat preview: the depth
  colours and the marks read Z from the face that is up), and its marks
  are read from that. The read-out, the origin mark, the park mark, the
  axes, the grid and the grid snap go through `sides::read_out`
  (`Turn::point`): the grid counts from the corner at the machine's
  bottom-left, so the grid drawn is the grid snapped to. A bottom-side
  Inlay's male board is `male_board` of the bottom view put through the
  turn's plan mirror, runs and all, so the mirrored camera draws it
  unmirrored, right of the stock.
- **The Scene is of the side shown** (`Scene::face`, `Scene::turn`):
  its operations and Profile tabs are that side's, tab crossings are
  read in the side's view (`dc_job::sides::view`), and each model
  carries `picture`, the model seen from that side, with its own key,
  which the 2D Viewport draws under the instance's own transform. The
  model itself, its box and its placement stay the project's, which
  Properties and the 3D view read. `Scene::build` is the top's;
  `Scene::build_on` takes the face. A one-sided project's Scene is
  what it was for either face.
- **`App::face` holds what is shown to the side.** The editor closes
  on an operation of the other side (the switch, or the operation moved
  away); `App::edit` on an operation of the other side shows its side;
  a project back to one side shows the top. A new operation
  (`operations::add_on`) and a new Profile tab (`tabs::add_tab_on`)
  are on the side shown. The list's rows are the side's and carry
  their place in the whole list (`ListRow::position`): the colour is
  still `colour_at` of that place, and a row dragged takes the place of
  the row it lands on (`reorder_shown`), so the other side's order is
  not disturbed.
- **`MoveOperationToSide` takes a Profile's own tabs with it:** the
  placed tabs on its targets, on the side it leaves, that no other
  Profile of that side cuts round. Left behind they would stand on a
  side where nothing crosses them.
- **`SetSides` refuses One by name** (`CommandError::KeepsTwoSides`,
  the four cases of open question 3 in validation's order). On the
  Stock step the Sides control is off while that stands, since Two is
  chosen and One is its only other option, and the reason is the line
  under it. The row is marked with what validation finds at
  `stock.sides` (`two_sided_needs_thickness`).
- **The switch.** In the step headers it is drawn in the title's row,
  at the right, and takes no room of its own, so a one-sided header
  is laid out as it was. Over the Viewport it is a pill at the bottom
  right with the chip beside it, not at the top left, where the zoom
  pill and the tool strip are; it is shown on every step that shows
  the 2D Viewport, not only with a toolpath preview, since the Design
  step is where the bottom is drawn on. **`T` and `B` are not bound:**
  `T` is already the Tab tool's key and `B` breaks a path while
  editing nodes. The keys are the maintainer's to choose.
- **Not drawn yet:** the turn glyph on the flip line. A bitmap is drawn
  mirrored, as said, because the camera mirrors everything.
- **Program Details** is `Ready::setups`: for each program, the turn
  before it, its setup's heading (`summary::setup_heading`) and its
  number in its setup. The turn is a row on the information tone
  between the sides. The switch does not scroll the list to its side:
  the list is short, and both sides are in view. The export result's
  Files part has the same row (`FileRow::turn`), and the report's
  `Part::Turn` line is that row and no longer one of the Run
  instructions' facts.
- **Add alignment holes** and its Diameter field are slice 33's.
- **Still refused, and said:** a surface operation of a two-sided
  project (`CamError::SidesNotBuilt`, until slice 28) is an error on
  its operation's row and in the Warnings, and blocks the export; the
  Simulate step said that the window cannot simulate a two-sided
  project yet where it says why nothing is simulated (until slice 32,
  which took the refusal away).

## Test plan

Names are `crate::module::test`; "(acc N)" is the acceptance test
carried, "(S N)" the safety rule. Tests first, per slice.

### The generated shapes

All three are DreamCarve's own, made by code under `test-support`, from
additions and multiplications alone (worklog, "the benchmark's two
builds"), with closed forms of their flat faces as the other shapes
have. No purchased or third-party model is used anywhere.

- **`lens`**: two spherical caps on one rim circle. `top_mm` and
  `under_mm` are each cap's facets; `edge_mm` is the rim's height.
- **A ball in a block**: `ball(10, …)` centred in the thickness of a
  stock 60 × 60 × 26 mm.
- **`spoon`**: a height pair over a plan, `top(x, y)` and `under(x,
  y)`, as polynomials: the outline is an ellipse (the bowl) joined to
  a tapering bar (the handle) by a cubic neck; the top face is hollow
  in the bowl and crowned on the handle, the underside convex in the
  bowl and crowned on the handle, and both come to one edge height
  along the outline. Meshed on a lattice of `cells` across, the rim
  stitched. About 250 × 60 × 22 mm by default. It is the test part's
  model (`dc-job/tests/parts/spoon.rs`, new) and the quick start's file
  (written by an example, as the relief's is).

### By slice

**Format (slice 23)** `dc_project::side::tests::`
`a_one_sided_project_saves_nothing_new` (acc 195, 169),
`two_sides_round_trip`, `a_top_operation_and_tab_save_no_side`,
`one_side_may_be_written_out_and_a_stray_key_is_refused`,
`every_kind_has_a_face_and_keeps_its_settings_when_moved` (acc 195),
`the_new_lengths_take_units`,
`two_sided_v33_loads_and_saves_the_same`,
`relief_v33_is_still_what_it_was`,
`every_committed_project_file_saves_what_it_saved` (169: every `.dcv`
the repository commits); `validate::tests::sides::` one test a new
`Problem`, and each in `problem_snapshot.txt`. The refusals of "Until a
side can be cut": `dc_cam` `tests/sides.rs`
`no_generator_cuts_a_two_sided_project_yet` and
`no_generator_cuts_a_bottom_side_operation_yet`; `dc_gcode`
`safety/tests/sides.rs` `a_program_of_a_two_sided_project_is_refused`
and `a_program_of_a_bottom_side_operation_is_refused` (sabotage);
`dc_job` `tests/sides.rs`
`a_two_sided_project_writes_nothing_until_a_side_can_be_cut`. The slice
that takes a refusal away replaces its tests with those of what it
builds.

**The shapes (slice 24)** `dc_geometry::mesh::shapes::`
`a_lens_encloses_its_volume_and_has_two_closed_forms`,
`the_spoon_is_closed_and_its_faces_meet_at_the_edge`,
`the_spoon_is_made_the_same_in_every_build` (its digest).

**The mirror (slice 25)** `dc_project::side::tests::mirror::`
`each_flip_is_its_table` (the four formulas on a marked point; S30),
`the_turn_is_its_own_inverse` (property, any point, both flips),
`turning_twice_is_the_project_again` (property: a project with every
kind of operation, a model, a bitmap, tabs; equal within 10⁻⁹ mm),
`work_zero_is_not_turned` (every `OriginXy`; acc 196),
`a_turned_model_is_the_rotated_mesh` (the world mesh of the bottom
view is `Turn::affine3` of the top's, vertex for vertex, and wound
outward; S30), `a_turned_heightmap_is_flat`,
`a_view_holds_only_its_sides_operations_and_tabs`,
`a_models_key_differs_by_face`. As built, also:
`turning_a_project_of_whole_numbers_twice_is_exact`,
`the_turned_project_is_the_stock_turned_over` (each mapped field
against a number worked out by hand),
`a_one_sided_project_has_no_bottom_view` (the typed errors),
`every_committed_one_sided_project_is_its_own_top_view`,
`a_hole_seen_from_both_sides_is_on_one_axis` (acc 197's geometry),
`tabs_follow_their_instance`,
`the_mirror_reverses_every_sense_seen_from_project_space` (winding,
bulges, left and right, an angle) and
`a_model_seen_from_below_and_above_again_is_the_same_mesh`; `dc_job`
`tests/sides.rs` `a_turned_shape_is_the_same_solid_with_its_underside_up`
(the eight generated shapes placed by `world_mesh`, both flips, an
instance already mirrored: closed, outward, the volume it had, its top
the thickness less the old underside by a reference sampler and by the
shapes' closed forms; the lens and the spoon join it once slice 24's
shapes are in, with `under_mm` for the face that has no closed form
here) and `a_shapes_own_mesh_seen_from_below_is_wound_outward`;
`dc_job::sides::tests::` `a_bottom_toolpath_comes_back_to_where_it_cut`,
`an_arc_keeps_its_shape_and_swaps_its_sense`,
`back_to_project_space_twice_is_the_toolpath`.

**Programs a side, 2.5D (slice 26)** `dc_job` `tests/sides.rs`:
`a_marked_point_is_cut_at_its_mirror_image` (both flips × centre and
four corners; acc 196), `a_hole_from_both_sides_meets_itself` (a Drill
on top, a Bore on the bottom, the bottom program's centre turned back
within 0.001 mm; acc 197, S30),
`a_pocket_on_the_bottom_lands_under_the_part` (acc 205),
`a_bottom_operation_is_the_top_operation_of_the_mirrored_drawing`
(property, S30: for each kind — Profile inside, outside and on line,
climb and conventional, with leads; an open-path Profile left and
right; Pocket offset and raster; Drill; Bore; Engrave; V-Carve; Inlay
female — the toolpath of the operation on the bottom of `P` equals,
move for move within 10⁻⁶ mm, its toolpath on the top of `P` mirrored
by hand, and turned twice is the top's own),
`climb_on_the_bottom_has_the_stock_on_the_same_hand` (first
principles: the sign of travel × outward normal on a circle, both
sides; S30), `an_arc_on_the_bottom_keeps_its_sense_in_its_program_and_
swaps_it_in_project_space`, `a_one_sided_project_writes_what_it_wrote`;
`dc_gcode` `safety/tests/sides.rs`: `no_program_holds_two_sides` (acc
204, S28), `every_header_names_its_side_on_six_posts` (S28),
`a_program_given_the_other_sides_span_is_refused` and
`a_program_with_its_side_line_removed_is_refused` (sabotage, S28),
`a_bottom_program_cut_into_the_top_view_is_refused` (sabotage, S30: a
bottom Pocket's program checked against the unturned project fails
S9), `a_bottom_program_of_the_other_flip_is_refused` (sabotage, S30:
written for front to back, checked against left to right); `dc_job` `tests/names.rs`: `programs_are_named_by_side`;
`dreamcarve` `tests/cli/sides.rs`: `export_side_writes_one_sides_files`
(acc 204). As built: the `dc_job` tests are in `tests/sides/programs.rs`
(a module of `tests/sides.rs`), with
`the_bottom_program_cuts_the_stock_as_it_lies_on_three_posts`,
`a_bottom_profiles_start_and_tabs_are_where_the_part_has_them`,
`a_side_that_cuts_nothing_has_no_program`,
`what_a_two_sided_project_still_refuses`,
`the_report_says_when_to_turn_the_stock_over`, `one_sides_programs_alone`,
`the_bottom_runs_come_back_to_where_they_cut` and
`a_floor_cleared_from_the_other_side_clears_nothing` beside the planned
ones; `no_program_holds_two_sides` and
`every_header_names_its_side_on_six_posts` are in both crates, on the
pipeline's programs and on the emitter's.
`a_one_sided_project_writes_what_it_wrote` is `dc_job`
`tests/one_sided.rs`: a digest of what every committed one-sided project
saves and exports, on six post-processors and three splits, against
`one_sided.digests`, which that same file wrote when run on the tree
before this slice (`1d89ab33`). `dc_cam` `tests/sides.rs` holds what the
generators still say of sides. `dreamcarve` `tests/cli/sides.rs` adds
`simulate_refuses_two_sides_until_the_stock_has_two_faces`.

**The window, sides (slice 27)** `dreamcarve_app` `tests/sides.rs`:
`sides_and_turned_over_on_the_stock_step` (acc 207),
`one_is_refused_while_the_bottom_has_an_operation` (acc 195),
`the_switch_is_one_state_on_three_steps` (acc 207),
`the_bottom_view_draws_the_mirror_and_says_so` (acc 196),
`moving_a_shape_on_the_bottom_moves_it_on_the_top`,
`an_operation_moved_to_the_other_side_keeps_its_settings` (acc 195),
`program_details_lists_the_turn`. As built: those seven, with
`a_frame_of_the_bottom_side_is_the_mirror` (rendered; skipped with no
adapter) and `a_one_sided_project_shows_no_sides`; and the model under
them in `dc_app` `tests/sides.rs`:
`sides_are_one_undo_step_and_one_side_saves_what_it_saved`,
`one_is_refused_while_something_needs_two_sides` (the four cases),
`the_stock_step_says_what_stays_put_for_the_work_zero`,
`an_operation_moved_to_the_other_side_keeps_its_settings` (undo, redo,
a Profile's tabs), `the_list_and_a_new_operation_are_the_side_shown`,
`a_one_sided_project_is_shown_as_it_was` (every checked project),
`the_bottom_sides_toolpaths_are_drawn_where_they_cut` (each move at
its `to_project`, both flips), `a_sides_tabs_are_shown_on_their_side`,
`the_bottom_side_is_drawn_as_the_stock_lies_turned_over` (both flips ×
centre and four corners; acc 196),
`moving_a_shape_on_the_bottom_moves_it_on_the_top`,
`program_details_lists_the_turn`,
`program_details_heads_an_inlay_by_side_and_board`,
`a_model_is_pictured_from_the_side_shown` and
`what_is_not_built_yet_is_said_on_its_operation`; `dc_app`
`tests/command.rs` holds both new commands to the file round trip;
and `dreamcarve_app::sim::renderer::tests::`
`a_mirrored_model_is_sent_with_its_faces_looking_outward` (the mesh
pass under a mirroring placement, slice 25's open item).

**Surfaces from below (slice 28)** `dc_cam::surface::rim::`
`the_edge_is_the_mean_and_the_rim_is_unchanged`,
`the_two_sides_read_one_edge_line` (ball, lens, spoon, a slab: the
bottom view's edge is `T −` the top's within 10⁻⁹);
`surface::tests::` `each_side_sees_its_own_face` (the lens: the top
finish within the accuracy bound of the upper cap, the bottom's turned
back of the lower, and no point of either inside the exact solid, four
tips; acc 198, S24), `past_the_edge_line_overlaps_or_leaves_a_band`
(0, 1 and −1 mm on the ball; acc 199),
`a_slab_is_cut_half_way_down_its_wall_from_each_side`,
`a_one_sided_project_is_cut_to_its_rim_as_before`,
`a_bottom_surface_operation_is_the_top_one_of_the_turned_model`
(property, S30: a rough and each finish strategy on the lens and the
spoon, move for move within 10⁻⁶ mm, and turned twice the top's own); `dc_gcode`
`safety/tests/sides.rs`: `the_ball_and_the_spoon_pass_on_six_posts_
and_both_splits` (acc 204), `a_bottom_program_into_the_underside_is_
refused` (sabotage, S24 from below). As built: the `dc_cam` tests are
all in `surface/tests/sides.rs` (the rim is read through `Surface`),
with `no_finish_gouges_the_face_it_sees_or_passes_the_edge_line`,
`a_rough_from_below_never_cuts_the_model`,
`a_boundarys_shapes_are_kept_from_below_where_they_are_drawn`,
`a_side_view_says_what_its_own_cut_frees`,
`the_other_boundaries_cut_to_the_floor_from_either_side`,
`what_a_surface_generator_still_refuses` and
`a_past_the_edge_line_that_is_no_number_is_refused` beside the planned
ones. `a_bottom_surface_operation_is_the_top_one_of_the_turned_model`
is on the lens and holds the two toolpaths within 0.05 mm of each
other in space, not move for move: the model turned by hand is stored
in single precision a second time, so the moves need not pair. The
`dc_gcode` tests are in `safety/tests/surface/sides.rs`, beside the
surface harness they use, with
`a_top_surface_toolpath_written_for_the_bottom_is_refused`; `dc_job`
`tests/sides/surfaces.rs` holds
`the_ball_is_cut_to_its_equator_from_both_sides` (acc 199 on the
written programs) and `a_top_rough_clears_nothing_for_a_bottom_finish`;
`dc_cam` `tests/sides.rs` holds that every generator cuts a view.

**Model tabs (slice 29)** `dc_cam::surface::boundary::`
`a_model_tab_is_one_body_from_both_faces` (its top in each view, the
thickness between), `a_tab_runs_past_the_operations_reach`;
`surface::tests::tabs::` `no_move_of_any_strategy_enters_a_tab`
(Parallel, Waterline, Constant scallop, a cleanup, a rough; four
tips; both sides; acc 200, S29), `dc_gcode` `safety/tests/sides.rs`:
`a_program_lowered_into_a_tab_is_refused` (sabotage, S29). As built:
the `dc_cam` tests are all in `surface/tests/tabs.rs`, beside the
two-sided fixtures they use and against a body worked out in that file
from each shape's outline and closed form: the two planned for
`boundary::`, `no_move_of_any_strategy_enters_a_tab` (with a slope
range, the four cutters and *Around the model* too),
`each_tab_is_left_at_its_width_and_thickness` and
`a_tab_that_cannot_stand_is_refused_and_not_cut_away`; `dc_gcode`
`safety/tests/surface/sides.rs` holds
`a_tabbed_model_passes_on_six_posts_and_both_splits` and the sabotage;
`dc_job` `tests/sides/surfaces.rs`,
`the_two_sided_fixture_exports_with_its_tabs_standing`.

**Never loose (slice 30)** `dc_cam::surface::held::`
`no_tab_and_no_skin_is_loose_and_names_the_bottom_rough`,
`one_tab_is_one_place`, `two_tabs_are_two_places`,
`a_negative_past_the_edge_line_is_a_skin_all_round`,
`a_tab_thinner_than_the_skin_holds_nothing`,
`a_tab_beside_a_whole_stock_cut_holds_nothing`,
`a_profile_through_a_tab_frees_the_part`,
`an_onion_skin_under_a_profile_holds` (acc 201);
`order::` `a_bottom_rough_listed_before_the_top_finish_warns` (acc
202); `dc_job` `tests/sides.rs`:
`a_loose_part_writes_nothing_for_either_side` (acc 201, S29; with
`--side top` too), `one_tab_warns_and_exports`,
`the_emitter_refuses_a_loose_part_whatever_it_is_told` (sabotage,
S29: `emit_programs` given runs that `project_checks` never saw).
As built: `dc_cam::surface::tests::held` has those (the first on all
three shapes, both flips, the sides meeting and passing, and naming
the bottom's finish where the rough leaves a skin), with
`the_tabs_hold_each_shape_at_every_tab`,
`a_tabbed_through_profile_holds_and_an_untabbed_one_does_not`,
`a_profiles_tabs_do_not_outlast_surfacing_from_the_other_side`,
`a_profiles_tabs_hold_where_they_reach_into_a_skin`,
`a_model_with_a_hole_is_held_by_its_outer_edge`,
`a_pocket_round_the_model_is_counted`,
`a_tab_between_two_models_holds_neither`,
`one_side_alone_is_not_this_checks`,
`an_operation_that_cannot_be_read_is_an_error`,
`cells_that_do_not_share_a_web_are_not_joined`,
`a_drawn_outline_profiled_through_frees_the_model_inside_it`,
`a_cut_across_a_model_tab_frees_what_it_held`,
`a_drill_through_a_tab_leaves_too_little_to_hold`,
`an_operation_far_from_the_model_changes_nothing` and
`what_a_surface_leaves_beside_its_model`; `order::tests` has
`a_bottom_rough_listed_before_the_top_finish_warns`. The `dc_job` tests
are in `tests/sides/held.rs`: the three named, `a_loose_part_is_an_
error_on_every_path` (three shapes, both flips, `project_checks`,
`finish`, and `emit_programs` and `emit` on six post-processors),
`a_bottom_rough_listed_before_the_top_finish_warns`,
`a_tabbed_profile_through_a_skin_exports_and_an_untabbed_one_does_not`,
`cuts_that_name_no_model_are_counted_on_every_path` (a frame cut out
with and without tabs, cuts across both tabs, a Drill through both, a
far Pocket: every path, and `Solid::pieces`),
`holding_and_the_simulated_stock_agree` (`dc_sim::Solid::pieces` on
the three shapes, both flips) and
`a_fin_at_the_edge_line_holds_nothing`; `tests/cli/sides.rs` has
`a_loose_part_is_not_exported` (`export`, `export --side` both sides,
six post-processors, no file written; `check`) and
`a_frame_cut_out_round_the_part_is_not_exported`.

**The stock from both faces (slice 31)** `dc_sim::solid::`
`a_cell_is_open_where_the_faces_meet`, `under_is_the_mirrored_cell`,
`pieces_are_joined_edge_to_edge`; `dc_job` `tests/simulate.rs`:
`the_ball_stands_within_tolerance_on_both_faces`,
`the_cut_round_the_ball_is_open_except_at_its_tabs` (one piece, and
with a tab removed from the fields by hand the ball is a piece of its
own; acc 200, 203), `playback_through_the_turn_ends_where_the_build_
ends` (acc 203), `a_gouge_on_the_bottom_is_the_bottoms` (acc 203),
`a_band_left_is_uncut_on_both_faces` (acc 199),
`the_bottom_programs_cut_the_underside_of_turned_stock` (each written
bottom program parsed back and simulated; acc 204);
`tests/cli/simulate.rs`: `side_writes_one_faces_picture`.
As built: `dc_sim::solid::tests::` has the three, with
`under_is_within_a_cell_on_a_board_of_part_cells`,
`the_volume_where_the_faces_pass_each_other_is_counted_once`,
`a_solid_cut_from_the_top_alone_is_the_heightfield` and
`faces_of_different_stocks_are_refused`. The `dc_job` tests are in a
file of their own, `tests/two_faces.rs`, on 2.5D operations of both
sides and both flips: `a_one_sided_project_plans_and_is_asked_as_
before`, `the_plan_has_the_turn_between_the_sides`,
`pockets_from_both_sides_meet_or_leave_their_web` (the through cut and
the web against their closed forms; each face's design and uncut
material), `a_bottom_hole_mapped_back_is_where_the_top_sees_it`,
`a_cut_through_from_the_bottom_is_open_and_its_tabs_stand_at_the_top`
(a move below the bed of the turned stock; a Profile's tabs; the part
a piece of its own without them),
`the_turned_project_simulates_to_the_mirrored_solid`,
`playback_through_the_turn_ends_where_the_build_ends` (acc 203),
`a_gouge_on_the_bottom_is_the_bottoms` (acc 203, with a Pocket into a
cube's underside) and
`the_bottom_programs_cut_the_underside_of_turned_stock` (acc 204, for
a Pocket and a Drill on three post-processors). `tests/cli/simulate.rs`
has `a_two_sided_project_is_reported_and_pictured_a_side` beside
`side_writes_one_faces_picture`. **Waiting:** on slice 28,
`the_ball_stands_within_tolerance_on_both_faces`,
`a_band_left_is_uncut_on_both_faces` (acc 199) and the ball and the
spoon in `the_bottom_programs_cut_the_underside_of_turned_stock`; on
slice 29, `the_cut_round_the_ball_is_open_except_at_its_tabs` (acc
200, 203) and a model tab's body in `Solid::pieces`. *Done (slice 33's
run, on the tree joined with slice 29):* both in `tests/two_faces.rs`,
the second as `a_model_tabs_body_stands_between_the_faces_and_joins_the_pieces`.

**The window, simulate (slice 32)** `dreamcarve_app`
`tests/sides.rs`: `the_turn_marker_stops_playback_once`,
`the_bottom_view_is_a_preset` (acc 207),
`a_frame_shows_an_opening_and_the_tabs` (skipped with no adapter),
`gouges_are_listed_by_side`.
As built: those four, with `the_side_switch_and_the_timeline_agree`;
the frame's opening is one the bottom side makes alone (the recess cut
through), seen open from the Top and from the Bottom and closed again
at the turn, and its tabs are the cut-out's, a Profile's (a model's
tabs are slice 29's). The model under them is `dc_app`
`tests/sim_sides.rs`: `a_two_sided_job_holds_a_field_a_face` (each
face the engine's own build of its side's runs; reuse a face),
`a_one_sided_job_is_built_and_played_as_before`,
`the_clock_is_the_top_then_the_bottom_and_a_seek_is_a_play` (both
flips; a seek from the end and from the start against the stock played
to the same time, within 10⁻⁹ mm and run for run),
`playing_stops_once_at_the_turn`,
`scrubbing_back_across_the_turn_restores_the_top_alone` (the bottom
face uncut to the bit), `the_side_and_the_clock_agree`,
`the_underside_is_the_bottom_face_at_the_turned_cells` (every cell
against `Turn::point` and `Solid::under`, a board of part cells, and
the changed cells followed through a playback),
`the_bottom_view_looks_up_at_the_stock_as_it_lies_turned_over`,
`the_rows_have_the_turn_between_the_sides` and
`gouges_and_uncut_material_are_listed_by_side`; and
`dreamcarve_app::sim::renderer::tests::`
`the_underside_is_sent_on_the_top_faces_cells`, with the globals' new
words in `the_globals_match_the_shader`. One-sided invariance of the
picture: the 40 pictures of `phase6_review` (the plaque, the sign and
the inlay on the Simulate step, both themes), taken by the build
before this slice and by this one into a scratch folder, are the same
bytes. No committed picture is taken again.

**Holes, tabs and the error in the window (slices 33, 34)** `dc_job`
`sides::` `holes_are_mirror_pairs_clear_of_every_outline`,
`no_room_is_refused`, `the_drill_stays_within_the_allowance` (S2),
`a_project_with_no_pair_gets_the_hint`; `dreamcarve_app`
`tests/sides.rs`: `add_alignment_holes_is_one_undo_step`,
`a_model_tab_has_a_thickness` and
`the_loose_error_is_on_its_operation` (acc 207). As built (slice 33):
the four `dc_job` tests are `sides::holes::tests` (with
`a_shape_in_the_way_moves_both_holes_of_a_pair` and
`lines_too_near_each_other_give_one_pair`), but
`the_drill_stays_within_the_allowance`, which is `tests/sides/holes.rs`
on the written programs of three post-processors (with
`the_alignment_drill_needs_its_tools_plunge_rate`); Centre in thickness
is `tests/sides/centre.rs` (the lens, the ball and the spoon against
their closed forms); `dc_app` `tests/sides.rs` holds both commands'
undo steps and refusals, and `dreamcarve_app` `tests/sides.rs` adds
`centre_in_thickness_is_in_a_models_properties`.

**Links and copies (slice 35)** `dc_job::model::`
`an_updated_model_keeps_its_tabs_by_fraction` (a file 1.5 times the
size: four tabs at the same fractions within 10⁻⁶, both sides'
operations kept; acc 206), `a_new_first_vertex_does_not_move_a_tab`;
`dc_app::command::copies::` `a_copy_carries_its_tabs_and_both_sides`
(functional 170). As built: the `dc_job` tests are in
`model/tests/tabs.rs` with
`a_tab_with_no_outline_to_stand_on_is_the_validation_problem`; the copy
test is `dc_app` `tests/sides.rs` (Duplicate linked and owned, undo and
redo, a paste into one side and into two).

**The test part and the pictures (slice 36)** `dc_job`
`tests/sides.rs`: `the_spoon_exports_on_six_posts_and_both_splits`
(acc 204); `dreamcarve_app` `tests/review.rs`: `two_sided_review`
(every state of acceptance 207, into `docs/specs/phase-7/review/`).

## Slices

Ordered; brackets are dependencies. Each ends with the gate green and
a row in `docs/phase-7-worklog.md`. Two worktrees and two agents at a
time: slices on one line of the table at the end can run together,
and the files they mainly touch do not overlap.

23. **Sides in format 33.** `Face`, `Flip`, `Sides`, `face` on every
    operation and on `PlacedTab`, `past_edge_mm`, `ModelTab`,
    `Model::seen_from`, validation, the fixture. Nothing reads them
    yet: a two-sided project, and any bottom-side operation, is refused
    by every generator and by the safety pass with "not built" ("Until
    a side can be cut"). *Files:* `dc-project` `side.rs`, `model.rs`,
    `model_data.rs`, `validate.rs`; `dc-cam` `context.rs`, `error.rs`;
    `dc-gcode` `safety.rs`, `error.rs`. [—]
24. **The shapes.** `lens`, `spoon`, `TwoFaced`. *Files:*
    `dc-geometry` `mesh/shapes.rs`, `transform.rs`. [—]
25. **The mirror.** `Turn`, `turned`, `on_side`, the turned model.
    *Files:* `dc-project` `side.rs`, `model_data.rs`. [23]
26. **Programs a side, 2.5D.** `dc_job::build` on views,
    `EmitOp::side`, setups, names, the header lines, S28, `export
    --side`. Usable from here: a pocket on the back of a profiled part,
    from the CLI. Surface operations on the bottom are still refused.
    *Files:* `dc-job` `build.rs`, `names.rs`, `summary.rs`, `sides.rs`;
    `dc-gcode` `emit.rs`, `safety.rs`, `error.rs`; `dc-cam` `run.rs`;
    `dreamcarve` `cli.rs`. [25]
27. **The window, sides.** The Stock step's Sides, the switch, the
    Bottom view, the per-side list, Program Details. *Files:* `dc-app`
    `sides.rs`, `command*`, `scene.rs`, `steps.rs`; `dreamcarve-app`
    `panels/{project, operations, export_step}.rs`, `viewport/mod.rs`,
    `widgets/`. [26]
28. **Surfaces from below, and the edge line.** `Rim`'s lowest and
    `edge_at`, `past_edge_mm` in `continued_at`, both surface kinds on
    the bottom, the safety pass on six post-processors. *Files:*
    `dc-cam` `surface/{rim, mod}.rs`; `dc-gcode` `safety/tests`. [26,
    24]
29. **Model tabs in the surface.** Footprints, every strategy, S23 on
    a tab. *Files:* `dc-cam` `surface/boundary.rs` and the strategies'
    tests. [28]
30. **Never loose.** `left_beside`, `holding`, `PartLoose` in
    `project_checks` and in `emit_programs`, `part_on_one_tab`,
    `side_order`. *Files:* `dc-cam` `surface/held.rs`, `order.rs`,
    `warning.rs`, `error.rs`; `dc-job` `build.rs`; `dc-gcode`
    `emit.rs`. [29]
31. **The stock from both faces.** `dc_sim::Solid`, the plan's
    `turn`, the design a face, the report, the pictures, `simulate
    --side`. *Files:* `dc-sim`; `dc-job` `simulate*`; `dreamcarve`
    `cli.rs`, `simulate` command. [26; the tab tests wait for 29]
32. **The window, simulate.** Two fields in `Built`, the clock over
    two playbacks, the turn marker, the renderer, `View3::Bottom`.
    *Files:* `dc-app` `sim/`; `dreamcarve-app` `sim/`,
    `panels/simulate.rs`. [27, 31]
33. **Alignment holes and Centre in thickness.**
    `sides::alignment_holes`, the command, the hint, `ModelEdit::
    CentreInThickness`, their rows. *Files:* `dc-job` `sides.rs`,
    `model/edit.rs`; `dc-app` `command.rs`, `models.rs`;
    `dreamcarve-app` `panels/{project, model_properties}.rs`. [27]
34. **The window, tabs and the error.** The Tab tool on a model
    (`AddModelTab`, `UpdateModelTabs`), Thickness, Past the edge
    line's row, the loose error with *Place tabs*. *Files:* `dc-app`
    `command.rs`, `viewport/tabs.rs`, `editor/`; `dreamcarve-app`
    `viewport/tab_tool.rs`, `panels/operations.rs`. [27, 30]
35. **Links and copies.** Tabs through an update, tabs on a copy.
    *Files:* `dc-job` `model.rs`; `dc-app` `command/copies.rs`. [29]
36. **The spoon, the book and the exit.** The test part's project and
    its programs, the quick start and the chapter, the updated
    chapters, `CONTEXT.md`, ADR-0003's third amendment, the changelog,
    the review pictures, the exit audit. [23–35]

| Step | Worktree A | Worktree B |
| --- | --- | --- |
| 1 | 23 | 24 |
| 2 | 25 | — |
| 3 | 26 | — |
| 4 | 28 | 27 |
| 5 | 29 | 31 |
| 6 | 30 | 32 |
| 7 | 34 | 35 |
| 8 | 33 | 36's chapters, drafted |
| 9 | 36 | — |

26 and 30 both change `dc-gcode` `emit.rs`; 27, 33 and 34 change
`dc-app` `command.rs` and files under `panels/`; 26 and 31 change
`cli.rs`. Each of those sets is on different steps for that reason.
Slice 31's two tests of tabs are added once 29 is in.

## Open questions

Design questions, each with what this spec takes. 3 to 7 are places
where the functional spec is wrong or cannot be met as written; they
are the maintainer's to settle and are not reinterpreted silently.
On 2026-12-06 the maintainer agreed 1, 2 and 9 and settled 3 to 6 as
taken, and the functional spec was amended to say them. On 2026-12-07
they settled 7 (the band rule). The rest stand as taken until someone
asks.

| # | Question | Taken, and why |
| --- | --- | --- |
| 1 | Is a side a board, and does this need an ADR? | **Agreed 2026-12-06.** A side is not a board: a board is other stock with its own plan, a side is the same stock and shares one solid. It is like a board only at emission (a setup of its own). No new ADR: ADR-0003 is amended, and the mirror is ADR-0001 applied, not changed. |
| 2 | Format 33 or 34? | **Agreed 2026-12-06.** 33, no migration: 33 is unreleased, every new field is absent at its default, and a one-sided project must save nothing new (functional 169). 34, with a step that changes nothing, if `v0.7.0` is tagged first. |
| 3 | **Functional 155** refuses the switch back to One only "while the bottom side has operations". A model tab, a bottom-side Profile tab and a *Past the edge line* have no meaning with one side, and 169 says a one-sided project saves nothing new. | **Settled 2026-12-06** as taken; functional 155 and acceptance 195 now say it. The switch back is also refused while any of those exist, with the reason. Deleting them silently was the alternative. |
| 4 | **Functional 160 and 165 disagree.** 160 and 168 fix the cut order: all of the top, one turn, all of the bottom. Then a bottom rough can never be cut before a top finish, and the sequence 165 warns of (and open question 7 allows) cannot be written at all: it needs two turns. | **Settled 2026-12-06** as taken; functional 165, its open question 7 and acceptance 202 now say it. One turn, as 160 and 168 say. `side_order` is raised from the list's order, where a file can still say it, and tells the user the top is cut first. Acceptance 202 is carried in that reading. Either drop 165's second half, or allow more than one turn (a larger change: programs, the simulation and S29 all count turns). |
| 5 | **Functional 155 and 163 disagree** on tabs: "every placed tab belongs to one side", and a model's tab is left by both sides. And an Inlay's male board has no side, though S28 has every program name one. | **Settled 2026-12-06** for the tabs, as taken; functional 155 and 163 now say it: a tab on a model belongs to the model, a bridge both sides leave. A Profile's tab has a side; a model tab has none. A male program is of neither side, named `-male-` as now, with no side line. |
| 6 | **Functional 160: "every kind works on either side."** A Photo V-Carve carves a picture, and a bitmap is a rectangle with pixels and no transform: mirroring it means a mirrored reading of its pixels in every reader, or a second picture. A surface operation on a heightmap from below sees a flat face. | **Settled 2026-12-06** as taken; functional 160 now says it. Photo V-Carve on the bottom is refused (`photo_on_bottom_side`) in this sub-phase; every other kind works. A heightmap from below is its flat underside, which is true and is cut as a plane. The cost of the picture is a pixel rule with a flip in `dc-project`'s bitmap reader and its two users. |
| 7 | **Functional 162 on an upright edge.** "The line where the model is widest" is a band on a model with a wall at its outline. Read as the one-sided rim, neither side would cut the wall and the part would never come through. | **Settled 2026-12-07** by the maintainer (functional open question 11): the middle of the stock's thickness wherever the wall crosses it; where the wall lies wholly above or below the middle, the end of the wall nearest it: in the project's Z, `edge = clamp(mid-stock, lowest of the band, highest of the band)`. With the middle of the wall, taken from slice 28 until then, a wall mostly in the top half made the bottom side cut much deeper than it needed to; mid-stock makes both sides' deepest cut as shallow as it can be. Where there is no band nothing changes, and a one-sided project keeps its rim. Built in `dc_cam::surface::rim::edge_of_band`, the middle from `Turn::mid_z_mm` ("The edge line, from both faces", the band rule's "As built"); held by `a_wall_is_cut_to_mid_stock_or_its_nearest_end_from_each_side` and `dc_job` `tests/sides/band.rs`. |
| 8 | What `holding` does not see. | Restated by slice 30 as built: it now counts every enabled operation of both sides, whatever it names, as what it may sweep, and holds a model only through stock joined to the remainder, so a Profile round a larger shape that encloses it, or a Pocket across its tab, is counted ("The part is never left loose", "As built"). Still open: a tab's strength is not judged beyond 0.2 mm of web and 2 mm of the outline; parts that are 2D shapes are not asked; what counts as the remainder (as built, the border cells no operation may cut, so facing the whole stock leaves none and refuses). Is a piece count in the Simulate step's Result, as a fact, wanted? |
| 9 | One held stretch: when is it "one tab"? | **Agreed 2026-12-06**, with the other thresholds of the never-loose check. When it is shorter than a quarter of the perimeter. A part held along half its outline by standing stock does not swing. The quarter is a judgement. |
| 10 | Does the 3D view turn the stock over at the marker? | **Decided 2026-12-07.** The picture stays in project space and the bottom's tool comes from below; the view goes to *Bottom* with the switch, and with the playback unless the user moved it by hand ("Visual design → Simulate"). |
| 11 | Angles on a bottom-side operation. | Read in the machine's frame for that side, so an operation moved across keeps its number and its direction in the wood is mirrored. The alternative, mapping the angle so the direction in the wood is kept, changes a setting behind the user's back. |
| 12 | The two faces' grids can be out of step by part of a cell. | Accepted: `Solid` is exact to one cell, which is the simulation's tolerance. Shifting the bottom's moves so the cells line up would also shift its design and its comparison. |
| 13 | Does the alignment-hole placement keep clear of shapes as well as models? | Yes, every closed shape that is not construction geometry: functional 159 says models, and a hole through a pocket's outline is no better. |
| 14 | A Profile's `PlacedTab` on a model through an update. | Unchanged in this sub-phase. Only model tabs are moved by fraction; doing the same for Profile tabs changes one-sided behaviour and wants its own decision. |
| 15 | An operation that reads another across the faces (found building slice 25). A Pocket's `rest_of` may name a Pocket of the other side, and validation's start-plane checks (`cleared_start_plane`) read the whole list, so a top Pocket can stand as the cleared floor of a bottom V-Carve. | **Built in slice 26.** A view holds one face's operations, so the generators never read across. `cleared_start_plane` counts only floors of the operation's own side, so validation, the generators and the safety pass agree in the project and in a view. A rest Pocket whose `rest_of` is cut from the other side is an error on it, by name, raised by `dc_job` before its view is cut; validation itself still accepts the file, so `validate` alone does not report it. |
