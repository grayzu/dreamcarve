# Phase 7 addendum: Rest roughing for Surface Rough — Functional Spec

**Status:** accepted 2026-12-13. The maintainer agreed the four open
questions' recommendations, changing the fourth: a cleanup after
roughing, on a Waterline too, treats the walls a rest rough opens as
roughed (232). Amended 2026-12-14 with *What a rough could not reach*
(244–247, acceptance 271–275, slice 69), the design the maintainer
approved that day; its sub-decisions are proposed. Amended 2026-12-13
with *A rough that cuts nothing* (280, acceptance 281, slice 71), as
the maintainer decided it.
**Augments:** `functional.md` (143 Surface Rough, 145 boundary, 147 kept
material, 148 warnings, S23–S27), `contour-heightmap.md` (175: the
rough's levels at the terraces), `two-sided.md` (sides),
`twins-and-through.md` (188–199: twins) and the phase 2 Pocket's rest
machining (`phase-2/functional.md` 13, S14; `phase-2/design.md`,
"Algorithms → Pocket", step 3). Numbering: capabilities 224–232,
244–247 and 280, acceptance tests 249–257, 271–275 and 281, safety rule
S37, slices 62–64, 69 and 71.
**Delivered as:** part of `v0.7.1`.

## Where this comes from

A layered depth map, 309 × 206 mm with eight terraces, roughed with a
1/4 in end mill takes 47 minutes, floors finished (Leave down 0).
Inlets narrower than the bit are never entered: 309 places, about
750 mm² (1 % of the map), some the full 12 mm deep. Today there are
two ways to reach them. A second Surface Rough with a 1/8 in end mill
clears the whole map again from the top, about 7 hours. Or the user
draws a shape round every inlet for *Inside shapes*. A wall clean-up
(Surface Finish ▸ After roughing ▸ Walls, 146) follows only walls the
rough opened, so it never enters an inlet. The maintainer asked for
"the best approach to quickly clear and then follow with a more
detailed pass … to reach some of the smaller spaces that a larger
clearing bit cannot reach", and approved rest roughing on 2026-12-13.

**PureCutCNC** (read at its current checkout) has rest machining for
2D work only. `camPlan/reconcileRest.ts` offers a rest operation for a
rough Pocket or an inside or outside edge route (`supportsRestOperation`),
and suggests a tool at most half the rough's diameter
(`toolPlanning.ts`, `CAM_PLAN_FINISH_REST_TOOL_FRACTION`).
`toolpaths/restRegions.ts` works out the leftover with the rough's
leaves set to 0 (`restAnalysisOperation`), as the region minus what the
rough's tool reaches, then turns it into drawn regions that a later
Pocket clears. **It has no rest roughing for its surface roughing.**
The leftover is ported already; its use level by level is new here.

**DreamCarve today.** A Pocket's `rest_of` names an earlier enabled
Pocket with the same targets (`dc-project/src/validate.rs:449, :4453`;
`CamError::RestOfInvalid`, `dc-cam/src/error.rs:690`). The generator
reads only the rough's tool radius and stock to leave, never its
toolpath (S14; `dc-cam/src/pocket.rs:472`). `dc-cam/src/pocket/rest.rs`
gives the reach (`reachable`, `:99`), the
leftover (`left_by`, `:116`, several references at once), the rest
tool-center region (`rest_centre`, `:189`) and rings in air (`in_air`,
`:219`). Nothing left warns `RestOfClearsNothing`. A rest Pocket
cannot rest on the other side's Pocket (`dc-job/src/build.rs:405`), and
a twin's `rest_of` names the twin of the reference
(`twins-and-through.md`, 190). The Surface Rough gives each level's
area through `level_areas` (`dc-cam/src/surface/rough.rs:924`) and
cuts it with `pocket::level`. Every surface operation is generated
again when an earlier one changes (`dc-app/src/generation.rs:225`).

## Capabilities

224. **Rest of, for a Surface Rough.** A Surface Rough may name an
     earlier enabled Surface Rough in **Rest of**. It then cuts only
     what that rough's tool could not reach, level by level, with its
     own (smaller) tool. The named rough must be earlier in the list,
     enabled, on the same side, with the same targets. Otherwise the
     rest rough is a validation error, by name, as a Pocket's is (the
     message says "an earlier enabled Surface Rough with the same
     targets"), and the generator refuses it with `RestOfInvalid`. The
     boundary may differ: the rest rough cuts only within its own (226).
     In the file: `rest_of`, absent when unset. Format 34 is unreleased
     (`dc-project/src/migrate.rs:25`), so the field joins it with no
     migration step; a file without it reads and writes as before.

225. **How it is asked for.** In the Surface Rough's panel, a **Rest
     of** choice: *None*, or each Surface Rough that 224 allows, by
     name ("Rest of: Surface Rough 1"). On a Surface Rough's row,
     **Add rest rough** makes a rest rough in one step. It goes straight
     after the rough in the list, named "<name> rest", with every
     setting copied, Rest of set to the rough, and Leave across and down
     equal to the rough's. Its tool is the one thing asked: the tool
     picker opens in place, with tools smaller than the rough's listed
     first; Undo removes it in one step. CLI: set `rest_of` in the
     project file (no command makes an operation).

226. **What it cuts.** Let the earlier rough have tool radius `R`,
     Leave across `A`, levels `z_1 > … > z_n` (step-downs, flats and
     terrace heights, as it computes them), and level areas `L_k`
     (`level_areas`, before the Pocket code's inset). At level `k` it
     reached `Reach_k = open(L_k, R + A)`: the area inset by `R + A`
     and grown back by `R + A`. Its skin counts as reached. What it
     left is `Left_k = L_k − Reach_k`, without noise (`rest::left_by`
     with one reference of radius `R + A` and stock to leave 0). The
     rest rough, tool radius `r`, Leave across `a`:
     - **Its levels** are the earlier rough's levels `z_k`. Between
       `z_{k−1}` (the stock top for `k = 1`) and `z_k` it adds levels
       evenly spaced, so that no step is taller than its own step-down.
       It adds no flats of its own: a contour heightmap's terraces and a
       mesh's flats are already among `z_k` wherever the earlier tool
       fitted.
     - **At each level** `z` in `[z_k, z_{k−1})`, its tool centers are
       the points of its own level area at `z` (as any Surface Rough
       works it out, with its own tool, leaves, boundary and shadow)
       inset by `r + a`, and within `r` of `Left_k`
       (`rest::rest_centre`). Rings wholly in air are dropped
       (`rest::in_air`). So each unreached inlet is cut from the top of
       its material down, in the rest rough's own step-downs: at
       `[z_k, z_{k−1})` nothing above `z_{k−1}` was removed there. Its
       cutter overlaps the reached area by at most its diameter.
     - **What it does not cut:** anything in `Reach_k`, including the
       skin of `A` the earlier rough left on walls it reached (that is
       the finish's or the wall clean-up's). A rest rough with a
       smaller Leave across does not take that skin off. This is where
       it differs from a rest Pocket, which clears its reference's
       stock to leave (phase 2, 13). Nor does it cut the stair over a
       flat too small for the earlier tool: that is between two of its
       levels, not unreached. The reach is a flat cutter's: after a
       ball nose rough, a reached wall's fillet stays for the finish.

227. **Order, entry and links.** *By area* cuts one inlet at a time,
     all of its levels top down, then goes to the nearest next one from
     where it ended. *By level* cuts every inlet at a level before
     going to the next level. By area is the default for *Add rest
     rough* whatever the rough's Order, because by level adds one trip
     to safe Z per inlet per level. Between inlets the cutter goes to
     safe Z and moves there by rapid. An inlet's first level is entered
     from safe Z with the Entry setting (plunge, ramp or helix, fed as
     S26). A ramp or helix with no room falls back to a plunge with
     today's warning. Each later level of the same inlet is entered
     from the level above it, inside what it has just cut (S37).
     Where an inlet's tool-center area at a level is thinner than a
     tenth of the tool's diameter (an inlet narrower than 1.1 × the
     bit), the bit cuts a full-width slot with the tool's own feed and
     step-down. (The Hint `rest_rough_slots` that said so is retired:
     247.)

228. **What it relies on.** A rest rough assumes the earlier rough was
     cut first. **It relies on that rough for how much it cuts, never
     for where it moves** (S37). If the earlier rough is not cut, every
     move is still a fed cut inside the rest rough's own level areas,
     clear of the model by its leaves (S23–S25), with no rapid and no
     link through material. The bit is then overloaded: an inlet's
     first level may be entered under uncut stock, and its overlap
     band cuts at full height. So each program that holds a rest rough
     has a comment line, ``o3 `Rough rest` assumes o1 `Rough` was cut
     first``, and the Export step's *Program Details* shows the same
     line. When the two are in different programs (one per tool), the
     line still names the earlier operation, in its earlier program
     (decided, open question 1).

229. **Problems and warnings.** Errors: Rest of that is not an earlier
     enabled Surface Rough of the same side and targets (224). That
     covers the earlier rough disabled, deleted or moved after it, as
     for a Pocket: the rest stays an error until Rest of is changed.
     Warnings: `rest_of_clears_nothing` when nothing left is within
     reach of its tool at any level. That is always the case when
     `r + a ≥ R + A`, and the message then says the tool is not
     smaller than the earlier one's. (Hint `rest_rough_slots`: retired,
     247.)
     Today's surface warnings apply unchanged (`surface_no_room` when
     its tool fits at no level, `surface_frees_model`, and so on).

