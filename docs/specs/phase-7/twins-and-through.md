# Phase 7 addendum: Twins and depths from the stock — Functional Spec

**Status:** accepted 2026-12-10; amended 2026-12-13 by the
maintainer's decision on tabs in a two-sided project (233–237).
Amended on 2026-12-10 with the
maintainer's review comments (relinking twins, *To the middle*, the
depth's choices kept out of the way, one twin each, drawn parts never
left loose) and their answers to every open question. Written 2026-12-09 at their request,
from two notes of their end-to-end testing:

1. *"Should be able to duplicate / sync top and bottom operations so
 that user does not need to duplicate them manually."*
2. *"Add ability to reference stock dimensions from operations so the
 user can define the depth of a profile, drill, bore as the thickness
 of the stock instead of having to keep them in sync or remember the
 thickness of the stock."*

**Augments:** `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30), phase 1 acceptance 5 and S1 (the through cut), and
`contour-heightmap.md` (171–187, 208–219, S31, slices 37–45), which
ships in the same release. Numbering: capabilities 188–199, 223,
233–237, 276 and 280, acceptance tests 220–229, 248, 258–263, 277–279
and 281–282, safety rules S32, S33, S36 and S39, slices 46–51, 65, 66, 70
and 71 (200–214,
230–239 and S34–S35 are `both-ways-and-carved-inlay.md`'s, 215–222
and 240–247 `rough-leave-and-air-cuts.md`'s; renumbered 2026-12-10).
**Decision records:** ADR-0002 (project format): one format bump,
shared with the contour heightmap if both land in `v0.7.1` (199).
ADR-0001 and ADR-0003 unchanged.
**Delivered as:** part of sub-phase 7.8, released as `v0.7.1`.

## Where this comes from

**Today.** A two-sided job needs the same Surface Rough and Surface
Finish on each side. The window has *Duplicate* (a plain copy, same
side, `dc-app/src/command/operations.rs`, `duplicate`) and *Move to
the bottom side* (`dc_job::sides::move_to_side`), so the bottom's
operations are made by duplicating and moving, and every later change
is made twice.

A depth is a number below the face that is up. Phase 1's through-cut
rule (acceptance 5, as changed 2026-11-24;
`dc-project/src/model.rs`, `through_cut_depth_mm`) makes a depth that
reaches the stock bottom a **through cut**: a Profile, Pocket, Engrave,
Bore or plain Drill so set goes on to the bottom minus its through-cut
allowance. The rule reads the depth against the thickness *at the
time of cutting*, so the number the user typed decides, and it does
not follow a thickness changed later:

- **Thickness raised** (18 → 19 mm, depth 18): the depth no longer
reaches the bottom and is cut as set. A 1 mm skin is left and the
part is not freed. Nothing says so.
- **Thickness lowered** past the depth by more than the allowance
(18 → 17 mm, depth 18, allowance 0.2): generation refuses the
operation (`dc-cam/src/passes.rs:76–83`, `BelowMaterialBottom`, "cuts
18 mm deep, but the stock and through-cut allowance permit 17.2
mm"); the export safety pass would refuse it too
(`dc-gcode/src/safety.rs:1166`). Safe, but late: validation has no
check of a depth against the thickness, so it shows only as a
generation error on the operation.
- **Lowered by less than the allowance** (18 → 17.9 mm): a through
cut, to 18.1 mm. Correct.
- **Thickness unset** (allowed since the fix *a model before the
thickness*, worklog 2026-12-09): `stock_thickness_unset` stops
export, as before.

**PureCutCNC.** No two-sided machining and no linked operations: its
`duplicateOperation` (`src/store/slices/operationsSlice.ts`) is a
plain copy, as ours is. For depths it has an answer: a feature's
bottom is a Z measured **up from the stock bottom** (`z_bottom`,
default 0; `featureDepth` in
`src/engine/operations/camPlan/createCamPlan.ts` is `thickness − z_bottom`). A cut to `z_bottom` 0 is through whatever the thickness,
and one to 0.5 leaves 0.5 mm. Its types also declare named
dimensions with a `formula` ("`stock_thickness - 3`",
`src/types/project.ts:74`), but nothing evaluates the formula:
`resolveDimensionRef` (`src/engine/toolpaths/geometry.ts:128`) returns
the stored value. So the measure from the bottom is ported (195);
the formula is not, there being nothing to port.

DreamCarve's own precedent: fields take sums (`dc-app/src/formula.rs`,
the maintainer's request of 2026-11-25), worked out as typed, with "no
variables, no names, no formula in the file".

## Goal

A user who cuts a part from both sides sets up each strategy once: the
bottom side's operation is the top's **twin** and follows every edit.
A user who cuts through says **Through**, not a number, and the cut
follows the stock when they measure it again. Neither feature changes
a program that a project without them writes.

## Users and scenarios

- **Sam** has a Surface Rough and a Surface Finish on the top side of
a two-sided spoon job. On each row's menu, *Copy to the other side*.
The Bottom side now lists both, each marked as the twin of the top's.
Sam raises the finish's step-over on the top; the bottom's changes
with it, in one undo step.
- **Alex** sets a cut-out Profile's depth to **Through**. The field
reads *Through · 18.20 mm*. After measuring the board at 17.6 mm,
Alex corrects the thickness, and the field reads *Through · 17.80 mm*
with no other edit.
- **Jo** made a project before this release, Profile depth 12 in
12 mm stock (a through cut by phase 1's rule), and now sets the
thickness to 12.7. Under the thickness field: *`Profile 1` went
through at 12 mm and now leaves 0.70 mm*, with **Make it Through**.
- **Kim** wants a 0.5 mm onion skin. The depth's menu has *Leave at
the bottom*: 0.5 mm. It stays 0.5 mm whatever the thickness.

## Capabilities

### The other side's twin

188. **Twins.** In a two-sided project an operation may have a
 **twin**: an operation of the same kind on the other side whose
 shared settings (189) are always equal to its own. A twin is an
 ordinary operation in every other way: its own id, its own place
 in its side's list, generated, checked, simulated and written to
 its side's programs as any operation is. The link is between two
 operations, both ways; neither is the original.
189. **Shared and own.** Every setting is shared except these, which
 are each twin's own:
     
     | Own                                     | Why                                     |
     | --------------------------------------- | --------------------------------------- |
     | Side (`face`)                           | it is what makes them twins             |
     | Name                                    | renaming one does not rename the other  |
     | On/off (`enabled`)                      | to cut or test one side alone           |
     | Place in the list                       | each side's order is its own (160, 165) |
     | A Profile's tab request                 | a two-sided project holds none (235)    |

      *Amended 2026-12-13 (233):* a two-sided project's tabs on a drawn
      shape belong to the shape, so twins have no tabs of their own.
     

      Shared, and copied as they are: tool, targets, depth (measured
      from each twin's own face, 160), step-down, depth passes,
      step-over, strategy, direction, leaves, boundary, *Past the edge
      line*, entry, leads, corner relief, last pass, start point,
      through-cut allowance, safe Z, and every other kind-specific
      field. Two are copied with a change, because the bottom is a
      mirror (`two-sided-design.md`, "Handedness"):
     - **Left and Right** of an open path swap, so the twin cuts the
     same physical side of the line. (A moved operation keeps its
     setting and cuts the other side, `side/turn.rs`; a twin must
     not.)
     - **A Pocket's `rest_of`** names the twin of the operation the
     other names. A Pocket whose `rest_of` has no twin cannot be
     copied (190).

      Nothing else changes. Climb stays climb: generators work in the
      side's own view, where a climb cut is a climb cut (the design
      addendum's worked example, "A climb Profile outside a part").
      Angles stay the same number, as the machine sees them: 0° and 90°
      lie the same way in the wood on both sides; any other angle lies
      mirrored, as for a moved operation.
190. **Making a twin.** *Copy to the other side* on an operation's row
 menu and in its editor's header makes its twin on the other side,
 at the end of that side's list, with the same name, and selects
 it with the side switch left where it was. It is one undo step.
 It is offered only in a two-sided project, for an operation with
 no twin, of a kind that may have one (191). When it cannot be
 made the item is disabled with the reason beside it (a refused
 kind; a `rest_of` with no twin; a Photo V-Carve).

     **Both sides at once.** In a two-sided project, the Operations
      step's *Add* lists Surface Rough and Surface Finish twice: on the
      shown side, and *on both sides*, which adds the operation and its
      twin in one step. When the project is turned to Two with top-side
      surface operations that have no twin, the Operations step shows,
      in place above the list, *2 surface operations have no twin on
      the bottom side* with **Add twins** (one undo step) and a close
      button. No dialog.
191. **Which kinds.** May have a twin: **Surface Rough, Surface Finish**
 (the case asked for), **Profile, Pocket, Drill, Bore** (a cut
 from both faces to meet, or a hole drilled from both to avoid
 breakout, as acceptance 197 drills one). Refused, with the
 reason: **V-Carve, Engrave, Inlay** (the twin would carve the
 drawing's mirror image on the back, which is almost never wanted;
 an Inlay's male board has one side), **Photo V-Carve** (refused on
 the bottom side already, 160).
192. **Editing, and what ends a link.**
     - An edit of a shared setting on either twin is made to both, in
      one undo step. That includes an edit made elsewhere that changes
      one: a target added by copying a model (170), a tool replaced,
      a shape deleted from the targets.
     - **Unlink**, on either twin's menu and in the editor's strip
     (193), ends the link and keeps both operations with their
     settings: from then they drift, as a copy would. One undo step.
     - **Delete** removes that twin only; the other stays, unlinked.
     The row menu also has *Delete both*. Each one undo step.
     - **Move to the other side** is refused for a twin, with the
     reason *it is linked to `<name>` on the bottom side: unlink it
     first*: moving one would put both on one side.
     - **Duplicate**, Copy and Paste make a plain operation on the
     same side, not linked.
     - Switching the project back to One is already refused while any
     operation is on the bottom side (155); nothing changes there.
     - **Link as twins** makes two existing operations twins, so a
     link ended by Unlink or Delete can be made again without undo
     (the maintainer's decision of 2026-12-10, open question 13).
     *Link to…* on a row's menu and in the editor's header opens a
     submenu of the other side's operations of the same kind with no
     twin; each item's second line, in muted text, says what linking
     changes on it (*3 settings change: tool, depth, step-over*, or
     *nothing changes*). The operation the command is invoked from
     wins: the chosen one takes its shared settings (189, Left and
     Right swapped and `rest_of` named across as a copy makes them),
     keeps its own, and the item says so (*Link `Profile 2` (bottom)
     here, taking these settings*). One undo step; undo is the way
     back, and no dialog asks first. Two operations cannot be picked
     together for it, as the list shows one side at a time.
     - Linking is not offered in a one-sided project, nor for an
     operation of a refused kind (191). The submenu lists no
     operation on the same side or of another kind; an operation of
     the other side that already has a twin is listed disabled, with
     *linked to `<name>` on the top side: unlink it first*; a Pocket
     whose `rest_of` has no twin is disabled with 190's reason.
193. **In the window.**
     - **Operations list:** a twin's row has a link glyph and, in muted
      text after its name, the other's side (*bottom*). Hover names
      the twin. Clicking the glyph turns the side switch and selects
      the twin.
     - **Editor:** under the header, a one-line strip: *Twin of
     `<name>` on the bottom side. Changes here change both, except
     the name, on/off, list place and tabs.* with **Go to twin** and
     **Unlink**. Fields look as they always do.
     - **Design Tree:** a shape's or model's hover lists the operations
     that cut it (phase 4, capability 67); a twin is listed with its
     side, *Surface Rough 1 (top), Surface Rough 1 (bottom)*.
     - **Warnings drawer, Program Details, Simulate:** each twin is
     listed as an operation of its side, named with the side where
     both sides are listed, as today.
194. **Twins in a file that does not agree.** A project is read as
 written. A twin link that is broken (names no operation, is not
 named back, is named by two operations, joins two operations on
 one side or of different kinds, or is in a one-sided project) is
 an error, `twin_broken`, worded as 199 gives it. A twin of a
 refused kind (191) is an error, `twin_kind_refused`. Twins whose
 shared settings differ (a hand-edited file) are an error,
 `twin_differs`, naming the first setting that differs. Each stops export and stands on the
 operation in place, with **Unlink** and, for `twin_differs`,
 **Take the top's** and **Take the bottom's**. Nothing is
 re-synced silently: which one is right is the user's to say.

### Depths from the stock

195. **Through, Leave and To the middle.** The depth of a **Profile,
 Pocket, Engrave, Bore or plain Drill** (the kinds phase 1's
 through-cut rule covers) is one of:
     - a **number**, below the face cut from, as today;
     - **Through**: the stock's thickness, so the cut goes on to the
     through-cut allowance below the far face. It resolves to
     `thickness + through_cut_allowance_mm`, exactly what the
     through-cut rule makes of a depth equal to the thickness;
     - **Leave** *n*: the cut stops *n* above the far face, a skin of
     *n* (PureCutCNC's bottom measured from the stock bottom). It
     resolves to `thickness − n`, *n* above 0 and below the
     thickness. *Leave 0* is Through;
     - **To the middle**, in a two-sided project only, for a Profile,
     Pocket, Bore or plain Drill (the kinds that may have a twin,
     191): the cut goes from its face to the middle of the stock's
     thickness and on past it by its through-cut allowance. It
     resolves to `thickness / 2 + through_cut_allowance_mm`. A
     Profile or Pocket and its twin so set meet in the middle and
     overlap by twice the allowance, so no ridge is left; with an
     allowance of 0 they meet exactly (the maintainer's decision of
     2026-12-10, open question 11).

      Each resolves from the thickness when it is read, so it follows
      every change of the thickness. A countersink Drill's depth
      follows its tool (format 21) and takes none of them. V-Carve,
      Inlay and Photo V-Carve depths are carving depths from the top
      and take none of them. Surface Rough and Surface Finish have no
      depth: they cut to their models, placed by their Top (131), and
      the edge line already follows the thickness (162); nothing
      changes for them. In a two-sided project each side resolves from
      its own face, so Through from either face cuts the whole
      thickness, and a twin's depth, being shared, is the same choice
      on both sides.

      **The middle is the stock's**, half the thickness, also where the
      target is a model. It is where the edge line lies on a model's
      upright walls (162, the maintainer's decision of 2026-12-07), so
      a Profile round such a model and the surface operations meet at
      one height. It does not follow a model's edge line elsewhere: a
      Profile or Pocket cuts to one depth all round, and the edge line
      of a rounded model rises and falls along the outline; a Profile
      that followed it would be a 3D cut, which the surface operations
      already are.

      **Safety with To the middle.**
     - The never-loose check (164, S29) reads both halves through the
     one resolver (S32): after the second twin the web is gone along
     the cut, so a model a Profile or Pocket pair cuts round must be
     held by tabs, or the error stands on the bottom twin, which
     frees it. Each twin's tabs are its own (189); the check counts
     each at the height it leaves. A part of drawn shapes is asked
     the same (223, the maintainer's decision of 2026-12-10, open
     question 16).
     - An allowance of half the thickness or more would take the first
     side's cut through the stock before the turn, freeing the part
     with nothing cut from the other face. It is an error at the
     field, `depth_middle_through`: *To the middle with an allowance
     of 10 mm goes through 18 mm stock from one side: keep the
     allowance under 9 mm*.
     - A one-sided project never shows or takes To the middle. A
     project turned back to One (possible only with no operation on
     the bottom side, 155) keeps the setting and gets an error at the
     field, `depth_middle_one_sided`: *To the middle needs two sides*,
     with **Make it Through**; the operation is not generated. A file
     that says it in a one-sided project gets the same.
     - **Not a silent default.** A depth is never defaulted (196). In a
     two-sided project the empty field offers **To the middle** first,
     before **Through**, and *Copy to the other side* of a Through
     Profile or Pocket reads *Copy to the other side, to the middle*
     and makes both To the middle in its one undo step: a Through cut
     from the top of a two-sided job frees the part before the turn,
     and the bottom side then cuts a part that is held by tabs alone.
     Open question 11.
196. **Shown and typed.** The depth stays **one plain field**, as
 every length field is (`unit_field`). It shows the resolved depth
 with the choice in front of it in muted text: *Through · 18.20
 mm*, *Leave 0.50 mm · 17.50 mm deep*, *To the middle · 9.20 mm*, or
 the number alone. The choices live behind one 32 × 32 quiet
 `ellipsis` icon button at the row's right end, the form of the
 Targets row's menu (phase 4 `experience.md`, "Targets row", line
 717; `dreamcarve-app/src/panels/editor.rs:1834–1846`): a menu of
 *Depth*, *Through*, *Leave at the bottom* and, in a two-sided
 project, *To the middle*, the chosen one ticked (`square-check`),
 each with its one-line meaning. Choosing *Leave at the bottom*
 puts the keyboard in the field, which then takes the skin (*Leave
 0.50 mm*). There are no radio buttons, no segmented control and no
 *Advanced* group: a user who only ever types a depth sees a field
 and a ⋯ (the maintainer's decision of 2026-12-10, open question
 14). The depth is a Setup row (`dc-app/src/editor/fields.rs`,
 `DEPTH`, line 608) under Tool, so its ⋯ lines up with the Targets
 row's. *To the middle*'s line names the overlap and where it is
 set: *past the middle by the through-cut allowance, 0.20 mm (Depth
 group)*. The words below are the keyboard's way to the same
 choices.

      The field takes words, read before the existing sums (the
      maintainer liked them, 2026-12-10, open question 15): `through`
      or `stock` sets Through; `stock - 0.5` (any length after the
      minus, with its unit; `stock − 1/32 in`) sets Leave of that
      much; in a two-sided project `middle` or `mid` sets To the
      middle, and in a one-sided one is refused: *To the middle needs
      two sides*. `stock +` anything is refused in the field: *deeper
      than the stock is the through-cut allowance's to say*; so is
      `middle +` or `middle −` anything: *how far past the middle is
      the through-cut allowance's to say*. No other name or formula is
      read, and none is kept in the file as text. Typing a number into
      a Through, Leave or To the middle field makes it that number, as
      typing always replaces a value; one undo step brings the choice
      back. An unset depth on a new operation stays unset (depth is
      never defaulted) and the empty field offers **Through** (and
      first **To the middle**, two-sided, 195) as a one-click choice
      beside its prompt.
197. **With no thickness.** Through and Leave are **unresolved** while
 the thickness is unset. The field shows *Through · needs the
 stock's thickness*, linked to the Stock step; the operation is
 not generated; `stock_thickness_unset` already stops export and
 is the one error. The preview and simulation show nothing for
 it, as for any operation that cannot be generated.
198. **When the thickness changes.** Through and Leave follow it with
 no further edit. A plain number does not; validation now reads
 it against the thickness, at the field, instead of leaving it to
 generation:
     - `depth_past_stock` (error): a plain depth past `thickness +  allowance`; today's `BelowMaterialBottom`, found before
      generation, with **Make it Through**.
     - `depth_leave_past_stock` (error): a Leave of the thickness or
     more.
     - `depth_short_of_through` (warning): a plain depth that leaves
     less than 1 mm (0.04 in) of stock above the far face. It is
     either a through cut that no longer reaches, or a skin that
     Leave would keep; it offers **Make it Through** and **Leave
     this much**. Open question 9.

      When the user changes the thickness in the window, the Stock step
      lists, in place under the field, each operation whose plain depth
      went through at the old thickness and does not at the new one,
      with **Make it Through** for each and for all. One undo step
      each. A project read from a file gets the warnings above; it has
      no old thickness to compare with.

### Both features

199. **In the project file, and on the command line.**
     - **Format 34**, with a step from 33 that changes nothing: every
      33 file reads as it was, every depth stays a plain number, and
      no operation has a twin. If the contour heightmap's storage
      (slice 40) needs a bump in the same release, the two share 34
      and its one step. A file of 34 that uses neither feature is a
      33 file with the version changed.
     - A depth is written as a number, `null` (unset), `"through"`,
     `"middle"`, or `{ "leave_mm": 0.5 }`, the last taking a unit as
     any length does (`{ "leave_mm": "1/32 in" }`). A twin is
     `"twin": "op7"` on each of the two, absent when there is none, as
     `face` is absent on the top side. (The design addendum may choose
     otherwise; open question 12.)
     - **One twin each** (the maintainer's decision of 2026-12-10, open
     question 5). A `twin` holds one id, so an operation names at most
     one; a pair is exactly two operations of the same kind, on
     opposite sides, each naming the other. In the window and the CLI
     no command can make anything else: *Copy to the other side* and
     *Link to…* are offered only for an operation with no twin and
     list only unlinked operations of the other side (190, 192), and
     `sides copy` and `sides link` refuse an operation that has one,
     with the window's words. A file that breaks it is read, not
     refused, and gets `twin_broken` (194) on each operation
     concerned, naming them: *`Profile 1` (top) names `Profile 2`
     (bottom) as its twin, but `Profile 2` names `Profile 3`*; *`Profile
     1` and `Profile 3` (top) both name `Profile 2` (bottom): an
     operation has one twin*; *`Profile 1` names `op9` as its twin,
     and there is no such operation*; *`Profile 1` and `Profile 2` are
     both on the top side: twins are on opposite sides*; *`Profile 1`
     is a Profile and `Pocket 2` a Pocket: twins are of one kind*;
     *`Profile 1` names a twin in a one-sided project*. Each stops
     export and offers **Unlink** in place.
     - **CLI.** No command sets an operation's fields; the file is
     edited, and `init`'s closing line says that `"through"` cuts
     through. New: `dreamcarve sides copy <dcv> <op> [--unlinked]` makes
     the twin (or an unlinked copy) on the other side, by the window's
     function; `sides link <dcv> <op> <other>`, the window's *Link to…*,
     `<op>`'s settings taken; `sides unlink <dcv> <op>`. `sides move`
     refuses a twin with the window's words. `check` reports every
     Problem above. Refusals exit 1, usage errors 2, as `sides` does.

### Drawn parts cut from both sides

223. **A part of drawn shapes is never left loose.** In a two-sided
     project with enabled operations on both sides, the never-loose
     check (164, S29) asks of drawn parts as it asks of models (the
     maintainer's decision of 2026-12-10, open question 16). A
     **drawn part** is a closed drawn outline, not a model's, that an
     enabled operation of either side cuts round from outside: the
     target of a Profile set *Outside* or *On the line*, or an island
     of a Pocket's target (a closed outline inside it that the Pocket
     clears round). Twin Profiles, *To the middle*, Through from
     either face and Pockets all cut round one; which side cut it
     first does not matter.
     - It is asked by the same check, with the same cells and the
     same rule (`dc_cam::surface::holding`; S29's and the two-sided
     design addendum's "The part is never left loose"): every enabled
     operation of both sides is cut into the stock's cells in cut
     order, each to its resolved depth (S32), and the part is held
     only where the stock beside its outline is joined, through at
     least 0.2 mm of web, to the stock's uncut border. A Profile's
     placed tabs count where they stand, on their own side and at
     their own height, as they do round a model; a skin left under
     the cut (Leave, a plain depth short of the far face) holds it
     all round.
     - A drawn part nothing holds is an error on the operation that
     frees it, **`shape_loose`**: *`Profile 2` would leave `Panel`
     loose: add tabs to `Profile 2`, or leave a skin*. It stops
     every export path, as `PartLoose` does: the Export dialog, the
     window's Program Details, `dreamcarve export`, `build`, and the
     emitter itself, which asks again whatever its caller checked.
     Its **Place tabs** goes to the tabs of the Profile that cuts round
     the part (the first such Profile of the side that frees it, else
     of the other side), not to a model's tabs. A drawn part held in
     one short place gets `part_on_one_tab`, as a model does.
     - It is a new id, not `PartLoose`, because its fix is another
     operation's: a model's tabs are the model's (163), a drawn part's
     are its Profile's (155), and the words name a shape and a
     Profile, not a model. `PartLoose` and its words are unchanged.
     - A one-sided project, and a two-sided one whose enabled
     operations are all on one side, are asked nothing new: a through
     cut on one side is held by its tabs as before (phase 1), and
     nothing changes in what they write.

### Tabs on drawn shapes, two-sided (amendment of 2026-12-13)

**Decided by the maintainer 2026-12-13:** *"Please use the same tab
approach for two-sided project as a model."* Their test that day: 12 mm
stock, one drawn shape, twin Profiles *To the middle* (allowance 0.15
mm), four placed tabs 8 mm wide and 3 mm high. A tab's Height was
measured from its own side's bed, so the top Profile, cutting to 5.85
mm, never reached the tabs (`tab_not_crossed`), and the bottom one cut
through them. `shape_loose` (S36) refused, rightly. Only a Height over
6.15 mm held, and nothing said so. This section amends 189, 223 and S36
here and 155 and 163 of `two-sided.md`. It is here, not in
`two-sided.md`, because what it changes is how *To the middle*, twins
and the drawn-part check (223) meet at a tab. One-sided projects keep
their tabs, Height and all, byte for byte.

233. **A two-sided tab on a drawn shape** is a **model tab** (163) on a
     drawn shape's outline. It belongs to the shape, not to a side or a
     Profile. It has a **Width** along the outline, a **Thickness** and a
     **Shape** (Rect or Smooth, ramped as today), and no Height and no
     side. It is centred in the stock's thickness: it stands from
     `T/2 − t/2` to `T/2 + t/2`, about the plane *To the middle* cuts to
     and a walled model's edge line lies on. It may stand on any outline
     of the shape, a hole's edge too, where it holds the slug as *On
     holes* does. A new tab is `min(3 mm, T/3)` thick (3 mm with no
     thickness set). The Thickness is above 0 and at most the stock's
     (`model_tab_size`, at the field).
234. **Every Profile that cuts the outline leaves it**, on either side,
     twins or not. Each rises over the tab as over a placed tab today,
     to the tab's top face **as seen from its own side**: `T/2 + t/2`
     above its own bed. So each side keeps the tab's stretch from its
     own cut floor up to that face. A cutter from one face cannot pass
     under a tab, so this is the one cuttable form, and the tab always
     reaches the floor of each cut.
     - *To the middle* from both faces, or To the middle and Through:
     the bridge is the Thickness, `T/2 ± t/2`.
     - Through from one face, no Profile on the other: the tab stands
     from the far face up to `T/2 + t/2`. It holds, and is thicker than
     asked; a Profile added on the other side trims it to the Thickness.
     - A cut that stops above the tab's face (a shallow depth, Leave)
     never reaches it and leaves its skin, as today.

      The bridge is `min(T, max(T/2 + t/2, f_t)) − max(0, min(T/2 − t/2,
      f_b))`, with `f_t` the lowest floor of the top's Profiles that
      cross it and `f_b` the highest the bottom's reach (project Z; none:
      `T` and `0`). It is never thinner than the Thickness. A Thickness
      above the stock's is refused; one equal to it leaves the outline
      uncut there. S36 counts the tab for both sides, from each side's
      view; under 0.2 mm thick or 2 mm long it holds nothing, as today.
      With no tab, `shape_loose` stands on every export path, unchanged.
235. **Placing and editing, in the window.**
     - The **Tab tool** on a drawn shape of a two-sided project places
     one from either view: the clicked point is taken into the shape's
     own coordinates through the view's placement (the bottom's is the
     project's turned by `Turn`), so a tab placed from the Bottom stands
     at the same place of the stock. Width and Shape are the tool's last
     used; Thickness the default (233).
     - A drawn shape's Properties gain the model's **Tabs** group (163):
     how many, **Place tabs**, **Count** and **Add evenly**, **Clear
     tabs**. Add evenly lays them as a count request lays them on the
     first enabled Profile that cuts the shape (along its tool path, off
     corners), else equally round the outer outline. Holes get none.
     - A tab's Properties show **Width**, **Shape** and **Thickness**,
     then *Leaves a bridge of 3.00 mm: Profile 1 (top), Profile 1
     (bottom)*, or *No Profile cuts round it yet*. No Height is shown in
     a two-sided project. The Design Tree lists the tabs under the
     shape; both views draw them.
     - **No tab request in a two-sided project.** Add evenly and `tabs
     place` place the tabs once, on the shape. The Profile editor's Tabs
     group reads *In a two-sided project, tabs belong to the shape* with
     **Place tabs**. A request in a two-sided file is a warning at the
     field, `tab_request_two_sided`, with **Place them** (Height becomes
     Thickness, 236); until then it is cut as before, each side laying
     it from its own bed, and S36 checks it.
     - Twins have no tabs of their own (189, amended). Moving a Profile
     to the other side moves no tab.
     - A shape replaced by a join or a boolean takes its tabs as its
     placed tabs go: to the new shape that inherits it, each re-seated on
     its outline with its id, width, thickness and shape; with no heir,
     they go with it. Either way in the one undo step.
236. **Files and turning over.** No format bump: format 34 is
     unreleased, and a model tab gains `shape`, absent when Rect.
     - **A Profile tab on a drawn shape in a two-sided file** (format 33
     or 34, written before this change) is read as a two-sided tab:
     same id, place, width and shape, **its Height becomes its
     Thickness**, its side dropped. Loading says so in a note. Both
     formats are unreleased; such a tab never did what the window
     showed; this keeps the bridge the user typed, centred where both
     sides leave it, and the result is checked as any tab is.
     - **One → Two** converts the same way; a Profile's request is kept,
     with its warning and *Place them*, so one → two → one gives the
     project back to the byte. **Two → One** turns each drawn shape's
     tab back into a top Profile tab, its Height its Thickness, so two →
     one → two gives the same tabs. A model's tabs still refuse the switch (155). A Profile
     tab on a model is not changed.
237. **The command line.** `tabs add <dcv> <shape> --at X,Y [--profile
     N] [--width W] [--thickness T] [--shape rect|smooth]` adds one to
     a drawn shape of a two-sided project as to a model. In a two-sided
     project `tabs place <dcv> <op> --count N | --at …` places these on
     the Profile's outlines, `--thickness` replacing `--height`, which
     is refused there; with neither, the Profile's own request, Height
     as Thickness. `tabs list` lists them with the bridge each leaves;
     `tabs clear` removes them; `check` reports the Problems above.

| # | Sub-decision | Why |
| --- | --- | --- |
| 1 | Stored as model tabs (`model_tabs`, `ModelTab` gains `shape`), not a third list (proposed) | one Tab tool, one panel, one CLI command, one id space |
| 2 | Default Thickness `min(3 mm, T/3)` (decided 2026-12-14) | a Profile tab's default 3 mm, but a third left to each side in thin stock |
| 3 | Through from one face: tab from the far face to `T/2 + t/2` (proposed) | the only form a cutter from above can leave; holds, and a later bottom Profile trims it |
| 4 | A tab on a hole's edge holds the slug (decided 2026-12-14) | as *On holes* does on one side |
| 5 | No request in a two-sided project; a file's is a warning, `tab_request_two_sided`, with *Place them* (decided 2026-12-14) | a request laid per side cannot put both sides' tabs at one place |
| 6 | Legacy two-sided tabs converted on read, Height → Thickness, with a note (decided 2026-12-14) | unreleased formats; keeps the user's number; checked like any tab |
| 7 | Two → One converts back instead of refusing (decided 2026-12-14) | nothing is lost, and the round trip is exact |

The maintainer agreed sub-decisions 2, 4, 5, 6 and 7 on 2026-12-14.

### No cut goes into a tab (amendment, slice 70)

**Asked by the maintainer:** the written program itself is checked
against the tabs that hold the part, independently of the generator.
Until now the safety pass held a Profile's own straight plunges at its
tabs (S9's tab rule, public rule 12) and trusted the generator for every
other move: a Profile whose toolpath ran through a tab at full depth, or
a Pocket that cleared across one, was written. This holds one-sided and
two-sided projects alike, and changes no program that keeps its tabs.

276. **No cut goes into a tab** (S39). Before a program is written, no
     cutting move of any of its operations may take the tool into a
     tab.
     - **The tabs** are those of the program's side: the project's
     placed tabs, those a Profile's tab request places, and a drawn
     shape's two-sided tab (233) as that side's view holds it, its top
     the face that side sees (234); on a male board, those an Inlay's
     cut-out places. Twins are two operations (S33): each side's
     programs are held to that side's tabs.
     - **The tab's body** is what the Profiles that cross it leave
     standing by the span rule (ADR-0005), worked out from the project
     and never from a toolpath. At a height between a crossing
     Profile's floor and the tab's top it is the stock within the
     tool's radius of the stretch of that Profile's bit path that rises
     over the tab there (the tab's width plus the tool's diameter along
     the path, a smooth tab's slope above that height, the outline's
     tabs merged), and at least the radius from every other stretch of
     the paths of every Profile that crosses it. The bit's path is the
     one on the side the Profile cuts: in the waste for Inside and
     Outside, the outline On line, beside an open path for Left and
     Right. Every enabled Profile of the side that cuts something
     crosses, whichever program holds it, before a stop or a glue-up or
     after it. Below every crossing Profile's floor there is no tab,
     only stock no Profile cut round.
     - **The moves** are every cutting move (`G1`, `G2`, `G3`, and the
     feed moves a canned cycle stands for) of every operation of the
     program: a Profile's laps, ramps, helixes, lead arcs and relief
     notches, and a Pocket, Drill, another Profile or a surface
     operation that passes by. Each is read at both ends and at most
     every 0.05 mm between (a quarter of the tool's radius when that is
     less), at its own height. The tool is a cylinder of its full
     radius from its tip up, whatever its shape.
     - **Tolerance.** The tool is taken narrower by the slack S9 allows
     (one unit in the last written place, the flatten tolerance, and
     the arc-fit tolerance when arc fitting is on), and the body
     thinner on every side by that slack and a tenth of the crossing
     Profile's tool radius, the margin S9 already allows a plunge at a
     tab's end. So a cut that reaches into a tab by more than a tenth
     of that radius and twice the slack is refused; one that grazes
     the thin cusp where a tab's end meets the far edge of the trench
     is not.
     - A move into a tab stops every export path (the Export dialog,
     the window's Program Details, `dreamcarve export`, `build`, and
     the emitter called directly) with **`CutIntoTab`**: *emitted line
     57 takes operation `op2`'s tool into tab `tab3` at 1.0000 mm
     above stock bottom; the tab stands to 3.0000 mm and holds the
     part; nothing is exported*.
     - A model's tab on a model is held as before, by S23 to S25
     (public rule 17), for every surface operation of both sides; this
     rule does not read it (sub-decision 4). Every other cut is held to
     it by 280.

| # | Sub-decision | Why |
| --- | --- | --- |
| 1 | Every cutting move of every operation of the side counts, not only the Profiles that cross the tab (proposed, taken) | a Pocket that clears the waste, or a neighbor's Profile, frees the part as surely; ADR-0005 stands: only a crossing Profile rises over a tab, and any other cut that would go into one is refused, not lifted |
| 2 | The body is what the crossing Profiles leave by the span rule, not a rectangle in the world nor a model tab's bar (proposed, taken) | the rule then holds exactly the stock the generator must leave, so a generator that keeps the span rule always passes, and the rule is the documented one |
| 3 | The tool is a full cylinder from its tip up (proposed, taken) | never less strict than the tool; a V-bit or ball nose below a tab's top beside it is rare |
| 4 | A model's tab on a model stays with rule 17 (proposed, taken) | its body, the bar of 163, is made by the surface operations' own code, which already holds every move of them; a Profile on a model's outline does not rise over a model's tab, which open question 20 asks about |
| 5 | Tolerance: a tenth of the crossing tool's radius and the slack (proposed, taken) | the body has thin cusps where a tab's end meets the trench's far edge, which an Inside Profile's ramp in the waste or a relief notch grazes by hundredths of a millimeter; the same margin S9 allows a plunge |
| 6 | A Profile that cuts nothing crosses nothing (proposed, taken) | nothing of it is cut, so it leaves no tab: a Profile whose tool is too wide for its shape adds no body for others to miss |

### No cut goes into a model's tab (amendment, slice 71)

**Open question 20, answered as proposed and taken while slice 71 was
built, for the maintainer's review.** A Profile may target a model's
instance and cut its outline, and nothing made it rise over the
model's tabs (163) or refused its cut through them. Measured on the
committed two-sided fixture: a Profile round the ball 12 mm deep from
either face cut 2 mm off every tab and was written, on every
post-processor, since what was left still held the ball (S29); so was a
Pocket, a Drill, an Engrave or a V-Carve across a tab's bar. With no
surface operation, a Profile through the stock round the ball cut every
tab away and was written: S29 asks nothing of a project whose
operations are all on one side. Only a cut that left the ball loose from
both sides was refused, as `PartLoose`, whose message says to add tabs
the project already has. A one-sided project has no model's tab
(validation refuses one, 155), so nothing changes there: a Profile's own
tabs on a model's outline are placed tabs, held by 276.

280. **No cut goes into a model's tab** (S39, extended). In a two-sided
     project, before a program is written, no cutting move of an
     operation that is not a surface operation (a Profile, Pocket, Drill,
     Bore, Engrave, V-Carve, Inlay or Photo V-Carve) may take the tool
     into a model's tab below its top.
     - **The tab's body** is made from the project, never from a
     toolpath, by the code rule 17 holds the surface operations to: in
     plan the tab's **bar** (163; two-sided design, "Model tabs"), as
     wide as the tab, square to the chord of its stretch of outline,
     outward from the model, less the models' outline, and ending at the
     first other model; in height up to the tab's top as the program's
     side's view reads it, half the tab's thickness above the edge line
     there, never above the stock top. The tool, a cylinder from its tip
     up, goes into it below the top wherever it reaches the bar.
     - **The bar is a tab across the cut round the model.** It holds
     where the cutter of an enabled operation of either side that names
     the model can be: over a surface operation's domain grown by its
     tool's radius, and within a tool's diameter (and a lead's arc) of
     the model's outline for any other operation that names it; each
     brought to the program's side through the turn (S30). Beyond that
     the bar is standing stock: an alignment hole drilled through in
     line with a tab is not in it. A model no operation names has no cut
     round it, and no tab body; S29 holds it.
     - **The moves, the cutter and the tolerance** are 276's: every
     cutting move of the program's operations but its surface
     operations, read at both ends and at most every 0.05 mm, the tool a
     cylinder of its full radius from its tip up, taken narrower and the
     bar thinner each by S9's slack. So a cut that reaches into the bar
     by more than twice the slack below the top less the slack is
     refused. No tenth of a radius is allowed: the bar has square sides
     and no cusp.
     - **The generator is not changed.** A Profile round a model still
     cuts the model's outline at its depth all round; one that would
     cut a tab stops every export path with **`CutIntoModelTab`**:
     *emitted line 57 takes operation `o6`'s tool into tab `tab1` of the
     model of instance `i1` at 14.0000 mm above stock bottom; the tab
     stands to 16.0000 mm and holds the model, and only a surface
     operation leaves a model's tab: keep this cut above the tab's top,
     cut round the model with surface operations, or move the tab;
     nothing is exported*.
     - A tab whose body cannot be made (its model cannot be read, or no
     edge line can be read where it stands) stops export with
     `HoldUnknown`: a tab not known is not cut past.

| # | Sub-decision | Why |
| --- | --- | --- |
| 1 | S39 extended (public rule 28), not a rule of its own (proposed, taken) | one rule, *no cut goes into a tab*, checked in one place of the emitter on the written text |
| 2 | The body is the bar of `model_tab.rs`, with its top from the side's own edge line (proposed, taken) | the code that holds every surface operation to the tab (rule 17) is the one definition; the check and the surface operations cannot disagree on where the tab is |
| 3 | The bar holds only across the cut round the model (proposed, taken) | rule 17's bar runs as far as its operation cuts and a cutter more, out to the corner of the box round it; the committed two-sided fixture drills its alignment holes through in line with every tab, in stock nothing cuts round the model; a bar to the stock's edge would refuse it |
| 4 | Surface operations are not held to it (proposed, taken) | rule 17 holds them, with their own exact tolerances, as before |
| 5 | Tolerance: S9's slack, no tenth of a radius (proposed, taken) | the tenth of 276 is for the cusp where a placed tab's end meets the trench; a bar has none |
| 6 | The generator is not changed; the check refuses and the message says what to do (proposed, taken) | a model's tab stands about the model's edge line, which only the surface code reads from the mesh; a Profile that rose over it would need that reading in the Profile generator, the safety pass's Profile rules and the preview: not a contained change. A Profile round a model is rare: the surface operations cut round it |

## What is refused

- A twin of a V-Carve, Engrave, Inlay or Photo V-Carve; a twin in a
one-sided project; a second twin; linking two operations on one side,
of different kinds, or one already linked; moving a twin to the other
side.
- To the middle in a one-sided project, on an Engrave, or with an
allowance of half the thickness or more; `middle ±` anything typed.
- Through or Leave on a countersink Drill, a V-Carve, an Inlay, a
Photo V-Carve, or anything but an operation's final depth.
- `stock + …` in a depth field; any other name or formula.
- Exporting with any error above, `shape_loose` (223) included.
- Exporting a program with a cut into a tab (`CutIntoTab`; 276, S39),
or with a cut but a surface operation's into a model's tab
(`CutIntoModelTab`; 280, S39).
- In a two-sided project: `--height` for a drawn shape's tab, and a
tab Thickness above the stock's (`model_tab_size`; 233, 237).

## Out of scope

- Depths relative to anything but the stock thickness (a model's
height, another operation's depth, the stock's width).
- A general expression or named-dimension language kept in the file.
- A middle that follows a model's edge line, or any middle but the
stock's (195).
- Linking two operations on one side, or more than two (192, 199).
- Re-syncing a file whose twins disagree without the user's choice.

## Acceptance tests

220. **Copy to the other side** (188–191). For each allowed kind, the
 twin is on the other side, at the end of its list, with every
 shared field equal and every own field as 190 says; an open-path
 Profile's Left is the twin's Right; a rest Pocket's `rest_of`
 names the twin of its rough, and is refused while that has none;
 each refused kind is refused with its reason, project unchanged.
221. **Editing twins** (192). For every shared field of every allowed
 kind (generated from the struct, so a new field cannot be
 missed), an edit of either twin changes both in one undo step;
 an own field changes one; a model copied into a twin's targets
 is in both.
222. **Ending and making a link** (192). Unlink keeps both, unlinked;
 Delete leaves the other unlinked; Delete both; Move refused with
 its reason; Duplicate and Paste unlinked; *Link to…* makes two
 unlinked operations twins with the invoked one's shared settings,
 its item's count of changed settings right, and each refusal of
 192 disabled with its reason; undo of each restores the project
 to the byte.
223. **A file that does not agree** (194, 199). Each case of
 `twin_broken` (one per sentence of 199, the three-way case included),
 `twin_kind_refused` and `twin_differs` raised by the smallest file that
 should raise it and by no committed fixture; each fix action leaves a
 project with no twin Problem.
224. **Twins cut as two operations** (188, S33). The ball of acceptance
 199 with a rough and a finish and their twins writes, on all six
 post-processors, programs byte-equal to the same project with
 the bottom's operations made by Duplicate and Move; with no tabs,
 the never-loose error stands on the bottom rough twin; a bottom
 twin listed before the top finish gets 165's warning.
225. **Through** (195, 196, S32). For each of the five kinds, in mm and
 inch, allowances 0 and 0.2 mm, one side and both faces: Through
 writes programs byte-equal to the same project with the depth
 typed as the thickness; the deepest Z of every program is
 exactly the stock bottom minus the allowance; after the thickness
 is changed the programs are those of the new thickness, with no
 other edit.
226. **Leave and To the middle** (195, 196). Leave 0.5 mm in 18 mm stock
 cuts to 17.5 mm and in 25 mm stock to 24.5 mm; Leave 0 is Through;
 Leave of 18 in 18 mm stock is `depth_leave_past_stock`. The words
 `through`, `stock`, `stock - 0.5`, `stock − 1/32 in` set the choices;
 `stock + 1` is refused in the field. Two-sided, 18 mm stock, allowance
 0.2: a Profile and its twin To the middle cut to 9.2 mm from each face,
 the simulation shows the cut open from face to face, and with no tab on
 the model it cuts round, the never-loose error stands on the bottom
 twin; allowance 9 is `depth_middle_through`; `middle` and `mid` set it,
 `middle + 1` is refused, and in a one-sided project the menu has no *To
 the middle* and the word is refused; turned back to One, the top
 operation gets `depth_middle_one_sided` and *Make it Through*; *Copy to
 the other side* of a Through Profile makes both To the middle in one
 undo step.
227. **The thickness unset and changed** (197, 198). With no thickness:
 the field's note, the operation not generated, export refused
 with `stock_thickness_unset` alone. Each Problem of 198 raised by
 the smallest project that should and by no committed fixture that
 should not, at the depth field; the Stock step's list after a
 change, its actions, one undo step each.
228. **The file** (199). Every committed `.dcv` of format 33 loads and
 saves as format 34 with only its version changed; a fixture
 `v34/twins-and-through.dcv` (the generated ball, twins, a Through
 Profile, a Leave Pocket, inch strings) round-trips to the byte;
 a 34 file read by a build of 33 is refused by version, as ADR-0002
 has it.
229. **The window and the CLI** (190, 193, 196, 199). Through the
 accessibility tree: *Copy to the other side*, *on both sides*,
 *Add twins*, the link glyph and its hover, the editor's strip,
 the depth's ⋯ menu (with and without *To the middle*) and its
 words, *Link to…* and its submenu, the field's resolved text, the
 Stock step's list. `sides copy`, `--unlinked`, `link`, `unlink`
 and the refused `move` give the window's project files and messages.
 Pictures of every state are in `docs/specs/phase-7/review/`.
248. **A drawn part is never loose** (223, S36). Two-sided, 18 mm
 stock, a drawn rectangle with an *Outside* Profile on the top and
 its twin on the bottom, both *To the middle*: with no tabs,
 `shape_loose` stands on the bottom twin and every export path
 refuses (the Export dialog's build, `dreamcarve export`, the
 emitter called directly); with two tabs on either twin it exports,
 and the deepest Z of each program is the resolved depth. The same
 with one Through Profile on the top and a surface operation on the
 bottom (the error on the top Profile), and with a Pocket that
 clears round an island. A Leave of 0.5 mm on either twin holds it.
 *Place tabs* on the error opens the Profile's tabs. One-sided, the
 same through Profile with no tabs exports as before. No committed
 fixture raises it. A test that removes drawn parts from the check
 (sabotage) fails by name.
258. **Two-sided tabs on written programs** (233, 234). On generated
 shapes (a rounded rectangle, a shape with a hole and a tab on it, a
 small shape whose outline is short), under both flips: twin
 Profiles *To the middle* with four default tabs are held, export on
 all six post-processors, and both sides' moves rise over each tab.
 An independent sampler of the two programs finds, at each tab, the
 Width along the tool path by the Thickness about mid-stock left
 standing, at most 0.01 mm thicker, and the stock above and below
 it cut.
259. **Other pairs** (234). The same with two unlinked Profiles; with
 a top Through and no bottom Profile (the tab from the far face to
 `T/2 + t/2`); with To the middle on one side and Through on the
 other.
260. **Placing** (235, 237). A tab placed from the Bottom view stands
 where one placed from the top at the mirrored point stands, the
 point mapped through `Turn` alone. Add evenly, `tabs place --count`
 and `tabs add` make the tabs 233 describes.
261. **Refused and checked** (233, 234, S36). A Thickness over the
 stock's is `model_tab_size` at the field, not a thinner tab. No tab:
 `shape_loose` on every export path. A bottom side that ignores the
 tabs is caught by a named test (sabotage).
262. **Files and turning over** (236). Every committed `.dcv`, program
 and golden, and the one-sided digests, unchanged. A two-sided file
 with top Height tabs loads as 236 says, with its note. Two → one →
 two gives the same tabs.
263. **The window and the CLI** (235, 237). Through the accessibility
 tree: the tab's Width, Shape, Thickness and bridge line and no
 Height; the shape's Tabs group; the Profile editor's line; the
 tree. `tabs add`, `place`, `list` in a two-sided project. The
 maintainer's project of 2026-12-13, its tabs converted, checks with
 no `shape_loose` and no `tab_not_crossed`.
281. **No cut into a model's tab** (280, S39). The committed two-sided
 fixture with a Profile round the ball 12 mm deep from either face,
 which cuts 2 mm into every tab and leaves the ball held, is refused
 with `CutIntoModelTab` naming the Profile and a tab, through the whole
 build and from the emitter given the runs, on all six
 post-processors; 9 mm deep, above every tab, it is written. With its
 surface operations removed, a Profile through the stock round the ball
 is refused so. A Pocket, a Drill, an Engrave and a V-Carve across a
 tab's bar, into it, are each refused by name on all six; above its top,
 written. A shape replaced by a join takes its two-sided tabs to its
 heir, re-seated, and with no heir they go (235).
282. **Honest programs unchanged** (280). The committed two-sided
 fixture, whose alignment holes are drilled through in line with its
 tabs' bars, is written on all six post-processors with both sides'
 programs; every committed project with tabs builds with no cut into a
 tab (278); every committed program and golden is byte-equal.

## Safety requirements

S1–S31 apply unchanged. S1 (no Z below the stock bottom minus the
allowance) is checked on the written program, so a resolved depth
cannot escape it. New:

- **S32 A depth from the stock is resolved in one place.** Through,
Leave and To the middle are resolved from the current thickness by one
function that generation, the preview, the simulation, validation and
the safety pass's limit all call; nothing stores a resolved depth.
Through resolves to the thickness plus the allowance and never deeper,
so it meets S1 exactly, never past it. To the middle resolves to half
the thickness plus the allowance, never past Through, and never through
the stock from one side (`depth_middle_through`); the never-loose check
(S29) reads both halves from the same function. With no thickness
nothing is resolved and nothing is generated. A plain depth past the
stock is an error in validation (`depth_past_stock`), not only at
generation, and is never clamped or turned into Through without the
user's click (S31's reasoning: a depth past the stock is a slip).
- **S33 A twin is two operations.** A link copies settings, never
toolpaths, a side or a program. Each twin is generated, checked
(S1–S30, the never-loose check S29, the order warning 165) and
written as an operation of its own side, by the code that does so
today, so no program holds moves of both sides (S28). Twins whose
shared settings differ stop export (`twin_differs`) rather than cut
what the window shows as linked differently on each side.
- **S39 No cut goes into a tab** (amendment, 276; extended, 280). Every
cutting move of every operation of a written program misses the body of
each tab of its side, made from the project as the stock the Profiles
that cross the tab leave by the span rule (ADR-0005), with the tool
taken as a cylinder of its radius from its tip up, within S9's slack and
a tenth of the crossing tool's radius. A move into one is `CutIntoTab`,
which stops every export path. In a two-sided project every cutting move
of an operation that is not a surface operation also misses each
model's tab: its bar across the cut round the model, up to its top as
the side sees it, within S9's slack; a move into one is
`CutIntoModelTab`. It is checked on the written text, after S1–S38, by
the emitter itself whatever its caller checked. Public rule 28.
- **S36 A drawn part cut from both sides is never left loose.** In a
two-sided project, S29's check asks of every drawn part (223) as of a
model, from the same cells, the same resolved depths (S32) and the
same 0.2 mm of web joined to the stock's uncut border; a Profile's
tabs count where they stand, and a drawn shape's two-sided tab (233)
counts for each side as that side's view leaves it (234; amended
2026-12-13). A drawn part nothing holds is
`shape_loose`, which stops every export path, the emitter included,
and is never cleared by a setting other than a tab, a skin or a
depth.

The Safety chapter gains a paragraph: Through follows the thickness
you set, so measure the stock; a thickness set too large leaves a
skin, one set too small cuts into the spoilboard by the difference,
never past the allowance on top of what you typed.

## Documentation deliverables

- User guide: **Two-sided machining** gains *Twins* (copying, what is
shared, unlinking and linking, To the middle); **Operations** gains
*Through and Leave*;
updated: Stock and origin (the list after a thickness change), The
project file, the CLI reference (`sides copy`, `sides link`,
`sides unlink`),
Safety.
- Quick start *Carve a spoon from both sides*: the bottom's operations
made with *Copy to the other side*.
- `CONTEXT.md`: **Twin**, **Through**, **Leave**, **To the Middle**
(below); **Through-cut
Allowance** revised to point at Through.

Proposed entries:

> **Twin**: One of two operations, one on each side of a two-sided
> project, whose settings are kept equal but for each one's side,
> name, on/off, place in the list and tabs.
> *Avoid*: Linked operation, mirror operation, pair, copy (a copy is
> not linked), Linked Copy (instances of one definition)
>
> **Through**: A depth that is the stock's thickness, so the cut goes
> on to the through-cut allowance below the far face; it follows the
> thickness.
> *Avoid*: Full depth, cut-through, stock depth
>
> **Leave**: A depth that stops a set distance above the far face of
> the stock, a skin, whatever the thickness.
> *Avoid*: Onion skin (the book's word for what it leaves), Stock to
> Leave (a wall's)
>
> **To the Middle**: In a two-sided project, a depth to half the
> stock's thickness and past it by the through-cut allowance, so an
> operation and its twin meet in the middle; it follows the thickness.
> *Avoid*: Half depth, mid-point, meet depth

## Exit criteria

- [ ] Acceptance tests 220–229 and 248 green on macOS, then on all three

  platforms in CI.
- [ ] S39 refuses a cut into a tab on all six post-processors
  (acceptance 277), and every committed program with tabs is unchanged.
- [ ] S39 refuses a cut into a model's tab on all six post-processors
  (acceptance 281), and the committed two-sided fixture is written
  (282).
- [ ] S32, S33 and S36 have tests on written programs for all six
  post-processors.
- [ ] Every committed program and golden byte-equal (neither feature

  changes a project that does not use it).
- [ ] The book sections written, with screenshots.
- [ ] `CONTEXT.md` updated.
- [ ] The maintainer's review of the working build.

## Slices

Each test-first: the first commit adds the slice's acceptance tests,
failing.


| #   | Slice                                                                                                                                                                                                                       | Depends on  |
| --- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------- |
| 46  | **Depths from the stock in the model**: format 34 and its step (shared with slice 40 if it lands first), the depth's four forms, the resolver (S32), `cut_depth_mm` and every depth reader through it, the Problems of 198 and of To the middle (195) | —           |
| 47  | **Depths in the window and the CLI**: the field's resolved text, ⋯ menu and words; the unset note; the Stock step's list; `init`'s line                                                                                       | 46          |
| 48  | **Twins in the model**: the `twin` field, `twin_*` Problems, `dc_job::sides` copy, link, unlink, delete and the shared-edit function (S33), `sides copy`, `sides link`, `sides unlink`, `move` refused; the drawn-part never-loose check (223, S36)                                        | 46 (format) |
| 49  | **Twins in the window**: *Copy to the other side*, *Link to…*, *on both sides*, *Add twins*, the row glyph, the editor strip, edits to both, Delete both, the Design Tree hover                                                         | 48          |
| 50  | **`depth_short_of_through`** (198), which the maintainer took (open question 9)                                                                                                                                            | 46          |
| 51  | **Book and review**: the sections, the spoon quick start redone with twins, review pictures; folded into slice 45's release audit                                                                                           | 47, 49      |
| 65  | **Two-sided tabs in the model**: `ModelTab` on drawn shapes and its `shape`, each side's view leaving it (234), S36, `tab_request_two_sided`, reading old files and turning over (236), the CLI (237); acceptance 258–262 | 48 |
| 66  | **Two-sided tabs in the window and the book**: the Tab tool, the shape's Tabs group, the tab's Properties and bridge line, the Profile editor's line, the tree; the Tabs and Two-sided pages and their references; acceptance 263 | 65 |
| 70  | **No cut into a tab**: the tab body from the project (`dc-gcode` `material/tabs.rs`), S39 in the emitter after the safety pass, `CutIntoTab`, the sabotage tests; the safety rules page (rule 28) and the Tabs page; acceptance 277–279 | 65 |
| 71  | **No cut into a model's tab** (open question 20): the bar across the cut round the model from `dc-cam` `surface/boundary/model_tab.rs`, S39 extended in `material/tabs.rs`, `CutIntoModelTab`, the sabotage tests; a replaced shape's tabs (235); rule 28 on the safety rules page and the Tabs and Two-sided pages; acceptance 281–282 | 70 |


## Open questions

Every question is decided: the maintainer answered 1–16 on
2026-12-10, and 17–19, raised while slices 46–48 were built, on
2026-12-11. Question 20 was raised while slice 70 was built and answered
as proposed, and taken, by slice 71, for the maintainer's review. Where
a row's answer has a **Proposed** part, the maintainer accepted it with
the row.


| # | Question | Options | Answer |
| --- | --- | --- | --- |
| 1 | How does the bottom get the top's operations? | (a) *Copy to the other side*, a one-shot copy that then drifts; (b) **twins** (188); (c) an operation with Face *Both*, one entry writing a run per side | **Agreed 2026-12-10** by the maintainer: **(b)**, which includes (a) by *Unlink* or `--unlinked`. (c) breaks "every operation belongs to one side" (155), which generation, the never-loose error's place, each side's order, S28 and the CLI's ids all rest on; (b) leaves every check and program as it is (S33). |
| 2 | Which kinds may have a twin? | all; surface only; 191's list | **Agreed 2026-12-10** by the maintainer: **191's list**: surface, Profile, Pocket, Drill, Bore. V-Carve, Engrave and Inlay would carve a mirror image. |
| 3 | Own settings. | 189's table; also share name and on/off | **Agreed 2026-12-10** by the maintainer: **189's table.** |
| 4 | Both sides' surface operations in one step? | no; *on both sides* in Add; also the *Add twins* note on turning to Two | **Agreed 2026-12-10** by the maintainer: **both** (190), in place, no dialog. |
| 5 | Twins that disagree in a file. | error; re-sync from the top; warning | **Decided 2026-12-10** by the maintainer: **error** with the fixes in place (194), and **one twin each**: a pair is two operations of one kind on opposite sides naming each other. The window and CLI cannot make anything else; a file that does gets `twin_broken` naming the operations (199). |
| 6 | How does a depth follow the stock? | (a) **Through**; (b) names and formulas kept in the file (`stock − 2`); (c) a fraction of the thickness; (d) measured from the bottom, as PureCutCNC | **Agreed 2026-12-10** by the maintainer: **(a) with Leave**, which is (d) for the one case it is used for, and covers `stock − 2` as typed words. (b) reverses the 2026-11-25 decision that no formula is kept, needs a parser, units and errors in `dc-project`, and PureCutCNC's own formula field is never evaluated. (c) is rarely what is meant. |
| 7 | Leave in `v0.7.1`, or Through only? | both; Through only | **Agreed 2026-12-10** by the maintainer: **both**: one resolver, and the onion skin is the other common case. |
| 8 | Typing a number into a Through field. | replaces it; asks first; keeps the link and refuses | **Agreed 2026-12-10** by the maintainer: **replaces it**, undo brings it back (the modern-UI rule; no question asked). |
| 9 | Warn of a plain depth just short of the far face? | no; under 1 mm; under a tenth of the thickness | **Agreed 2026-12-10** by the maintainer: **yes, under 1 mm (0.04 in)**, a warning. It catches the raised thickness of "Where this comes from". It adds a warning to old projects that leave a thin skin on purpose, which a Leave then silences. |
| 10 | A plain depth past the stock: a Problem in validation? | stays a generation error; error at the field | **Agreed 2026-12-10** by the maintainer: **error at the field** (`depth_past_stock`), with *Make it Through*. |
| 11 | *To the middle* for twins cut to meet? | no; a depth choice of half plus an overlap | **Decided 2026-12-10** by the maintainer: **yes**, *To the middle*, a two-sided project's only, half the thickness plus the through-cut allowance (195). With it: the stock's middle, not a model's edge line (one depth all round; it is the edge line on upright walls); **not a silent default**, a depth being never defaulted, but offered first in the empty field and taken by *Copy to the other side* of a Through Profile or Pocket, as a Through from the top frees the part before the turn. |
| 12 | The file's shape. | depth as `"through"` / `{ "leave_mm" }` in `depth_mm`, or a separate key; `twin` absent or `null` | **Agreed 2026-12-10** by the maintainer: **in `depth_mm`** (with `"middle"`), one key so a depth cannot disagree with itself; **`twin` absent when none**, as `face`. The design addendum confirms it. |
| 13 | Relinking after Unlink without undo? | undo only; *Link to…* | **Decided 2026-12-10** by the maintainer: **yes**, *Link to…* (192). With it: the invoked operation's settings win, the item counting what changes, one undo step, no dialog. |
| 14 | How are the depth's choices offered? | radio buttons; a segmented control; an *Advanced* group; a ⋯ menu on the field | **Decided 2026-12-10** by the maintainer: **not in the user's face.** One plain field showing the choice, its ⋯ menu as the Targets row's (196). |
| 15 | Typed words in the depth field. | none; `through`, `stock`, `stock − n` | **Agreed 2026-12-10** by the maintainer (196), with `middle` and `mid` in a two-sided project. No arithmetic on `middle`: the overlap is the allowance. |
| 16 | Should the never-loose check ask of drawn shapes cut from both faces? | no, tabs as on one side; yes | **Decided 2026-12-10** by the maintainer: **yes**. In a two-sided project a drawn part (a closed drawn outline an operation cuts round from outside) is asked as a model is, by S29's check, held only through 0.2 mm of web joined to the stock's uncut border, a Profile's tabs counting where they stand; a drawn part nothing holds is `shape_loose` on every export path, its *Place tabs* going to the Profile's tabs (223, S36). One-sided projects are unchanged. |
| 17 | *To the middle* from both faces: how far past the middle does each side cut? | each by the through-cut allowance, overlapping by twice it; the two sides sharing one allowance | **Decided 2026-12-11** by the maintainer: *"yes, cut past middle extends into each hemisphere of the model by the through cut threshold"*: **each side** cuts past the middle by its through-cut allowance, so a pair overlaps by **twice** the allowance (195), as built. |
| 18 | A drawn part whose cut reaches the stock's edge (a cut-out as large as the board): is it asked by the drawn-part check (223)? | asked, and found loose; not asked, held by what holds the board | **Agreed 2026-12-11** by the maintainer (*"sounds fair"*): **not asked**; the book states it as a limit of the check. Design open question 6. |
| 19 | Does a Profile's tab request count as tabs for the drawn-part check (223)? | only placed tabs; the request too, placed as every generator places it | **Agreed 2026-12-11** by the maintainer: **the request counts**, placed first as generation places it. |
| 20 | Should a Profile that cuts a model's outline rise over the model's tabs, and S39 hold it to them? | no, as built: a model's tabs are the surface operations' (163) and rule 17 holds them; yes, as a drawn shape's tab (234) | **Proposed, taken 2026-12-13** (slice 71, for the maintainer's review): S39 holds every cut but a surface operation's to a model's tab, its bar across the cut round the model (280); the Profile generator is not changed, and `CutIntoModelTab` says what to do. Measured before: a Profile 12 mm deep round the committed fixture's ball cut 2 mm off every tab and was written; with no surface operation, a through Profile cut every tab away and was written. |
