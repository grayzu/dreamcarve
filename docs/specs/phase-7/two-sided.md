# Phase 7 addendum: Two-sided machining — Functional Spec

**Status:** accepted 2026-12-06 by the maintainer ("looks great"),
with the open questions as taken and one instruction: the spoon they
tested with is a purchased design and is never used in the repository,
its tests, its fixtures or its documentation. Written that day at
their request after testing the phase 7 build ("should be a way to cut
both sides of a 3D model").
**Amended 2026-12-06** by the maintainer, on four points the design
addendum raised (its open questions 3 to 6): the order warning (165),
whose a model's tab is (155, 163), what refuses the switch back to One
(155, acceptance 195), and a Photo V-Carve on the bottom side (160).
**Amended 2026-12-07** by the maintainer, settling the point that
stayed open: the edge line where a model's edge is upright (162;
"Open questions", 11).
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27). Numbering continues from there: capabilities from
155, acceptance tests from 195, safety rules from S28.
**Reverses:** `functional.md` "Out of scope" ("a second side, flipping
the stock") and phase 6's ("a second face"). Undercuts that neither
side can see stay out.
**Decision records:** ADR-0003 (the cut stock is a heightfield) is kept
and extended: a two-sided stock is two heightfields, one from each
face. ADR-0001 (Y-up, Z-up) is unchanged: the bottom side is a
mirrored view of the same project space.
**Delivered as:** sub-phase 7.7, on the phase 7 branch, before `v0.7.0`.

## Where this comes from

PureCutCNC has no two-sided machining, so there is nothing to port and
this is designed here. `docs/plan.md` keeps such things until after
1.0 as a rule; the maintainer has asked for this one now, as phase 3
did for Inlay and Photo V-Carve.

The behaviour reference is how hobby CAM is used for it in public: the
maintainer pointed at a video walk-through of a spoon and spatula set
cut from both sides (*The BEST CNC Spoons & Spatulas I've Ever Made*,
Cutting It Close, <https://www.youtube.com/watch?v=HQTH2i6T-Hk>), and
Vectric's published description of a double-sided job. Both are used
at the level of what the operator does and why. No proprietary file is
opened and no product's computation is inferred (`AGENTS.md`). What
that walk-through does, in its own order:

1. The job is two-sided, flipped left to right, with work zero at the
   stock's centre, which the flip does not move.
2. Pairs of alignment holes, mirrored across the flip line, are drilled
   through the stock into a board under it. Screws or dowels through
   them hold the stock and put it back in the same place after the
   flip. The XY zero is never touched again.
3. Top side: rough around and over the models with a long end mill,
   then finish with a tapered ball nose. Only the models are selected,
   with a boundary a tool's width outside them.
4. Flip, same holes, re-zero Z only. Bottom side: rough, then finish.
   The second rough goes through to where the first left off, so the
   parts are then held only by **tabs**: thick bridges between each
   part and the stock round it, which are part of what is modelled and
   are cut off by hand afterwards.
5. How far each side cuts past the middle is a setting: past it for a
   clean edge with a long tool, or to the middle only with a shorter
   tool and more sanding.
6. Roughing both sides before finishing either was tried and found
   unsafe: after the second rough only the tabs hold the part.

## Goal

A hobbyist can carve a part that has shape on both faces: a spoon, a
spatula, a handle, a bowl with a foot. They place the model inside the
stock's thickness, say which way the stock is turned over, drill
alignment holes, cut the top side, turn the stock over on the same
holes, and cut the bottom side. Tabs they placed hold the part in the
stock until they cut it free by hand. DreamCarve shows the model and
the simulated stock from both faces before anything is cut, writes one
set of programs a side, and never writes a program that would leave
the part loose.

## Users and scenarios

- **Sam** imports a spoon as an STL. On the Stock step they turn on
  **Two-sided**, flipped **left to right**, and the thickness is
  32 mm. The spoon is 26 mm thick; *Centre in thickness* puts 3 mm
  above and below it. **Add alignment holes** puts two pairs of holes
  beside the spoon, mirrored across the stock's centre line, and a
  Drill operation for them on the top side. Sam places four tabs round
  the spoon's outline. On the top side: a Surface Rough and a Surface
  Finish. Sam presses **Bottom** on the side switch: the Viewport shows
  the stock turned over, the spoon's underside up. They add a rough and
  a finish there too. Simulate plays the top side, shows *Turn the
  stock over*, and plays the bottom; Sam drags the view round to look
  at the underside. Export writes `spoon-top-….nc` and
  `spoon-bottom-….nc` files.
- **Alex** forgets the tabs. The Operations step marks the bottom
  side's rough with an error: *this cut would leave `spoon` loose: add
  tabs round it, or leave a skin*. Export refuses until one or the
  other is there.
- **Jo** has only a short end mill. They set each side's roughs to stop
  at the model's edge line and not pass it. The two sides meet in the
  middle; Simulate shows a faint ridge there under *Uncut material*,
  which Jo sands off.
- **Sam, later,** cuts a plaque that needs only a pocket and a
  chamfered rim on its back. The bottom side takes ordinary 2.5D
  operations, drawn as they will be seen once the stock is turned over.

## Capabilities

### The two-sided job

155. **Two sides.** The Stock step gains **Sides**: *One* (the
     default, and every project until now) or *Two*, and with Two,
     **Turned over**: *Left to right* (about the stock's centre line
     that runs front to back) or *Front to back* (about the one that
     runs left to right). A two-sided project has a **top side** and a
     **bottom side**. Shapes, models and tools belong to the project;
     every operation belongs to one side, and so does every tab placed
     for a Profile. A tab on a model belongs to the model, not to a
     side (163). Switching a project back to One is refused, with the
     reason, while it has an operation on the bottom side, a tab on
     the bottom side, a tab on a model, or a *Past the edge line*
     (162) that is not 0: none of them means anything with one side,
     and none is deleted silently. *Amended 2026-12-13*
     (`twins-and-through.md`, 232–235): a tab on a drawn shape belongs
     to the shape, as a model's does, and turning back to One makes it
     a Profile tab again.

156. **The side switch.** Wherever operations are shown (the
     Operations and Simulate steps, the Viewport's toolpath preview,
     the Export step's Program Details) a two-way control, **Top** and
     **Bottom**, says which side is being looked at. On the Bottom the
     2D Viewport shows the stock as it lies on the machine after it is
     turned over: mirrored about the flip line, the model's underside
     up, shapes where they will be. A shape or model is still one
     thing: moving it on either side moves it on both. Coordinates in
     the read-out are the machine's for the side shown.

157. **Work zero does not move.** Work zero is set once for both
     sides. With zero at the stock's centre the flip leaves it where it
     was. With zero at a corner or an edge, the same corner *of the
     machine's view* is used on both sides (bottom-left stays
     bottom-left), which is the same point on the table as long as the
     stock goes back in the same place: that is what the alignment
     holes are for. Z zero follows the project's existing choice (the
     stock top or the bed) on each side. The Stock step says, for the
     chosen zero, in one line, what must stay put between the sides.

158. **A model inside the thickness.** A model's Properties already
     have Top (131). In a two-sided project they add **Centre in
     thickness** and read back the stock above the model and below it.
     A model taller than the stock is an error in a two-sided project,
     not a warning, since both faces are cut.

159. **Alignment holes.** **Add alignment holes** (Stock step, and the
     Shape menu) adds pairs of circles mirrored across the flip line,
     outside every model's outline, of a diameter the user gives (their
     dowel or screw), and one Drill operation for them on the top side.
     They are ordinary circles and an ordinary Drill: the user may move
     them, add more, or draw their own. A two-sided project with no
     pair of same-sized holes mirrored across the flip line gets a
     hint, not an error: clamps against a fence also work. A Drill
     never goes below the stock bottom by more than the existing
     through-cut allowance (S2 stands); the book says how the holes
     reach the board underneath.

