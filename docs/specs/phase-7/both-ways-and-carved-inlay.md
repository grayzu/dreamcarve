# Phase 7 addendum: Both ways, and an inlay in a carved surface — Functional Spec

**Status:** accepted 2026-12-11: the maintainer read it whole and agreed
every recommendation in the open questions. Amended 2026-12-09: feature
4 is the inlay on the carved surface (maintainer). Written that day from two
requests made while testing the phase 7 build, quoted whole: *"Allow
carving both directions: conventional + climb"* and *"Inlay on 3d
model"*. The first draft read the second as "inlay first, glue up, then
carve the relief over it" (its reading (b)). The maintainer answered the
same day: *"For the inlay, I do want it to be on the 3D surface, not
before the relief is done."* So feature 4 is rewritten for its reading
(a), and the glue-up-before-carving items of the first draft are
withdrawn (2026-12-09). The workflow below is the one woodworkers use
for an inlay in a curved surface, described in DreamCarve's terms.
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27), `two-sided.md` (155–170, 195–207, S28–S30) and
`contour-heightmap.md` (171–187, 208–219, S31; slices 37–45), and the
phase 3 Inlay (`docs/specs/phase-3/design.md`, "Algorithms → Inlay").
Another v0.7.1 addendum holds 188–199, 220–229, S32–S33 and slices
46–51. Numbering here: capabilities 200–214, acceptance tests 230–239,
safety rules S34–S35, slices 52–58.
**Decision records:** ADR-0001 (Y-up, millimetres) and ADR-0003 (3D is
heightfields only) are kept. The plug's face is the carved surface
over the design's area turned over: mirrored and negated, which is
again one height over each point of the plan, so a heightfield. The
male board stays one-sided; nothing is carved on its back.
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

# Feature 4: an inlay in a carved surface

## The workflow

The relief is carved first, and the inlay is cut into the carved
surface. A woodworker doing this takes these steps,
each for a reason:

1. **Female, in the same setup as the relief.** After the relief's
   Surface Rough and Surface Finish, a V-carve of the design whose
   start and flat depths are measured down from the carved surface at
   each point, not from the flat stock top. So the pocket's walls start
   at the surface and its floor is the surface lowered by the inlay's
   depth. The floor is curved, so it is cleared with a small tapered
   ball nose at a small step-over: a flat end mill leaves steps on it.
   The design is kept off steep and upright parts of the surface, where
   the bit cannot follow.
2. **Male, on a separate small board.** The board is just bigger than
   the design, and the design keeps exactly its place relative to the
   model: moved alone, the plug never fits. The board's top is first
   carved, with a rough and a finish limited to a boundary just round
   the design, into the carved surface **turned over**, so that when
   the plug is turned over and pressed in its face follows the pocket's
   curved floor. That surface is raised in the board so enough wood is
   left behind the plug.
3. **The plug's walls.** A V-carve of the design's surround measured
   from that turned-over surface, with its own start and flat depths as
   in a flat inlay (the glue gap), and an outer boundary for the
   surround. A tapered ball nose leaves a ridge at the foot of the
   walls that can stop the plug seating, so a second pass that only
   clears, a little deeper, cleans it.
4. **Free, glue, flush.** The plug is cut free or sawn off and glued
   in. Once cured it stands proud of the carved surface. Bringing it
   flush is not part of the workflow as described (it ends at the
   plug); this spec adds it: the plug's back is sawn down, and the
   relief's rough and finish are run again over the design's area.

## How DreamCarve does each step