230. **Edge cases.**
     - *The earlier rough changed.* The rest reads its settings, never
       its toolpath, and is generated again with it: it cannot be stale.
     - *A chain* (1/4 in, then 1/8 in resting on it, then 1/16 in
       resting on the 1/8 in) is allowed and needs nothing special, as
       for a Pocket. The 1/8 in reaches `open(L_k, r₁ + a₁)`, which holds
       the 1/4 in's reach, so naming the immediate predecessor is the
       same as resting on the union of all earlier ones. Every rest in a
       chain takes the first rough's levels as its `z_k`.
     - *Boundary.* The leftover comes from the earlier rough's level
       areas and is cut only within the rest rough's own. So a rest
       rough *Inside shapes* clears the inlets of one area of the map.
       Targets must match (224): a different set of models changes
       what "unreached" means.
     - *By area with several targets*: each target on its own part.
     - *Meshes, picture heightmaps and contour heightmaps* work the same
       way: the unreached part of each level area. On a contour
       heightmap the levels are its terraces (175), so every inlet is
       cut to its own terrace.
     - *Two-sided.* One side for both (`dc-job/src/build.rs:405`); the
       never-loose checks (S29, S36) see its cuts as any operation's.
     - *Twins.* Its twin rests on its reference's twin; with no such
       twin it cannot be copied across, as for a Pocket (190).
     - *Simulation.* **Uncut material** asks nothing of a rough (151)
       and is unchanged; `surface_finish_outside_rough` counts the rest
       rough's cuts as cleared, so a finish after it meets less stock
       (232).

