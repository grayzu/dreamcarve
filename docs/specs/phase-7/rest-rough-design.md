# Phase 7 addendum: Rest roughing for Surface Rough — Design Spec

**Status:** written 2026-12-13 against the phase 7 branch, with the
functional spec accepted the same day. A slice amends it in the commit
that changes what it describes.
**Functional spec:** `rest-rough.md` (capabilities 224–232, acceptance
249–257, S37, slices 62–64). It is the authority.
**Decision records:** ADR-0001 kept (everything here is areas and
heights, which the frame does not change). ADR-0002: format 34 gains an
optional field and no step. ADR-0003 kept.

## The field

`SurfaceRoughOp::rest_of: Option<OperationId>`, the last field,
`#[serde(default, skip_serializing_if = "Option::is_none")]`: absent from
the file when unset, so every file without it reads and writes
byte-identically. Format 34 is unreleased, so the field joins it with no
step. `v33_to_v34` gains `rest_rough::check_v33`
(`dc-project/src/migrate/rest_rough.rs`), as the other v0.7.1 features
have theirs: a file marked 33 whose Surface Rough holds `rest_of` is
refused. A twin carries `rest_of` across already: `twin::carried` maps
the key `rest_of` to the twin of the operation it names, whatever the
kind, and refuses one with no twin (`TwinRefusal::RestOf`).

## Validation

`Problem::SurfaceRestOfInvalid` (`surface_rest_of_invalid`, an error, at
`operations[<id>].rest_of`): `rest_of` does not name an earlier enabled
Surface Rough with the same targets on the same side (`face`). The
Pocket's `rest_of_invalid` keeps its words ("Pocket"), so the surface
one is its own problem with its own words. `dc-cam` refuses the same
with `CamError::SurfaceRestOfInvalid` before reading anything, for each
link of the chain. A chain cannot loop: every link is earlier.

## The chain

`rough::rest` (`dc-cam/src/surface/rough/rest.rs`, a child of
`rough.rs`, so it uses `Setup`, `level_areas_at` and `parts_of`
directly). `chain_of(project, op)` walks `rest_of` to the first rough:
`[root, …, reference]`. Only the root's levels and the reference's
areas are read (230: the reference's reach holds every earlier one's).

## Levels and the leftover

`level_areas` is split: `levels_for(setup, surface, part)` makes the
levels as today and `level_areas_at(setup, surface, whole, part,
levels)` the areas at any given levels; `level_areas` is the two in
turn, so a rough without `rest_of` is unchanged byte for byte.

Per part (the rest's own `parts_of`; the root and the reference are
taken with the part's targets, `whole` over all of theirs):

1. `z_k`: the root's levels (`levels_for` with the root's setup).
2. `L_k`: the reference's areas at the `z_k` (`level_areas_at` with the
   reference's setup), nested.
3. `Left_k`: `L_k` less its opening by `R + A`, taken
   `REACH_SHORT_MM` (0.01 mm) short, then opened by `OPENING_MM`
   (0.02 mm) (`rest::left_of`), so the reach is `open(L_k, R + A)` and
   its skin counts as reached (226). The ring round a model is exactly
   as wide as that rough's cutter and leave, so an inset by the whole
   of it leaves nothing; the short reach's skin along reached walls is
   what the second opening takes away. (Built so instead of
   `pocket::rest::left_by`, whose noise rule keeps a hairline skin
   joined to a cusp whole.)
4. The rest's levels: each `z_k`, and between `z_{k−1}` (the stock top
   for `k = 1`) and `z_k` the fewest evenly spaced levels so that no
   step exceeds the rest's own step-down; each tagged with its band `k`.
   Levels below the rest's own floor are dropped. At most `MAX_LEVELS`.
5. Its own areas at those levels (`level_areas_at` with its own setup,
   boundary, leaves and shadow): S24/S25 hold as for any rough.
6. At each level, `plan_level` with `LevelSettings::left = Some(Left_k)`
   (new field; every other caller passes `None`): for each own region,
   its tool-center region (inset by `r + a`) is kept within `r` of the
   pieces of `Left_k` whose box meets the region's
   (`rest::rest_centre`), and root rings wholly in air are dropped
   (`rest::in_air`), exactly as a rest Pocket's. The helper
   `level::rest_centres` is shared with `surface_rest_centres`, so the
   safety pass reads the generator's own centers.

`surface_rough_areas` gives a rest rough's own areas at its own levels
(step 5), so the safety pass holds it as any rough.

## Order, entries and links

Every level is planned and cut with descents from safe Z, and S9 is
checked per level as today (`check_level`). Then:

- **Inlets.** The union of every level's rest centers, in components:
  one inlet each. A block belongs to the component that holds its entry
  (the nearest, at a boundary).
