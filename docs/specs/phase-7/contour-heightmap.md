# Phase 7 addendum: Contour heightmaps — Functional Spec

**Status:** draft for the maintainer's review, 2026-12-08; not accepted.
Written that day at their request ("Can we please add support for svg,
eps and dxf to the model import? I have these files that were
specifically developed for heightmaps but cannot use in the current
version").
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27) and `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30). Numbering continues from there: capabilities from
171, acceptance tests from 208, safety rules from S31.
**Decision records:** ADR-0003 (3D is heightfields only) is kept: a
contour heightmap is a heightmap, one height over each point of the
plan, and adds nothing the ADR does not already allow. ADR-0001
(Y-up, millimetres) is kept: the SVG reader flips Y as it does today;
DXF is Y-up already.
**Delivered as:** sub-phase 7.8, on the phase 7 branch, if the
maintainer takes it into `v0.7.0` (open question 7).

## Where this comes from

A phase 7 model is a mesh (STL, OBJ, 3MF) or a heightmap read from a
grayscale picture (PNG, JPEG, TIFF; capability 132). A common kind of
design for carved maps is neither: a **layered depth map**, drawn in a
vector program as stacked filled regions, one per depth band, with the
deepest painted first and each shallower one painted over it. Such
designs ship as SVG, DXF and EPS, in three arrangements: all layers in
one file; the layers laid out side by side in one file (for cutting
each from its own sheet); and one file per layer, every file the same
page so they register. The maintainer has such a set and wants to
carve it as a relief with Surface Rough and Surface Finish.

What such files are, read as published formats (`AGENTS.md`,
"File-format interoperability"):

- **SVG.** One group holding a page-sized rectangle and one path per
  layer, each path's fill given by a CSS class in a `<style>` block,
  `fill-rule: evenodd`, no strokes, a `width` and `height` in mm with a
  `viewBox`, and a plain `<!DOCTYPE svg PUBLIC …>` line. Each layer's
  path is the page rectangle with the deeper water cut out of it as
  holes, so painting them in order leaves each point the colour of
  the shallowest sheet that covers it.
- **DXF.** One `SPLINE` per closed loop (cubic, closed, clamped knots,
  no weights), all on one layer, told apart only by their indexed
  colour (group 62; no true colour, no `HATCH`, no fill). Each
  layer's loops include its own copy of the page rectangle. The
  exporter maps fills to the 255-entry indexed palette, so two close
  fills can land on one index and two layers then share a colour.
- **EPS.** A DOS-binary EPS (a 30-byte header, the PostScript, and a
  TIFF preview larger than the PostScript), Language Level 2, whose
  drawing operators are short names defined in the application's own
  procedure set at the top of the file.

PureCutCNC has no model from vectors and no EPS reader. What it does
have that applies: its SVG reader resolves each element's fill through
CSS inheritance and records whether a shape is filled
(`src/import/svg.ts`, `hasFill`), and its import classifier nests
closed profiles by strict smallest-container parentage and reports
touching, crossing and duplicate loops as ambiguous
(`src/import/classifier.ts`, `buildNestingTree`). The loop checks of
173 port that nesting; the rest is designed here. The heightmap it
produces is consumed by surface code already ported in phase 7.

## Goal

A hobbyist with a layered depth map in SVG or DXF adds it as a
**model**. DreamCarve reads its filled regions, groups them into
**height regions** (one per layer), lists them in stacking order with
an evenly spaced depth each, and shows the relief in 3D before
anything changes. The user edits a depth, leaves out the page
background, chooses steps or slopes, and adds the model. From then on
it is a heightmap: placed, linked to its file, cut by Surface Rough
and Surface Finish, simulated, checked for gouges, exported.

## Users and scenarios

- **Alex** has a lake chart as one SVG: eight filled layers. *Add
  model* reads it and the sheet lists eight regions by their fill
  colour, darkest first, spaced 0 to 7 mm deep. Alex sets the deepest
  to 14 mm, presses *Space evenly*, unticks the land colour so the
  shore stands at the stock top, and adds it. A Surface Rough and a
  Surface Finish later, Simulate shows terraces.
- **Alex, again,** wants a smooth bed instead: *Between regions:
  Slopes* turns each band into a ramp from one contour to the next.
- **Jo** has the same chart as eight files, one per layer. *Add model*
  with all eight selected, or `dreamcarve model add lake.dcv L*.svg`,
  reads them as one model, a region a file, in file-name order.
- **Sam** has only the DXF. The sheet groups by colour and marks two
  rows: *two layers seem to share one colour (the same loop is in this
  region twice)*. Sam uses the SVG of the same design instead.
- **Kim** has only the EPS. DreamCarve says it reads SVG and DXF
  layered maps, not EPS, and how to convert one with a free program
  (open question 1).

## Capabilities

### What a contour heightmap is

171. **A model from filled regions.** A **contour heightmap** is a
     model made from a drawing's closed, filled regions. The regions
     are grouped into **height regions** (172), each with one depth.
     The model's surface at a point is the depth of the **topmost**
     height region that covers it: for SVG, the one painted last
     (document order, as SVG paints); for DXF, which has neither fills
     nor a paint order, the one whose first entity comes last in the
     `ENTITIES` section (the order the exporting program wrote, which
     is its paint order; open question 2); for one file per region,
     the last file in the list. Where no included region covers a
     point the surface is at the **base** depth (default: the
     shallowest region's depth, so a left-out land colour stands at
     the top). The model's rectangle is the SVG's page, or for DXF the
     bounds of every region read; outside it the surface continues at
     its edge height, as a heightmap's does (132).

     In every other respect it is a heightmap: placed by 131 (Turn
     excepted), linked by 136–139, cut by 143–150, checked by 151–152,
     and in a two-sided project treated as a heightmap is (a flat
     underside, no edge line, no model tabs). Nothing in those
     capabilities changes.

172. **Height regions: how layers are told apart.** One rule, **Group
     by**, shown in the sheet and Properties and changeable at any
     time:

     | Group by | SVG | DXF |
     | --- | --- | --- |
     | *Colour* | each distinct fill colour, after CSS classes, `style` and inheritance are resolved | each distinct colour: true colour (420) if present, else the index (62), `BYLAYER` taken from the layer table, `BYBLOCK` from the insert |
     | *Layer* | each top-level `<g>` (an Inkscape layer or any group), by its id or label | each DXF layer |
     | *Path* | each `<path>`, `<rect>`, `<circle>`, `<ellipse>` or `<polygon>` | each entity |
     | *File* | one region a file (173) | one region a file |

     The default is *File* for several files; for one file, *Colour*
     when it has more than one fill colour, else *Layer* when it has
     more than one layer or group, else *Path*. Within a height region
     a point is covered by the SVG fill rule of the path it comes
     from; in DXF, which has none, by even–odd over the region's
     loops, so a loop inside a loop is a hole and a loop inside that
     an island. A `HATCH` is a filled region with its own loops (its
     pattern is not read). An SVG shape with no fill (`fill="none"`)
     is not a region: it is listed in a note and left out.

173. **One file per region.** *Add model* takes several SVG or DXF
     files at once (all one format). They form one model, one region a
     file, in natural file-name order (`L2` before `L10`), which the
     user may reorder. They register by their own coordinates: SVG
     pages by their bottom-left corner, DXF by its origin. Files whose
     SVG pages differ in size beyond 0.01 mm are a Problem
     (`contour_files_page_differs`), naming them. Each file is a
     source (136): a change to any one offers Update.

174. **Depths.** The sheet lists the height regions in stacking order,
     bottom first. Each row: a swatch (the fill colour, or the DXF
     colour), its name (the colour's hex or index, the layer or group
     name, the path id, or the file name), how many loops and its area,
     **Include**, and **Depth**: how far below the stock top the
     region's surface is, in the project's units, as *White at* and
     *Black at* are for a picture. The default spaces the included
     regions evenly from **Deepest** (6 mm, or 1/4 in in an inch
     project, or half the stock's thickness if less) for the bottom
     region to 0 for the top one; *Space evenly* reapplies it after
     edits, **Reverse** turns the order over (for a drawing painted
     shallowest first), and rows can be dragged into another order.
     A region left out is as if it were not drawn: what is beneath it
     shows through. **Base** sets the depth where nothing covers.
     Properties keep every one of these editable after the model is
     added; Top (131) reads back the shallowest depth, and setting it
     moves every depth by the same amount. Each change is one undo
     step.

175. **Steps or slopes.** **Between regions**: *Steps* (the default)
     gives each region a flat floor at its depth and a wall at its
     edge, true to the drawing. Smoothing (132, 0 to 50 cells, on the
     model's own grid) softens the walls. *Slopes* sets each point of
     a region between its own depth at its outer edge and the next
     region's depth at the next contour inside it, in proportion to
     the distances to the two (the region's surface becomes a ramp
     from one contour line to the next); a region with no contour
     inside it (the deepest pool, an island's top) is flat at its own
     depth. Slopes never leave the range between the two neighbouring
     depths. Open question 3 is whether *Slopes* is built in 7.8.

176. **Resolution and accuracy.** The regions are sampled on a square
     grid of **Cell** size, 0.1 mm by default, from 0.02 to 2 mm, made
     coarser when needed so that neither side exceeds 8192 cells (a
     heightmap picture's limit; the sheet then says the cell it used).
     A cell takes the depth at its centre: no blending across an edge,
     so every terrace's floor is exactly its depth (to the stored
     16-bit value, within 1/65,535 of the model's depth range). The
     surface between cell centres is blended as a heightmap's is
     (132), so a wall between two terraces is a ramp one cell wide,
     placed within half a cell of the drawn line. The book states it
     as: *floors exact; edges within one cell; a cutter cannot follow
     a wall closer than its own radius anyway.* Changing Cell, Depth,
     Base, Group by, Include or Between regions rebuilds the surface
     and recalculates the toolpaths, as any edit.

177. **Size and units.** An SVG's size comes from its `width` and
     `height` with their units and its `viewBox`, as the SVG import
     reads it today; a size in px or none is read at 96 per inch and
     the facts line says so. A DXF's comes from `$INSUNITS`; without
     it the unit dropdown is outlined until chosen, as for a 2D DXF
     import and an STL. **Width** (with Height locked to the
     drawing's proportions unless unlocked) scales the model, and
     **Fit to stock** scales it to the stock's inside with the
     proportions kept. Depths are not scaled by the plan size.

178. **What is read, and what is refused.** Read: every closed SVG
     shape with a fill, after transforms, `use` and CSS; DXF `LINE`,
     `ARC`, `CIRCLE`, `ELLIPSE`, `LWPOLYLINE`, `POLYLINE` (2D),
     `SPLINE` and `HATCH` in the XY plane, joined into loops as a 2D
     DXF import joins them. Listed in a note and left out: text, images
     and unfilled shapes in an SVG; dimensions, text and points in a
     DXF. Problems (each named, inline, and the model is not added
     while an error stands):

     | Problem | Kind | When |
     | --- | --- | --- |
     | `contour_region_open` | error | a filled SVG subpath whose ends are more than the join tolerance apart (SVG's fill would close it with a straight line nobody drew), or a DXF chain that does not close; names the path or entity and the gap |
     | `contour_loop_crosses` | error | a DXF loop crosses itself, or two loops of one height region cross, by more than the join tolerance (even–odd over crossing loops is rarely what was drawn). An SVG path that crosses itself is read by its fill rule, which defines it exactly |
     | `contour_region_repeats_loop` | error | the same loop (within 0.01 mm) twice in one DXF height region: even–odd would cancel it, and it is the mark of two layers sharing a colour. Says so, and suggests *Layer* or *Path*, or the SVG of the same design |
     | `contour_no_regions` | error | nothing filled and closed is left, or every region is left out |
     | `contour_too_many_regions` | error | more than 256 height regions, more than 200,000 loops, or more vertices than an import may have (5,000,000) |
     | `contour_3d_entity` | error | a DXF entity off the XY plane, or a 3D one (`3DFACE`, `MESH`, a polyface `POLYLINE`, a `SPLINE` with Z): a contour heightmap is drawn flat |
     | `contour_depth_out_of_stock` | error | S31 |
     | `contour_files_page_differs` | error | 173 |
     | `contour_depths_equal` | warning | two neighbouring included regions at the same depth: their edge will not show |
     | `contour_region_new` | warning | 179: a region an update added, at a depth DreamCarve chose |

     A file the existing readers refuse is refused here with the same
     message: a compressed SVG, entities or document type rules, a
     nesting or attribute count over the limits, a DXF over its join
     budget (`xml_limits.rs`, `dxf/stitch.rs`).

179. **Update from the file.** A contour heightmap's source is its file
     or files (136). Update (138) reads them again and keeps Group by,
     the order, Include, the depths, Base, Cell and Between regions
     when the regions still **match**: the same grouping keys (the
     colour, layer or group name, path id, or file) in the same
     stacking order. Geometry may change freely; that is the point of
     the update, and its line says *regions changed: 3 of 8*. When the
     keys differ, a key still present keeps its depth and Include; a
     new key is placed in the order where the file puts it, given the
     depth of the region beneath it, and raised as
     `contour_region_new` until its depth is edited or confirmed; a key
     gone is listed in the update line. Automatic following (139)
     applies an update only when the keys match; otherwise it offers
     it.

180. **The window.** *Add model* (the Design step, File ▸ Add Model to
     Project…, `dreamcarve model add`) takes `.svg` and `.dxf` as well,
     one file or several. A dropped SVG or DXF is still a drawing, as
     before; its sheet gains *Add as a model instead…*, as a dropped
     picture's has (132). The model sheet, in place as it is today
     with no OK/Cancel form, shows for a contour heightmap: the 3D
     preview, turning, and beside it the plan tinted by depth; **Group
     by**; the regions table of 174 with its swatches, Include, Depth
     fields, drag handles, *Reverse* and *Space evenly*; **Deepest**,
     **Base**; **Between regions**; **Cell**; **Smoothing**; Width,
     Height and the lock, *Fit to stock*; units where the DXF needs
     them; a facts line (size, regions, loops, cell, grid). Each
     Problem stands under the row or field it is about, in the error or
     warning colour, and *Add* is disabled with the first error as its
     reason. Properties show the same controls after the model is
     added, under the model's Source.

181. **On the command line.** `dreamcarve model add <project> <file>…`
     with `--group colour|layer|path|file`, `--deepest`, `--base`,
     `--depths d1,d2,…` (bottom first, included regions only),
     `--leave-out n,…` (1-based, in stacking order), `--reverse`,
     `--between steps|slopes`, `--cell`, `--smoothing`, `--width`,
     `--units`. `model list` prints the regions table with each key and
     depth. `model set <project> <model> --region <n> --depth <d>`
     (and `--include`, `--exclude`) edits one row. A Problem that is
     an error stops the command with its name and message, as
     validation does.

### Importer gaps closed on the way

These are prerequisites found by reading the readers, each its own
slice. All are in `crates/dc-import/src/`.

182. **SVG fills reach the importer.** usvg already resolves CSS
     classes, `style`, inheritance, transforms and `use`; the
     importer then drops every paint (`svg.rs`, `import_path`, reads
     the fill only to warn of a gradient) and the fill rule. A reading
     of the same tree for regions keeps, per path in document order:
     its fill colour (none, a solid colour; a gradient or pattern is
     read as its first stop's colour with the existing
     `PaintServerIgnored` warning), its fill rule, and its enclosing
     group's id and label. The 2D import is unchanged; the same
     information could later tell a filled island from an outline in a
     2D import, as PureCutCNC's classifier does, but that is not in
     this sub-phase.

183. **A plain DOCTYPE is read, and tested.** The pre-scan
     (`xml_limits.rs`) passes a DOCTYPE with no internal subset (it
     ends at its first `>` outside a quoted literal), and usvg parses
     with DTDs allowed, so an SVG that opens with
     `<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "…svg11.dtd">` is
     read today; only the internal-subset case is under test
     (`svg.rs`, `inspect_root_scans_before_it_parses`). A test pins it,
     with a `<style>` CDATA block and a comment beside it, for 2D
     import and for 171. No code change is expected.

184. **DXF colours.** The DXF reader reads no colour: group 62 and 420
     are framed by the group reader but never looked at, and no
     layer's colour is kept. It reads them, per entity: true colour
     (420) first, else the index (62), with 256 (`BYLAYER`) from the
     `LAYER` table's 62 and 0 (`BYBLOCK`) from the inserting entity.
     The 2D import's layer list may show a layer's colour; nothing else
     changes for it.

185. **DXF duplicates by colour.** The reader drops a shape that
     repeats another on the same layer (`dxf/stitch.rs`, `dedupe`,
     before the stitch). For a contour heightmap the key is the
     grouping key: two equal loops in different height regions are
     both kept (every layer of the designs above carries the page
     rectangle), and two in one region are `contour_region_repeats_loop`.
     The 2D import keeps its rule.

186. **DXF `SPLINE`: already read; tested for this.** The reader reads
     `SPLINE` as a rational B-spline of degree 1 to 11 (`dxf/spline.rs`),
     takes the closed flag (70, bit 1), and fits it with arcs within the
     tolerance; the domain runs from knot *p* to knot *n*+1, so clamped
     and unclamped knot vectors both evaluate. A test adds a closed
     cubic spline of several thousand control points, clamped and
     periodic, and checks that it closes within 0.001 mm and stays
     within the tolerance of the exact curve. Version is not a gate:
     the reader takes R12 to R2018 files alike, ASCII and binary.

187. **EPS is named, not read** (if open question 1 is answered (a)).
     An `.eps` or `.ps` file given to *Add model*, dropped, or passed
     to `model add` or `import` is refused before it is read, with a
     message that says DreamCarve reads layered maps as SVG or DXF,
     that most such designs also ship in those, and that a free vector
     program the user runs can open an EPS and save it as plain SVG
     (the book names such programs and the steps). Nothing is run.

## Out of scope

- Reading EPS or PostScript (open question 1), PDF, AI or CDR.
- The arrangement with the layers laid out side by side in one file
  (open question 4).
- Colour pictures read by colour: a picture is still read by its
  brightness (132). A drawing's colours are read only as keys.
- A height per loop, or a gradient fill read as a slope.
- Writing a contour heightmap back out as vectors or as a picture.
- Cutting each layer from its own sheet as 2.5D parts (that is a
  Profile per region, which the 2D import already allows).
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
209. **DXF regions** (172, 184, 185, 186). The generated DXF as
     `SPLINE`s, as `LWPOLYLINE`s with bulges, and as `HATCH`es, each
     with colours by index, by true colour and `BYLAYER`: the same
     regions, order and keys as the SVG. Two height regions holding
     the same rectangle keep both. Two layers given one colour raise
     `contour_region_repeats_loop` on that region, and *Layer* clears
     it.
210. **One file per region** (173). The generator's per-region files
     make the same model as the single file, to the byte of its
     stored data; `L10` sorts after `L9`; a file with a different
     page raises `contour_files_page_differs` naming it.
211. **Heights** (171, 174, 176). At 10,000 random points more than one
     cell from any drawn edge, the model's height equals the
     closed-form depth within 1/65,535 of the depth range, for SVG,
     DXF and per-file input; outside every region it is the base;
     outside the rectangle, the edge height; no point is outside the
     range of the two depths that meet nearest it.
212. **Defaults and the table** (174). Five regions get 0 to Deepest
     evenly, bottom deepest; Reverse turns them over; leaving one out
     shows the one beneath; Space evenly after an edit; Top moves all
     depths together; each is one undo step.
213. **Resolution** (176). A 300 mm drawing gets a 0.1 mm cell; a
     1200 mm one is coarsened to fit 8192 cells and says so; a step's
     wall lies within half a cell of the drawn line on every row.
214. **Slopes** (175, if built). Between two concentric circles the
     depth along a radius is linear within one cell; the inner pool is
     flat; no point leaves its two neighbours' range.
215. **Problems and refusals** (178, 187). Each Problem of 178 is
     raised by the smallest drawing that should raise it and by no
     fixture that should not; text, images, unfilled shapes go to the
     note; a 3D DXF entity, an open path, crossing DXF loops, too many
     regions, a compressed SVG and an SVG with an internal subset are
     refused with the project unchanged; an EPS is refused naming the
     route, nothing read past its first bytes.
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
219. **The window and the CLI** (180, 181). Through the accessibility
     tree: Group by, the table with Include, Depth, Reverse and Space
     evenly, Deepest, Base, Between regions, Cell, each Problem under
     its row, *Add* disabled with its reason. `model add`, `list` and
     `set` give the app's project file. Pictures of every state are in
     `docs/specs/phase-7/review/`.

## Safety requirements

S1–S30 apply unchanged: the model is a heightmap, so S23 (never below
the stock bottom or the floor), S24 (the cutter stays out of the
model), S25 (kept material), S26 (descents as plunges) and S27 (no
silent update) cover it as they cover a picture. New:

- **S31 A typed depth stays in the stock.** Each included region's
  depth and the base are typed by the user, region by region, unlike
  a mesh whose shape comes from its file. A depth above the stock top
  or below the stock bottom is an error (`contour_depth_out_of_stock`,
  naming the region and the depth) that stops export; it is never
  clamped. Clamping would cut two different depths as one terrace
  without a word, and a depth past the stock is almost always a
  typing slip or a unit mistake (inches typed into a millimetre
  project). Checked in validation and on the Export step, and on the
  written programs by the existing safety pass (acceptance 218).

The Safety chapter's 3D section gains one paragraph: a terraced
relief has vertical walls, which a ball nose leaves rounded by its
radius and a Surface Rough leaves stepped by its step-down.

## Test part

**A generated layered pond.** A drawing DreamCarve's own generator
writes, 200 × 140 mm: five nested closed curves, each
`r(θ) = Rₖ (1 + 0.15 cos 3θ)` about one centre, `Rₖ` from 65 to 15 mm,
plus one circular island 8 mm across inside the second band, and the
page rectangle. Written as stacked sheets (each layer the page
rectangle with the curve inside cut out, `evenodd`, deepest first,
as the designs above are), and again as nested discs painted largest
first. Each in SVG (curves as cubic Béziers within 0.001 mm of the
formula) and DXF (closed cubic `SPLINE`s, and `LWPOLYLINE`s), in one
file and one file per region, in millimetres and in inches. Depth at
a point: the depth of the innermost curve containing it, by the
polar test `|p − c| < r(θ)`, the island's ring excepted. Default
depths 0 to 7.5 mm in 1.5 mm steps. The generator lives with the
importer's test support and `tools/`; no outside drawing is used.

Cut in MDF: Surface Rough with a 1/4 in end mill, Surface Finish
Parallel with a 1/8 in ball nose. Success: each terrace floor measures
within 0.2 mm of its depth; each wall stands within 0.5 mm of where it
is drawn; the island stands. A tester may carve a design of their own
at the bench; only the generated pond is in the repository, and no
purchased design is committed, pictured or named.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Layered pond (steps) | | | |
| Layered pond (slopes), if built | | | |

## Documentation deliverables

- Quick start: **Carve a layered map** (the generated pond, SVG to
  cut part, with the depth table).
- User guide, Models chapter: a section **Contour heightmaps** (what
  file works, Group by, the depth table, steps and slopes, cell and
  accuracy, one file per layer, updating, why EPS is not read and how
  to convert one, why a DXF may join two layers that share a colour).
- Updated: Importing (the SVG/DXF sheet's *Add as a model instead…*),
  Linked models, Safety, The project file, the CLI reference.
- `CONTEXT.md`: **Contour Heightmap** and **Height Region** (below);
  **Model** and **Heightmap** revised to name the new kind.

Proposed entries:

> **Contour Heightmap**: A heightmap made from a drawing's closed,
> filled regions (SVG or DXF), grouped into height regions, each at one
> depth below the stock top; the surface at a point is the depth of the
> topmost region over it, the base where none is. Sampled on a square
> grid of a set cell, with steps or slopes between regions. Linked to
> its file or files like any model.
> _Avoid_: Layered relief, vector heightmap, layer (a DXF's, or the
> Viewport's display toggles), level (a Surface Rough's), band (an
> Inlay's)
>
> **Height Region**: One row of a contour heightmap's table: the
> regions that share a key (a fill colour, a layer or group, a path, a
> file), their place in the stacking order, whether they are included,
> and their depth.
> _Avoid_: Layer, tier, step

## Exit criteria

- [ ] Acceptance tests 208–219 green on macOS, then on all three
      platforms in CI.
- [ ] S31 has tests in validation and on written programs for all six
      post-processors.
- [ ] The layered pond cut and its row filled.
- [ ] The quick start and the section written, with screenshots.
- [ ] `CONTEXT.md` updated.
- [ ] The maintainer's review of the working build, with their own
      layered files tried at the bench (not in the repository).

## Slices

Each test-first: the first commit adds the slice's acceptance tests,
failing.

| # | Slice | Depends on |
| --- | --- | --- |
| 37 | **Generated layered pond**: the generator (SVG, DXF, per-file, mm and inch), fixtures, closed-form depth oracle | — |
| 38 | **SVG regions**: paint, fill rule and group reaching the importer (182); the DOCTYPE test (183); regions in paint order, Group by for SVG | 37 |
| 39 | **DXF regions**: colours (184), duplicates by key (185), the spline test (186), even–odd regions, order by entity, Group by for DXF, the loop checks ported from PureCutCNC's nesting | 37 |
| 40 | **Rasterising to a heightmap**: cell, sampling at centres, base, the rectangle, storage in the project file, S31 in validation | 38 |
| 41 | **Add model for SVG and DXF**: the sheet, the regions table, Problems inline, *Add as a model instead…*, `model add/list/set` | 39, 40 |
| 42 | **One file per region and Update**: several sources, match by key, `contour_region_new`, following | 41 |
| 43 | **EPS named** (187), if open question 1 is (a) | — |
| 44 | **Slopes** (175), if open question 3 says so | 40 |
| 45 | **Release of 7.8**: the pond cut, the book, review pictures, exit audit | all |

## Open questions

For the maintainer to decide. Each row has the options and a
recommendation.

| # | Question | Options | Recommended |
| --- | --- | --- | --- |
| 1 | **EPS.** PostScript is a programming language: an EPS reader is an interpreter. | **(a) No EPS.** Such designs almost always also ship as SVG and DXF (the set that prompted this does). The user converts any other with a free vector program they run themselves (open the EPS, save as plain SVG); such programs are often GPL and use a GPL or AGPL PostScript interpreter to open EPS, which is fine for the user to run and never bundled, linked or called by DreamCarve. Cost: slice 43, a message and a book section. **(b) A restricted reader** for the path subset (`moveto`, `lineto`, `curveto`, `closepath`, `fill`, `eofill`, `setrgbcolor`, `setcmykcolor`, `gsave`/`grestore`, `concat`). The 30-byte DOS header (Adobe's EPSF 3.0) and the preview are easy to skip. But drawing programs do not emit those operators directly: they define short names in their own procedure set and call those, and the file seen uses its procset's names throughout. Reading them means either executing the procset (an interpreter after all: `def`, `bind`, dictionaries, `ifelse`, `repeat`, string and array operators) or hard-coding one product's names, which is inferring a proprietary program's output and against `AGENTS.md`. Untrusted programs can loop for ever and name file operators, so it needs an operation budget and no file access. Cost: several slices and a fixture per exporter, for one format. **(c) A crate.** A search found one PostScript interpreter in Rust, `stet` (0.8.x, Level 3, pure Rust, renders to raster, PDF or a display list; Apache-2.0 OR MIT, with a vendored BSD-3 graphics library, all allowed by the dependency policy). Not verified: whether its display list gives paths with fill colours, its dependency count, whether file operators can be turned off, a budget for runaway programs, its maintenance (a young 0.x project, apparently one author). | **(a)** for 7.8. It costs almost nothing, closes no door, and the formats that carry the same drawing are read exactly. Revisit (c) after 1.0, with an ADR (a second job for a large dependency), if users bring EPS-only designs. |
| 2 | **Stacking order and default depths for DXF**, which has no fills and no paint order. | (a) Entity order in `ENTITIES`, first is bottom. (b) Containment depth: a loop inside *k* others is level *k*. (c) The colour or layer table's order. | **(a)**, with Reverse and drag. Exporters write paint order, which in the design looked at matches its SVG; (b) fails for stacked sheets, where every layer contains the page rectangle; (c) is arbitrary. Depths spaced evenly, bottom deepest. |
| 3 | **Steps or slopes by default, and are Slopes built?** | (a) Steps only. (b) Steps default, Slopes an option (slice 44). (c) Slopes default. | **(b).** Steps are what the drawing says and need nothing new. Slopes are what many people want for a lake bed, and Smoothing at its 50-cell limit (5 mm at a 0.1 mm cell) cannot ramp a 10 mm band. Cost: one slice, two distance transforms a region on the grid, well under a second for eight regions at the grid limit. It is a guess between contours, so not the default; the slice can be dropped without touching the rest. |
| 4 | **Layers laid out side by side in one file**: supported? | (a) No. (b) The user marks each region's place and registers them by two points each. | **(a).** That arrangement is for cutting each layer from its own sheet; the same design ships all-in-one and one file per layer, which are read. Registering by hand is error-prone and new UI for one arrangement. |
| 5 | A depth past the stock (S31): error or clamp? | (a) Error, export refuses. (b) Warning and clamp, as a mesh is (131). | **(a).** Each depth is typed; clamping merges terraces silently. |
| 6 | Two layers sharing a DXF colour: detect only, or split? | (a) `contour_region_repeats_loop` and advice. (b) Also split the region where the repeated outer loop recurs in entity order. | **(a)** in 7.8; (b) only if a DXF-only design needs it. The SVG of the same design is exact. |
| 7 | **Release.** | (a) In `v0.7.0`, as sub-phase 7.8. (b) `v0.7.1` or phase 8, after `v0.7.0`. | **(b)**, if 7.7's test cuts and review are near: this is a new import path, and nothing in 7.1–7.7 depends on it. **(a)** if the maintainer wants the layered maps carved in the same release; it is about 8 slices. The maintainer's call. |
| 8 | **The term** for `CONTEXT.md`. | Contour Heightmap / Layered Heightmap / Vector Heightmap; for a row: Height Region / Layer / Tier. | **Contour Heightmap** and **Height Region**: "layer" already means a DXF's layer and the Viewport's display toggles, "level" a Surface Rough's, "band" an Inlay's, and "tier" is a type in `dc-job`. The book may say *layered map* for the kind of file. |
| 9 | Default **Base** (where no included region covers). | (a) The shallowest region's depth. (b) The deepest's. (c) The stock top. | **(a)**: leaving out the land colour or the page background then leaves land at the top, which is what such maps mean. |
| 10 | Default **Cell**. | 0.05, 0.1 or 0.2 mm. | **0.1 mm**: finer than any ball nose's reach, 3,000 cells across a 300 mm map, well inside 8192. |