231. **Time.** A rest rough cuts what was left plus a band at most its
     diameter wide round each inlet, and travels between inlets at safe
     Z: on the map above, a small part of the 7 hours a full 1/8 in
     rough takes (target in 252; slice 62 measures it for the book).

232. **Roughed before, with a rest rough** (decided 2026-12-13, open
     question 4). Where a finish asks what was roughed before it, an
     area at a level counts as roughed when a rough of the chain it
     reads reached it there, a rest rough included. Two places ask:
     - *The cleanup after roughing* (Surface Finish ▸ After roughing ▸
       Walls and Floors, 146; on a Waterline too). It reads the
       terraces of the nearest enabled Surface Rough before the finish
       that shares a target with it (`dc-cam/src/surface/cleanup.rs`,
       `source_rough`, `rough::terraces`), and a pass runs at a level
       only within what that rough reached there: its tool centers'
       area grown by the difference of its clearance and the finish's
       (`Plan::level`). When that rough is a rest rough, its chain is
       read: the terraces are those of the chain's first rough (its
       levels, areas, walls and floors, as with no rest), and what was
       reached at a level is the union of what each rough of the chain
       reached there: the first rough's tool centers, and each rest
       rough's own cut centers at that level (226: the centers within
       its radius of what was left), each grown by the difference of
       its clearance and the finish's. So the walls and floors of every
       inlet a rest rough opened are cleaned, at their deepest level as
       a reached wall's are, and an inlet no rough of the chain reached
       stays out, as today. A rough before the nearest one that is not
       in its chain is not read, as today, so a project with no
       `rest_of` cleans exactly as before.
     - *`surface_finish_outside_rough`* (148,
       `dc-job/src/build/surface.rs`). It counts as cleared everything
       inside a rough's bounds, the models not a bound, so an inlet the
       first rough could not enter is cleared there already. A rest
       rough cuts only inside its reference's level areas (226), which
       lie inside those bounds, so it adds nothing and is not read: its
       own bounds would count stock its boundary covers that it never
       cuts.

     A Waterline's own rings read no rough and are unchanged.

