# Phase 7 addendum: Twins and depths from the stock — Functional Spec

**Status:** draft for the maintainer's review, 2026-12-09; not
accepted. Written that day at their request, from two notes of their
end-to-end testing:

1. *"Should be able to duplicate / sync top and bottom operations so
 that user does not need to duplicate them manually."*
2. *"Add ability to reference stock dimensions from operations so the
 user can define the depth of a profile, drill, bore as the thickness
 of the stock instead of having to keep them in sync or remember the
 thickness of the stock."*

**Augments:** `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30), phase 1 acceptance 5 and S1 (the through cut), and
`contour-heightmap.md` (171–187, 208–219, S31, slices 37–45), which
ships in the same release. Numbering continues: capabilities 188–199,
acceptance tests 220–229, safety rules S32–S33, slices 46–51.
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
     | A Profile's placed tabs and tab request | tabs belong to a side (155)             |
     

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
192. **Editing, and what ends a link. \[MG Comment: Can a user relink a twin after unlinking without going through undo path?\]** 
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
 named back, joins two operations on one side or of different
 kinds, or is in a one-sided project) is an error,
 `twin_broken`. A twin of a refused kind (191) is an error,
 `twin_kind_refused`. Twins whose shared settings differ (a
 hand-edited file) are an error, `twin_differs`, naming the first
 setting that differs. Each stops export and stands on the
 operation in place, with **Unlink** and, for `twin_differs`,
 **Take the top's** and **Take the bottom's**. Nothing is
 re-synced silently: which one is right is the user's to say.

### Depths from the stock

195. **Through and Leave.** The depth of a **Profile, Pocket,
 Engrave, Bore or plain Drill** (the kinds phase 1's through-cut
 rule covers) is one of:
     - a **number**, below the face cut from, as today;
     - **Through**: the stock's thickness, so the cut goes on to the
     through-cut allowance below the far face. It resolves to
     `thickness + through_cut_allowance_mm`, exactly what the
     through-cut rule makes of a depth equal to the thickness;
     - **Leave** *n*: the cut stops *n* above the far face, a skin of
     *n* (PureCutCNC's bottom measured from the stock bottom). It
     resolves to `thickness − n`, *n* above 0 and below the
     thickness. *Leave 0* is Through.

      Each resolves from the thickness when it is read, so it follows  
      every change of the thickness. A countersink Drill's depth  
      follows its tool (format 21) and takes neither. V-Carve, Inlay  
      and Photo V-Carve depths are carving depths from the top and  
      take neither. Surface Rough and Surface Finish have no depth:  
      they cut to their models, placed by their Top (131), and the  
      edge line already follows the thickness (162); nothing changes  
      for them. In a two-sided project each side resolves from its own  
      face, so Through from either face cuts the whole thickness, and  
      a twin's Through is Through on both sides. \[MG Comment: for two sided, we should provide an option, maybe the default to have through be to the model's mid point. Maybe another option that is only available for a two sided model? This should honor the through\_cut\_allowance\_mm so it can cut past mid-point by this amount.\] \[MG Comment: is this implemented as radio buttons next to the field? Please consider how to offer these in the UI but not clutter up the UI. Maybe an advanced or ... button that allows these advanced settings to be seen and set without putting them in the user's face when they may not care about them.\]
196. **Shown and typed.** The depth field shows the resolved depth
 with the choice: *Through · 18.20 mm*, *Leave 0.50 mm · 17.50 mm
 deep*, or the number. A trailing menu button on the field offers
 *Depth*, *Through* and *Leave at the bottom*. The field also
 takes words, read before the existing sums: `through` or `stock`
 sets Through; `stock - 0.5` (any length after the minus, with
 its unit; `stock − 1/32 in`) sets Leave of that much. `stock +`
 anything is refused in the field: *deeper than the stock is the
 through-cut allowance's to say*. No other name or formula is
 read, and none is kept in the file as text. Typing a number into
 a Through or Leave field makes it that number, as typing always
 replaces a value; one undo step brings the choice back. An unset
 depth on a new operation stays unset (depth is never defaulted)
 and the empty field offers **Through** as a one-click choice  
 beside its prompt. \[MG Comment: I like the typed formula (if you will) options here!\]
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
     - A depth is written as a number, `null` (unset), `"through"`, or
     `{ "leave_mm": 0.5 }`, the last taking a unit as any length
     does (`{ "leave_mm": "1/32 in" }`). A twin is `"twin": "op7"` on
     each of the two, absent when there is none, as `face` is absent  
     on the top side. (The design addendum may choose otherwise; open  
     question 12.) \[MG Comment: we should prevent setting multiple of these and have an appropriate error message. Yes?\]
     - **CLI.** No command sets an operation's fields; the file is
     edited, and `init`'s closing line says that `"through"` cuts
     through. New: `dreamcarve sides copy <dcv> <op> [--unlinked]`
     makes the twin (or an unlinked copy) on the other side, by the
     window's function; `sides unlink <dcv> <op>`. `sides move`
     refuses a twin with the window's words. `check` reports every
     Problem above. Refusals exit 1, usage errors 2, as `sides` does.

## What is refused

- A twin of a V-Carve, Engrave, Inlay or Photo V-Carve; a twin in a
one-sided project; a second twin; moving a twin to the other side.
- Through or Leave on a countersink Drill, a V-Carve, an Inlay, a
Photo V-Carve, or anything but an operation's final depth.
- `stock + …` in a depth field; any other name or formula.
- Exporting with any error above.

## Out of scope

- Depths relative to anything but the stock thickness (a model's
height, another operation's depth, the stock's width).
- A general expression or named-dimension language kept in the file.
- *To the middle* (half the thickness plus an overlap) for twins cut
to meet: Leave and a number cover it by hand. Open question 11.
- Linking two operations on one side, or more than two.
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
222. **Ending a link** (192). Unlink keeps both, unlinked; Delete
 leaves the other unlinked; Delete both; Move refused with its
 reason; Duplicate and Paste unlinked; undo of each restores the
 project to the byte.
223. **A file that does not agree** (194). Each case of `twin_broken`,
 `twin_kind_refused` and `twin_differs` raised by the smallest file
 that should raise it and by no committed fixture; each fix action
 leaves a project with no twin Problem.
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
226. **Leave** (195, 196). Leave 0.5 mm in 18 mm stock cuts to 17.5 mm
 and in 25 mm stock to 24.5 mm; Leave 0 is Through; Leave of 18 in
 18 mm stock is `depth_leave_past_stock`. The words `through`,
 `stock`, `stock - 0.5`, `stock − 1/32 in` set the choices;
 `stock + 1` is refused in the field.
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
 the depth's menu and its words, the field's resolved text, the
 Stock step's list. `sides copy`, `--unlinked`, `unlink` and the
 refused `move` give the window's project files and messages.
 Pictures of every state are in `docs/specs/phase-7/review/`.

## Safety requirements

S1–S31 apply unchanged. S1 (no Z below the stock bottom minus the
allowance) is checked on the written program, so a resolved depth
cannot escape it. New:

- **S32 A depth from the stock is resolved in one place.** Through and
Leave are resolved from the current thickness by one function that
generation, the preview, the simulation, validation and the safety
pass's limit all call; nothing stores a resolved depth. Through
resolves to the thickness plus the allowance and never deeper, so
it meets S1 exactly, never past it. With no thickness nothing is
resolved and nothing is generated. A plain depth past the stock is
an error in validation (`depth_past_stock`), not only at generation,
and is never clamped or turned into Through without the user's
click (S31's reasoning: a depth past the stock is a slip).
- **S33 A twin is two operations.** A link copies settings, never
toolpaths, a side or a program. Each twin is generated, checked
(S1–S30, the never-loose check S29, the order warning 165) and
written as an operation of its own side, by the code that does so
today, so no program holds moves of both sides (S28). Twins whose
shared settings differ stop export (`twin_differs`) rather than cut
what the window shows as linked differently on each side.

The Safety chapter gains a paragraph: Through follows the thickness
you set, so measure the stock; a thickness set too large leaves a
skin, one set too small cuts into the spoilboard by the difference,
never past the allowance on top of what you typed.

## Documentation deliverables

- User guide: **Two-sided machining** gains *Twins* (copying, what is
shared, unlinking); **Operations** gains *Through and Leave*;
updated: Stock and origin (the list after a thickness change), The
project file, the CLI reference (`sides copy`, `sides unlink`),
Safety.
- Quick start *Carve a spoon from both sides*: the bottom's operations
made with *Copy to the other side*.
- `CONTEXT.md`: **Twin**, **Through**, **Leave** (below); **Through-cut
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

## Exit criteria

- [ ] Acceptance tests 220–229 green on macOS, then on all three

  platforms in CI.
- [ ] S32 and S33 have tests on written programs for all six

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
| 46  | **Depths from the stock in the model**: format 34 and its step (shared with slice 40 if it lands first), the depth's three forms, the resolver (S32), `cut_depth_mm` and every depth reader through it, the Problems of 198 | —           |
| 47  | **Depths in the window and the CLI**: the field's resolved text, menu and words; the unset note; the Stock step's list; `init`'s line                                                                                       | 46          |
| 48  | **Twins in the model**: the `twin` field, `twin_*` Problems, `dc_job::sides` copy, unlink, delete and the shared-edit function (S33), `sides copy`, `sides unlink`, `move` refused                                          | 46 (format) |
| 49  | **Twins in the window**: *Copy to the other side*, *on both sides*, *Add twins*, the row glyph, the editor strip, edits to both, Delete both, the Design Tree hover                                                         | 48          |
| 50  | **`depth_short_of_through`** (198), if the maintainer takes it (open question 9)                                                                                                                                            | 46          |
| 51  | **Book and review**: the sections, the spoon quick start redone with twins, review pictures; folded into slice 45's release audit                                                                                           | 47, 49      |


## Open questions

All open, for the maintainer. Recommendations are the author's.


| #   | Question                                               | Options                                                                                                                                                  | Recommended                                                                                                                                                                                                                                                                                                  |
| --- | ------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1   | How does the bottom get the top's operations?          | (a) *Copy to the other side*, a one-shot copy that then drifts; (b) **twins** (188); (c) an operation with Face *Both*, one entry writing a run per side | **(b)**, which includes (a) by *Unlink* or `--unlinked`. (c) breaks "every operation belongs to one side" (155), which generation, the never-loose error's place, each side's order, S28 and the CLI's ids all rest on; (b) leaves every check and program as it is (S33).                                   |
| 2   | Which kinds may have a twin?                           | all; surface only; 191's list                                                                                                                            | **191's list**: surface, Profile, Pocket, Drill, Bore. V-Carve, Engrave and Inlay would carve a mirror image.                                                                                                                                                                                                |
| 3   | Own settings.                                          | 189's table; also share name and on/off                                                                                                                  | **189's table.**                                                                                                                                                                                                                                                                                             |
| 4   | Both sides' surface operations in one step?            | no; *on both sides* in Add; also the *Add twins* note on turning to Two                                                                                  | **Both** (190), in place, no dialog.                                                                                                                                                                                                                                                                         |
| 5   | Twins that disagree in a file.                         | error; re-sync from the top; warning                                                                                                                     | **Error** with the fixes in place (194).                                                                                                                                                                                                                                                                     |
| 6   | How does a depth follow the stock?                     | (a) **Through**; (b) names and formulas kept in the file (`stock − 2`); (c) a fraction of the thickness; (d) measured from the bottom, as PureCutCNC     | **(a) with Leave**, which is (d) for the one case it is used for, and covers `stock − 2` as typed words. (b) reverses the 2026-11-25 decision that no formula is kept, needs a parser, units and errors in `dc-project`, and PureCutCNC's own formula field is never evaluated. (c) is rarely what is meant. |
| 7   | Leave in `v0.7.1`, or Through only?                    | both; Through only                                                                                                                                       | **Both**: one resolver, and the onion skin is the other common case.                                                                                                                                                                                                                                         |
| 8   | Typing a number into a Through field.                  | replaces it; asks first; keeps the link and refuses                                                                                                      | **Replaces it**, undo brings it back (the modern-UI rule; no question asked).                                                                                                                                                                                                                                |
| 9   | Warn of a plain depth just short of the far face?      | no; under 1 mm; under a tenth of the thickness                                                                                                           | **Yes, under 1 mm (0.04 in)**, a warning. It catches the raised thickness of "Where this comes from". It adds a warning to old projects that leave a thin skin on purpose, which a Leave then silences.                                                                                                      |
| 10  | A plain depth past the stock: a Problem in validation? | stays a generation error; error at the field                                                                                                             | **Error at the field** (`depth_past_stock`), with *Make it Through*.                                                                                                                                                                                                                                         |
| 11  | *To the middle* for twins cut to meet?                 | no; a depth choice of half plus an overlap                                                                                                               | **No** for now; Leave and numbers do it by hand.                                                                                                                                                                                                                                                             |
| 12  | The file's shape.                                      | depth as `"through"` / `{ "leave_mm" }` in `depth_mm`, or a separate key; `twin` absent or `null`                                                        | **In `depth_mm`**, one key so a depth cannot disagree with itself; **`twin` absent when none**, as `face`. The design addendum's to confirm.                                                                                                                                                                 |
