# Phase 7 addendum: What a rough leaves, and air cuts — Functional Spec

**Status:** shelved 2026-12-12 by the maintainer, not accepted and not to
be built for now: the air cutting that prompted it came from running
the wrong program at the machine, not from the rough's leaves. Kept
as a draft in case it is wanted later; its numbers (capabilities
215–222, acceptance 240–247, slices 59–61) stay reserved.
**Augments:** `functional.md` (143 Surface Rough, 144 Surface Finish,
148 the surface warnings, 151–152 checking against the model) and the
phase 6 Simulate step (`docs/specs/phase-6/functional.md`, 116–124).
The other v0.7.1 addenda hold 171–214, 208–239, S31–S35 and slices
37–58. Numbering here: capabilities 215–222, acceptance tests 240–247,
slices 59–61. **No new safety rule**: everything here is advice.
**Delivered as:** not scheduled; it is not part of `v0.7.1`.

## Where this comes from

In a test of a relief, a Surface Rough left 0 mm across and 0.32 mm
down; a simulation showed about 23 % of the finish's cutting length
removing under 0.02 mm, cutting air on flanks the rough had already
brought to the finished surface. The maintainer asked: *"would be good to
provide some better guidance on the roughing pass so that intended
finish surface can be cut by the finishing pass. Should a roughing
pass always leave material along both axes? Or can we call out air
cuts in the simulation?"* On 2026-12-11 the maintainer approved three
things: a default leave, a warning, and air cuts in Simulate. Declined
the same day, and out of scope: a "rest only" finish that cuts only
where the rough left material, and a Z-zero note on the setup sheet.

**What DreamCarve does today** (read from the code at `03e64635`):

| What | Where | Today |
| --- | --- | --- |
| A new Surface Rough's leaves | `crates/dc-app/src/operations.rs:575–576` | `leave_radial_mm: 0.0`, `leave_axial_mm: 0.0` (capability 143's table: "0 across, 0 down") |
| The leave offer | `crates/dc-app/src/editor/surface.rs:377` (`LEAVE_SHARE` 0.2), `:387` (`leave_offer`); shown under Leave down, `crates/dreamcarve-app/src/panels/editor.rs:580` | Offered only while **both** leaves are 0 and a later Surface Finish shares a target: a fifth of the finish tool's radius, for both leaves (*Leave 0.3 mm* for a 1/8 in ball). With 0 across and 0.32 down, as in the test, nothing is offered. |
| The CLI | `crates/dreamcarve/src/init.rs:36, :262` | No command makes an operation. A project file must give both leaves: the fields have no serde default (`crates/dc-project/src/model.rs:912–917`). |
| Quick starts, fixtures | `docs/book/src/quick-start/relief.md:192`, `lake.md:193`, `spoon.md:364`, `user-guide/surface-rough.md:25`, `tests/fixtures/book/spoon.dcv:93` | 0.3 and 0.3. The tray (`modeller.md:89, :109`) uses 0 and 0 on purpose, with no finish. PureCutCNC's goldens (`tests/golden/surface-*-rough`) use 1.016 (0.04 in). |
| Warnings before a finish | `crates/dc-job/src/build/surface.rs:104` | `surface_finish_outside_rough`: a finish that reaches stock no rough or Pocket cleared. Nothing checks a rough that leaves too little. |
| Tiers | `crates/dc-job/src/build.rs:56–64` | Error, Warning, and Hint. A Hint is "advice about the job's setup, not about its cuts". |
| Per-move removal in Simulate | `crates/dc-sim/src/cut.rs:190–230` (`Stamp`), `field.rs:151` (`lower`) | **Not kept.** A cut reports the cells it changed (a bounding box) and how many cells it tested. `lower` compares the old and new heights of each cell and discards the difference. `facts.rs` gives only the total removed. |
| Simulate's toolpath layer | `crates/dreamcarve-app/src/sim/mod.rs:135–170` | Cutting moves are drawn in the operation's colour and rapids dashed in `viewport.rapid`. The Toolpaths step has two colour modes (`crates/dc-app/src/view.rs:123`, `ColourMode`: By operation, By depth). Simulate has its own `Colouring` for the stock (`crates/dc-app/src/sim/prefs.rs:20`). |