## Safety

- **S37 A rest rough relies on the earlier rough only for how much it
  cuts.** Every move of a rest rough below the stock top is fed. It
  lies within that rest rough's own level area at its height. Every
  move at a level, other than the descent into it, lies within what the
  rest rough itself cuts at that level: a link that would leave that
  area goes up to safe Z. Every descent into an inlet's first level
  starts at safe Z. So a rest rough run on uncut stock moves nowhere
  it would not move on roughed stock, and cuts nothing of the model.
  The rough's link rule (stay down in the level's area eroded by `R`)
  is not used: the earlier rough, not this one, cleared that area.

S23–S27 apply as to any Surface Rough, checked by the export safety
pass on its emitted moves; S14 holds.

## Acceptance tests

Fixtures are generated maps in the form of
`dc-job/tests/contour_shore.rs` (`channel_map`, the nested shores):
18 mm stock, a 12 mm deep map, a 6.35 mm end mill, then a 3.175 mm rest
rough, Leave across 0.3 mm on both. Each map has inlets 0.4×, 0.9×,
1.5× and 2.5× the big bit's diameter wide (not 0.5× and 1×: those are
exactly the two bits' diameters, where a test rests on rounding) and
4, 8 and 12 mm deep, and one map has about 1 % of its area unreached.

249. **Nothing reached is recut** (226). For every cutting move of the
     rest rough, the tool center is within `r + 0.01` mm of `Left_k`
     at its level. In a simulation of rough then rest, no cell farther
     than `2r` from every `Left_k` is lowered by more than 0.01 mm by
     the rest. The 1.5× and 2.5× inlets (reached) take rest cuts only
     within `2r` of their corners.
250. **After both, stock stands only where the small bit cannot go.**
     The simulated stock after rough and rest is compared with the
     surface plus leaves: every cell more than 0.05 mm above it lies
     where the small tool's center region is empty (within one cell).
     The 0.9× inlets are cut to their floors. The 0.4× inlets (2.5 mm,
     narrower than the 1/8 in bit) keep their stock.
251. **Levels** (226). The rest rough's levels include every one of the
     earlier rough's. No step is taller than its step-down. In every
     inlet, each level is cut only after every level above it at that
     place.
252. **A small fraction of a second rough** (231). On the 1 % map, the
     rest rough's cutting length is at most 10 % of a full Surface
     Rough with the same tool and settings, and its estimated time at
     most 15 %.