| Step | What exists (read at `13b68170`) | What is new |
| --- | --- | --- |
| Female V-carve | The Inlay's female is a V-Carve with start depth 0 and flat depth `D` from a flat start plane, `thickness − start_depth` (`dc-cam/src/inlay.rs`, `Values::start_depth_mm`, `side_of`; `vcarve::Carve`) | The start plane becomes the carved surface, a height per point (205, 206) |
| Curved floor | Clearing passes are flat end mills at one Z (`ClearingPass`); the V-bit clears what is left (`vcarve/floor`) | Every floor pass dropped onto the floor surface by the surface machinery (207) |
| Male board | `Project::on_male_board` (`dc-project/src/inlay.rs`) swaps the stock for `MaleBoard::stock`; the board shares the stock's bottom-left corner; `male_mirror` mirrors the design about its centre line | One transform, mirror then centre, for the design and the surface; the board's size computed (209) |
| Male's face | Nothing: the male's top is the flat board top | The turned-over surface, cut by the relief's own rough and finish limited to the area (209, 210) |
| Plug walls | Male start plane `D − G` below the top, flat `P` below that, band `margin_mm` wide (`male_band`), cut-out (`cut_out_paths`) | Measured from the plug's face; a clean-up pass (210) |
| Glue-up, flush-up | Nothing | A stop between setups, the plug solid after it, the rough and finish again over the area (211, 212) |
| The surface | `dc_cam::surface::Surface`: one surface from named models (mesh or heightmap), its heights (`model_grid`, `refined`, `FINE_CELL_MM` 0.04 mm), the boundary *Inside shapes* (`Boundary::Shapes`), the drop of any cutter shape onto it (`drop_tip_mm`) | Built for an Inlay from its models; turned over for the male |

## Capabilities

205. **On the model's surface.** An Inlay and a V-Carve gain **On the
     model's surface** (`surface`). Set, it names the models whose
     surface the carve follows (the panel fills in every model under
     the design), and every depth of the carve is measured straight
     down from the **carved surface** `C(p)`: those models' surface as
     the surface operations read it (`Surface`, mesh or heightmap
     alike), raised by the stock to leave of the last Surface Finish
     that cut it (normally 0). The Inlay's female is still "the same
     carve as a V-Carve with start depth 0 and flat depth `D`", now
     both on the surface, move for move. Off, nothing changes.

206. **Depth at a point, and how steep.** A cutting point of the V-bit
     at depth `d` cuts a circle of radius `d · tan(α/2)` at the surface
     (`β` for a tapered ball nose). Its depth is measured from the
     **highest** carved surface over that circle. On a level surface
     that is `C(p)` itself and the carve is exactly the flat one. On a
     slope the cut's edge then lies on or inside the drawn outline,
     never outside it (S35), by at most `Δ · tan(α/2)`, where `Δ` is
     the surface's rise across the circle. That holds only while the
     surface is less steep than the bit's flank, so the surface's slope
     anywhere under the design, grown by the widest cut, must be under
     `90° − α/2 − 5°` (70° for a 30° bit, 40° for a 90° bit;
     `90° − β − 5°` for a tapered ball nose). Steeper is refused,
     naming the point and its slope (214). Over 45° it warns: the glue
     gap across the surface there is under 0.71 of its height.

207. **The floor on a curve.** The floor is `C(p) − D` (the male's,
     210, likewise from its face). Every pass that clears it, the
     V-bit's own floor rings and each clearing pass, is dropped onto
     that floor surface by the surface machinery, so no part of the
     tool is below it (S24 for the floor), and kept off the V walls as
     the flat floor's passes are. A clearing pass may be a ball nose, a
     tapered ball nose or an end mill, at its own step-over, as a
     Parallel finish over the floor's region. An end mill is allowed
     (it never gouges) and warns `inlay_floor_stepped` with the height
     of the steps it leaves when they are over half the glue gap
     (open question F4-4).

208. **Carved first.** On a surface the Inlay (or V-Carve) must come
     after an enabled Surface Finish that names its models and covers
     the design's area grown by the widest cut; otherwise it is refused
     (`inlay_surface_not_carved`): its V-bit would meet uncut stock. It
     is cut in the same setup as the relief, so the pocket follows the
     surface as the machine cut it, with no re-registration.

