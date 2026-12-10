# Phase 7 addendum: Both ways, and an inlay carved over — Functional Spec

**Status:** draft for the maintainer's review, 2026-12-09; not accepted.
Written that day from two requests made while testing the phase 7
build, quoted whole: *"Allow carving both directions: conventional +
climb"* and *"Inlay on 3d model"*. Both are short, so each feature
starts by setting out what it most likely means and asks first
whether that is right (open questions F3-1 and F4-1).
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27), `two-sided.md` (155–170, 195–207, S28–S30) and
`contour-heightmap.md` (171–187, 208–219, S31; slices 37–45). Another
v0.7.1 addendum holds 188–199, 220–229, S32–S33 and slices 46–51.
Numbering here: capabilities 200–214, acceptance tests 230–239, safety
rules S34–S35, slices 52–58.
**Decision records:** ADR-0001 (Y-up, millimetres) and ADR-0003 (3D is
heightfields only) are kept. Nothing here needs more than one height
over each point of the plan. The reading that would need a carved back
on the male (reading 4a) is the one this addendum leaves for later.
**Delivered as:** part of sub-phase 7.8, released as `v0.7.1` with the
contour heightmap, unless the maintainer splits it out.

## Where this comes from

**PureCutCNC.** Its cut direction is Conventional or Climb, offered
on Pocket, the edge routes, V-carve, the surface operations and
trochoidal carving (`src/components/cam/operationFields.ts`,
`cutDirection`). It has no third choice. Its Parallel finish cuts
both ways whatever the direction is (`finishSurfaceParallel.ts`, the
pick-up order, which `parallel.rs` ported as *Both ways* and records
as a change). Its Engrave retracts after every level. It has **no
inlay** of any kind. The inlay method is Corbin's Workshop's, as
`docs/plan.md` records. So the PureCutCNC parts here are ported
already, and the rest is designed in this document.

**What DreamCarve does with `direction` today** (read from the code at
`ceadf9ed`):

| Operation | Field | What it governs today |
| --- | --- | --- |
| Surface Finish, Parallel | `FinishDirection`: Conventional (default), Climb, **Both ways** | Conventional cuts every pass toward `+u` and Climb toward `−u`, and each lifts to safe Z and travels back. Both ways takes the pass whose nearer end is nearest the tool, from that end (`surface/parallel.rs`, `pick`), and links it by a move that stays down where that is safe (`Cut::link`, `Cut::enter`). |
| Surface Finish, Waterline / Constant scallop | Conventional or Climb | Each closed ring or curve is cut one way round. *Both ways* is refused (`waterline.rs`, `refuse`; `constant_scallop.rs`) and not offered in the panel. |
| Surface Rough, Pocket (Raster) | `CutDirection` | Only the wall rings. The raster lines already alternate (`pocket/raster.rs`, `raster_lines`, `first_reversed`). They are then ordered nearest-first and entered from whichever end links with no lift (`order_nearest_first`). |
| Surface Rough, Pocket (Offset) | `CutDirection` | Every ring's winding (`pocket.rs`, `ring_is_ccw`). Rings are closed, so there is nothing to link back. |
| Profile, closed outlines | `CutDirection` (default Climb) | The winding (`profile.rs`, `traversal_is_ccw`). `last_pass.reverse` cuts the finishing pass the other way. |
| Profile, open paths (On line, Left, Right) | `CutDirection` | Which end every pass starts from (`open_runs_reversed`). **Every depth pass starts at the same end**: retract, rapid back, plunge (phase 2 design, "On line Profile of an open path"). |
| Engrave, open paths | `alternate_direction` | Odd passes run backwards and plunge straight from the last (`engrave.rs`). |
| V-Carve / Inlay floors, clearing passes, Bore | `CutDirection` | Ring and helix winding. The Inlay's own floor rings are always Climb (`inlay.rs`). |

So the request's literal reading, a Parallel finish cut both ways, is
**already built** and listed in the panel (`functional.md`, 144:
*"Parallel also offers both ways, which halves the travel"*). It is
not the default, and nothing on screen says what it would save. What
is not built is the same choice on the one 2.5D cut that still goes
back to the start before every pass: a Profile along an open path.

# Feature 3: both ways

## Readings