253. **Safe on every post-processor** (S23–S27). The rough and rest
     programs pass the export safety pass and S24's sweep against the
     map, on three post-processors (GRBL, LinuxCNC and Mach3), by area
     and by level, Offset and Raster.
254. **Safe on uncut stock** (S37). The rest rough alone, simulated on
     uncut stock: no rapid ends below the stock top except at safe Z.
     Every move below the stock top is a feed and lies inside its own
     level area at that height. Every move at a level, other than a
     descent, lies inside the footprint it cuts at that level. No cell
     is lowered below the surface plus leaves.
255. **Problems** (224, 229). Disabled, deleted, later, other side,
     other targets, or not a Surface Rough: an error by name. A tool no
     smaller gives `rest_of_clears_nothing` and no moves. An inlet 1.05×
     the small bit wide is cut as a slot, with no hint (247). A chain of three cuts what the
     last tool can reach and nothing more (250 with the 1/16 in bit).
     A twin rests on the twin.
256. **Nothing else changes.** Every committed program, golden and
     fixture is byte-identical where `rest_of` is unset. A format 34 file
     without the field round-trips unchanged, and a file marked 33 that
     holds the field is refused.
257. **The cleanup follows the rest** (232). On the shore map, a
     Waterline (3.175 mm end mill, Leave 0) with *After roughing ▸
     Walls* after the rough and its rest: the cleanup has wall passes
     inside the 0.9× inlets and none inside the 0.4× inlets; with the
     rest disabled it has none inside the 0.9× inlets either. Every
     cleanup pass at a level lies within what the rough or the rest
     reached there.

## Slices

| # | Slice (test first: its acceptance tests fail first) | Needs |
| --- | --- | --- |
| 62 | `rest_of` on `SurfaceRoughOp` (format 34, no step), validation and `RestOfInvalid`; `rest::left_by` per level and the rest levels and centers in `surface/rough.rs`; S37's links and descents; `reads_earlier`; 249–252, 254, 256; the 7 h figure measured | — |
| 63 | Problems, Hint, program comment and *Program Details* line, sides and twins, CLI `check`; S37 in the export safety pass; the cleanup's chain (232); 253, 255, 257 | 62 |
| 64 | The panel's Rest of choice and *Add rest rough*; the book | 62, 63 |

## Documentation

`user-guide/surface-rough.md` gains *Rest roughing* (what it cuts and
leaves, order, slots, the assumption, chains) and its Problems;
`quick-start/layered-map.md` an optional 1/8 in rest step with its
time; `warnings.md`, `project-file.md`, `safety.md` (run the rough
first) and `two-sided.md` a line each; `CONTEXT.md`'s **Rest
Machining** says a Surface Rough may rest too.

## Open questions (decided by the maintainer, 2026-12-13)

| # | Question | Options | Decision |
| --- | --- | --- | --- |
| 1 | How safe without the earlier rough? | (a) S37: never moves where it would not on roughed stock, relies on the rough for load, and says so in the program; (b) safe on any stock: each inlet cut from the stock top down with everything above it, which is a full second rough over every inlet's column; (c) no rule, the header only | **(a)**, S37 as written: every move below the stock top is a feed inside the rest rough's own areas, it goes to safe Z between inlets, and the program and the setup sheet name the rough that must run first (228). (b) gives up most of the time saved; (c) leaves a dragging link possible. |
| 2 | Chains of rests | Allowed, each on its predecessor (the union, 230); or one level of rest only | **Allowed** (1/4 → 1/8 → 1/16 in), each resting on everything the earlier ones in its chain reached (230). |
| 3 | *Add rest rough* as one step | One step that asks only for the tool (225); or only the Rest of field | **One step** that asks only for the tool, alongside the Rest of choice (225). |
| 4 | Wall clean-up after a rest rough | Leave 146 as it is; or let *After roughing ▸ Walls* also follow the rest rough's walls | **Changed** from the draft's "leave it for now": the cleanup after roughing, on a Waterline too, treats the walls a rest rough opens as roughed (232, 257). |