### Cutting each side

160. **Operations on a side.** A new operation is added to the side
     being looked at, and can be moved to the other. Every kind works
     on either side but one: a Photo V-Carve is refused on the bottom
     side, since a bitmap has no mirrored form. On the bottom side a 2.5D operation's depth is
     measured from the bottom face, and its shapes are cut as they lie
     once the stock is turned over. Cut order is: every top-side
     operation in its order, then every bottom-side one.

161. **A surface operation sees its own side.** On the top side a
     Surface Rough or Surface Finish cuts the model as seen from above;
     on the bottom side, as seen from below. Everything else about them
     is as in 143–149: the same strategies, tools, boundary choices,
     accuracy and limits. What neither side can see (a hollow under an
     overhang on both faces) is left as walls, and the model sheet's
     note says so.

162. **To the model's edge, from both sides.** With the default
     boundary (*To the model's edge*, 145 as amended on 2026-12-06)
     each side cuts round the model down to its **edge line**, the
     line where the model is widest as that side sees it, and no
     lower. Where the model's edge is upright, a wall at its outline,
     the edge line is the middle of the stock's thickness wherever the
     wall crosses it, and the end of the wall nearest the middle where
     the wall lies wholly above or below it (the maintainer's decision
     of 2026-12-07, open question 11): so the deeper of the two sides'
     cuts round the model is as shallow as it can be. After both
     sides the stock round the model is cut through along that line,
     except at the tabs (163). **Past the edge line**
     (0 by default, up to the tool's cutting length) lets a side's
     operations go that much further down round the model, so the two
     sides overlap and leave no ridge; a side whose tool cannot reach
     may stay at 0 or stop short with a negative value, and the ridge
     left in the middle is reported as uncut material (166).

163. **Tabs on a model.** The Tab tool places tabs on a model's
     outline as it does on a Profile's: where, how many (*Add evenly*),
     and each one's **width** along the outline. A model's tab also has
     a **thickness** (6 mm by default) and runs from the model across
     the cut round it to the standing stock. It is centred on the edge
     line where it stands. It belongs to the model, not to a side: it
     is a bridge that both sides leave. Surface operations on both
     sides leave it standing: they ride over it as they ride over a Profile's tabs
     (144). Tabs are shown on both sides and in the simulation. They
     are cut off by hand; nothing DreamCarve writes cuts them. *Amended
     2026-12-13:* the same tab stands on a drawn shape's outline, centred
     in the stock's thickness, and every Profile of either side that cuts
     that outline leaves it (`twins-and-through.md`, 232–236).

164. **The part is never left loose.** After the bottom side's cuts, a
     model that both sides cut round must still be joined to the
     standing stock: by at least two tabs, or by a **skin** (a bottom
     side surface operation with *Past the edge line* negative enough
     that the sides do not meet, or a Profile that leaves an onion
     skin). Otherwise the operation that would free it has an error,
     and export refuses (S29). One tab is a warning: the part can
     swing on it.

165. **Order within a side.** The Operations step warns when a side's
     Surface Finish comes before that side's Surface Rough (as today),
     and, new, when in the list of operations the bottom side's rough
     for a model stands before the top side's finish of it. With one
     turn (160, 168) the top side is always cut first, so a bottom
     rough can never run before a top finish: the warning is raised
     from the order of the list, and says that the list shows an order
     that is not the one cut. Roughing the bottom before the top is
     finished would leave only the tabs holding the part, the sequence
     the reference found unsafe, and it is not offered. It is a
     warning; the list's order is the user's.

### Seeing and checking

166. **The stock from both faces.** The simulation of a two-sided
     project cuts the top-side runs into the stock from above and the
     bottom-side runs from below, and shows what is left between: a
     solid with both faces carved, open where the two meet. The view
     turns freely, underside included, and a **Bottom** view joins
     Top, Front and Right. Playback runs the top side, pauses on a
     marker, *Turn the stock over*, and runs the bottom. **Gouges**
     and **Uncut material** (151, 152) are checked on each face against
     the model as that face sees it, and listed with their side.

167. **The model from both faces.** The Model layer and the model
     sheet draw the model's own mesh (as amended on 2026-12-06), so
     its underside is seen as it is. In the 2D Viewport the Bottom
     side shows the model's view from below.

### Writing programs

168. **Programs a side.** Export writes the top side's programs and
     the bottom side's programs as separate files, named with the
     side, each split by tool as the project's setting says. No
     program holds moves of both sides (S28). Each program's header
     comment names its side and, for the bottom, how the stock is
     turned over. Program Details lists them in the order they are
     run, with the turn between. `dreamcarve export --side top|bottom`
     writes one side; `check` and `simulate` cover both, and
     `simulate --side` shows one face's picture.

169. **In the project file.** The project holds the Sides choice and
     the flip, each operation's and each Profile tab's side, a model's
     tabs with their thickness, and each surface operation's *Past the edge line*. A
     project with one side saves nothing new. (Whether this is still
     format 33, which no release has written, or 34 is the design
     addendum's to say.)

170. **Everything else follows.** Undo, selection, copies (a copy of a
     model carries its tabs and its operations on both sides), linked
     models (an updated model keeps its tabs where they were along its
     outline, by distance round it), the Warnings drawer, units and
     themes work on both sides.

## Out of scope

- More than two sides; a rotary axis; indexed turning.
- Flipping about any line other than the stock's two centre lines.
- Cutting the tabs, or cutting the part free, in a program.
- Drilling alignment holes into the spoilboard below the stock bottom
  beyond the existing through-cut allowance.
- A different stock, or a different work zero, for each side.
- Arranging several parts in one stock automatically (nesting is phase
  8); several models in one two-sided stock, each with its tabs, do
  work.
- Undercuts neither side sees.
- Probing, or measuring how well the stock went back.

## Acceptance tests

195. **Sides** (155, 160, 169). A project switched to Two and back
     with no bottom operations saves as it was; with a bottom
     operation, a bottom-side tab, a tab on a model or a *Past the
     edge line* that is not 0 the switch back is refused. An operation
     moved to the other side keeps its settings.
196. **The mirrored view** (156, 157). For both flips and for zero at
     the centre and at each corner: a marked point of the top side is
     shown, and cut, on the bottom side at its mirror image about the
     flip line, and work zero is the same point of the table.
197. **A hole through both sides** (160). A Drill on the top and a
     Bore on the bottom on the same circle meet on one axis within
     0.001 mm, for both flips: the bottom program's circle centre,
     turned back, is the top's.
198. **Each side sees its own face** (161). On a lens with a different
     curve on each face, the top finish follows the upper curve and
     the bottom finish, turned back, the lower: the cutter never
     enters the exact solid from either side, and comes within the
     finish's accuracy bound of each face.
199. **The edge line** (162). On a ball in a block: each side cuts
     round it to the equator and no lower with *Past the edge line*
     0; with 1 mm the two sides overlap by 2 mm; with −1 mm a 2 mm
     band is left and reported as uncut on both faces.
200. **Tabs stand** (163, 164). With four tabs on the ball, no move of
     any surface operation on either side enters a tab's body, for
     every strategy and tool shape; the simulated stock joins the ball
     to the block through each tab and nowhere else.
201. **Never loose** (164, S29). The ball with no tab and no skin: the
     bottom rough has the error and export writes nothing for either
     side. With one tab: a warning, and it exports. With two: clean.
     With a skin left by a negative *Past the edge line*: clean.
202. **Order** (165). A bottom rough listed before the top finish of
     the same model warns; listed after it, not.
203. **The stock from both faces** (166). After both sides the
     simulated ball stands within the simulation's tolerance of the
     exact ball on both faces; the cut round it is open except at the
     tabs; playback ends where the build ends, through the turn; a
     gouge made on the bottom face is listed as the bottom's.
204. **Programs a side** (168, S28). For the ball and for the
     generated spoon, on all six post-processors and both splits: no
     file holds moves of both sides; every header names its side; the
     bottom programs, simulated on stock turned over, cut the model's
     underside; `--side` writes one side's files only; each program
     passes the safety pass.
205. **A two-sided plaque** (160). A pocket on the bottom of a part
     profiled from the top lands under the part, mirrored correctly,
     at its depth from the bottom face.
206. **An updated model keeps its tabs** (170). A linked model updated
     from a larger file keeps its four tabs at the same fractions round
     its outline and both sides' operations.
207. **The window** (155–168). Through the accessibility tree: Sides
     and Turned over on the Stock step; the side switch on Operations,
     Simulate and Export; Add alignment holes; a model tab's thickness;
     the never-loose error on its operation; the Bottom view. Pictures
     of every state are in `docs/specs/phase-7/review/`.

## Safety requirements

S1–S27 apply to each side's programs unchanged, measured from the face
that is up: in particular S23 (never below the stock bottom or the
floor) and S24 (the cutter stays out of the model) hold for the bottom
side against the model as it lies once turned over. New:

- **S28 A program belongs to one side.** No program holds moves of both
  sides; its header says which side it is and how the stock lies for
  it. Checked on every written file (acceptance 204).
- **S29 A two-sided part stays held.** Export refuses when, after the
  bottom side's cuts, a model both sides cut round would be joined to
  the standing stock by nothing: no tab and no skin. It is worked out
  from the project (the operations' boundaries, the edge line, *Past
  the edge line*, the tabs), never from a simulation (S22 stands), and
  checked again on the written programs: no cutting move of either
  side enters a tab's body (acceptance 200, 201).
- **S30 The bottom side is the mirror, exactly.** A bottom-side program
  is the project's geometry mirrored about the flip line and turned
  over, by one function that the generators, the preview, the
  simulation and the safety pass all use. A hole drilled from both
  sides meets itself (acceptance 197); arc directions, climb and
  conventional, and tool-side rules are re-derived for the mirrored
  view and tested, not assumed.

The Safety chapter gains a section on turning the stock over: holding
with screws or dowels through the alignment holes, never changing XY
zero between sides, re-zeroing Z, roughing and finishing one side
before turning, what holds the part after the second rough, and
cutting the tabs with a hand saw with the machine stopped.

## Test part

**A two-sided spoon.** A generated spoon of DreamCarve's own (a bowl
and a handle, curved on both faces), about 250 × 60 mm in 25 mm
hardwood, two pairs of alignment holes, four tabs. Top: rough with a
1/4 in end mill, finish with a ball nose or a tapered ball nose. Turn
over. Bottom: rough, finish. Success: the two faces meet at the edge
line within 0.3 mm all round (the step between them, felt and
measured); the bowl's wall thickness is within 0.4 mm of the model's;
the tabs held through both sides. A tester may use a spoon of their
own at the bench, but only DreamCarve's generated spoon is in the
repository: no purchased or third-party model is committed, pictured
or named.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Two-sided spoon | | | |

## Documentation deliverables

- Quick start: **Carve a spoon from both sides** (the generated spoon,
  end to end, with the turn).
- User guide, new chapter: **Two-sided machining** (sides and the flip,
  work zero, placing a model in the thickness, alignment holes and how
  to use them, operations on each side, the edge line and going past
  it, tabs on a model, what holds the part, the simulation from both
  faces, the programs and the order to run them).
- Updated: Stock and origin, Operations, Tabs, Surface Rough, Surface
  Finish, Simulation, Exporting, Safety, The project file, Models.
- `CONTEXT.md`: **Side**, **Top Side**, **Bottom Side**, **Flip Line**,
  **Alignment Hole**, **Edge Line**, **Model Tab**, **Skin**.
- ADR-0003: a third amendment (a two-sided stock is two heightfields).

## Exit criteria

- [ ] Acceptance tests 195–207 green on macOS, then on all three
      platforms in CI.
- [ ] S28–S30 each have tests on written programs for all six
      post-processors.
- [ ] The two-sided spoon cut and its row filled.
- [ ] The quick start and the chapter written, with screenshots.
- [ ] `CONTEXT.md` and ADR-0003 updated.
- [ ] The maintainer's review of the working build.

## Open questions

Accepted by the maintainer on 2026-12-06 as taken; 7 amended and 11
added the same day; 11 settled on 2026-12-07.

| # | Question | Decided |
| --- | --- | --- |
| 1 | Which flip is the default? | Left to right, as the reference job is set up; Front to back is offered. |
| 2 | What holds the part: tabs as bridges of stock left by the surface operations (163), or tabs modelled as part of the mesh, as the reference file has them? | Tabs placed in DreamCarve, on the model's outline, with a thickness. The user's model stays as their modeller made it, and an updated model keeps its tabs. |
| 3 | Is a part with no tab and no skin an error, or a warning? | An error that stops export (S29). A part coming loose under a spinning tool is the most dangerous thing this feature can do. |
| 4 | Should DreamCarve drill alignment holes into the board under the stock? | No: a Drill stays within the through-cut allowance. The book gives the two usual ways (drill the board first with the same operation and no stock on it; or finish the holes by hand, as the reference does). |
| 5 | How far past the edge line by default? | 0: the sides meet at the widest line, which works with any tool long enough to reach it. The user raises it for a cleaner edge with a longer tool. |
| 6 | A model tab's shape and default size. | A rectangular bridge 6 mm thick and 10 mm wide, centred on the edge line. The reference uses thick round ones; a rectangle is what a flat or ball tool leaves cleanly from both sides. |
| 7 | Rough both sides, then finish both? | Not offered (amended 2026-12-06): with one turn every top-side operation is cut before any bottom-side one. A list that puts a bottom rough before the top finish gets the warning of 165, which says so. The reference tried the sequence and advises against it. |
| 8 | 2.5D operations on the bottom side in this sub-phase, or surface operations only? | Both: the mirror is the same function for every kind, and a pocket or a profile on the back is the simplest two-sided job there is. |
| 9 | Is this in `v0.7.0`, or its own release? | In `v0.7.0`, as sub-phase 7.7: the maintainer asked for it as part of this phase's 3D work. |
| 10 | One-sided projects that only need the default boundary fix: does anything here change them? | No. A project with one side behaves exactly as phase 7 does after the 2026-12-06 boundary change. |
| 11 | What is the edge line (162) where a model's edge is upright? A vertical wall at the outline is a band of heights, not a line. | **Settled 2026-12-07** by the maintainer: the middle of the stock's thickness wherever the wall crosses it; where the wall lies wholly above or below the middle, the end of the wall nearest it (in the project's Z, `clamp(mid-stock, lowest of the band, highest of the band)`). With the middle of the wall, which was built until then, a wall mostly in the top half made the bottom side cut much deeper than it needed to; mid-stock makes both sides' deepest cut as shallow as it can be. Where there is no band (a ball's equator) nothing changes, and a project with one side keeps its rim. The design addendum's open question 7 says how it is built. |