| | Reading | What the user gets | Built today? |
| --- | --- | --- | --- |
| **A** | Cut a raster both ways: one pass climb, the next conventional, linked instead of lifted | Shorter surface finishes | Yes, on Parallel (*Both ways*). Surface Rough and Pocket raster lines already alternate. |
| **B** | The same on the cuts that still lift every pass | Shorter open-path Profiles | No. Engrave has it (`alternate_direction`); Profile does not. |
| **C** | Every pass cut twice, once each way (a spring pass) | A cleaner wall or surface, at twice the time | A Profile's last pass can be reversed (`last_pass.reverse`). For a surface, a second Surface Finish set the other way does it. |
| **D** | Climb on the roughing, conventional on the finish (or the reverse) | A choice per operation | Yes: every operation has its own Direction. |

**Recommended: A, made easy to find, plus B.** The words *"carving"*
and *"both directions"* point to the 3D finish, where a lift and a
plunge-rate descent per pass cost the most (see the estimate below).
Since A exists, the work is (1) telling the user, in place, what lifting
costs when they have not chosen *Both ways* (202), and (2) closing the
one gap B names (203). C and D need nothing new. The open questions
keep them in view.

## Capabilities

200. **Direction says what it does.** The Direction help of Surface
     Rough and Pocket says that raster lines are cut back and forth
     whatever the Direction, and that Direction sets the rings. Today
     it says only *"along the wall"*. The behaviour in the table above
     is pinned by tests (acceptance 230), so a change to it is seen.
     No toolpath changes.

201. **Both ways on Parallel, as built, stated.** A *Both ways*
     Parallel takes passes nearest-end-first, so alternate passes are
     cut in opposite senses. A pass's end is joined to the next pass's
     start by a **link** that stays down only when all of these hold:
     - it is at most two spacings long in plan (`LINK_SPACINGS`);
     - it lies inside the boundary's domain all along, within
       0.005 mm, and inside the slope range when one is set;
     - its straight line is nowhere more than half a surface cell
       below the surface with the stock to leave;
     - the cutter's body along it enters no kept material.

     A link that stays down then follows the surface, as a pass does.
     It is never below its own straight line or the surface. It is fed
     at the cutting feed, and slowed on descents to the plunge rate
     (S26). Any other link retracts to safe Z, rapids across, and
     descends at the plunge rate. **S23–S27 hold for every link as for
     every pass.** The safety pass already reads links as cutting
     moves; acceptance 231 checks it on a relief. Nothing in this
     rule changes.

     *What it does to the surface.* Alternate passes are climb and
     conventional, and the tool deflects to opposite sides. On a stiff
     machine with a sharp ball nose the difference is below what a
     sanding removes. On a flexible hobby machine, or with a long
     tapered bit, alternate passes can stand a few hundredths of a
     millimetre apart, seen as a faint corduroy across the passes. The
     help says so in a sentence. The book shows how to check it on a
     test piece, and says to choose Conventional or Climb for a show
     surface on such a machine.

202. **The cost of lifting, said in place.** Under the Direction of a
     Parallel set to Conventional or Climb, once the toolpath is
     generated, one line gives the time its lifts take and what is
     left: *Lifting between passes: about 18 min of 29. Both ways
     links most passes.* It is worked out from the toolpath itself
     (each retract, rapid at safe Z and descent to a pass, timed by
     the estimator the Export step uses). Nothing is generated twice.
     The line is shown only when lifting is at least a tenth of the
     operation's time and at least a minute. It is never shown on
     *Both ways*, a Waterline or a Constant scallop. It is a hint, not
     a Problem, and it holds no button: Direction is the row above.