- **By area** (the default for *Add rest rough*): each inlet is a shape
  of its own (`ShapeRef::profile` is the inlet's index), its passes its
  levels top down; the sequencer, full depth first, takes the nearest
  inlet next from where the last one ended (227).
- **By level**: one shape per part, its passes the levels, as a rough.
- **Later levels of an inlet** (by area). The first block of an inlet's
  next level is entered from the level above when the straight line at
  that level's height from where the tool ended to the block's entry
  lies inside what the inlet's blocks cleared there (their `cleared`
  areas) exactly: it crosses no edge of theirs and its points read
  every 0.5 mm are in them (`rest::line_within`). Reading it at points
  only let a link through a notch narrower than the step, which the
  safety pass refused on a real map; a test holds it. Its descent
  becomes a feed along that line and a straight plunge of one step at
  the plunge rate (S26), starting where the tool is, so the sequencer
  writes no link (`Link::None`). Otherwise it keeps its descent from
  safe Z. The Entry setting applies to each inlet's first level; a
  later level's step is plunged (a decision for the maintainer: a ramp
  inside an inlet narrower than 1.1 × the bit has no room anyway).
- Links within a level are the sequencer's: a stay-down only inside
  the union of two blocks' `cleared` areas, else safe Z.
- After sequencing: `limit_descents` (S26) and `check_on_stock`, then
  `check_rest_moves`, the generator's own S37 (below): a failure is a
  defect, `CamError::Internal`.

## Warnings

- `rest_of_clears_nothing` (existing) when the tool fits some level and
  no level has a rest center; then no moves.
- `surface_no_room` as for a rough; `surface_floor_collapsed` is not
  raised for a rest (a flat the rest does not cut is normal).
- **`rest_rough_slots`** (new `Warning::RestRoughSlots { op, places,
  deepest_mm }`, a Hint in `dc-job`'s tiers): a rest-center region at a
  level that loses at least `d/20 · d` of its area when opened by `d/20`
  holds a part narrower than `d/10` over a tool's length: a slot (an
  inlet narrower than `1.1 d`). Once per operation, with the number of
  inlets that have one and the deepest such level below the stock top.

## Generation dependency

`dc-app/src/generation.rs::reads_earlier` is already true for every
surface operation, so a rest rough is generated again whenever an
earlier operation (its reference among them) changes. A test pins it.

## The program and the setup sheet

Each program holding an enabled rest rough has, after the header's side
lines, the comment `( o3 Rough rest assumes o1 Rough was cut first )`
(the post's comment form, `comment_text`). `dc_job::report::notes` gains
the same sentence, with the names quoted, so `export` prints it and the
setup sheet and the window's *Program Details* repeat it.

## S37 in the export safety pass

`dc_cam::surface::surface_rest_centres(project, op) -> Option<Vec<
RestCenters { z_mm, centers }>>` (`None` for a rough with no `rest_of`).
`dc-gcode`'s `Held::Rough` gains them, each level's centers grown by
`S37_MARGIN_MM` (0.05 mm: the rounding, the chords and the booleans) and
joined where they overlap (two centers either side of a pinch grow into
each other) as areas, and a move must stay `S37_WALL_MM` (0.01 mm) inside them, so a
move that crosses their edge is caught. The centers are grown with
`dc_geometry::offset` in `dc-gcode`, not a generator's helper (the
S17 guard). Over every motion block of the span, rapids included, with its
ends in project space:

1. A rapid any part of which is below the stock top must not move in
   plan (beyond the plan slack): only straight up or down (S2 holds
   where it stops).
2. A feed below the stock top that does not descend lies, as a
   tool-center path, inside the centers of its level: the highest rest
   level at or below its lowest height.
3. A feed that descends lies inside the centers of some rest level at
   or below its lowest height: a plunge or ramp into an inlet.

A block that breaks one is `ExportError::RestOutsideItsAreas`
(`rest_outside_its_areas`), naming the line and the point. A link that
crossed from one inlet to another at a level fails 2; a rapid across
under the stock top fails 1; a diagonal feed between inlets fails 3,
since inlets are components of the union over all levels. The sabotage
tests build each.

## The cleanup after roughing (232)

`rough::terraces(project, op)` of a rest rough gives its chain root's
terraces, each with `reached: Vec<(Vec<Region>, f64)>`: for every rest of
the chain, its centers at that level (the rest levels hold every root
level) and its clearance `r + a`. `cleanup::clean` takes the leaves and
radius of the root (`rough::root_of`), and `Plan::level` widens
`allowed` by each pair, grown by its clearance less the finish's plus
the slack, as the root's own centers are. Without `rest_of` `reached` is
empty and nothing changes. `dc-job`'s `rough_cleared` skips a rest rough
(232).

## The window and the CLI

- **Rest of** row in the Surface Rough's Strategy group, after
  Step-over, as a Pocket's (`FieldKind::EarlierPocket`;
  `editor::earlier_pockets` offers, for a Surface Rough, the enabled
  Surface Roughs before it on its side). *None* by default, as a
  Pocket's; the editor's record holds the key as `null` when the file
  leaves it out, as it holds *Past the edge line* at 0.