209. **The male follows the surface.** With On the model's surface, the
     Inlay's male gets its face from the female's surface, with nothing
     modelled by hand:
     - **The area** is the male's band (`male_band`: the design grown by
       `margin_mm`, or the drawn boundary) grown by **Surface margin**
       (`surface.margin_mm`, default the male finish cutter's diameter),
       so the V-bit works over finished face everywhere.
     - **One transform.** The male's design, band, face and cut-out are
       all the female's design and surface taken through one transform
       `W`: the mirror of `male_mirror`, then the move that centres the
       area on the male board. `W` is computed once per generation from
       the design and the board. Nothing on the male is placed on its
       own, so moving the design and the model together changes no male
       program, and moving the design alone moves the face with it.
     - **The plug's face** over the area is `F(W(p)) = K − C(p)`: the
       carved surface mirrored and negated, read on the female's own
       grid cell for cell (a heightmap's pixels, a mesh at
       `FINE_CELL_MM`), so both boards read one height function. `K`
       hangs the face from the board: its highest point is at the male
       board's top, which leaves least to cut.
     - **Raise** (`surface.raise_mm`, default 6 mm, the phase 3 plug
       base): the board left under the male's deepest floor. The board
       needed is `Raise + (D − G) + P + (highest − lowest C over the
       area)`; a thicker board leaves more base. The panel says the
       size needed, and a thinner board is refused
       (`inlay_male_board_too_thin`, with both figures).
     - **The board's size.** An unset male width or height is computed:
       the area's box grown by the cut-out tool's diameter (or the
       finish cutter's) and 5 mm a side for holding, rounded up to the
       millimetre. A set size smaller than that is refused
       (`inlay_male_board_small`). The male program's X and Y zero is
       the male board's own bottom-left corner, as today.

210. **The male's programs.** On the male board, in order: the relief's
     own enabled Surface Roughs and Surface Finishes that name the
     Inlay's models, each with its tools and settings, its boundary
     replaced by the area, cut on the plug's face; the floor's clearing
     passes and the V-bit, with start depth `D − G` and flat depth `P`
     measured from the face (206, 207); the **clean-up pass** if set
     (`surface.clean_up_mm`, off by default): the clearing passes only,
     floor `P + c` from the face, which cleans the ridge a tapered ball
     nose leaves at the wall's foot so the plug seats. It lowers only
     the floor, in the part of the plug that stands above the female's
     surface and is flushed off. Last the cut-out, if set, from the
     floor's highest point along its path, through the board as today.
     The male's cone check reads `D − G + P` (+ `c`) as today.

211. **The glue-up and the flush-up.** An Inlay on the surface divides
     the stock's programs at a **glue-up**: everything up to and
     including its female is cut before; every enabled operation after
     it in the list (the part's cut-out Profile, say) after. With
     **Flush up** (`surface.flush_up`, on by default), the first after
     programs are the **flush-up**: the same relief Surface Roughs and
     Finishes again, limited to the plug's footprint (the band's edge,
     taken back through `W`) grown by the finish cutter's diameter. The
     finish's passes are the original finish's passes clipped to that
     area, so they lie on the same lines and leave no seam. The setups,
     in order: the stock before the glue-up, the male board, the stock
     after it. The after programs are named
     `<stem>-glued-<k>-T<n>.<ext>`, each with a header comment `Plug
     glued in, back sawn to the stock top` written through
     `comment_text`. Program Details, the setup sheet and the Export
     step print the step between: *Glue the plug in and let it cure.
     Leave the stock clamped if you can. Saw the plug's back down to the
     stock top or below. If the stock came off, put it back against the
     same stops and set Z zero on its uncut top.* The panel gives how
     far the plug's back stands above the stock top: once seated it is
     flat at `min C + T_male − (D − G)` over the area.

212. **The stock after the glue-up.** Over the plug's footprint the
     stock is solid to the stock top (S34); elsewhere it is as cut. The
     simulation, the hold analysis (`surface/held.rs`) and the safety
     pass's material model all start the after setup from it. Simulate
     plays the before setup, pauses at the glue-up with the plug in its
     own tint (the male board's wood colour) filling its footprint to
     the stock top, then plays the flush-up, which leaves the plug's
     outline showing on the surface.

213. **In the window and on the command line.** In the Inlay's panel,
     **On the model's surface** is a group of its own: the models,
     Raise, Surface margin, Clean-up pass and Flush up, with three
     lines under them: the male board needed (*Male board at least 60 ×
     58 × 13.8 mm*), how far the plug's back stands above the stock top,
     and the largest seat lift (accuracy, below). The V-Carve panel has
     the toggle and the models only. In the Operations list a divider
     row, *Glue-up*, follows the Inlay, with the flush-up under it; an
     operation dragged past it changes sides. Problems stand under
     their rows; nothing opens a dialog. `export --glue-up
     before|after` writes one part (with `--board` as today); `check`
     reports 214.

214. **Refused and warned.** Errors, inline and in `check`; export
     stops:
     - `inlay_surface_off_model`: the design, grown by the widest cut,
       is not wholly over the named models;
     - `inlay_surface_too_steep` (206), `inlay_surface_not_carved` (208),
       `inlay_male_board_too_thin`, `inlay_male_board_small` (209);
     - `inlay_surface_twice`: a second Inlay on a surface in a project;
     - `inlay_floor_through`: in a two-sided project, the pocket's floor
       within 2 mm of the other face's carved surface (F4-6).

     Warnings: `inlay_surface_steep` (206), `inlay_floor_stepped`
     (207), `inlay_glue_gap_small` and `inlay_seat_lift` (accuracy),
     `glue_up_nothing_after` (flush-up off and no operation after).

## How well the plug fits

Phase 7 reads a surface within stated bounds: no cutter is below it by
more than 0.01 mm (S24), and a finish comes within 0.10 mm of touching
it (acceptance 178). The fit rests on these:

- **One height function.** Both boards read `C` on the same grid, the
  male's mirrored cell for cell, so the pocket's floor `C − D` and the
  plug's face are the same surface offset straight up and down: they
  are parallel everywhere, the gap `G` measured vertically (`G · cos θ`
  across a slope `θ`).
- **The face must not land first.** The plug seats on its walls. The
  glue gap must exceed the female floor's scallop, the male face's
  scallop and both sampling bounds together; the panel computes that
  sum from the tools and step-overs and warns `inlay_glue_gap_small`
  when `G` is under it.
- **Walls.** Where the surface is level across a groove the walls are
  the flat inlay's and mate exactly. On a slope, 206 keeps the pocket
  inside the outline and the plug outside its mirror, each by up to
  `Δ · tan(α/2)`, so the plug seats higher, never loose. The seat lift
  is at most `Δ_female + Δ_male`; the panel shows the largest, and over
  half of `D − G` warns `inlay_seat_lift`. A narrow bit keeps it small:
  `Δ = 1 mm` moves a 15° wall 0.13 mm and a 90° wall 1 mm.
- **Registration.** The female is cut in the relief's setup, the male
  through `W` alone. The only re-registration is the flush-up's, if the
  stock was unclamped: its error shows as a step at the plug's edge.

## Project file

Format **34**. `InlayOp` gains `surface: Option<InlaySurface>`,
`InlaySurface { models: Vec<InstanceId>, raise_mm: f64, margin_mm:
Option<f64>, clean_up_mm: Option<f64>, flush_up: bool }` (`margin_mm`
`None` is the finish cutter's diameter); `VCarveOp` gains
`surface_models: Vec<InstanceId>`, empty for a flat carve. Lengths in the
project's units on input (`units_input::mm`). Migration from 33 writes
`null` and `[]`, so the programs are byte-equal; one step, `v33_to_v34`,
with the Profile field of 203. `MaleBoard` is unchanged: an unset width
or height means computed (209) only when the Inlay is on a surface.

## Safety requirements (both features)

S1–S31 apply; S23–S27 hold for every move of the female's and male's
carves on a surface, their floor passes, and the male's rough and finish.
Feature 4 brings three ways to cut wrong: a V-bit that leaves the design
on a slope, a pocket taken for air after the glue-up, and a proud plug
under the rapids.

- **S34 A glue-up is a stop, and after it the plug is solid.** No
  program holds moves from both sides of a glue-up. Each after program
  names it in its header, and the operator's step, which says to saw
  the plug's back to the stock top, is printed between the setups.
  Every after program is checked against a stock solid to the stock top
  over the plug's footprint: a rapid below safe Z there, or a descent
  faster than the plunge rate into it, is refused as over uncut stock
  (S2, S26). Checked on every written file (acceptance 238).
- **S35 A carve on a surface stays in its design.** No cutting move of a
  V-Carve or Inlay on a surface puts any part of the bit (tip, flank,
  ball) below the carved surface outside the design's outline (on the
  male, inside the plug's mirrored outline) by more than 0.01 mm, nor
  below the floor `C − D` (male: its face less `D − G + P + c`) inside
  it. Checked by sweeping the true tool shape along the written moves
  against the surface, as S24 is (acceptance 235, 236).

The first draft's S34 (a glue-up before carving) and S35 (the pocket
refilled before carving) are withdrawn (2026-12-09); the new S34 keeps
their stop and their solid pocket.

## Out of scope

- Reading (b), inlay then carve over it, and reading (c), a model's
  outline as the design: withdrawn (2026-12-09).
- A depth measured along the surface's normal (F4-10).
- Facing the plug's back by machine; the operator saws it (S34).
- A male carved on both faces, and an inlay of a model's 3D shape.
- A raster cut one way only, and a spring pass on a surface finish.
- Any change to the flat Inlay's toolpaths, the V-bit rules, or S17.

## Acceptance tests

Numbered from 230. Fixtures are generated: the dome of "Time saved";
the **lens**, the same hemisphere scaled to 8 mm high, its top at the
stock top of a 100 × 100 × 19 mm stock; and a five-point star 30 mm
across centred on it.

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
234. **Format 34** (203, 205, 209). A format 33 file with every operation
     kind loads, saves as 34 with `false`, `[]` and `null`, and exports
     byte-equal programs. A 34 file is refused by v0.7.0 by name.
235. **The female on the lens** (205–208, 214, S35). The star, `D` 3 mm,
     a 30° V-bit and a tapered ball nose clearing pass, after a Parallel
     finish: at 200 sampled floor points the simulated stock is `D`
     below the lens within 0.02 mm plus the clearing pass's scallop;
     along the outline the walls meet the surface on or inside it, by
     no more than `Δ · tan(α/2)` + 0.02 mm; outside the star the
     simulated stock equals that after the finish within 0.01 mm. A
     constructed program with one move 0.05 mm under the surface
     outside the star is refused (S35). A V-Carve on the surface with
     flat depth `D` equals the female move for move. Each error of 214
     is raised by the smallest project that should (the star off the
     lens's edge; the lens 30 mm high under it; the Inlay before the
     finish), and an end-mill clearing pass warns `inlay_floor_stepped`.
236. **The male follows** (209, 210, S35). The simulated male board's
     face over the area equals `K − C`, through `W`, within the finish's
     0.10 mm and never below it by 0.01 mm; outside the area the board
     is uncut; the clean-up pass lowers only the floor, by `c`. The
     computed board is 60 × 58 × 13.8 mm; 1 mm thinner is
     `inlay_male_board_too_thin`. Moving the star and the lens together
     by (17, −9) mm changes no male program by a byte; moving the star
     alone moves the face with it.
237. **The fit** (accuracy). The simulated male, turned over through
     `W` and lowered onto the simulated female until it touches,
     touches on the walls, not the floor; its face stands above the
     floor by `G` within the two scallops at every sampled point; the
     gap across the walls at the surface is under 0.05 mm; the seat
     lift is under the panel's figure. On a flat heightmap at the stock
     top both boards equal the flat Inlay's byte for byte, the male's
     rough and finish apart.
238. **Glue-up and flush-up** (211, 212, S34). Three setups in order;
     the names; the header line on all six post-processors and only on
     the after programs; the operator's step in Program Details and the
     setup sheet; no program mixes setups; `export --glue-up` writes
     each part alone. The after material is solid to the stock top over
     the footprint, and a constructed rapid 1 mm under the top there is
     refused. The flush-up's finish passes lie on the original finish's
     lines, and the simulated surface over the star after it is the
     lens within the finish's bound and never below by 0.01 mm. Flush
     up off writes no flush-up.
239. **Window and CLI** (213, 214). Through the accessibility tree: the
     Profile's Alternate direction (shown only with an open path); the
     Surface Finish hint; the Inlay's surface group and its three
     lines; the V-Carve toggle; the Glue-up divider and dragging across
     it; Simulate's pause; each error of 214 under its row, with export
     disabled and the reason given. `check` and `export --glue-up` give
     the app's results. Pictures of each state are in
     `docs/specs/phase-7/review/`.

## Test part

**An inlaid lens.** The lens on a 100 × 100 × 19 mm board, roughed with
a 1/4 in end mill and finished Parallel with a 1/8 in ball nose; the
star inlaid 3 mm deep (glue gap 0.5 mm, plug depth 3 mm) with a 30°
V-bit, the floor cleared with a 1/8 in tapered ball nose at 0.1 mm
step-over; the plug from a 19 mm board of a contrasting wood, with the
clean-up pass at 0.5 mm; then the glue-up and the flush-up. Success: the
plug seats on its walls by hand pressure; after the flush-up no glue
line or female wood shows inside the star and no gap at its edge; the
star's points lie within 0.3 mm of where they are drawn; no step at the
plug's edge can be felt. Generic woods. A tester may use their own
design and model; none is committed.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Inlaid lens | | | |
| Open-path Profile, Alternate direction (a slot along a curve) | | | |

## Documentation deliverables

- User guide, Surface Finish: *Both ways*, what it saves and what it
  can show on the surface. Profile: Alternate direction.
- User guide, Inlay: a section **An inlay in a carved surface** (the
  order of the work, keeping the design off steep parts, which bits,
  the male board and Raise, the clean-up pass, the glue-up, sawing the
  back, the flush-up, what the fit depends on). V-Carve: on the surface.
- Quick start: **Inlay a star into a lens**.
- `CONTEXT.md` (proposed): **Carved Surface**, the models' surface a
  carve on the surface measures its depths from. **Plug Face**, the
  male board's top carved to the carved surface turned over, so the
  seated plug follows the pocket's floor; _Avoid_: inverse model,
  negative. **Glue-up**, the stop after an Inlay on a surface, after
  which its plug is solid to the stock top; _Avoid_: stage, second job.
  **Flush-up**, the relief's rough and finish run again over the plug.
  **Both ways** revised to name Profile's Alternate direction.

## Exit criteria

- [ ] Acceptance 230–239 green on macOS, then on all three platforms.
- [ ] S34 and S35 tested on written programs for all six post-processors.
- [ ] The inlaid lens and the open-path Profile cut, rows filled.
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
| 55 | **Carve on a surface**: `surface` on V-Carve and Inlay, the carved surface, depth at a point, the slope rule, floor passes dropped onto the floor, carved first, the female's refusals, S35 (205–208, 214; 235) | 54 |
| 56 | **The male follows**: the area, `W`, the plug face, Raise, the board's size, the male's rough and finish, walls from the face, clean-up pass (209, 210; 236, 237) | 55 |
| 57 | **Glue-up and flush-up**: the split, setups, names, header, operator's step, solid footprint, flush-up, Simulate's pause, two-sided per F4-6, S34 (211, 212; 238) | 56 |
| 58 | **Window and book**: panels, divider, review pictures, the inlaid lens cut; joins slice 45's release (213; 239) | 53–57 |

## Open questions

All decided on 2026-12-11: the maintainer agreed the recommended answer
in every row below ("it looks good and I agree with your
recommendations"). The Recommended column is what is to be built.

| # | Question | Options | Recommended |
| --- | --- | --- | --- |
| F3-1 | **Is this what you meant?** | A: Parallel cut both ways (built: Direction ▸ *Both ways*); B: the same for open-path Profiles; C: each pass cut once each way; D: a direction per operation (built) | A, shown in place (202), plus B (203). Tell us if it was C, or an operation not in the table. |
| F3-2 | Default Direction of a new Parallel finish | Conventional (today); *Both ways* | **Decided 2026-12-09 (maintainer): keep Conventional** ("leave the default as is for now"); *Both ways* stays an option, with the hint of 202. |
| F3-3 | On an alternating Profile, which pass is in Direction? | The last (wall finish); the first (as Engrave) | The last. |
| F3-4 | *Both ways* on a Constant scallop's open passes | Offer it; keep it refused | Keep it refused. |
| F3-5 | A spring pass on a surface finish | A setting; a second operation | A second operation (already possible). |
| F3-6 | **Where is *Both ways*?** The maintainer could not find it on a Parallel Surface Finish (passes run the model's length, lift, return, lower) | — | It is there: Direction offers Conventional, Climb and *Both ways* for Parallel (`dc-app/src/editor/fields.rs`, `FINISH_DIRECTIONS`), hidden only for Waterline and Constant scallop (`editor/surface.rs`, `offered`). The remedy is visibility: the lifting line of 202 under Direction. Surface Rough has no *Both ways* because its raster already alternates and Direction only sets the wall rings; show that as a note under its Direction (200's text, visible, not only in help). |
| F4-1 | **Is this what you meant?** | (a) a pocket into the carved surface; (b) inlay, glue-up, then carve; (c) a model's outline as the design | **Decided 2026-12-09 (maintainer): (a)**, on the carved surface. (b) and (c) withdrawn. |
| F4-2 | Name of the option | *On the model's surface*; *Follow the model*; *On the relief* | *On the model's surface* (`surface`): it says what the depths are measured from. |
| F4-3 | Does plain V-Carve get it, not only Inlay? | Yes; Inlay only | Yes, in slice 55: the female is that carve, so it costs one field and one test (a carved name on a curved panel). |
| F4-4 | An end mill clearing a curved floor | Refuse; warn; allow silently | Warn with the step height when it is over half the glue gap (207): it never gouges, and it is fine for the male's clean-up pass. |
| F4-5 | Defaults of Surface margin and Raise | Margin: the finish cutter's diameter, or a fixed 3 mm; Raise: 6 mm, or 0 | Margin the finish cutter's diameter, so the V-bit works only on finished face; Raise 6 mm, the phase 3 plug base. |
| F4-6 | Two-sided projects | Refuse; top face only; either face | Either face (a spoon's bowl is natural): the glue-up and flush-up fall in that face's programs, before the stock is turned over or after, as the face's order says; the male board stays one-sided; `inlay_floor_through` keeps 2 mm under the floor. Built so unless you say otherwise. |
| F4-7 | Format number | One bump, 34, for all of v0.7.1; one per feature | One bump shared with the contour heightmap and the other addendum, whichever slice lands first writes `v33_to_v34`. |
| F4-8 | The flush-up | Rough and finish again; finish only | Both: the plug's back stands up to the stock top. A finish only when the back is within the finish's leave is a later setting. |
| F4-9 | More than one inlay on a surface | One per project; several, one glue-up | One in v0.7.1 (`inlay_surface_twice`); several sharing one glue-up later. |
| F4-10 | Depth measured straight down or along the surface's normal | Vertical; normal | Vertical: the floor and the plug's face stay one surface offset, a heightfield; the book says the gap across a slope is `G · cos θ`. |