## What a rough could not reach (amended 2026-12-14)

**Where this comes from.** On the traced layered map above, the
maintainer built a 1/8 in rest rough and found it reached little more
than the 1/8 in finish did; a 1/16 in one reached much more. Nothing
said so before it was built. They asked: "Can the roughing pass tell
the user the narrowest widths that it could not reach to help the user
know what bit they should use for rest of?", and approved this design
("sounds perfect"). Not the narrowest width: an inlet tapers to a
point, so the narrowest unreached width is near zero on any map.
Instead, how much is left, and how much of it each smaller bit would
reach.

244. **Left unreached, on every Surface Rough.** Under its *Rest of*
     row the panel of every Surface Rough reads, for example,
     "Left unreached: 750 mm² in 309 places". The figure is defined
     so:
     - *At a level.* At each level `z_k` of its chain's first rough
       (its own levels when it rests on none; 226, 230), what it left
       is 226's `Left_k`: its own area at that level, `L_k`, less its
       opening by its own radius and Leave across, `r + a`, made as
       `rest::left_of` makes it (reached short by 0.01 mm, then opened
       by 0.02 mm). A rest rough's own figure is the same rule with its
       own bit: what a rest of it would rest on, which by 230 is what
       none of its chain reached.
     - *Seen from above.* The levels are joined in plan: a point is
       unreached when it is unreached at any level. Area and places
       then mean what a user sees from above, a column of uncut stock
       counted once whatever its depth (proposed, sub-decision 1).
     - *Places.* The joined area's connected pieces. A piece under
       0.1 mm² (the corner a 1.4 mm bit leaves where two walls meet
       square) is the booleans' rounding: it counts neither in the
       area nor as a place (sub-decision 2).
     - *With several targets*, each is taken on its own, as a rest
       rough of it (by area) cuts them; the pieces of all are joined.
     The skin the rough leaves on a wall it reached (its Leave across)
     counts as reached, as in 226. The area is shown in mm² to the
     nearest whole one, or in in² to two decimals when the display
     units are inches or feet; "1 place" for one. With nothing left:
     "Nothing left unreached". While it is worked out: "Left
     unreached: working it out…". When it cannot be worked out (an
     error stops the rough) nothing is shown: the rough's own problem
     says why.

245. **What each smaller bit would reach, where a rest tool is
     chosen.** *Add rest rough* (225) lists, before anything else, the
     candidate bits, each with the share of what the rough leaves that
     its rest rough would reach: "1/8 in end mill: 58 % of what is
     left", while worked out "1/8 in end mill: working it out…".
     - *The candidates* are the cutters a rest rough may use, end
       mills and ball noses (224), smaller than the rough's bit: the
       project's tools and the tool library's. A library tool of the
       same kind and diameter as a candidate already listed is left
       out; a library tool is marked "(library)" and, when chosen, is
       added to the project and the rest rough made with it, in one
       undo step. The list keeps the eight largest, largest first:
       the next size down is the one tried first (sub-decision 4).
       The project's other end mills and ball noses follow, after a
       separator, as 225 has them.
     - *The share* is worked out by the rule the rest rough's
       generator uses, for the rest rough *Add rest rough* would make
       with that bit (every setting copied, the rough's Leave across
       and down among them; by area): at each of the chain's first
       rough's levels, its tool centers there (226: its own area inset
       by its `r + a`, kept within `r` of `Left_k`), grown by `r + a`,
       are taken from `Left_k`; what remains, joined in plan and
       without pieces under 0.1 mm², is what it would leave. The share
       is the area of the read-out (244) not in that, over the
       read-out's area, to the nearest whole percent. It is 100 % only
       when nothing would be left: 99.5 % and up shows 99 %
       (sub-decision 5).
     - In a rest rough's own panel, its **Tool** picker shows the same
       share after each candidate of the project's tools, with that
       rest rough's own settings and the rough it rests on.
     - With nothing left unreached the menu says "Nothing left
       unreached" at its top and lists the bits without a share.

