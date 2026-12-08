# Phase 7 addendum: Contour heightmaps — Functional Spec

**Status:** draft, amended 2026-12-08 with the maintainer's decisions;
awaiting their review of the text; question on cell size open. Written
that day at their request (support for SVG, EPS and DXF in the model
import, for files made to be heightmaps). Their review the same day
took SVG only ("let's leave both eps and dxf out for now"), agreed the
name, and asked that it be part of the existing model flow (180).
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27) and `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30). Numbering continues from there: capabilities from
171, acceptance tests from 208, safety rules from S31. Items dropped
with DXF keep their numbers, marked withdrawn.
**Decision records:** ADR-0003 (3D is heightfields only) is kept: a
contour heightmap is a heightmap, one height over each point of the
plan. ADR-0001 (Y-up, millimetres) is kept: the SVG reader flips Y as
it does today.
**Delivered as:** sub-phase 7.8, released as `v0.7.1` after `v0.7.0`
(open question 7). It is not part of `v0.7.0`'s exit.

## Where this comes from

A phase 7 model is a mesh (STL, OBJ, 3MF) or a heightmap read from a
grayscale picture (132). A common kind of design for carved maps is
neither: a **layered depth map**, drawn in a vector program as stacked
filled regions, one per depth band, the deepest painted first and each
shallower one painted over it. Such designs come either with all
layers in one file or as one file per layer, every file the same page
so they register (a third arrangement, layers side by side for cutting
each from its own sheet, is not read; open question 4).

As SVG such a file is typically one group holding one filled path per
layer, fills given by CSS classes in a `<style>` block, `fill-rule:
evenodd`, no strokes, `width` and `height` in mm with a `viewBox`, and
a plain `<!DOCTYPE svg PUBLIC …>` line. Each layer may be the page
rectangle with the deeper areas cut out as holes, so painting in order
leaves each point the colour of the shallowest sheet over it.

PureCutCNC has no model from vectors. Its SVG reader resolves each
element's fill through CSS inheritance (`src/import/svg.ts`,
`hasFill`), which 182 follows. Its nesting classifier
(`src/import/classifier.ts`, `buildNestingTree`) is **not** ported:
an SVG path's fill rule and the document's paint order already say
exactly which region covers each point, so nothing needs nesting. It
was needed only for DXF, which has neither. The heightmap produced is
consumed by surface code already ported in phase 7.

## Goal

A hobbyist with a layered depth map in SVG adds it the way any model
is added. DreamCarve reads its filled regions, groups them into
**height regions** (one per layer), lists them in stacking order with
an evenly spaced depth each, and shows the relief in 3D. The user
edits a depth, leaves out the page background, and adds the model.
From then on it is a heightmap: placed, linked to its file, cut by
Surface Rough and Surface Finish, simulated, checked for gouges,
exported. Its regions and depths stay editable in its Properties.

## Users and scenarios

- **Alex** has a lake chart as one SVG: eight filled layers. *Add
  model* reads it and the sheet lists eight regions by fill colour,
  bottom first, spaced 0 to 7 mm deep. Alex sets the deepest to 14 mm,
  presses *Space evenly*, unticks the land colour so the shore stands
  at the stock top, and adds it. A Surface Rough and a Surface Finish
  later, Simulate shows terraces.
- **Jo** has the same chart as eight files, one per layer. *Add model*
  with all eight selected, or `dreamcarve model add lake.dcv L*.svg`,
  reads them as one model, a region a file, in file-name order.
- **Sam** drops the SVG on the window. It opens as a drawing, as every
  dropped SVG does; the sheet's *Add as a model instead…* makes it a
  contour heightmap.
- **Kim** has the design only as EPS or DXF. *Add model* refuses it by
  name and says to save it as SVG with a program Kim runs (187).

## Capabilities

### What a contour heightmap is

171. **A model from filled regions.** A **contour heightmap** is a
     model made from an SVG's closed, filled regions, grouped into
     **height regions** (172), each with one depth. The surface at a
     point is the depth of the **topmost** height region covering it:
     the one painted last (document order, as SVG paints), or for one
     file per region, the last file in the list. Where no included
     region covers a point the surface is at the **base** depth
     (default: the shallowest region's, so a left-out land colour
     stands at the top). The model's rectangle is the SVG's page;
     outside it the surface continues at its edge height, as a
     heightmap's does (132).

     In every other respect it is a heightmap: placed by 131 (Turn
     excepted), linked by 136–139, cut by 143–150, checked by 151–152,
     and in a two-sided project treated as a heightmap is (a flat
     underside, no edge line, no model tabs). Nothing in those
     capabilities changes.

172. **Height regions: how layers are told apart.** One rule, **Group
     by**, in the sheet and Properties, changeable at any time:

     | Group by | Each height region is |
     | --- | --- |
     | *Colour* | one distinct fill colour, after CSS classes, `style` and inheritance are resolved |
     | *Layer* | one top-level `<g>` (an Inkscape layer or any group), by its id or label |
     | *Path* | one `<path>`, `<rect>`, `<circle>`, `<ellipse>` or `<polygon>` |
     | *File* | one file (173) |

     The default is *File* for several files; for one file, *Colour*
     when it has more than one fill colour, else *Layer* when it has
     more than one group, else *Path*. Within a height region a point
     is covered when any of its paths covers it by that path's own
     fill rule. A shape with no fill (`fill="none"`) is not a region:
     it is listed in a note and left out.

173. **One file per region.** *Add model* takes several SVG files at
     once. They form one model, one region a file, in natural
     file-name order (`L2` before `L10`), which the user may reorder.
     They register by their pages' bottom-left corners. Pages that
     differ in size by more than 0.01 mm are a Problem
     (`contour_files_page_differs`), naming the files. Each file is a
     source (136): a change to any one offers Update.

174. **Depths.** The sheet lists the height regions in stacking order,
     bottom first. Each row: a swatch (the fill colour), its name (the
     colour's hex, the group name, the path id or the file name), how
     many loops and its area, **Include**, and **Depth**: how far below
     the stock top the region's surface is, in the project's units, as
     *White at* and *Black at* are for a picture. The default spaces
     the included regions evenly from **Deepest** (6 mm, or 1/4 in in
     an inch project, or half the stock's thickness if less) for the
     bottom region to 0 for the top one; *Space evenly* reapplies it,
     **Reverse** turns the order over (for a drawing painted shallowest
     first), and rows can be dragged into another order. A region left
     out is as if it were not drawn: what is beneath shows through.
     **Base** sets the depth where nothing covers. Top (131) reads back
     the shallowest depth, and setting it moves every depth by the
     same amount. Each change is one undo step.

175. **Steps, and slopes later.** Between regions the surface is
     **stepped**: each region a flat floor at its depth with a wall at
     its edge, true to the drawing. Smoothing (132, 0 to 50 cells)
     softens the walls. *Slopes* (each band a ramp from one contour to
     the next, never leaving the range of its two depths; a region
     with no contour inside it flat at its own depth) is an optional
     later slice (44); the slices before it do not depend on it.

176. **Cell size and accuracy.** A drawing has no pixels, so DreamCarve
     samples its regions onto a square grid of heights; **Cell** is
     that grid's spacing, 0.1 mm by default. It sets how closely a
     step's edge follows the drawn curve (within half a cell: 0.05 mm
     at the default) and how much memory and time the model takes: an
     A4 drawing at 0.1 mm is about 6.2 million cells (2,100 × 2,970)
     and an A3 one about 12.5 million, 25 MB at two bytes a cell. Most
     users never change it, so it is recommended as an advanced
     setting, shown folded under the sheet's other choices (open
     question 10).

     Cell runs from 0.02 to 2 mm and is made coarser when needed so
     that neither side exceeds 8192 cells (a picture heightmap's
     limit; the sheet then says the cell it used). A cell takes the
     depth at its centre, with no blending across an edge, so every
     floor is exactly its depth (to the stored 16-bit value, within
     1/65,535 of the model's depth range). Between cell centres the
     surface is blended as a heightmap's is (132), so a wall is a ramp
     one cell wide. The book says: *floors exact; edges within one
     cell; a cutter cannot follow a wall closer than its own radius
     anyway.* Changing any setting rebuilds the surface and
     recalculates the toolpaths, as any edit.

177. **Size and units.** The size comes from the SVG's `width` and
     `height` with their units and its `viewBox`, as the SVG import
     reads it today; a size in px or none is read at 96 per inch and
     the facts line says so. **Width** (Height locked to the drawing's
     proportions unless unlocked) scales the model, and **Fit to
     stock** scales it to the stock's inside, proportions kept. Depths
     are not scaled by the plan size.

178. **What is read, and what is refused.** Read: every closed shape
     with a fill, after transforms, `use` and CSS. Listed in a note and
     left out: text, images and unfilled shapes. Problems (each named,
     inline; the model is not added while an error stands):

     | Problem | Kind | When |
     | --- | --- | --- |
     | `contour_region_open` | error | a filled subpath whose ends are more than the join tolerance apart (the fill would close it with a straight line nobody drew); names the path and the gap |
     | `contour_no_regions` | error | nothing filled and closed is left, or every region is left out |
     | `contour_too_many_regions` | error | more than 256 height regions, more than 200,000 loops, or more vertices than an import may have (5,000,000) |
     | `contour_depth_out_of_stock` | error | S31 |
     | `contour_files_page_differs` | error | 173 |
     | `contour_depths_equal` | warning | two neighbouring included regions at the same depth: their edge will not show |
     | `contour_region_new` | warning | 179: a region an update added, at a depth DreamCarve chose |

     A path that crosses itself is read by its fill rule, which
     defines it exactly. A file the SVG reader refuses today is
     refused here with the same message: compressed, entities or an
     internal DTD subset, nesting or attribute counts over the limits
     (`xml_limits.rs`).

179. **Update from the file.** A contour heightmap's source is its file
     or files (136). Update (138) reads them again and keeps Group by,
     the order, Include, the depths, Base and Cell when the regions
     still **match**: the same keys (colour, group, path id or file) in
     the same stacking order. Geometry may change freely, and the
     update's line says *regions changed: 3 of 8*. When the keys
     differ, a key still present keeps its depth and Include; a new
     key is placed where the file puts it, given the depth of the
     region beneath it, and raised as `contour_region_new` until its
     depth is edited or confirmed; a key gone is listed. Automatic
     following (139) applies an update only when the keys match;
     otherwise it offers it.

180. **Part of the model flow.** A contour heightmap is not a separate
     import, mode or wizard: it is what the model entry points make of
     an SVG. *Add model* on the Design step, **File ▸ Add Model to
     Project…**, **New from model…** on the start screen, and
     `dreamcarve model add` take `.svg` beside meshes and pictures, one
     file or several. The sheet is the model sheet of 128, in place
     with no OK/Cancel form; for an SVG it shows the 3D preview and
     beside it the plan tinted by depth, Group by, the regions table of
     174, Deepest, Base, Smoothing, Width and Fit to stock, Cell under
     the advanced choices, and a facts line (size, regions, loops,
     cell, grid). Each Problem stands under the row or field it is
     about, and *Add* is disabled with the first error as its reason.
     Once added, the same controls are in the model's Properties under
     its Source, edited in place as a picture heightmap's settings are.

     **The entry point decides, never the file.** An SVG is also what
     the 2D import reads. The 2D entry points are unchanged and keep
     making shapes: **File ▸ Add Drawing to Project…**, **New from
     drawing…**, and `dreamcarve init` on an SVG. A dropped SVG is
     still a drawing, as before; its sheet gains *Add as a model
     instead…*, exactly as a dropped PNG's does (132). Nothing changes
     for an existing SVG import.

181. **On the command line.** `dreamcarve model add <project> <file>…`
     with `--group colour|layer|path|file`, `--deepest`, `--base`,
     `--depths d1,d2,…` (bottom first, included regions only),
     `--leave-out n,…` (1-based, in stacking order), `--reverse`,
     `--cell`, `--smoothing`, `--width`. `model list` prints the
     regions table with each key and depth. `model set <project>
     <model> --region <n> --depth <d>` (and `--include`, `--exclude`)
     edits one row. An error stops the command with its name and
     message, as validation does.

### Importer gaps closed on the way

Prerequisites found by reading the SVG reader, in
`crates/dc-import/src/`.

182. **SVG fills reach the importer.** usvg already resolves CSS
     classes, `style`, inheritance, transforms and `use`; the importer
     then drops every paint (`svg.rs`, `import_path`, reads the fill
     only to warn of a gradient) and the fill rule. A reading of the
     same tree for regions keeps, per path in document order (the paint
     order): its fill colour (none, or a solid colour; a gradient or
     pattern is read as its first stop's colour with the existing
     `PaintServerIgnored` warning), its fill rule, and its enclosing
     top-level group's id and label. The 2D import is unchanged.

183. **A plain DOCTYPE is read, and tested.** The pre-scan
     (`xml_limits.rs`) passes a DOCTYPE with no internal subset, and
     usvg parses with DTDs allowed, so an SVG opening with
     `<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "…svg11.dtd">` is
     read today; only the internal-subset case is under test (`svg.rs`,
     `inspect_root_scans_before_it_parses`). A test pins the plain
     line, with a `<style>` CDATA block and a comment beside it, for 2D
     import and for 171. No code change is expected.

184. Withdrawn (DXF, 2026-12-08).

185. Withdrawn (DXF, 2026-12-08).

186. Withdrawn (DXF, 2026-12-08).

187. **EPS and DXF are named, not read.** An `.eps`, `.ps` or `.dxf`
     file given to *Add model*, *New from model…* or `model add` is
     refused before it is read, with a message that says DreamCarve
     reads layered maps as SVG, that most such designs also ship as
     SVG, and that a free vector program the user runs can open the
     file and save it as plain SVG (the book names such programs and
     the steps). Nothing is run. A `.dxf` given to the 2D entry points
     is read as a drawing exactly as today.

## Not in this sub-phase

Decided 2026-12-08. The analysis is kept so either can be taken up
later.

- **DXF as a model.** Ordinary 2D DXF import is unaffected. Reading a
  DXF as a contour heightmap would need: the reader to read colour
  (groups 62 and 420, `BYLAYER` from the layer table, `BYBLOCK` from
  the insert), which it ignores today; a stacking order, since DXF has
  no fills or paint order (entity order in `ENTITIES` was the
  proposal; containment fails when every layer repeats the page
  rectangle); coverage by even–odd over each region's loops, with the
  loop checks ported from PureCutCNC's nesting classifier; duplicate
  handling by grouping key rather than by layer (`dxf/stitch.rs`,
  `dedupe`), with a Problem when two layers share an indexed colour
  and one loop lands in a region twice; refusal of 3D entities; and a
  test of large closed cubic `SPLINE`s (`dxf/spline.rs` already reads
  them). About one slice plus tests.
- **EPS.** PostScript is a programming language, so a reader is an
  interpreter: drawing programs call their own procedure sets, not the
  path operators, and reading those means executing them (with an
  operation budget and no file access) or hard-coding one product's
  names, which `AGENTS.md` rules out. A Rust interpreter crate
  (`stet`, Apache-2.0 OR MIT, young, unverified for paths with fills)
  could be weighed after 1.0, with an ADR, if users bring EPS-only
  designs.

## Out of scope

- PDF, AI or CDR.
- Layers laid out side by side in one file (open question 4).
- Colour pictures read by colour: a picture is still read by its
  brightness (132). A drawing's colours are read only as keys.
- A height per loop, or a gradient fill read as a slope.
- Writing a contour heightmap back out as vectors or as a picture.
- Cutting each layer from its own sheet as 2.5D parts (a Profile per
  region, which the 2D import already allows).
- Any change to the surface operations, the simulation, or G-code.

## Acceptance tests

Numbered from 208. Every drawing is generated by the test (the test
part, below), so every depth has a closed-form answer.

208. **SVG regions** (171, 172, 182, 183). The generated SVG, with a
     DOCTYPE line, fills by class in a `<style>` CDATA block, one path
     `evenodd` and one `nonzero`, a group transform: by Colour, the
     regions are the generator's, in its paint order, with its
     colours; by Layer and by Path, the groups and the paths. A
     `fill="none"` shape is in the note and not a region.
209. Withdrawn (DXF, 2026-12-08).
210. **One file per region** (173). The generator's per-region files
     make the same model as the single file, to the byte of its stored
     data; `L10` sorts after `L9`; a file with a different page raises
     `contour_files_page_differs` naming it.
211. **Heights** (171, 174, 176). At 10,000 random points more than one
     cell from any drawn edge, the height equals the closed-form depth
     within 1/65,535 of the depth range, for one file and per-file
     input; outside every region it is the base; outside the
     rectangle, the edge height; no point is outside the range of the
     two depths that meet nearest it.
212. **Defaults and the table** (174). Five regions get 0 to Deepest
     evenly, bottom deepest; Reverse turns them over; leaving one out
     shows the one beneath; Space evenly after an edit; Top moves all
     depths together; each is one undo step.
213. **Resolution** (176). A 300 mm drawing gets a 0.1 mm cell; a
     1200 mm one is coarsened to fit 8192 cells and says so; a step's
     wall lies within half a cell of the drawn line on every row.
214. **Slopes** (175, slice 44 only). Between two concentric circles
     the depth along a radius is linear within one cell; the inner
     pool is flat; no point leaves its two neighbours' range.
215. **Problems and refusals** (178, 187). Each Problem of 178 is
     raised by the smallest drawing that should raise it and by no
     fixture that should not; text, images and unfilled shapes go to
     the note; an open path, too many regions, a compressed SVG and an
     SVG with an internal subset are refused with the project
     unchanged; an EPS and a DXF given as a model are refused naming
     the route, nothing read past the name; the same DXF given to the
     2D import reads as before.
216. **Update** (179). The SVG regenerated with one curve moved keeps
     every depth and offers the update with *regions changed: 1 of
     5*; with a region added, it is placed by the file's order with
     `contour_region_new`; with one removed, it is listed; with *Update
     automatically* on, the first applies and the second waits.
217. **A contour heightmap cuts as a heightmap does** (171). The same
     surface stored as a 16-bit picture heightmap gives byte-equal
     Surface Rough and Surface Finish programs.
218. **Programs** (171, S23–S27, S31). The test part exports on all six
     post-processors; every program passes the safety pass; a depth
     below the stock bottom refuses export.
219. **The model flow and the CLI** (180, 181). Through the
     accessibility tree: an SVG chosen by *Add model* and by *New from
     model…* opens the model sheet with Group by, the table with
     Include, Depth, Reverse and Space evenly, Deepest, Base, Cell
     under the advanced choices, each Problem under its row, *Add*
     disabled with its reason; the added model's Properties show the
     same controls. The same SVG through *Add Drawing to Project…*,
     *New from drawing…* and a drop makes shapes as before, byte-equal
     to the project the last release makes. `model add`, `list` and
     `set` give the app's project file. Pictures of every state are in
     `docs/specs/phase-7/review/`.

## Safety requirements

S1–S30 apply unchanged: the model is a heightmap, so S23 (never below
the stock bottom or the floor), S24 (the cutter stays out of the
model), S25 (kept material), S26 (descents as plunges) and S27 (no
silent update) cover it as they cover a picture. New:

- **S31 A typed depth stays in the stock.** Each included region's
  depth and the base are typed by the user, unlike a mesh whose shape
  comes from its file. A depth above the stock top or below the stock
  bottom is an error (`contour_depth_out_of_stock`, naming the region
  and the depth) that stops export; it is never clamped. Clamping
  would cut two different depths as one terrace without a word, and a
  depth past the stock is almost always a typing slip or a unit
  mistake. Checked in validation and on the Export step, and on the
  written programs by the existing safety pass (acceptance 218).

The Safety chapter's 3D section gains one paragraph: a terraced relief
has vertical walls, which a ball nose leaves rounded by its radius and
a Surface Rough leaves stepped by its step-down.

## Test part

**A generated layered pond.** A drawing DreamCarve's own generator
writes, 200 × 140 mm: five nested closed curves, each
`r(θ) = Rₖ (1 + 0.15 cos 3θ)` about one centre, `Rₖ` from 65 to 15 mm,
plus one circular island 8 mm across inside the second band, and the
page rectangle. Written as SVG (curves as cubic Béziers within
0.001 mm of the formula) as stacked sheets (each layer the page
rectangle with the curve inside cut out, `evenodd`, deepest first) and
again as nested discs painted largest first; in one file and one file
per region; in millimetres and in inches. Depth at a point: the depth
of the innermost curve containing it, by the polar test
`|p − c| < r(θ)`, the island's ring excepted. Default depths 0 to
7.5 mm in 1.5 mm steps. The generator lives with the importer's test
support and `tools/`; no outside drawing is used.

Cut in MDF: Surface Rough with a 1/4 in end mill, Surface Finish
Parallel with a 1/8 in ball nose. Success: each terrace floor measures
within 0.2 mm of its depth; each wall stands within 0.5 mm of where it
is drawn; the island stands. A tester may carve a design of their own
at the bench; only the generated pond is in the repository, and no
purchased design is committed, pictured or named.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Layered pond (steps) | | | |
| Layered pond (slopes), if slice 44 is built | | | |

## Documentation deliverables

- Quick start: **Carve a layered map** (the generated pond, SVG to cut
  part, with the depth table).
- User guide, Models chapter: a section **Contour heightmaps** (which
  files work, Group by, the depth table, cell size and accuracy, one
  file per layer, updating, why the model entry points read SVG and
  the drawing entry points make shapes, and how to save an EPS or DXF
  as SVG).
- Updated: Importing (the dropped SVG's *Add as a model instead…*),
  Linked models, Safety, The project file, the CLI reference.
- `CONTEXT.md`: **Contour Heightmap** and **Height Region** (below);
  **Model** and **Heightmap** revised to name the new kind.

Proposed entries:

> **Contour Heightmap**: A heightmap made from an SVG's closed, filled
> regions, grouped into height regions, each at one depth below the
> stock top; the surface at a point is the depth of the topmost region
> over it, the base where none is. Sampled on a square grid of a set
> cell. Added and linked like any model.
> _Avoid_: Layered relief, vector heightmap, layer (a DXF's, or the
> Viewport's display toggles), level (a Surface Rough's), band (an
> Inlay's)
>
> **Height Region**: One row of a contour heightmap's table: the
> regions that share a key (a fill colour, a group, a path, a file),
> their place in the stacking order, whether they are included, and
> their depth.
> _Avoid_: Layer, tier, step

## Exit criteria

- [ ] Acceptance tests 208–219 (209 is withdrawn; 214 only with slice
      44) green on macOS, then on all three platforms in CI.
- [ ] S31 has tests in validation and on written programs for all six
      post-processors.
- [ ] The layered pond cut and its row filled.
- [ ] The quick start and the section written, with screenshots.
- [ ] `CONTEXT.md` updated.
- [ ] The maintainer's review of the working build, with their own
      layered files tried at the bench (not in the repository).
- [ ] Tagged `v0.7.1`.

## Slices

Each test-first: the first commit adds the slice's acceptance tests,
failing.

| # | Slice | Depends on |
| --- | --- | --- |
| 37 | **Generated layered pond**: the SVG generator (one file and per-file, mm and inch), fixtures, closed-form depth oracle | — |
| 38 | **SVG regions**: paint, fill rule and group reaching the importer (182); the DOCTYPE test (183); regions in paint order, Group by | 37 |
| 39 | Withdrawn (DXF, 2026-12-08). | |
| 40 | **Rasterising to a heightmap**: cell, sampling at centres, base, the rectangle, storage in the project file, S31 in validation | 38 |
| 41 | **SVG in the model flow**: the model sheet and Properties for an SVG, the regions table, Problems inline, *Add as a model instead…* on a dropped SVG, `model add/list/set` | 40 |
| 42 | **One file per region and Update**: several sources, match by key, `contour_region_new`, following | 41 |
| 43 | **EPS and DXF named** (187) | — |
| 44 | **Slopes** (175), optional, after `v0.7.1` if not by then | 40 |
| 45 | **Release `v0.7.1`**: the pond cut, the book, review pictures, exit audit | 37–43 |

## Open questions

Decided by the maintainer on 2026-12-08, except 10.

| # | Question | Decided |
| --- | --- | --- |
| 1 | **EPS**: read it? | No EPS reader. An `.eps` given as a model is refused by name, with the route to SVG (187). See "Not in this sub-phase". |
| 2 | **DXF**: read layered maps from DXF? | Not for now: this sub-phase reads SVG only, and a `.dxf` given as a model is refused by name (187). Ordinary 2D DXF import is unchanged. See "Not in this sub-phase". |
| 3 | Steps or slopes by default, and are Slopes built? | Steps by default; Slopes an optional later slice (44). |
| 4 | Layers laid out side by side in one file: supported? | No. |
| 5 | A depth past the stock (S31): error or clamp? | An error that stops export, never clamped. |
| 6 | Two layers sharing a DXF colour. | Withdrawn (DXF, 2026-12-08). |
| 7 | **Release.** | A point release after `v0.7.0`: `v0.7.1`. Not part of `v0.7.0`'s exit. |
| 8 | **The term**, and how it is reached. | **Contour Heightmap** and **Height Region**. It is part of the existing model flow, not a separate import or wizard: the model entry points make one from an SVG, its settings live in the model's Properties, and the 2D entry points keep making shapes (180). |
| 9 | Default **Base**. | The shallowest region's depth. |
| 10 | Default **Cell**, and is it shown? | **Open.** What it is for is in 176. Options: 0.05, 0.1 or 0.2 mm. Recommended: **0.1 mm** (edges within 0.05 mm, finer than any cutter follows; an A3 drawing about 12.5 million cells, well inside the 8192-per-side limit), shown as an **advanced** setting folded under the sheet's other choices and in Properties, since most users never change it. |