**PureCutCNC.** New operations leave 0 and 0
(`src/store/helpers/operationDefaults.ts:346`); its CAM planner gives a
rough 0.005 in (0.127 mm) on both axes (`camPlan/toolPlanning.ts:25–30`,
applied in `createCamPlan.ts:137`). It has no air-cut measure: the
nearest is a Pocket's planned engagement colouring moves by feed scale
(`src/components/toolpathVisibility.ts:30–42`), from the generator, not
a simulation. Ported: one fixed value for both axes, in the project's
units. The rest is designed here.

# Feature 1: a default leave

215. **A new Surface Rough leaves 0.3 mm across and down.** Both
     fields start at **0.3 mm** in a millimetre project and at
     **0.012 in** (0.3048 mm, stored) in an inch project, so each shows
     a round number. This applies everywhere a Surface Rough is made:
     *Add ▸ Surface Rough*, a twin made by *Copy to the other side*
     (which copies its source's values, as now), and the start screen's
     examples.
     - *Why 0.3 mm.* The book already uses it; it is today's offer for
       a 1/8 in ball (radius ÷ 5, 0.32 mm); it is under the radius of
       any finish tool down to a 1 mm ball. PureCutCNC's 0.127 mm can be
       eaten by a hobby machine's deflection. A rule tied to the finish
       tool cannot apply when the rough is added, before the finish
       (R-1).
     - *Not a guessed value.* The never-guess rule (AGENTS.md, "CNC
       safety"; `functional.md` 107) guards values that can drive the
       tool into the part or break it. A leave only moves the rough's
       cut **away** from the model, never deeper; it is shown in its
       field and was already a default (0). A wrong leave costs time or
       finish load, never the part, so the rule does not apply.
     - *Existing projects are unchanged*: nothing is migrated, and
       **the file format is not touched** (both fields stay required).
     - *The CLI* has no default to change: the file must give both
       values, and the book's JSON already says 0.3.
     - *Refused, as today:* a Leave down taller than the model
       (`rough.rs:366–375`), so a new rough over a model under 0.3 mm
       tall shows that error on Leave down. Rare, and it names the field.

216. **The offer, widened.** The offer under Leave down (`leave_offer`)
     appears whenever 217 would raise its warning, not only when both
     leaves are 0. It offers **Leave 0.3 mm** (or 0.012 in) for both
     leaves, as one undo step. If the finish's own Stock to leave is
     above 0, it offers that value plus 0.3 mm. The radius ÷ 5 rule and
     `LEAVE_SHARE` are retired, so one number is used everywhere.
     Capability 143's sentence *"suggests the finish tool's radius ÷ 5
     when both are 0"* becomes *"warns when it leaves nothing for a
     finish (217) and offers 0.3 mm"*.

# Feature 2: a warning when a rough leaves nothing

217. **`surface_rough_leaves_nothing`**, a **Warning** (not a Hint:
     Hints are about the job's setup, and this is about its cuts). It
     never stops export, and appears in the Warnings drawer and in
     `check` on the rough, at the field concerned. It is raised on an
     enabled Surface Rough *R* when all of these hold:
     - an enabled Surface Finish *F* comes after *R* in cut order,
       shares a target with *R*, and is on the same side (`face`). A
       twin on the other side is a separate pair;
     - *R*'s Leave across or Leave down is under `F.leave_mm + 0.05 mm`
       (`LEAVE_MIN_MM`, 2.5 times the air threshold of 219). A value of
       0 counts, and so does a skin thinner than the finish's own;
     - *F* covers what that leave governs. Leave across governs slopes
       steeper than 45°, and Leave down governs slopes of 45° and
       under. A finish with no slope range covers both. A finish whose
       range lies wholly on the other side of 45° is not warned of for
       that axis;
     - *F*'s domain overlaps what *R* cuts (`surface_rough_areas`,
       `rough.rs:572`, the measure `surface_finish_outside_rough`
       uses) by at least the area of *F*'s cutter disc. A finish bounded
       off the rough's area is not warned of.

     It is **not** raised in these cases, where a leave of 0 is correct:
     - no finish follows (the tray);
     - every target of *R* is a stepped contour heightmap (no Slopes)
       and *R*'s tool is an end mill. The rough is then the finished cut
       (`contour-heightmap.md`, 175);
     - *F* has **After roughing** on (146). Its clean-up reads *R*'s
       leaves (`cleanup.rs:907–911`) and takes the terraces back to the
       surface, which makes a leave of 0 a deliberate pairing.

     Wording, in the style of `surface_finish_outside_rough`:
     ``operation `op1`: leaves 0 mm across, and Surface Finish `op2`
     after it cuts the same model, so where this rough reaches the
     surface the finish cuts air; leave 0.3 mm across and down as a
     skin for the finish``. Where only one axis is short, only that axis
     is named. Text and button are 216's offer, in place under Leave
     down. A click on the drawer's row selects the rough and focuses
     that field, as for every warning.

218. **Refused:** nothing new, and no switch silences it. It is cleared
     by a leave, a narrower slope range, or After roughing.

# Feature 3: air cuts in Simulate

219. **What an air cut is.** The simulation already lowers each cell
     to the lowest point the cutter reaches over it (`Heightfield::cut`).
     - **Removal** at a cell, for a move: the cell's height before the
       move minus its height after (0 or more). `lower` already has
       both numbers.
     - **Engagement** of a *stretch* of a move: the greatest removal of
       any cell whose nearest point on the move's path falls in that
       stretch. A move is divided into stretches of 1 mm, or 4 cells if
       that is longer. A shorter move is one stretch.
     - An **air cut** is a stretch whose engagement is under **0.02 mm**
       (`AIR_MM`).
     - Counted: every feed move (`Motion::Cut`) whose travel in XY is at
       least one cell. This includes passes, ramps, lead-ins and links
       that stay down, because each is feed time spent at the surface.
       Not counted: rapids (`Motion::Travel`), dwells, and feed moves
       whose XY travel is under one cell (plunges, descents to a pass,
       lifts). Those are the lifting time that `both-ways-and-carved-inlay.md`
       202 reports.
     - **Cutting length** of an operation: the 3D length of its counted
       moves. **Air length**: the length of its air stretches. **Air
       time**: each air stretch's share of its move's `seconds`. The
       **share** is air length divided by cutting length.

220. **Accuracy and cost.**
     - *Accuracy.* Removal is measured at cell centres, so material
       between centres is not seen. Between centres a cutter's surface
       can rise above its lowest point by up to `e`: 0 for an end mill,
       about `c² / (8 r)` for a ball of radius `r` on cells `c` wide,
       and it is read from the cutter's profile for the other shapes. A
       share is given only when `e ≤ AIR_MM / 2`. For a 1/8 in ball this
       means cells of 0.35 mm or less (Standard quality on boards up to
       about 360 mm). Otherwise the line says the quality is too coarse
       to tell air from a thin skin, and names the quality that would
       do. A rough's stair steps narrower than a cell can be read as
       air. The book says that the share is an estimate at the cell
       size it states.
     - *Cost.* Removal is not kept today. Keeping it is one
       subtraction, projection and maximum per lowered cell; no extra
       cell is tested and chunking changes nothing (moves are cut
       whole). Target: under 5 % of the relief's build time. Air
       stretches are kept per run as merged spans (move, from, to) with
       the checkpoints; a rebuild from run *k* keeps earlier runs'.
     - *Two-sided.* Each side is measured on its own field and
       reported under its heading, as gouges are.

221. **Shown.**
     - **Result ▸ Air cuts.** One line per operation
       whose share is at least 1 %, in cut order: *Surface Finish 1:
       23 % of its cutting length removes nothing (4.1 m, 11 min).*
       With none: *No air cuts over 1 %.* A line at **15 %** or more on
       a Surface Finish carries the `status.warning` glyph. When a
       Surface Rough before it on the same side leaves under
       `LEAVE_MIN_MM` (217's test, without its exemptions), the line
       adds *Likely cause: `Rough` leaves 0 mm across* with **Leave
       0.3 mm** in place, the same command as 216. Taking it is an undo
       step and makes the simulation stale, as any edit does. Other
       kinds are listed but never marked: a rough's first level and a
       Pocket's rest areas cut some air by design. A click on a line
       frames that operation's air stretches.
     - **The toolpath layer.** While Result's **Air cuts** switch is on
       (off by default, remembered in `gui.toml` under `[simulation]`
       like Uncut material's), the shown operations' air stretches are
       drawn **dotted** in a new token `sim.air` over their normal
       colour. The dots mean the colour is not the only signal, since
       an operation's colour can be close to it. Proposed values: light
       `#7A3FB0` (6.2:1 on `viewport.bg`, 4.0:1 on `sim.stock`) and
       dark `#8442C8` (3.2:1 and 3.1:1). Both meet the 3:1 rule for
       marks (`phase-4/experience.md` 1223) on the background and the
       stock. The row goes in experience.md's Viewport table, and the
       theme test reads it.
     - **Not a Problem.** Like gouges (152; S22) it is Simulate's and
       `simulate`'s, not the drawer's or `check`'s, which do not
       simulate. Feature 2 is the drawer's counterpart.
     - **CLI.** `simulate` prints the same lines after Gouges, a marked
       one as `warning:`; `--air-over <percent>` (1–100, default 1) sets
       which are listed. Scrubbing does not measure.

222. **What stays out.** No air figure before simulating (it needs
     the stock earlier runs leave); no toolpath or feed change. In the
     window everything is in place, inline, with no dialogs.

## Acceptance tests

Numbered from 240. Fixture: `dc_geometry::mesh::shapes::cube(20.0)`,
centred in a 40 × 40 × 25 mm stock and standing on its bottom, so its
top is 5 mm under the stock top. The rough uses a 6.35 mm end mill,
2 mm step-down, *To the model's edge*. The finish is a Parallel with a
3.175 mm ball, 10 % stepover, *To the model's edge*. Cells are 0.05 mm.

240. **Default** (215). `new_operation(SurfaceRough)` gives 0.3 and 0.3
     in a mm project, 0.3048 and 0.3048 in an inch project, and the
     editor shows *0.012 in*. Every v0.7.0 file and golden loads with
     its leaves unchanged and exports byte-equal. No format step
     exists.
241. **Offer** (216). The offer is present for (0, 0), (0, 0.32) and
     (0.32, 0) with a finish after it, and absent for (0.3, 0.3).
     Taking it gives (0.3, 0.3) as one undo step, or `F.leave_mm + 0.3`
     on both when the finish leaves a skin.
242. **Warning raised** (217). On the cube, a rough (0, 0.32) and the
     finish give one `surface_rough_leaves_nothing` naming *across*
     only. (0.32, 0) names *down* only. (0, 0) names both. Export still
     writes the program.
243. **Warning not raised** (217). No finish; finish disabled; finish
     before the rough; finish on the other side; finish slope range
     0–40° with Leave across 0; finish boundary off the rough's area;
     After roughing on; a stepped contour heightmap with an end mill
     and leave 0.
244. **Air measured** (219). In `dc-sim`: a slot cut to 5 mm, then a
     second run along a line that lies half over the slot at the same
     depth and half over uncut stock. Its air share is 50 % ± one
     stretch, its air time is the same share of the move's seconds, and
     plunges and rapids add nothing. A run over uncut stock shares 0 %.
245. **Air on the cube** (219, 221). Rough (0, 0) then finish: the
     finish's share is at least 90 %. With rough (0.3, 0.3): 5 % or
     less. The window's Result line, the report line and the CLI line
     carry the same numbers. The 15 % mark and *Likely cause*
     appear for the first case and not the second.
246. **Accuracy gate and cost** (220). The same job at a cell size where
     `e > 0.01 mm` gives the "too coarse" line and no share. On the
     relief quick start, the build with air measured is under 5 %
     slower than without it (bench test, reported in the PR). Air
     spans are equal however the build is chunked or resumed from a
     checkpoint.
247. **Two-sided and drawing** (220, 221). On the spoon, each side's
     lines are under its heading and measured on its own field. The
     Air cuts switch draws dotted `sim.air` segments exactly over the
     reported stretches. The theme test finds `sim.air` in both themes
     at 3:1 or better on `viewport.bg` and `sim.stock`.

## Documentation deliverables

- `user-guide/surface-rough.md`: defaults table (0.3, 0.3), why a
  skin, the new offer and warning, when 0 is correct.
- `user-guide/surface-finish.md`: a paragraph, *what the rough should
  leave*, with the 45° split of 217.
- `user-guide/simulation.md`: a new "Air cuts" section under Result,
  with a picture of the cube with dotted air, and the accuracy note.
- `user-guide/warnings.md`: `surface_rough_leaves_nothing`.
- Quick starts: `relief.md:672–673` and `spoon.md:96` drop "take the
  offer", since the default already leaves 0.3. `modeller.md:89` adds
  a window step that sets both leaves to 0 for the tray.
- The `simulate` reference in `overview.md`: `--air-over` and the Air
  cuts lines.

## Slices

Each test-first: the first commit adds the slice's acceptance tests,
failing.

| # | Slice | Depends on |
| --- | --- | --- |
| 59 | **Default and offer**: 0.3 / 0.012 in on a new rough, the widened offer, 143's text, book defaults (215, 216; 240, 241) | — |
| 60 | **`surface_rough_leaves_nothing`**: the rule, its exemptions, the wording, the drawer row and `check` (217, 218; 242, 243) | 59 |
| 61 | **Air cuts**: removal kept per stretch in `dc-sim`, the report, `simulate --air-over`, Result ▸ Air cuts, `sim.air`, the accuracy gate, book (219–222; 244–247) | 60 (for *Likely cause*) |

## Open questions

All for the maintainer.

| # | Question | Options | Recommended |
| --- | --- | --- | --- |
| R-1 | Default leave | Fixed 0.3 mm / 0.012 in; the finish tool's radius ÷ 5 when a finish exists; PureCutCNC's 0.127 mm | Fixed 0.3 mm: known when the rough is made, matches the book, survives a change of finish tool. |
| R-2 | When a leave counts as "nothing" | Exactly 0; under 0.05 mm; under the finish's leave + 0.05 mm | Under the finish's leave + 0.05 mm: this also covers a semi-finish that leaves a skin. |
| R-3 | Warning or Hint | Warning; Hint | Warning: it is about the cuts, and Hints are defined as setup advice. It never blocks export either way. |
| R-4 | Slope split between the two leaves | 45°; the rough's step-down geometry | 45°: simple to state and to test. |
| R-5 | Air threshold | Fixed 0.02 mm; a setting from 0.01 to 0.2 mm | Fixed in v0.7.1. The accuracy gate ties it to the cell size, and a setting can come later. |
| R-6 | Links and lead-ins | Counted as air when they remove nothing; left out | Counted: they are feed time at the surface. Plunges and lifts are left out (202 reports them). |
| R-7 | Where the 15 % mark shows | Result line only; also the step's summary line, as gouges | Result line only: it is advice, and gouges are about the part. |
| R-8 | Air in the Toolpaths step's colour modes | A third mode *Air* once simulated; Simulate only | Simulate only: the data exists only after a build. |
| R-9 | Marked kinds | Surface Finish only; every kind | Surface Finish only. Other kinds are listed but not marked. |