203. **Both ways on a Profile's open paths.** A Profile gains
     **Alternate direction** (`alternate_direction`), as Engrave has.
     It is offered when the Profile cuts at least one open path, On
     line, Left or Right. With it on, each pass of an open path starts
     where the one before ended and plunges straight down from it (or
     ramps, by the Profile's entry), with no retract. The passes are
     arranged so that the **last pass runs in the Profile's Direction**:
     with an even number of passes the first runs the other way.
     - **On line:** both flanks cut, so there is no milling mode and
       nothing to trade. The saving is one retract, one rapid the
       path's length, and one plunge per pass.
     - **Left and Right:** alternate passes are climb and
       conventional against the kept wall. The wall's final surface is
       the last pass's, in the Direction chosen. The help says the
       earlier passes alternate.
     - **Closed outlines** in the same Profile are unchanged: a lap
       ends where it starts.
     - **Tabs** on an open path are measured from its first vertex as
       drawn, whichever way a pass runs, as today
       (`Tabs::layout_open`).
     - **Bottom side** (two-sided): the rule is applied in the side's
       view, as Direction is (S30, `two-sided.md` handedness table).
       The last pass is in Direction as seen from the face that is up.

     Off by default, so v0.7.0 projects and new Profiles cut exactly
     as before.

204. **What stays one way, and why.** Not offered, and refused in the
     project file:
     - Waterline and Constant scallop: each ring or curve is one loop
       or one stroke, so there is no way back to cut. Alternating
       whole rings would only change the hand of the finish from ring
       to ring.
     - Offset rings of Pocket, Surface Rough and the V-Carve and Inlay
       floors: closed.
     - A Profile's closed outlines, and its last pass (`last_pass`
       already offers *Reverse*).
     - Surface Rough and Pocket raster: already both ways (200). A
       raster cut **one** way only is the opposite request and is out
       of scope.

## Time saved: an estimate

A generated dome, `dc_geometry::mesh::shapes::hemisphere(30.0, 48,
12)`, 60 mm across and 30 mm high, its top at the stock top. Surface
Finish Parallel at 0°, *To the model's edge* (the cutter's centre
reaches a diameter past the outline, so a disc of radius 33.2 mm),
with a 1/8 in ball nose at 10 % stepover (0.3175 mm). Assumed: feed
1,500 mm/min, plunge 500 mm/min, rapid 5,000 mm/min, safe Z 5 mm, no
acceleration. Reasoned from the passes and moves the code makes, not
measured.

