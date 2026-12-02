# Golden corpus

The golden corpus is PureCutCNC's own output for a set of small projects,
committed to this repository, and RasterCarve's for the Photo V-Carve.
`cargo test` compares DreamCarve's program for the same project against
it. It is how a port proves it matches PureCutCNC, and how a Y-up mistake
is caught (see [Porting](porting.md)).

Node (or, for the photo cases, Python and a RasterCarve checkout) is
needed only to capture a case. Running the comparison needs Rust alone.

## Where things are

| Path | What |
| --- | --- |
| `tools/parity/cases/<case>.camj` | The PureCutCNC project for each case. |
| `tools/parity/cases/<case>.notes.md` | Notes copied into the case README: the equivalent DreamCarve project, the tolerance, and every known difference. |
| `tools/parity/capture.ts` | Runs PureCutCNC's engine on a case and writes its output. |
| `tools/parity/photo/` | `capture.py`, which runs RasterCarve's command line for a photo case, its own tests, and each photo case's notes. |
| `tests/golden/<case>/` | The captured output: `program.nc` (G-code), `toolpath.json` (PureCutCNC's toolpath, Y-down; not for the photo cases), and `README.md` (the PureCutCNC or RasterCarve commit and the notes). |
| `tests/golden/<case>/dreamcarve.dcv` | The equivalent DreamCarve project, for the phase 2 and phase 3 cases. Written by hand, not captured. |
| `crates/dc-gcode/tests/golden.rs` | One test per case. The phase 1 tests build their DreamCarve project in Rust; the later tests load `dreamcarve.dcv`. `phase_1_and_2_cases_are_unchanged` runs the phase 1 and 2 cases and checks that every directory under `tests/golden/` but `smoke` and the `post-*-coaster` cases has a test. |
| `crates/dc-gcode/tests/golden/harness.rs` | The comparison, and the `Difference`s. |
| `crates/dc-gcode/tests/golden/vcarve.rs`, `photo.rs` | The V-Carve comparison in three dimensions, and the Photo V-Carve's groove by groove. |
| `crates/dc-cam/tests/surface_golden.rs` | The surface cases, compared at the toolpath: `toolpath.json` against the generator's own. The Surface Rough cases (`surface-*-rough`) level by level. Since surface operations export (phase 7, slice 12), `golden.rs` also writes the four surface cases through the safety pass, and holds each rough's program to `program.nc` in its levels, to 0.001 mm; where the rings run stays compared here. The Surface Finish cases (`surface-*-parallel`) pass by pass: the layout of the passes exactly, and their heights within the bound each case's README states, since DreamCarve samples a model conservatively and rides at or above PureCutCNC. The models are written by `tools/parity/mesh-export.ts`. |

## The cases

| Case | Covers |
| --- | --- |
| `profile-outside-rect` | Outside Profile of a 100 × 50 mm rectangle, off-centre, so a lost Y flip moves every point. |
| `profile-inside-circle` | Inside Profile of a 60 mm circle, 10 mm deep in 4 mm passes: the last pass is shallower. |
| `profile-ring` | A circle in a circle: the inner one cut as a hole. PureCutCNC needs two operations for what DreamCarve does in one. |
| `profile-tabs-circle` | The coaster: a 90 mm circle with four rect tabs. |
| `pocket-offset-rect` | Offset Pocket of a 60 × 40 mm rectangle. |
| `pocket-offset-island` | Offset Pocket round a circular island: each ring starts at its nearest point, on an arc too (#196). |
| `pocket-raster-0deg`, `pocket-raster-45deg` | Raster Pocket at 0° and 45°. The `.camj` says −45°: PureCutCNC's angles are mirrored by its Y-down frame. The scan starts at the machine-frame top, PureCutCNC's Y-down `minY` (#195). |
| `pocket-rough-then-rest` | A rough leaving 0.5 mm, then a rest Pocket with a smaller tool, in one program with `M6`. |
| `drill-simple`, `drill-peck` | Four holes drilled in order, simple and peck. |
| `engrave-open-closed` | Engrave of an open polyline and a closed rectangle. |
| `profile-ramp`, `profile-helix-inside` | Profile entries: a ramp on an outside cut, a helix on an inside one. |
| `profile-lead` | Lead-in and lead-out arcs on an outside Profile. |
| `profile-dogbone` | Dogbone relief on an inside Profile. |
| `order-full-depth-first`, `order-pass-first` | Three parts with holes, in two operations, compared in order. |
| `vcarve-medial-rect`, `vcarve-medial-square`, `vcarve-medial-circle`, `vcarve-medial-ring`, `vcarve-medial-l`, `vcarve-medial-triangle` | Medial V-Carve of simple shapes: spine and corner tips, diagonals, a circle that collapses to one plunge, an island, a junction with a reflex corner, three arms. Each is clamped within the bench bit's cone. |
| `vcarve-medial-text-rag` | Medial V-Carve of the outline text "Rag", the polygons of `tests/fixtures/vcarve/rag.json`. |
| `vcarve-offset-square` | Offset V-Carve of a square: rings 1 mm apart. |
| `photo-raster-inch`, `photo-raster-metric` | Photo V-Carve, captured from RasterCarve: see [Photo V-Carve cases](#photo-v-carve-cases). |
| `smoke` | The phase 0 check that capture runs and is repeatable. No test compares it. |

The `post-*-coaster` cases are different: DreamCarve captured them itself,
after their post-processor definitions were checked against the
controllers' documentation. `crates/dreamcarve/tests/cli.rs` compares them
byte for byte. Each one's `README.md` says how.

Each case's `README.md` lists its known differences from PureCutCNC. Read
it before you change the case or the code it covers.

## Run the comparison

```sh
cargo test -p dc-gcode --test golden
```

It also runs as part of `cargo test --all`.

## What the harness checks

`harness::check` generates every enabled operation of the case's project
and emits them as one program, with `T<n> M6` between tools, as
`dreamcarve export --one-program` would. It reads both programs back as a
controller would and compares them in the machine frame they share:

1. **Safety** on both programs: no Z below the stock bottom minus the
   allowance, and every cut at one of the project's tool rates. A rapid
   that moves in XY must be at or above safe Z. A Drill may also rapid
   straight down to its retract height, and inside its hole between pecks.
2. **Levels.** The Z values of the cutting passes are the same.
3. **Moves per level, after start alignment.** Each run of horizontal
   cuts is split into three kinds of move. *Loops* end where they began: a
   lap, a pocket ring. *Links* are single moves from the end of one loop
   to the start of the next. *Open paths* are the rest: an engraved line,
   raster lines. At each level, every point of every loop and open path,
   sampled every 0.05 mm, lies within 0.01 mm (plus rounding) of the other
   program's moves. It travels the same way as a move there and is cut at
   the same feed. The total length of the loops and open paths agrees.
   Links move with their loops' start points, so only their lengths are
   compared. Comparing sets of moves lets the two programs start a loop at
   different points, or cut contours in another order.
4. **Sloped moves.** Ramps and helices are compared the same way, in three
   dimensions.
5. **Vertical moves.** Plunges and lifts have the same feeds, except where
   the case lists a `Difference`.
6. **Holes.** For a project with a Drill, the holes are compared in the
   order they are drilled: the same places, depths and plunges.

Header, tool-change and spindle lines are not compared: they differ by
design.

## V-Carve cases

A V-Carve's cuts move in X, Y and Z together, so the `vcarve-*` cases are
compared in three dimensions instead of level by level
(`crates/dc-gcode/tests/golden/vcarve.rs`):

1. **Safety**, as above. A cut that descends while it moves in XY may
   run between the plunge rate and the feed (S10).
2. **Regions in order.** Each cut lies in one region of the carve (an
   outline less its holes), and both programs visit the regions in the
   same order.
3. **Chains as sets.** Within each region, every point of every medial
   cut, sampled every 0.05 mm, lies within 0.02 mm in XYZ (plus
   rounding) of the other program's cuts, both ways. Direction is not
   compared: DreamCarve may start a chain from its other end. An offset
   carve's rings are compared level by level, the same way round.
4. **Depth.** Neither program cuts below the flat depth, and the deepest
   cut above it is the same.
5. **The flat depth.** PureCutCNC clamps at `maxCarveDepth` but has no
   floor; DreamCarve traces and clears the floor with the V-bit. Cuts at
   the flat depth are not compared point for point. Instead every golden
   cut there must lie within the V-bit's radius at that depth of a
   DreamCarve cut there.
6. **Links.** PureCutCNC bridges chain ends that DreamCarve retracts
   between (security review H2), so links are not compared. A cut off the
   other program's path passes only as a link: one straight move between
   two points where the other program lifts and plunges. An offset
   carve's links between levels are not compared.

The `.camj` cases turn off PureCutCNC's export arc fitting
(`arcFittingEnabled: false`): it turns a square ring into a circle
through its corners.

On failure, the message names the check and prints a unified diff of the
two programs, with the dated header line normalised.

## Photo V-Carve cases

PureCutCNC has no Photo V-Carve, so the Photo V-Carve goldens are
RasterCarve's output instead (`tools/parity/photo/`; phase 3 design spec,
"Golden corpus"). RasterCarve is GPLv2+, and DreamCarve is
Apache-2.0, so the boundary is strict:

- **What is captured.** `program.nc`, the G-code RasterCarve writes from
  its own command line for one of DreamCarve's own synthetic fixture
  pictures, exactly as written, and a `README.md` with the command line,
  RasterCarve's commit, its statistics and the frame mapping. A GPL
  program's output on our own input is not covered by the GPL, and it
  holds no RasterCarve source text.
- **What is not.** Nothing else of RasterCarve's: no source, no test, no
  picture, no part of its engine. `tools/parity/photo/capture.py` runs
  RasterCarve's command line from its own environment in a fresh folder,
  without importing it or adding it to its own path. A hatch case is not
  captured, because the only way would be to drive RasterCarve's engine
  from a script, which would make a combined work; hatch is covered by
  DreamCarve's unit tests alone.
- **No code is ported.** RasterCarve is a behaviour reference: the
  generator was written from its documented behaviour and VCarve's, and
  never from its source. Never read its code to fix a difference; read
  its documentation and the golden's numbers.

| Case | Picture | What it covers |
| --- | --- | --- |
| `photo-raster-inch` | `ramp.png`, 64 × 32, black left to white right | RasterCarve's defaults, 0.1 in wide, in inches; the harness scales the golden by 25.4. |
| `photo-raster-metric` | `radial.png`, 64 × 64, white centre to black edge | Metric settings: 100 mm wide, 30°, 2 mm deep, 22.5°, 110 %, 0.25 mm samples. |

RasterCarve's origin is the picture's top-left corner with Y up, so the
picture lies at negative Y. The harness scales its program by 25.4 (it
writes inches) and maps `y = y_mm + height_mm + y_rc` before it compares;
the case READMEs give the full mapping. The grooves are compared groove
for groove, in order, each sample within 0.01 mm in XY and 0.05 mm in Z
(acceptance 60). Rapids, the lifts between grooves, and RasterCarve's
final move are not compared: its lift is a different setting.

Two differences are RasterCarve's own and are allowed in their case only,
never globally:

- **`photo-raster-inch`, resampling.** RasterCarve shrinks the picture to
  200 pixels per inch before it reads depths, so its depth lags the ramp
  by up to 0.107 mm. A depth past 0.05 mm passes if it is within 0.05 mm
  of the picture's depth within one shrunk pixel.
- **`photo-raster-metric`, the far corner.** RasterCarve leaves the groove
  through the picture's far corner uncut at some widths. DreamCarve cuts
  it; the harness checks it lies one spacing past the last shared groove
  and inside the picture.

`tools/parity/photo/README.md` is the record of how to capture a case and
what each one's differences are.

## Comparing order

Sets do not see the order of the cuts. A case built with `Order::InOrder`
compares that too (functional spec, acceptance test 38). Each program's
runs of horizontal cuts at one Z are taken in program order, and the n-th
run of each must match as a set: one pass of one shape, in the same
sequence in both. `order-full-depth-first` and `order-pass-first` use it.

## Several operations

A case may have several operations, as `pocket-rough-then-rest` and the
`order-*` cases do. The harness numbers each move by the
`( Operation k: … )` comment above it, which both programs write, so a
`Difference` can single out one operation. The `.camj` and the `.dcv`
list their operations in the same order. Where PureCutCNC needs a
different set of operations for the same cuts, the notes say so: it
routes an outside edge only round `add` features and an inside edge only
round `subtract` ones.

To write a multi-operation case:

1. **List the operations in one order in both projects.** DreamCarve runs
   them in list order and never regroups them by tool, so the `.camj`'s
   operations come in the order the `.dcv` lists them. Where PureCutCNC
   needs two operations for one of DreamCarve's (a part and its holes),
   put them next to each other and say so in the notes.
2. **Set the machining order on both sides.** PureCutCNC's
   `machiningOrder: feature_first` is DreamCarve's `full_depth_first`, and
   `level_first` is `pass_first`. Set it explicitly in both files, so a
   changed default cannot change the case.
3. **Make the tools match.** The harness emits every case as one
   program, with a tool change before each tool after the first
   (`ProgramSplit::OneProgram`, as `dreamcarve export --one-program`),
   whatever the project's `tool_change_mode` says. Tool-change lines are
   not compared, but each cut is checked against its own tool's rates,
   so the `.dcv`'s tools carry the `.camj`'s diameters and feeds, in the
   same order. Number them (`"number": 1`, `2`, …) and use grblHAL with
   `"tool_change_mode": "m6"`, as `pocket-rough-then-rest` does, so the
   `.dcv` exports the same single program from the command line.
4. **Expect no warnings.** `harness::check` fails when any operation, or
   the emitter, warns. A case that needs a warning to be right is a
   `cli.rs` test instead.
5. **Pick the comparison.** `Order::Sets` for a case about what is cut;
   `Order::InOrder` when the order of shapes or passes is what the case
   covers. An in-order case needs every intentional difference in order
   to be a `Difference` with a check of its own, as
   `PassOrderWithinLayer` checks DreamCarve's walk against D5.
6. **Say which operation a difference concerns.** A `Difference` is
   listed per case, but the harness tags every move with its operation's
   index, counted from the `( Operation k: … )` comments, so a
   difference's own check can be limited to the operation it concerns
   (`RestMachiningAgainstFinishPass` compares only the rough). The notes
   name that operation.

## Intentional differences

Where DreamCarve deliberately differs from PureCutCNC, the harness checks
each program against its own rule rather than comparing them. Each
difference is:

- a variant of `harness::Difference`, such as `RectTabStepsAtPlungeRate`
  (DreamCarve steps onto and off a rect tab at the plunge rate; PureCutCNC
  at the cutting feed);
- listed in the `differences` of each case that exercises it;
- explained in the case's notes, and so in its `README.md`.

| Difference | Reason | What is checked instead |
| --- | --- | --- |
| `RectTabStepsAtPlungeRate` | Phase 1 design, "Profile contour" | Tab steps at the plunge rate in DreamCarve, the cutting feed in PureCutCNC. |
| `EntryPlacement` | #147, #165, #174 | The laps are compared, not the ramp or helix. Both programs descend at the entry angle; a helix has the entry's diameter and turns the same way in both; DreamCarve's ramp starts on the path it enters. |
| `PecksFromRetractPlane` | #153 | Hole positions, depths and order. Each program's pecks follow its own rule. |
| `RestMachiningAgainstFinishPass` | #163 | The rough is compared. Both programs cover the pocket at full depth; the rest cuts every level, the finish only the last. |
| `RasterLineOrder` | #146, decision 5; #150 | Raster lines are compared without direction; links between lines are not. PureCutCNC orders the pieces nearest-first outright; DreamCarve prefers pieces a link inside the region reaches, and keeps scan order where that lifts less (#150). |
| `LeadArcsAtCuttingFeed` | #185 | Lead arcs at the tool's feed in DreamCarve, below it in PureCutCNC. |
| `PassOrderWithinLayer` | Design, "Sequence", D5 | The passes are compared in order, each as a set. DreamCarve's walk within a pass is checked against D5. |
| `DescentsHeldToPlunge` | S10 | A V-Carve cut that descends while it moves in XY falls no faster than the plunge rate in DreamCarve; PureCutCNC's runs at the cutting feed. |
| `NotchRisesFromLapEnd` | #240, #373 | A Profile's relief notches are cut from the lap: DreamCarve's lifts into each notch are not compared (PureCutCNC has none) and must run at the plunge rate. |
| `ChainDepthFitted` | #404, decision 2; #410 | Where medial chains differ in depth at one XY, DreamCarve's point lies on the V surface, and a deeper golden point reaches past a wall: PureCutCNC's simplified chords gouge, DreamCarve's depth fitting raises them. |
| `EveryCornerReached` | #456 | DreamCarve comes within 0.01 mm of every convex corner turning more than 20°; the golden program must miss one, and a DreamCarve cut on no golden cut must lie on the V surface and reach a wall the golden misses. |
| `ChainsOnTheAxis` | #457 | DreamCarve's chains follow the medial axis between its nodes. Where the programs part, DreamCarve's point is on the final V surface and the golden point is carved at least as deep by DreamCarve, or reaches past a wall. |

The photo cases have differences of their own, `Resampled` and
`LastLineUncut` in `golden/photo.rs`, described under
[Photo V-Carve cases](#photo-v-carve-cases).

A difference needs a reason in a spec, a recorded decision or a safety
rule. "Our output is different" is not one: fix the port instead. When a
case shows a real bug, file an issue with the diff and a proposed fix, and
mark the test `#[ignore = "#<issue>: <what differs>"]` until it is fixed.
Never widen the tolerance to make a case pass.

## Add a case

1. In PureCutCNC, build the project and save it as
   `tools/parity/cases/<case>.camj`. Keep it small. Freeze `meta.created`
   and `meta.modified` so a re-capture is byte-identical.
2. Write `tools/parity/cases/<case>.notes.md`: the equivalent DreamCarve
   project (stock, origin, shapes in Y-up coordinates), the tolerance, and
   every intentional difference.
3. Capture, from `tools/parity/`, with a PureCutCNC checkout that has run
   `npm install`:

   ```sh
   npx tsx capture.ts --purecutcnc ../../../purecutcnc --case <case>
   ```

   Run it twice; the output must not change.
4. Write the equivalent DreamCarve project as
   `tests/golden/<case>/dreamcarve.dcv`. Then add a `#[test]` to
   `crates/dc-gcode/tests/golden.rs` that loads it with `case(…)` and calls
   `harness::check`, with the case's differences and order mode. Its doc
   comment says what the case covers and how its Y-down coordinates map
   to Y-up.

   PureCutCNC turns on some things by default that DreamCarve does not
   do. Set them in the `.camj`: `roundOutsideCorners: false` on a Pocket,
   `roundLinkCorners: false`, `cleanWallCorners: false`, and
   `pocketSlotFeedPercent: 100`, or the slot cuts run at 60 % feed. A
   `circle` segment is sampled coarsely. Where its offsets must match
   within 0.01 mm, draw a fine polygon on the circle in the `.camj`
   instead.
5. Run `cargo test -p dc-gcode --test golden`.
6. Commit the case, its notes, the golden files, and the test together,
   with a message that says what the case covers.

The DreamCarve stock and origin must give the same machine frame as the
`.camj`. A point at PureCutCNC `y` is at DreamCarve `height − y`.

## Change a golden file

Never edit a golden file by hand. Re-capture it, and commit it with a
message that says why it changed: a new PureCutCNC commit, a changed case,
or a fixed capture script.