246. **Worked out on demand, off the window's thread.** Nothing of 244
     or 245 is worked out while generating, and generating does not
     wait for it. The read-out is worked out while a Surface Rough's
     panel is open; a share while the menu or the picker that shows it
     is open. Each runs on a worker thread of its own beside
     generation's, at most three at once (sub-decision 6), and is
     stopped as soon as nothing shows it any more (the panel or menu
     closed, the project changed): the engine asks between levels.
     Each result is kept against a digest of everything it reads (the
     rough's generation digest, which covers every operation before
     it, its tools and its models; for a share, also the rest rough's
     record and the bit's), so reopening the panel shows it at once,
     and any change to those inputs works it out again. The window
     keeps the last 64 results. **Time:** on the generated dense shore
     (a level's outline of over 11,000 sides) the read-out takes under
     a second and each bit under half a second; the test holds each to
     20 s in a test build. A larger traced map takes some seconds for
     each, which the slice's report gives.

247. **The command line, and the slot hint retired.** The command
     line is unchanged: `check`, `export` and `simulate` print nothing
     new. A `dreamcarve tools reach` command would need the operation,
     the bits and a library path, and print a table nothing else in
     the CLI prints; it is left for later (the window only,
     sub-decision 7). The Hint `rest_rough_slots` (227, 229) is
     retired: the number of places it gave counted pieces of
     rest-center area, and connected leftovers along one shore merged
     into one place, so it misled. Its code is no longer raised by
     anything; `Messages` drops its row; `Tier::of_warning_code` no
     longer names it (an unknown code is a warning, as any other). The
     Surface Rough guide page says, in one sentence, to take a slot
     barely wider than the bit gently: a lighter step-down or feed.
     The generated *Project checks* page lists validation problems
     only and is unchanged.

280. **A rough that cuts nothing says so** (amended 2026-12-13). A
     mesh of separate blocks under *To the model's edge* has one
     outline piece per block, so the slots between them are material
     to keep: the rough has nothing to cut there, and a read-out of
     "Nothing left unreached" misled. What the rough cuts is unchanged
     (the maintainer's decision). The read-out (244) of a Surface Rough
     that cuts nothing at all says so instead: it has no level, or at
     none of its levels does its bit, with its Leave across, fit in its
     area (`rest::left_of`'s reach is empty at every level, which is
     when the generator lays no ring). The line is "This rough cuts
     nothing"; when the rough's Boundary is *To the model's edge* it
     adds "Set Boundary to Around the model to cut round and between the
     models". The read-out is otherwise as 244 has it, and *Add rest
     rough*'s list (245) heads with the same line. A rest rough reads
     the same rule with its own bit: one whose bit fits nowhere in its
     own area says it cuts nothing; one whose bit fits but finds nothing
     left says "Nothing left unreached", as before.

### Acceptance tests (amended 2026-12-14)

Fixtures are generated: the cove map of 249–257 (inlets 0.4×, 0.9×,
1.5× and 2.5× of the 6.35 mm end mill, 4, 8 and 12 mm deep); the
layered-map sweep's generator (`contour_shore.rs`) with channels at
those four widths, and its dense shore (a level's outline over 11,000
sides), each roughed with the maintainer's settings (Leave across and
down 0.32 mm); and the mesh of three blocks with a 4 mm and a 2.5 mm
slot. The independent measure is the simulation: each operation's own
toolpath cut with a flat cutter as wide as its bit and twice its Leave
across (its reach, skin included), on cells 0.1 or 0.15 mm, a cell
counted as left when it stands more than the Leave down and 0.05 mm
over the surface.

271. **The read-out is what stands after the rough.** On each map the
     read-out's area (on the map's page) equals the simulated cells
     left after the rough alone within 5 % and half a cell along every
     edge of the pieces. On the mesh it equals the exact figure, the
     two slots less the caps the 6.95 mm reach takes from their mouths
     (190.78 mm²), within 0.5 %, in 2 places. A 0.4× and a 0.9× cove's
     middle are unreached, a 1.5× and a 2.5× cove's are not.
272. **The share is what the rest rough reaches.** For 3.175, 2,
     1.5875 and 1 mm end mills on each map, the share worked out
     before the rest rough is made equals the share of the simulated
     cells left after the rough that building that rest rough and
     cutting it after the rough lowers, within two percentage points.
     On the mesh, the 3.175 mm bit's share is the exact 61.1 % (the
     4 mm slot's leftover reached whole, none of the 2.5 mm slot's)
     within one point, and the 1.5875 mm bit's 99 % or more.