| | Conventional (today's default) | Both ways |
| --- | --- | --- |
| Passes | 209 | 209 |
| Cutting length (over the dome π/2 longer than in plan) | ≈ 15,970 mm, 10.6 min | same |
| Lifts | 209: up 35 mm, back ≈ 52 mm (mean chord), down 35 mm at the plunge rate: ≈ 5.2 s each | ≈ 28: only the passes with `|v| > 0.87 R`, where neighbouring ends are more than two spacings apart |
| Lifting time | ≈ 18 min | ≈ 2.4 min |
| **Total** | **≈ 29 min** | **≈ 13 min** (about 55 % less) |

The descent from safe Z at the plunge rate is most of each lift. A
shallower relief saves less, and a finish over the whole stock (every
link one spacing) lifts almost never. An open-path Profile saves far
less (a retract, a rapid and a plunge per pass), but it is free.

## Project file

Format **34** (shared with every v0.7.1 addition; open question
F4-7). `ProfileOp` gains `alternate_direction: bool`. Migration from
33 writes `false`, so the programs are byte-equal. `init` and the
app's *Add* write `false`. A Profile with `alternate_direction: true`
and no open path is a warning (`alternate_direction_unused`), not an
error. `FinishDirection` is unchanged: `"both_ways"` has been in the
file since format 33.

## The window and the CLI

- Surface Finish: the hint of 202 under Direction, in the panel's
  text style, updated when the toolpath is.
- Profile: **Alternate direction**, a checkbox in Strategy beside
  Direction, shown when a target has an open path. With it on, the
  Direction help reads *"the last pass on open paths"*.
- Preview and Simulate need nothing new. The direction arrows show
  each pass's sense, and a stay-down link draws as a cutting move.
- CLI: there is no command that sets operation fields. The field is
  set in the project file, and `dreamcarve check` prints
  `alternate_direction_unused`. `export` and Program Details give the
  shorter time.

## Safety

S1–S31 apply unchanged. A link that stays down is a cutting move, so
S23 (floor), S24 (out of the model), S25 (kept material) and S26
(descents as plunges, no link crossing uncut stock higher than the
pass it left) hold for it. A Profile's straight plunge between passes
is the move Engrave already makes, under S1–S3 and S10. **No new
rule.**

# Feature 4: an inlay carved over

## Readings

**(a) An inlay pocket cut into a carved surface.** The relief is
carved first. The female's V-walls then start at the carved surface
rather than at a flat top, and its floor follows the surface down.
The plug then needs a back shaped to the surface: its start "plane"
becomes the relief mirrored. That means either a male carved on both
faces (two-sided, on the male board, registered to the design), or a
flat male glued in and then carved flush by a second Surface Finish
with the stock put back exactly. Under ADR-0003 this is possible: each
board is still a heightfield from each face. But the glue gap must
hold to a tenth of a millimetre over a curved seat, and the plug must
be registered in three places. Cost: a V-carve whose depth reference
is a surface, a two-sided male, new checks, and test cuts. Several
slices, high risk. **Later**, if ever.

**(b) Inlay first, then carve the relief over the glued-up board.**
The existing flat Inlay is cut, the plug is glued in and planed flush,
and the board goes back on the machine for Surface Rough and Surface
Finish over the design. This is how a carved piece with a contrasting
wood is usually made by hand. Most of it can be done today with two
projects, but nothing joins them. Nothing:
- says the second job starts after a glue-up;
- treats the pocket as solid again (the simulation shows air, and the
  hold analysis counts the female as cut through);
- warns that the relief goes deeper than the plug;
- says where the inlay's edge will show on the carved surface.

That last point matters. A V-walled plug is narrower the deeper it
goes, so on a surface carved `h` below the top the inlay's edge lies
`h · tan(α/2)` inside the drawn outline. That is 1.7 mm at 3 mm deep
with a 60° bit, and 0.35 mm with a tapered ball nose of 6.7° a side.
Thin parts of the design narrower than `2 · h · tan(α/2)` disappear.

**(c) A model's outline as the inlay's design.** The design is the
outline of a model in the project. Combined with (b), a leaf's plug is
inlaid in its own outline and then carved as the leaf. A 2.5D
operation may already name a model's outline as a shape
(`functional.md`, 134). The Inlay resolves its targets' profiles, a
model's definition holds its outline as profiles, and validation
refuses non-models only for the surface operations. So (c) probably
works today. **Not verified by a build**: it needs a test.

**Recommended for v0.7.1: (b) with (c).** Inlay, glue-up, then carve,
in one project, with the pocket refilled, the depths checked, and a
model's outline accepted as the design. (a) is out of this sub-phase
(see "Not in this sub-phase").

## Capabilities

205. **A glue-up.** An Inlay gains **Glue up, then carve**
     (`glue_up`). Set, it divides the stock's operations in two.
     Everything up to and including the Inlay's female is cut
     **before** the glue-up. Every enabled operation after the Inlay
     in the list, on the stock, is cut **after** it. The Inlay's male
     is cut on its male board as today. One Inlay in a project may
     have a glue-up, and only in a one-sided project (213).

206. **The stock after the glue-up.** After the glue-up the female's
     pocket is solid again, to the top. The plug fills it and is
     planed flush. **Planed off** (`planed_off_mm`, 0 or more, default
     0) is how much the planing took from the whole top. The stock
     after the glue-up is that much thinner, and Z zero is set again on
     the planed top. The simulation, the hold analysis
     (`surface/held.rs`), the material model of the safety pass, and
     the surface operations' floors all start the after part from that
     block. The simulation shows the plug in its own tint (the male
     board's wood colour, or a second stock tint) down to its face,
     which is `depth_mm − glue_gap_mm − planed_off_mm` under the
     planed top at the outline and narrows with the V-walls. So a
     carve shows where the inlay will show.

207. **Programs and setups.** The glue-up is a stop between setups,
     as turning the stock over is (`two-sided-design.md`, setups):
     - the setups are, in order: the stock before the glue-up, the male
       board, then the stock after the glue-up;
     - the after programs are named `<stem>-glued-<k>-T<n>.<ext>`;
     - each after program's header gains a comment line, `Plug glued
       in and planed flush; Z zero on the planed top`, written through
       `comment_text` as the side lines are, so no bundled definition
       changes;
     - Program Details, the setup sheet and the Export step list a row
       between the setups: *Glue the plug in and let it cure. Cut and
       plane it flush. Put the stock back against the same stops at the
       same X and Y zero, and set Z zero on its top.*

208. **The carve stays in the plug.** In the design's area, after the
     glue-up, any cutting point deeper than the plug reaches (its face,
     206) raises `inlay_carved_through`. It names the operation, the
     deepest point and the depth over the plug's limit, inline on that
     operation and in `check`. It is a warning (open question F4-2):
     carving through to the female wood can be what the user wants.

209. **Where the edge will show.** For each after operation that cuts
     over the design's outline, the Inlay's panel shows a line: *The
     inlay's edge moves in up to 1.7 mm where the carve is 3.0 mm
     deep (60° bit)*. That is the largest `h · tan(α/2)` along the
     outline, using the tool's half-angle (or the tapered ball nose's
     taper). A part of the design that is gone at its carved depth
     raises `inlay_design_carved_away`, a warning that names where. The
     book explains the rule and recommends a narrow V-bit or a tapered
     ball nose for an inlay that will be carved.

210. **A model's outline as the design.** An Inlay's targets may be a
     model's instance. Its design is the model's outline, on both
     boards, exactly as a drawn shape with the same outline would be.
     A model's outline is never edited by hand, so an update to the
     model (136–139) changes the design, and the Inlay is regenerated
     like any operation. The update line says so.

211. **In the window.** In the Inlay's panel, **Glue up, then carve**
     is a toggle in its own group, with **Planed off** under it and the
     line of 209 under that. Problems stand under their rows, inline.
     In the Operations list, a divider row, *Glue-up*, sits after the
     Inlay. It moves with the Inlay, and an operation dragged past it
     changes sides of the glue-up. Simulate plays the before setup,
     pauses at the divider with the plug shown filling the pocket,
     then plays the after setup. Nothing opens a dialog.

212. **On the command line.** `export --glue-up before|after` writes
     one part (with `--board` as today). `check` reports 208, 209 and
     213. The fields are `glue_up` on the Inlay in the project file.

213. **Refused.** Each is an error, inline and in `check`, and export
     stops:
     - `glue_up_two_sided`: a glue-up in a two-sided project;
     - `glue_up_twice`: a second Inlay with a glue-up;
     - `glue_up_nothing_after`: a glue-up with no enabled operation
       after it on the stock (a warning, not an error);
     - `glue_up_planed_too_much`: `planed_off_mm` at or past the plug's
       face at the outline.

     An operation before the glue-up that cuts the design's area other
     than the Inlay itself is a warning, `glue_up_cut_before`: its cut
     is filled by the plug.

214. **What (b) does not do.** It does not trim the proud plug by
     machine. It does not register the stock by alignment holes in a
     one-sided project, and it does not grow the design so the
     carved edge lands on the outline (open questions F4-4, F4-5,
     F4-8).

## Project file

Format **34**. `InlayOp` gains `glue_up: Option<GlueUp>`, with
`GlueUp { planed_off_mm: f64 }`, saved as `"glue_up": null` or
`{ "planed_off_mm": 0.0 }`, in the project's units on input as every
length is (`units_input::mm`). Migration from 33 writes `null`, so the
programs are byte-equal. The migration is one step, `v33_to_v34`,
with the Profile field of 203. The CHANGELOG records the format.

## Safety requirements (both features)

S1–S31 apply. Feature 4 brings two new ways to cut wrong, a plug that
stands proud and a pocket taken for air:

- **S34 A glue-up is a stop.** No program holds moves from both sides
  of a glue-up. Each after program's header names the glue-up (207),
  and the operator's step is printed between the setups. A plug left
  proud of the top would stand in the path of rapids at safe Z, so the
  after setup is cut only from the planed top: the step says to plane
  flush and set Z zero there, and the depths are measured from it.
  Checked on every written file (acceptance 235).
- **S35 After a glue-up the pocket is solid.** Nothing in an after
  program relies on the female's pocket being empty. The simulation,
  the hold analysis, the surface operations' floors and the safety
  pass's material model all take the pocket as stock to the planed
  top. A rapid below safe Z over the design's area, or a descent
  faster than the plunge rate into it, is refused as it would be over
  uncut stock (S2, S26). Checked by a constructed program that does
  both (acceptance 236).

## Out of scope

- Reading (a), and any female whose depth follows a surface.
- Trimming the proud plug by machine (a facing pass over the plug).
- An inlay of a model's 3D shape (a plug carved as a relief on both
  faces).
- A raster cut one way only, and a spring pass on a surface finish.
- Any change to the Inlay's own toolpaths, the V-bit rules, or S17.

## Acceptance tests

Numbered from 230. Fixtures are generated: the dome of "Time saved", a
disc design, and the hemisphere scaled to 3 mm high.

230. **Direction pinned** (200, 204). For each row of the table: a
     Parallel's passes all `+u` (Conventional), all `−u` (Climb),
     alternating (*Both ways*). Surface Rough and Pocket raster lines
     run both senses under either Direction, and their rings follow
     it. Waterline and Constant scallop refuse *Both ways*. Open-path
     Profile passes all start at one end.
231. **Both ways links on a relief** (201, S23–S26). On the dome: every
     link that stays down is within two spacings, inside the domain,
     clear of kept material, never under the surface by more than
     0.01 mm along it (the true-shape sweep of 178), and descends no
     faster than the plunge rate. Fewer than a fifth of the passes
     lift. The estimator gives *Both ways* at least 40 % less time than
     Conventional.
232. **The lifting hint** (202). Its two numbers equal the estimator's
     sums of the toolpath's lift moves and its total, within a second.
     It is absent on *Both ways*, Waterline, Constant scallop, and
     where lifting is under a tenth or a minute.
233. **Alternate direction on a Profile** (203). On line, Left and
     Right open paths with 3 and 4 passes: no retract between passes;
     senses alternate; the last pass is in Direction; tabs sit where
     they did. Closed outlines and every Profile with it off are
     byte-equal to v0.7.0. On the bottom side, the mirrored program
     equals the top program of the mirrored drawing (S30).
234. **Format 34** (203, 205). A format 33 file with every operation
     kind loads, saves as 34 with `false` and `null`, and exports
     byte-equal programs. A 34 file is refused by v0.7.0 by name.
235. **Glue-up setups** (205, 207, S34). The disc inlay with a Surface
     Rough and a Surface Finish after it: three setups in order; the
     names; the header line on all six post-processors and only on the
     after programs; the operator row in Program Details and the setup
     sheet; no written program mixes the setups; `export --glue-up`
     writes each part alone.
236. **The pocket refilled** (206, S35). After the glue-up, a Surface
     Rough over the disc inlay with `planed_off_mm` 0 is byte-equal to
     the same rough in the project without the Inlay. With 0.5 mm it
     equals that rough on stock 0.5 mm thinner. The simulation's
     heights after the glue-up equal the block's, and the plug's tint
     covers the cells inside the plug's face. The hold analysis gives
     the same verdict as without the Inlay. A constructed program
     with a rapid 1 mm under the top over the pocket is refused.
237. **Depth and edge** (208, 209). The dome 3 mm high over a disc
     inlay: `inlay_carved_through` when `depth − glue gap − planed off`
     is under 3 mm, and not otherwise; the edge line gives
     `3 · tan(α/2)` within 0.05 mm for a 60° and a 90° V-bit and a
     tapered ball nose; a strip of the design 1 mm wide is reported
     carved away at 1 mm deep with a 90° bit.
238. **A model's outline as the design** (210). An Inlay on the dome's
     instance makes both boards byte-equal to an Inlay on a drawn
     circle of the same outline. After the model is updated to a
     larger dome, the design follows and the update line says so.
239. **Window and CLI** (211–213). Through the accessibility tree: the
     Profile's Alternate direction (shown only with an open path); the
     Surface Finish hint; the Inlay's toggle, Planed off and edge line;
     the Glue-up divider, dragging across it; Simulate's pause; each
     refusal of 213 under its row, with export disabled and the reason
     given. `check` and `export --glue-up` give the app's results.
     Pictures of each state are in `docs/specs/phase-7/review/`.

## Test part

**A carved medallion.** A disc 70 mm across inlaid 5 mm deep (glue
gap 0.5 mm) with a 60° V-bit into a 100 × 100 × 19 mm board, the plug
from a board of a contrasting wood. After the glue-up, the generated
dome (60 mm across, scaled to 3 mm high, centred on the disc) is cut
with Surface Rough using a 1/4 in end mill and Surface Finish Parallel
*Both ways* using a 1/8 in ball nose. Success: no glue line or female
wood shows on the dome; the inlay's edge on the flat round the dome
lies within 0.3 mm of the drawn circle; the medallion is back in
register within 0.3 mm (the dome's centre to the disc's). Generic
woods. A tester may use their own design; none is committed.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Carved medallion | | | |
| Open-path Profile, Alternate direction (a slot along a curve) | | | |

## Documentation deliverables

- User guide, Surface Finish: *Both ways*, what it saves and what it
  can show on the surface. Profile: Alternate direction.
- User guide, Inlay: a section **Inlay, then carve** (the glue-up,
  planing flush, putting the stock back, why the edge moves in, which
  bit to choose, a model's outline as the design).
- Quick start: **Carve over an inlay** (the medallion).
- `CONTEXT.md` (proposed): **Glue-up**, the stop an Inlay may make
  between its female and the operations that carve over its plug,
  after which the pocket is solid and the top is planed flush.
  _Avoid_: Stage, phase, second job. **Both ways** revised to name
  Profile's Alternate direction.

## Exit criteria

- [ ] Acceptance 230–239 green on macOS, then on all three platforms.
- [ ] S34 and S35 tested on written programs for all six post-processors.
- [ ] The medallion and the open-path Profile cut, rows filled.
- [ ] The book sections and the quick start, with screenshots.
- [ ] The maintainer's review of the working build.

## Slices

Each test-first: the first commit adds the slice's acceptance tests,
failing.

| # | Slice | Depends on |
| --- | --- | --- |
| 52 | **Direction pinned and said**: tests of today's behaviour, the Rough and Pocket help (200, 204; 230) | — |
| 53 | **Lifting hint**: lift time from the toolpath, the line under Direction (202; 231, 232) | 52 |
| 54 | **Profile Alternate direction** and format 34's step (203; 233, 234) | 52 |
| 55 | **Glue-up data and setups**: `glue_up`, the split, names, header, operator row, `export --glue-up`, refusals (205, 207, 212, 213, S34; 234, 235) | 54 |
| 56 | **The refilled stock**: simulation and plug tint, hold analysis, floors, safety pass (206, S35; 236) | 55 |
| 57 | **Depth and edge checks; a model's outline as the design** (208–210; 237, 238) | 56 |
| 58 | **Window and book**: panels, divider, Simulate's pause, review pictures, the medallion cut; joins slice 45's release (211; 239) | 53–57 |

## Open questions

All for the maintainer.

| # | Question | Options | Recommended |
| --- | --- | --- | --- |
| F3-1 | **Is this what you meant?** | A: Parallel cut both ways (built: Direction ▸ *Both ways*); B: the same for open-path Profiles; C: each pass cut once each way; D: a direction per operation (built) | A, shown in place (202), plus B (203). Tell us if it was C, or an operation not in the table. |
| F3-2 | Default Direction of a new Parallel finish | Conventional (today); *Both ways* | Keep Conventional, as asked, with the hint. *Both ways* would save the most for most users, and the faint corduroy of 201 is the cost. |
| F3-3 | On an alternating Profile, which pass is in Direction? | The last (wall finish); the first (as Engrave) | The last. |
| F3-4 | *Both ways* on a Constant scallop's open passes | Offer it; keep it refused | Keep it refused. |
| F3-5 | A spring pass on a surface finish | A setting; a second operation | A second operation (already possible). |
| F4-1 | **Is this what you meant?** | (a) a pocket into a carved surface; (b) inlay, glue-up, then carve over it; (c) a model's outline as the design | (b) with (c) for v0.7.1; (a) later, if asked. |
| F4-2 | Carving deeper than the plug | Warning; error | Warning: it can be intended. |
| F4-3 | **Planed off** | A field; always 0 | A field, default 0: sanding flush often takes 0.2–0.5 mm. |
| F4-4 | The proud plug | Always planed flush by hand; trimmed by a machine pass | By hand for v0.7.1 (S34); a facing pass later. |
| F4-5 | Putting the stock back after the glue-up | Same stops and corner zero (book); alignment holes in a one-sided project | Stops and corner zero; holes later. |
| F4-6 | A glue-up in a two-sided project | Refuse; allow on either side | Refuse in v0.7.1. |
| F4-7 | Format number | One bump, 34, for all of v0.7.1; one per feature | One bump shared with the contour heightmap and the other addendum, whichever slice lands first writes `v33_to_v34`. |
| F4-8 | Growing the design so the carved edge lands on the outline | Never; a setting later | Later: the inset varies with the carved depth along the outline, and a uniform grow puts plug wood outside the outline where the carve is shallow. The line of 209 says how far it moves. |