- **Add rest rough** on a Surface Rough's row menu:
  `operations::add_rest_rough(project, id, tool)` gives one
  `Command::AddOperation` at the index after the rough: every setting
  copied, a new id, name "<name> rest", `rest_of` the rough, `order` By
  area, no twin (`Command::AddRestRough`). The menu item opens a list of
  the end mills and ball noses beside it, those smaller than the
  rough's first (`operations::rest_rough_tools`); choosing one applies
  the command (one undo step).
- CLI: `rest_of` in the file; `check` shows the problem and warnings.

## Slices

| # | Files | Tests (red first) |
| --- | --- | --- |
| 62 | `dc-project` model, migrate (`rest_rough.rs`), validate; `dc-cam` `pocket/level.rs`, `surface/rough.rs`, `surface/rough/rest.rs`, `error.rs`, `warning.rs` | `dc-cam/src/surface/rough/rest/tests.rs`: levels, leftover, zero recut, after-both, chains, slots, clears nothing, safe on uncut stock (generator side); `dc-project` round trip and v33 refusal; `dc-job/tests/rest_rough.rs`: the generated maps (inlets 0.4×–2.5×), the 252 fraction, simulation after both, regeneration |
| 63 | `dc-gcode` `material/surface.rs`, `error.rs`, `emit.rs`; `dc-job` `report.rs`, `build.rs`, `build/surface.rs`; `dc-cam` `surface/cleanup.rs` | S37 accepted and sabotaged (rapid across, feed across, diagonal), three post-processors, problems, twins, the program line, the cleanup following the rest (257), the mesh slot case |
| 64 | `dc-app` `editor`, `operations.rs`, strings; `dreamcarve-app` row menu; the book | the row offered and set, *Add rest rough* one undo step, the menu entry |

## What a rough could not reach (slice 69, amended 2026-12-14)

Functional spec capabilities 244–247.

- **`dc-cam`**, `surface/rough/rest/reach.rs` (a child of `rest`, so it
  uses `left_of`, `centres_at`, `chain_of` and the rough's `Setup`,
  `levels_for` and `level_areas_at`). `surface_unreached(project, op,
  stop)` gives `Unreached { regions, area_mm2, places, cuts_nothing }`
  and keeps each part's `Left_k` by level (private) for the share.
  `cuts_nothing` (capability 280, slice 71) is true when no level's
  `left_and_reached` reached anything: `left_of`'s reach, the area
  inset by `R + A` less `REACH_SHORT_MM`, is empty at every level.
  `rest_reach_share(project, rest, tool, of, stop)` makes the rest's own
  areas at the root levels with `tool` (`Setup::with_tool`,
  `Surface::of_rough_with`: the tool need not be in the project), its
  centers there with `centres_at`, grows them by `r + a` with
  `boundary::grown`, takes them from `Left_k`, joins what remains and
  drops pieces under `PLACE_MIN_MM2`. `stop` is asked before each part,
  before its levels' areas and before each level; `None` when it said
  stop. Nothing in a generator calls either.
- **`dc-job::reach`** re-exports them, with `rest_rough_of(rough, tool,
  id)` (what `AddRestRough` makes, which `add_rest_rough` now builds
  from) and `whole_percent`.
- **`dc-app::reach`**: `Ask` (`Unreached(op)`, `Share { rest, tool }`),
  `App::want_reach` (the frame's asks; a share asks for its read-out
  first), `reach_jobs(free)`, `reach_wants(key)`, `accept_reach`,
  `reach_unreached`, `reach_share`, `execute`. `unreached_line` takes
  the rough's Boundary: a rough that cuts nothing reads
  `unreached_cuts_nothing`, or under *To the model's edge*
  `unreached_cuts_nothing_edge` (slice 71). Keys: FNV of the
  operation's generation digest (the rest's own when the project has
  it, else the rough's), the rest record and the tool record. 64 kept.
  `candidates(project, library, of)` and `add_command`
  (`Command::AddRestRoughWithTool` for a library bit: the tool and the
  rest rough in one step). `Harness::reach` runs the jobs inline.
- **The shell**: `panels::reach::{ask, take}` (egui temp data);
  `shell::reach_worker::ReachWorker`, a thread per job, at most
  `MOST_AT_ONCE` (3), a stop flag each, the thread waking the window
  when done; `Shell::reach_busy`, which `tests/common::settle` waits on.
  The panel's line is under `rest_of`; *Add rest rough* is
  `panels::operations::rest_rough_items`; the Tool picker of a rest
  rough labels each candidate with its share (`rest_share_ask`). The
  tool library is read when the window opens and when its sheet closes.
- **Retired**: `Warning::RestRoughSlots`, `WarningCode::RestRoughSlots`,
  `rest::has_slot`, `SLOT_FRACTION` and the tier entry.