273. **The list.** With ten smaller end mills and ball noses in the
     project and the library, *Add rest rough* lists the eight largest,
     largest first, then the others; a library duplicate of a project
     tool is not listed; a library tool chosen adds the tool and the
     rest rough in one undo step.
274. **On demand, cancelled, cached.** Generating every operation of a
     project with a Surface Rough works out no read-out and no share.
     A read-out asked for and then no longer asked for is stopped, and
     stops within one level's work. Asked again with nothing changed,
     the kept result is shown with no work; after the rough's Leave
     across changes, the read-out is worked out again. On the dense
     shore the read-out and each share take at most 20 s in a test
     build.
275. **The window, and nothing else changes.** A Surface Rough's
     panel shows "Left unreached: … in … places" once worked out, and
     *Add rest rough* shows "…: …% of what is left" after each
     candidate. No build raises `rest_rough_slots`. Every committed
     project, program and golden is byte-identical.
281. **A rough that cuts nothing** (280). The mesh's three blocks, each
     with its own outline, roughed *To the model's edge*: the rough's
     toolpath has no cut and its read-out says it cuts nothing; *Around
     the model* cuts round and between them, and so does *To the
     model's edge* on blocks under one outline round the row with a
     slot 8 mm wide, and neither says so. A rough whose bit is too wide to fit anywhere
     reads "This rough cuts nothing" under any other boundary and adds
     the *Around the model* suggestion under *To the model's edge*; its
     panel shows that line and not "Nothing left unreached".

### Slice

| # | Slice (test first: its acceptance tests fail first) | Needs |
| --- | --- | --- |
| 69 | `dc-cam` `surface/rough/rest/reach.rs` (the read-out and the share), `Setup::with_tool`, `Surface::of_rough_with`; `dc-job::reach`; `dc-app::reach` (the asks, the digest keys, the cache) and the candidates; the shell's reach worker; the panel's line, the menu's and the picker's shares; `rest_rough_slots` retired; the book; 271–275 | 62–64 |
| 71 | `Unreached::cuts_nothing` (`rest::reach`), `reach::unreached_line` with the rough's Boundary, the two strings, the panel and the menu; the book's line; 281 | 69 |

### Sub-decisions (proposed)

| # | Sub-decision | Why |
| --- | --- | --- |
| 1 | Levels joined in plan: unreached at any level | a column of stock counted once is what a user sees from above; a sum over levels counts one inlet once per level |
| 2 | A place is a piece of at least 0.1 mm² | drops the booleans' slivers, keeps every corner a bit of 1.4 mm or more leaves |
| 3 | The read-out shows while the panel is open, not in the list or the Warnings drawer | it is advice about one rough, worked out on demand |
| 4 | End mills and ball noses smaller than the rough's, project and library, the eight largest, largest first | the cutters a rest rough takes; the next size down is the usual choice, and a long menu is no help |
| 5 | The share by the generator's own rule, for the rest rough *Add rest rough* makes | the number then is what building it gives; whole percents, never 100 % while anything is left |
| 6 | At most three worked out at once | a menu of eight bits on a large map otherwise takes most of a minute |
| 7 | No CLI command now | `check` and `simulate` stay as they are; a command can come with a use for it |
