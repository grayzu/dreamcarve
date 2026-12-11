# Phase 7 addendum: Twins and depths from the stock — Design Spec

**Status:** written 2026-12-10 against the phase 7 branch at
`632ef739` (format 33, unreleased), the day the functional spec was
accepted. A slice amends it in the commit that changes what it
describes.
**Functional spec:** `twins-and-through.md` (capabilities 188–199 and 223,
acceptance 220–229 and 248, S32, S33 and S36; renumbered 2026-12-10), accepted 2026-12-10.
**Augments:** `two-sided-design.md` (its "Handedness", "The part is
never left loose (S29)" and "The command line"), and `design.md`.
Slice numbers are the functional spec's, 46 to 51.
**Decision records:** ADR-0002: format 34, one step from 33, shared
with the contour heightmap (`contour-heightmap-design.md`, "Format
34"), which is built at the same time on another branch. ADR-0001 and
ADR-0003 unchanged; no new ADR.

## Overview

Two features that share a format bump and nothing else.

- **A depth is a choice, resolved in one place.** The five depth
  fields of the through-cut kinds hold a `Depth`: a number, Through,
  Leave *n* or To the middle. One function, `dc_project::resolve_depth_mm`,
  turns it into millimetres from the stock as it is now; every reader
  of a final depth (generation, the never-loose check, validation, the
  window's text, the summaries, the simulation's depths) calls it
  through `Operation::cut_depth_mm`, and nothing stores what it
  returns (S32). The Rust field is renamed `depth` so that every
  reader had to be revisited to compile; the file keeps the key
  `depth_mm` (open question 12).
- **A twin is a field and a rule.** Each operation may name one other
  as its `twin`. What the two share is everything but a short list of
  own keys, worked out from the operation's serialized form, so a
  field added later is shared without anyone remembering to list it
  (acceptance 221). One function copies the shared settings across
  (`dc_project::twin::carried`), and every place that makes, links,
  follows or checks a twin calls it: `dc_job::twins` for the window's
  commands and the CLI, the app's command pipe for "an edit of either
  is made to both", and validation for `twin_differs`.
- **The never-loose check asks of drawn parts** in two-sided projects
  (223, S36): the same cells, the same depths, a new list of parts.

Neither feature changes a project that does not use it: a file
without `twin` and with numeric depths saves to the same bytes but the
version, and every generator sees the same millimetres as before
(`Depth::Mm` resolves through `through_cut_depth_mm` exactly as the
old `cut_depth_mm` did).

## PureCutCNC sources

- `src/engine/operations/camPlan/createCamPlan.ts`, `featureDepth`:
  a depth measured from the stock bottom (`thickness − z_bottom`).
  Leave is that rule for the one case it is used for; its formula
  field (`src/types/project.ts:74`) is not evaluated there and is not
  ported.
- `src/store/slices/operationsSlice.ts`, `duplicateOperation`: a plain
  copy. Twins have no upstream.

## Data model

### dc-project (format 34)

```rust
/// crates/dc-project/src/depth.rs
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Depth {
    /// Below the face cut from, mm; the through-cut rule applies.
    Mm(f64),
    /// The stock's thickness, and on by the through-cut allowance.
    Through,
    /// Stops `leave_mm` above the far face.
    Leave { leave_mm: f64 },
    /// Half the thickness and past it by the allowance; two-sided only.
    Middle,
}
```

In the file (open question 12, confirmed): a number (or a length with
its unit, `"12.7 mm"`, `"1/2 in"`, as every `*_mm` field takes),
`"through"`, `"middle"`, or `{ "leave_mm": 0.5 }` whose value takes a
unit too. The words are lower case and exact; any other string is a
schema error at the field, as today. `save` writes a number, the two
words and the object, so a file round-trips to the byte.

`ProfileOp`, `PocketOp`, `DrillOp`, `BoreOp` and `EngraveOp` change

```rust
#[serde(rename = "depth_mm", deserialize_with = "depth::opt_depth")]
pub depth: Option<Depth>,
```

in the place `depth_mm` held, so the key order is unchanged. Inlay,
V-Carve and Photo V-Carve keep their numeric fields: their depths are
carving depths and take no choice (195).

Every operation kind gains, after `face`:

```rust
/// The operation on the other side whose shared settings are this
/// one's (capability 188); absent when none, as `face` is on the top.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub twin: Option<OperationId>,
```

on all ten kinds, so that a file naming a twin on a refused kind is
read and gets `twin_kind_refused` rather than a schema error (194).
`Operation::twin()` and `Operation::with_twin()` read and set it.

**Format 34.** `CURRENT_VERSION` becomes 34 and `STEPS` gains
`v33_to_v34`, which changes nothing. It refuses a "33" file that holds
what 33 cannot: an operation with a `twin` key, or a `depth_mm` that is
`"through"`, `"middle"` or an object. The refusal lives in its own
module, `migrate/twins_and_through.rs`, as one function the step calls
(`check_v33`), so that the contour heightmap's own check of the same
step (models of kind `contour`) and this one sit side by side when the
two branches meet: the merged `v33_to_v34` calls both, and nothing
else of either feature touches `migrate.rs`.

### The resolver (S32)

```rust
/// crates/dc-project/src/depth.rs
pub fn resolve_depth_mm(
    depth: Option<Depth>,
    thickness_mm: Option<f64>,
    two_sided: bool,
    allowance_mm: f64,
) -> Result<f64, Unresolved>;

pub enum Unresolved { Unset, NoThickness, MiddleOneSided }
```

| Depth | Resolves to | Unresolved |
| --- | --- | --- |
| `Mm(d)` | `through_cut_depth_mm(d, T, a)`; `d` with no thickness | — |
| `Through` | `T + a` | no thickness |
| `Leave { n }` | `T − n` (Leave 0 is `T + a`, Through) | no thickness |
| `Middle` | `T / 2 + a` | no thickness; one-sided |
| `None` | — | unset |

`Operation::cut_depth_mm(&self, stock: &Stock) -> Option<f64>` is the
one door: it applies the resolver to the through-cut kinds, returns the
carving depth of the others, and `None` where nothing resolves. The
old `Operation::depth_mm()` is removed; `Operation::depth()` returns the
choice for the few callers that show it. In `dc-cam`,
`context::cut_depth_mm` takes the `Option<Depth>` and the project and
maps `Unresolved` to `MissingDepth`, `MissingThickness` or the new
`CamError::DepthNeedsTwoSides`. Both faces resolve from one thickness,
so a side's view (`Project::on_side`) resolves the same number.

Resolution does not clamp. A `Leave` of the thickness or more resolves
to 0 or less, which validation refuses (`depth_leave_past_stock`) and
every generator refuses (a non-positive depth) before the safety pass
sees it; a plain number past `T + a` stays the number, refused by
validation (`depth_past_stock`), by generation (`BelowMaterialBottom`)
and by the safety pass (S1). Through never resolves past `T + a`,
Middle never past it while `a < T/2` (`depth_middle_through` refuses
the rest).

### Twins: shared and own (189)

`crates/dc-project/src/twin.rs` holds the rule, from the serialized
operation (a `serde_json::Map`, keys in declaration order):

- **Own keys**: `id`, `name`, `enabled`, `face`, `twin`, and a
  Profile's `tabs` (its tab request). Placed tabs are the project's,
  per side, and never copied.
- **Copied with a change**: `side` `left` ↔ `right` (an open path's
  side, so the twin cuts the same physical side of the line;
  `side/turn.rs` keeps the setting for a *moved* operation, which then
  cuts the other side); a Pocket's `rest_of` names the twin of the
  operation it names, and no twin is a refusal (`TwinRefusal::RestOf`).
- **Every other key is shared** and copied as it is.

```rust
pub fn carried(project: &Project, from: &Operation, onto: &Operation)
    -> Result<Operation, TwinRefusal>;      // onto's own keys, from's shared
pub fn first_difference(project: &Project, a: &Operation, b: &Operation)
    -> Option<String>;                       // the first shared key that differs
pub fn may_have_twin(op: &Operation) -> Result<(), TwinRefusal>;
```

`carried` serializes both, replaces `onto`'s shared keys with `from`'s
mapped ones, and deserializes; the round trip is exact (every value is
written as it is read). `first_difference` compares `carried(a, b)`
with `b`, so the swap and the `rest_of` mapping are not differences.

### dc-job

`crates/dc-job/src/twins.rs`, the one definition the window's commands
and the CLI call (as `sides::edits` is for sides):

| Function | Does | Refuses (`TwinError`, the window's words) |
| --- | --- | --- |
| `copy_to_other_side(p, id, linked)` | the twin (or an unlinked copy) at the end of the other side's list, same name, fresh id `op<n>`; a Through Profile or Pocket and its twin both To the middle (195) | one side; a refused kind; already twinned; a `rest_of` with no twin |
| `link(p, from, to)` | `to` takes `from`'s shared settings; both name each other | one side; same side; another kind; either twinned; refused kind; `rest_of` |
| `changes_on_link(p, from, to)` | the shared keys that linking changes on `to`, for the item's second line | — |
| `unlink(p, id)` | both keep their settings; neither names the other | not a twin |
| `delete_both(p, id)` | removes both | not a twin |
| `follow(before, after)` | for each pair in `after` that was a pair in `before`, when one changed its shared settings and the other did not, the other takes them (192) | — |
| `add_twins(p)` | a twin for each top-side surface operation with none (190's note) | one side |

`sides::move_to_side` refuses a twin (`SideEditError::Twinned`, *it is
linked to `<name>` on the bottom side: unlink it first*). Delete (the
app's `DeleteOperation`) clears the other's `twin`; Duplicate, Paste
and `AddOperation` clear the copy's.

`follow` is called at the end of `dc_app::Command::apply`, beside
`linked::share`, so every command that changes an operation, from the
editor's fields to a tool replaced or a shape deleted from targets, is
made to both in the same undo step. The CLI has no field setters; its
commands that change operations (`tabs`, `sides`) call `follow` too.

### Validation

New Problems, codes as the functional spec names them; each stands on
the operation's `depth_mm` (or `twin`) for `SourceMap::locate`:

| Code | Severity | When |
| --- | --- | --- |
| `depth_past_stock` | error | `Mm(d)`, `d > T + a + EPS` |
| `depth_leave_past_stock` | error | `Leave { n }`, `n ≥ T` (and `n < 0`) |
| `depth_middle_through` | error | `Middle`, two-sided, `a ≥ T / 2` |
| `depth_middle_one_sided` | error | `Middle` in a one-sided project |
| `depth_choice_refused` | error | Through, Leave or Middle on a countersink Drill; Middle on an Engrave |
| `depth_short_of_through` | warning | `Mm(d)`, `T − 1 mm < d < T − EPS` (slice 50; `dc_project::SHORT_OF_THROUGH_MM`), its field offering *Make it Through* and *Leave this much* |
| `twin_broken` | error | one per sentence of 199 |
| `twin_kind_refused` | error | a twin on a V-Carve, Engrave, Inlay or Photo V-Carve |
| `twin_differs` | error | `first_difference` is `Some` |

`depth_choice_refused` is this design's: 196 refuses those choices in
the window, and a file needs a Problem to say so. With no thickness,
Through, Leave and Middle raise nothing of their own:
`stock_thickness_unset` is the one error (197).

`twin_broken` carries a `TwinBreak` naming the operations, worded as
199 gives each case: `NotNamedBack`, `NamedByTwo`, `NoSuchOperation`,
`SameSide`, `DifferentKinds`, `OneSided`. It is raised once per
operation concerned.

### The drawn-part never-loose check (223, S36)

`dc_cam::surface::holding` asks of models today. It gains drawn parts:

- **Which.** `drawn_parts(project)`: for each enabled Profile set
  Outside or On the line, each target instance whose definition is not
  a model, its closed placed paths nested into regions
  (`dc_geometry::nest`); for each enabled Pocket, the holes of its
  targets' nested regions (an island the Pocket clears round). One
  part per instance (several regions when it is in pieces), the
  Profile that cuts round it remembered for *Place tabs*: the first
  such Profile, in cut order, whose side frees it, else the first.
- **How.** The same `Grid`: every enabled operation is cut in, in cut
  order, at its resolved depth, and each point of the part's outline is
  asked as a model's is. A drawn part's inside is not marked as the
  part, as a model's solid is: it is stock the operations may cut, and
  a model or a part inside a drawn frame is asked as before. A
  Profile's placed tabs rise over their cells (`ProfileTab`), and a
  tab request is placed first (`placed_tabs::place_requests`), as every
  generator places it. A Profile whose cut, its tool and a lead's arc
  and a cell, reaches the stock's edge cuts out the board itself, held
  by what holds the board: its target is not asked (open question 6).
- **What it says.** `Holding` gains `part: Part` (`Model` or
  `Shape { profile }`). `Holding::loose` returns
  `CamError::ShapeLoose { op, name, instance, instance_name, profile }`
  for a shape; `dc_gcode`'s emitter returns `ExportError::ShapeLoose`
  (it asks `holding` itself, so every path that writes refuses);
  `dc_job::build` adds it as an error finding on the freeing operation
  and the shape, with the Profile, so the window's *Place tabs* on it
  edits that Profile's tabs (`Action::EditOperation` of the Profile,
  its Tabs group open) instead of a model's.
- **Sabotage.** A test (`drawn_parts_are_asked`) builds the two-sided
  tab-less cut-out and asserts `ShapeLoose`; with the parts list made
  empty under the `cfg(test)` switch `holding::ask_drawn_parts(false)`
  the same project exports, which the test asserts too, so a change
  that drops drawn parts from the check fails it by name.

One-sided projects return early as before; a two-sided project with
every enabled operation on one side asks nothing (`holding`'s rule).

## The window

### The depth field (196, 197)

`dc_app::editor::depth` (new module) holds what the panel draws, as
pure functions:

- `shown(project, op, units) -> Shown`: the field's number (the
  resolved depth, `None` when unresolved) and its muted prefix:
  *Through ·*, *Leave 0.50 mm · … deep*, *To the middle ·*, or none;
  *needs the stock's thickness* when unresolved for want of it.
- `menu(project, op) -> Vec<Choice>`: *Depth*, *Through*, *Leave at the
  bottom*, and in a two-sided project *To the middle*, each with its
  one line and ticked when chosen; absent for a countersink Drill and,
  without *To the middle*, an Engrave.
- `typed(project, op, text, units) -> Result<Depth, String>`: the words
  (`through`, `stock`, `stock - n`/`stock − n` with any length,
  `middle`/`mid` two-sided) read before `formula::evaluate`; `stock +`
  and `middle ±` refused with 196's words; else the sum as a number.

The panel (`dreamcarve-app/src/panels/editor.rs`) draws the depth row
as today's length field with the prefix painted inside its left edge
in `text_secondary`, and a 32 × 32 quiet `Icon::Ellipsis` button at
the row's right end whose popup lists the choices with
`Icon::SquareCheck` on the chosen one: the Targets row's form
(`editor.rs`, the `EditorTargetsMenu` button). Choosing *Leave at the
bottom* sets `Leave { 0.5 mm }` (1/32 in in inch projects) and gives
the field focus.

### The Stock step's list (198)

`dc_app::sides::went_short(before, after) -> Vec<(OperationId, String,
f64)>`: each operation whose plain depth was a through cut at the old
thickness and is not at the new one, with what it now leaves. The
Stock step keeps the last thickness change's list in the app state
(cleared on any other command) and draws it under the thickness field
with **Make it Through** per row and for all, each `Command::SetDepths`
(one undo step).

### Twins (190, 192, 193)

New `Command`s, each one undo step through `dc_job::twins`:
`CopyToOtherSide { id, linked }`, `LinkTwins { from, to }`,
`Unlink(id)`, `DeleteBoth(id)`, `AddTwins`, `AddOnBothSides(Operation)`
and `SetDepths(Vec<(OperationId, Depth)>)` (*Make it Through*, *Leave
this much*, and the Stock step's list).

- **Row menu** (`panels/operations.rs`, the context menu): *Copy to the
  other side* (or *…, to the middle*), *Link to…* (a submenu: each item
  the other side's operation, its second line the count of changes),
  *Unlink*, *Delete both*; disabled items carry their reason as hover
  text.
- **Row**: a `Icon::Link` glyph before the name and the other side in
  muted text; its hover names the twin; a click selects the twin and
  turns the side switch.
- **Editor strip**: one line under the header, *Twin of `<name>` on the
  bottom side. Changes here change both, except the name, on/off, list
  place and tabs.*, with **Go to twin** and **Unlink**.
- **Add**: in a two-sided project, *Surface Rough on both sides* and
  *Surface Finish on both sides*.
- **Add twins** note: above the list when two-sided and a top-side
  surface operation has no twin, with a close button (dismissal kept in
  the app state for the session).
- **Design Tree hover**: the operations that cut a shape are listed
  with their side in a two-sided project.

As built (slice 49, 2026-12-10): the pure functions are
`dc_app::twins` (`menu`, `mark`, `strip`, `fix`, `add_twins_note`,
`both_sides_kinds`, `add_on_both_sides`, `listed_name`), and the
commands are `Command::CopyToOtherSide`, `LinkTwins`, `Unlink`,
`DeleteBoth`, `AddTwins`, `AddOnBothSides(Box<Operation>)` and
`TakeTwinSettings(id)`, the last the fix of `twin_differs` (*Take the
top's* is `TakeTwinSettings` of the top twin: its twin takes its shared
settings, `dc_job::twins::take`). `SetDepths` carries the operations
whole, as slice 47 built it. Three departures from the text above:

- *Copy to the other side* leaves the side switch and the editor where
  they were: the editor shows the side shown
  (`App::keep_to_side`), so the twin is not opened; the original's
  editor strip names it, and its row's glyph opens it.
- *Copy to the other side* and *Link to…* are on the row's menu only,
  not in the editor's header: the header stays as phase 4 made it.
- A broken link's fixes stand under the editor's header, an error strip
  with validation's words, *Unlink* and, for `twin_differs`, *Take the
  top's* and *Take the bottom's*; the Warnings drawer lists the error
  as before.

The empty depth field's one-click offers (capability 195) are
`editor::depth::offers`: *To the middle* first in a two-sided project,
then *Through*, as secondary buttons under the field, each named *Set*
and its choice for assistive tools.

## The command line (199)

- `dreamcarve sides copy <dcv> <op> [--unlinked]`: `copy_to_other_side`;
  prints *made `<new>` (`<name>`) on the bottom side, the twin of
  `<op>`*.
- `dreamcarve sides link <dcv> <op> <other>`: `link(op, other)`;
  `<other>` takes `<op>`'s settings; prints what changed.
- `dreamcarve sides unlink <dcv> <op>`.
- `sides move` refuses a twin with the window's words.
- Refusals exit 1, usage errors 2. `check` lists every Problem above.
- `init`'s closing line gains *A depth of `"through"` cuts through the
  stock, whatever its thickness.*

## Module layout

| File | Slice | What |
| --- | --- | --- |
| `dc-project/src/depth.rs` (+ `depth/tests.rs`) | 46 | `Depth`, serde, `resolve_depth_mm` |
| `dc-project/src/migrate/twins_and_through.rs` | 46 | the 33 → 34 check |
| `dc-project/src/validate/depths.rs` | 46, 50 | depth Problems |
| `dc-project/src/twin.rs` (+ tests) | 48 | shared and own, `carried`, `first_difference` |
| `dc-project/src/validate/twins.rs` | 48 | twin Problems |
| `dc-cam/src/context.rs`, generators | 46 | depth through the resolver |
| `dc-cam/src/surface/held.rs`, `held/drawn.rs` | 48 | drawn parts |
| `dc-gcode/src/emit.rs`, `error.rs` | 48 | `ShapeLoose` |
| `dc-job/src/twins.rs` (+ tests) | 48 | commands |
| `dreamcarve/src/sides.rs`, `cli.rs`, `init.rs` | 47, 48 | CLI |
| `dc-app/src/editor/depth.rs` | 47 | the field's text, menu and words |
| `dc-app/src/command/twins.rs` | 49 | commands |
| `dreamcarve-app/src/panels/{editor,operations,side}.rs` | 47, 49 | the window |
| `docs/book/src/user-guide/{operations,two-sided,cli…}.md` | 51 | the book |

## Test plan

Each slice's first commit adds its tests, failing; the second makes
them pass. Fixtures and programs committed before this addendum stay
byte-identical; `format_33_fixtures_load_unchanged` loads every
committed `.dcv` and saves it, asserting the bytes differ only in the
version line.

| Slice | Tests (file: names) |
| --- | --- |
| 46 | `dc-project/src/depth/tests.rs`: `each_form_reads_and_writes`, `inch_leave_reads`, `unknown_word_is_refused`, `through_resolves_to_thickness_plus_allowance`, `leave_resolves_from_the_far_face`, `leave_zero_is_through`, `middle_resolves_to_half_plus_allowance`, `middle_one_sided_is_unresolved`, `no_thickness_is_unresolved`, `number_keeps_the_through_cut_rule`; `dc-project/tests/format_34.rs`: `format_33_fixtures_load_unchanged`, `v33_with_twin_or_word_is_refused`, `v34_fixture_round_trips`, `v35_is_refused`; `validate/tests.rs`: one per depth Problem and none on any committed fixture; `dc-job/tests/depths.rs`: `through_writes_as_typed_thickness` (5 kinds, mm and inch, allowance 0 and 0.2, both faces, six post-processors), `deepest_z_is_bottom_minus_allowance`, `thickness_change_follows_through_and_leave`, `leave_cuts_from_the_far_face`, `middle_from_both_faces_overlaps_by_twice_the_allowance`, `safe_z_and_feeds_unchanged` |
| 47 | `dc-app/tests/depth_field.rs`: `shown_text`, `menu_choices_one_and_two_sided`, `typed_words`, `stock_plus_refused`, `middle_arithmetic_refused`, `number_replaces_choice_one_undo`, `went_short_list_and_make_through`; `dreamcarve/tests/cli.rs`: `init_says_through` |
| 48 | `dc-project/src/twin/tests.rs`: `own_keys_stay`, `left_right_swap`, `rest_of_maps`, `every_shared_key_is_carried` (generated from each kind's serialized form); validation: one per `twin_broken` case, `twin_kind_refused`, `twin_differs`; `dc-job/tests/twins.rs`: `copy_each_kind`, `copy_refused_kinds`, `copy_through_makes_middle`, `bottom_twin_matches_hand_mirror` (1e-6 mm), `follow_edits_both`, `own_fields_stay_apart`, `unlink_delete_both_link`, `move_refused`, `twins_write_as_duplicate_and_move` (six post-processors); `dc-job/tests/sides/drawn_parts.rs`: `tabless_two_sided_cut_out_refused_on_every_path`, `tabs_hold_it`, `leave_holds_it`, `pocket_island_is_a_part`, `one_sided_unchanged`, `drawn_parts_are_asked` (sabotage); CLI: `sides_copy`, `sides_link`, `sides_unlink`, `sides_move_refuses_twin` |
| 49 | `dc-app/tests/twins.rs`: the commands through `App::run`, one undo step each, undo to the byte; `dreamcarve-app/tests/twins.rs` (kittest): the row glyph and menu, *Link to…*, the editor strip, the *Add twins* note and *on both sides*, the depth ⋯ menu and its prefix, the empty depth's offers, the Stock step's list |
| 50 | `validate/tests/depths.rs`: `depth_short_of_through_*`; `dc-app/tests/depth_field.rs`: `short_of_through_offers_through_and_leave_this_much`; `dc-job/tests/twin_programs.rs` (six post-processors): `a_drawn_part_is_refused_and_held_on_six_posts`, `a_middle_pair_follows_the_thickness_on_six_posts`, `an_open_paths_twin_writes_as_one_swapped_by_hand` |
| 51 | `mdbook build`; the book's examples checked by `dreamcarve/tests/book.rs` where one exists |

## Steps

| Step | Slice | Red commit | Green commit |
| --- | --- | --- | --- |
| 1 | 46 | depth forms, resolver, format 34, depth Problems, emitted moves | `Depth`, resolver, every reader, step, Problems |
| 2 | 47 | field text, menu, words, Stock list, `init` | `editor::depth`, panel, Stock list, CLI line |
| 3 | 48 | twin rule, Problems, `dc_job::twins`, drawn parts, CLI | the same |
| 4 | 50 | `depth_short_of_through` | the warning |
| 5 | 49 | window commands and panels | the same |
| 6 | 51 | — | the book |

Slice 50 is built before 49: it is small and model-only, and 49 is the
largest.

## Open design questions

| # | Question | Proposed |
| --- | --- | --- |
| 1 | `depth_choice_refused`, a Problem the functional spec does not name, for a file that sets Through on a countersink Drill or Middle on an Engrave. | Add it (error at the field). |
| 2 | *Leave at the bottom* from the menu: which skin does it start with? | 0.5 mm (1/32 in in an inch project), the field focused to change it. |
| 3 | `follow` when both twins changed their shared settings in one command, differently (no command does today). | Leave both; `twin_differs` stands and the user chooses. |
| 4 | Is a Pocket's island a drawn part when the Pocket does not reach the far face from either side? | It is asked; a skin holds it all round, so nothing is raised. |
| 5 | The Profile *Place tabs* goes to for a `shape_loose`: the one on the freeing side. | The first Outside/On Profile of the freeing side that targets the shape, else the first of any side. |
| 6 | A cut-out as large as the board, its cut reaching the stock's edge: the conservative model finds no uncut border to hold it. | Not asked: it is held by the clamps that hold the board. Found when the quick start's plaque was made two-sided. |

The maintainer's answers of 2026-12-11 (functional spec, open
questions 17–19): *To the middle* cuts past the middle by the
through-cut allowance from **each** side, so a pair overlaps by twice
it, as built; question 6 is agreed (a cut-out whose cut reaches the
stock's edge is not asked, and the book says so as a limit of the
check); and a Profile's tab request counts for the drawn-part check,
placed first as every generator places it.
