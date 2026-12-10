# Phase 7 addendum: Contour heightmaps — Functional Spec

**Status:** accepted 2026-12-10, every open question decided by the
maintainer. Amended twice on 2026-12-10 with the maintainer's
reviews: up or down, even spacing, heights from the vectors; then the
band margin and clearing the rest. Written 2026-12-08 at their
request; their review that day took SVG only, agreed the name, and
made it part of the existing model flow (180).
**Augments:** `functional.md` (capabilities 128–154, acceptance
159–194, S23–S27) and `two-sided.md` (capabilities 155–170, acceptance
195–207, S28–S30). Numbering continues from there: capabilities from
171, acceptance tests from 208, safety rules from S31. Items dropped
keep their numbers, marked withdrawn.
**Decision records:** ADR-0003 (3D is heightfields only) is kept: a
contour heightmap is a heightmap, one height over each point of the
plan ("ADR-0003", below). ADR-0001 (Y-up, millimetres) is kept: the
SVG reader flips Y as it does today.
**Delivered as:** sub-phase 7.8, released as `v0.7.1` after `v0.7.0`
(open question 7). It is not part of `v0.7.0`'s exit.

## Where this comes from

A phase 7 model is a mesh (STL, OBJ, 3MF) or a heightmap read from a
grayscale picture (132). A common kind of design for carved maps is
neither: a **layered map**, drawn in a vector program as stacked
filled regions, one per height band. It may be a lake, each band
deeper than the one round it, or a mountain, each band higher. Such
designs come either with all layers in one file or as one file per
layer, every file the same page so they register (a third arrangement,
layers side by side for cutting each from its own sheet, is not read;
open question 4).

As SVG such a file is typically one group holding one filled path per
layer, fills given by CSS classes in a `<style>` block, `fill-rule:
evenodd`, no strokes, `width` and `height` in mm with a `viewBox`, and
a plain `<!DOCTYPE svg PUBLIC …>` line. Two drawing habits are common,
and the same lake may be drawn either way:

- **Stacked sheets.** Each layer is the page rectangle with a hole
  where the next band begins, painted from the lowest band up, so each
  sheet laid on stands higher, like paper cut-outs.
- **Nested shapes.** Each layer is a closed shape inside the last,
  painted from the largest in. For a mountain each shape is higher than
  the one under it; for a lake, deeper.

Painting order says which region covers each point. Whether a region
painted on top is higher or deeper is not in the file, so it is a
setting (174).

PureCutCNC has no model from vectors. Its SVG reader resolves each
element's fill through CSS inheritance (`src/import/svg.ts`,
`hasFill`), which 182 follows. Its nesting classifier
(`src/import/classifier.ts`, `buildNestingTree`) is **not** ported:
an SVG path's fill rule and the document's paint order already say
exactly which region covers each point, so nothing needs nesting. It
was needed only for DXF, which has neither.

### Why there is no picture (2026-12-10)

The draft of 2026-12-08 turned the drawing into a grid of heights, a
picture, so that it could be stored and read as a picture heightmap
is. The maintainer asked why. Reading the code answered it: nothing
needs a stored grid. Every reader of a heightmap asks for heights over
cells it chooses:

- The surface operations build their grids with `HeightGrid::from_fn`,
  asking each heightmap for the highest it reaches over a cell
  (`crates/dc-cam/src/surface/mod.rs:930` and `:937`, through
  `Picture::highest_over`, `heights.rs:142`). The fine grid a finish's
  cutter is dropped on is made the same way, tile by tile, in cells of
  0.04 mm or less, only where a cutter comes near (`refined.rs:74`,
  `FINE_CELL_MM`, and `:443`).
- The simulation's kept surface asks at each of its cells' middles
  (`crates/dc-job/src/model/view.rs:364`).
- The window draws a heightmap from heights it asks for at up to 512
  points a side (`crates/dc-app/src/sim/model.rs:214`, `heights_mesh`).
- A Surface Rough's levels read a grid of a heightmap made the same
  way and contoured (`mod.rs:1094`; `section.rs:133`).

So a grid made at import would be sampled a second time by every
reader: two losses where none is needed, a cell-size setting nobody
should have to choose, and 25 MB for an A3 drawing. Instead the model
keeps its regions as vectors, and its height at any point is worked
out from them, exactly (171, 176 withdrawn). The readers still sample,
each at its own cells, as they sample a mesh; that is reading, not a
conversion. And because the model's flats and walls are known exactly,
a Surface Rough can cut the terraces flat at their own heights (175).

## Goal

A hobbyist with a layered map in SVG adds it the way any model is
added. DreamCarve reads its filled regions, groups them into **height
regions** (one per layer), and shows the relief in 3D, its bands
spaced evenly over a Depth below a Top, going up or down. The user
leaves out the page background if it is not wanted, flips the
direction if the map came out upside down, and adds the model. From
then on it is a heightmap: placed, linked to its file, cut by Surface
Rough and Surface Finish, simulated, checked for gouges, exported.
Every setting stays editable in its Properties.

## Users and scenarios

- **Alex** has a lake chart as one SVG: eight nested shapes, the
  largest the shoreline. *Add model* reads it and the 3D preview shows
  a hill: the stack goes up by default. Alex turns **Invert** on
  (*regions go down*), sets Depth to 14 mm, and adds it: the land round
  the lake at the stock top, then the eight bands 1.75 mm apart. A Surface
  Rough with an end mill cuts the terraces; Simulate shows them flat.
- **Robin** has a mountain drawn as stacked sheets, lowest first. *Add
  model* shows it right way up; Robin sets Depth to 10 mm and adds it.
  Robin sets **Band margin** to 3 mm so the lowest layer reaches
  3 mm past its contour, and cuts with the boundary *The whole stock*,
  which clears the rest of the board one step lower.
  Later Robin opens **Custom heights** and sets one band 1 mm lower
  than its even place; when Depth is changed to 12 mm afterwards,
  every band, that one with them, scales with it.
- **Jo** has a chart as eight files, one per layer. *Add model* with
  all eight selected, or `dreamcarve model add lake.dcv L*.svg`, reads
  them as one model, a region a file, in file-name order.
- **Sam** drops the SVG on the window. It opens as a drawing, as every
  dropped SVG does; the sheet's *Add as a model instead…* makes it a
  contour heightmap.
- **Kim** has the design only as EPS or DXF. *Add model* refuses it by
  name and says to save it as SVG with a program Kim runs (187).

## Capabilities

### What a contour heightmap is

171. **A model from filled regions.** A **contour heightmap** is a
     model made from an SVG's closed, filled regions, grouped into
     **height regions** (172), each at one height. The model keeps the
     regions as vectors, never as a picture. Its surface at a point is
     the height of the **topmost** included height region covering it:
     the one painted last (document order, as SVG paints), or for one
     file per region, the last file in the list. Round the drawing is
     the **band**, **Band margin** wide, at the band's level; the
     drawing and its band together are the model's **footprint**,
     which is its outline. Beyond the footprint the surface continues
     at the **Rest** level, whatever the boundary, as a picture
     heightmap's continues at its edge height beyond its rectangle
     (132). Both are under "Band margin and the rest of the stock"
     (174). The page only frames the drawing: a region is clipped to
     it, and the band is not.

     The height is exact to the drawing: each region's area is its
     paths' fill under their fill rules (`dc_geometry::resolve_fill`),
     its curves flattened within the SVG import's tolerance (0.01 mm),
     so a floor is exactly its height and a wall stands where the
     drawn line is, within 0.01 mm. On a drawn line a point takes the
     higher side, so the surface is never below the drawing. How the
     height is worked out, and what it costs, is under "Heights from
     the vectors" below.

     In every other respect it is a heightmap: placed by 131 (Turn
     excepted), linked by 136–139, cut by 143–150, checked by 151–152,
     and in a two-sided project treated as a heightmap is (a flat
     underside, no edge line, no model tabs). Nothing in those
     capabilities changes, except that a Surface Rough gets a level at
     each terrace (175).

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

174. **Heights: up or down, Top and Depth.** A contour heightmap is set
     the way a picture heightmap is, with the same three settings and
     their meanings exactly (the decision of 2026-12-09 for pictures):

     | Setting | Default | Means | Command line |
     | --- | --- | --- | --- |
     | **Top** | 0 | How far the model's highest point is below the stock top. Changing it moves the model and keeps its Depth | `--top` |
     | **Depth** | 6 mm (1/4 in in an inch project), or half the stock's thickness if less | How deep the relief is, from its highest point to its lowest: above 0. Changing it keeps the Top and moves the bottom | `--depth` |
     | **Invert** | off: regions go up | Off, each region painted over another stands **higher** (a terrain, or a lake drawn as stacked sheets); on, each stands **deeper** (a lake drawn as nested shapes). The model stays where it is | `--invert` |

     In the sheet and Properties, Invert is one toggle whose caption
     says what it does, *Regions go up* or *Regions go down*, beside a
     small stack picture with an arrow. A picture's Invert says white
     is low; a contour heightmap's says the last painted is low. Both
     read the same in the project file and on the command line.

     **Why up by default.** The file cannot say, and asking before the
     preview is not allowed, so a default is chosen and the preview
     shows it at once: a wrong guess is one click, seen before *Add*.
     Up is chosen because it is what a picture heightmap does with
     Invert off (the brighter, or here the later, is higher); because
     a drawing read as paper cut-outs stands higher where more sheets
     are laid on; and because the stacked-sheet habit, the usual one
     for layered maps, reads right that way for lakes and mountains
     alike. Only nested shapes drawn deepest-inward need Invert.

     **Even by default.** The levels are spaced evenly over the Depth
     below the Top, bottom first: with `n` levels counted from the one
     the stack starts from, level `k` (0 to `n − 1`) is at
     `Top + Depth × (n − 1 − k) / (n − 1)` below the stock top going
     up, and `Top + Depth × k / (n − 1)` going down. The levels are
     the included regions' and the one the stack starts from where
     nothing is drawn, when it shows: going up, the **Rest** when it
     is cleared (the plain round a mountain, the bottom level); going
     down, the land round the drawing at the Top (the decision of
     2026-12-08, open question 9), when the band or the Rest shows
     it. When it does not show (the drawing covers everything, as
     stacked sheets do) it is not a level. One level alone stands at
     the Top. The user sets only Top, Depth and Invert; leaving a
     region out, reordering, or changing Group by spaces the levels
     again.

     **Band margin and the rest of the stock** (the maintainer's
     answer to open question 12, 2026-12-10: *"provide a way to clear
     the remainder of the stock for this scenario or provide a
     parameter where the user can say how far out this layer goes
     from the contour line. Similar to the boundary for an inlay."*).
     Two settings, both after the Inlay's band and the surface
     operations' boundaries, which do the clearing:

     | Setting | Default | Means | Command line |
     | --- | --- | --- | --- |
     | **Band margin** | 0 | How far the outermost layer reaches beyond the drawing's outer edge, in the project's units, 0 or more. The Inlay's **Band margin** (`margin_mm`) is the same idea: the band round its design | `--margin` |
     | **Rest** | going up, *Cleared to the bottom*; going down, *Left at the Top* | The level beyond the footprint: *Cleared to the bottom* (Top + Depth, the model's bottom) or *Left at the Top*. Under Custom heights it is a row of its own and may be any height in the stock (S31) | `--rest bottom\|top` |

     Rest follows Invert until the user sets it, as one undo step with
     Invert; once set it stays. Band margin and Rest are each one
     undo step, in Properties and through `model set`, like every
     other setting.

     - **The band.** The drawing's outer edge is the outer edge of the
       included regions, united. The band is that edge offset outward
       by the margin, less the drawing, with **round corners**, as
       every DreamCarve offset is and as the Inlay's band is
       (`dc_geometry::surround`, which makes it). Its level is the
       outermost layer's: going up, the lowest drawn level (the
       mountain's foot reaches out); going down, the Top (the land
       round the lake). An area the drawing encloses but does not
       cover (an undrawn island, a crater) is inside the footprint
       and takes the band's level whatever the margin. With a margin
       of 0 there is no band and the footprint is the drawing.
     - **The footprint** is the drawing and its band: the model's
       outline, which the Viewport draws, *To the model's edge* and
       *Around the model* follow, and other operations keep out of.
       It is not clipped to the page. Where it leaves the stock it is
       as any model placed partly off the stock: only the stock is
       cut, since every surface operation's reach is the stock seen
       from above (`boundary::stock_area`), grown by the bit's radius
       for a rough so its edge clears the stock's.
     - **The rest** is everything beyond the footprint, on the page
       and off it. The model's surface continues there at the Rest
       level, whatever the boundary. So what is cleared, and how far,
       is the surface operation's **Boundary**, unchanged: *To the
       model's edge* (the default) cuts the footprint and a ring one
       pass wide round it, down to the Rest; *Around the model, down
       to its base* the same ring down to the floor, which is the
       Rest when it is cleared; **The whole stock** clears all of the
       rest of the stock, to its edges, down to the Rest; *Inside
       shapes* clears only within the shapes drawn. The whole stock is
       the "clear the remainder of the stock" the maintainer asked
       for; nothing new is needed to cut it.
     - **What is new** is only where the rest stands. A stated depth
       below the lowest layer was weighed and is not a setting: going
       up, the even spacing puts the Rest one step below the lowest
       layer already, and a different depth is a custom height of
       its row. *Left at the Top* keeps the board round a lake.
     - **The outermost contour always shows.** With the defaults,
       going up, the Rest is a level of its own one step below the
       lowest layer; going down, the land at the Top is one step above
       the outermost layer. So the drawing's outer edge, or the band's
       when the margin is over 0, is a step in either direction. Going
       down with *Cleared to the bottom*, the band's outer edge is a
       step from the Top to the bottom.

     *Worked example, going up.* 18 mm stock, Top 0, Depth 5, five
     nested layers, Band margin 3 mm, Rest cleared to the bottom, a
     Surface Rough with *The whole stock*. Six levels, 1 mm apart:
     the summit layer at 0 below the stock top (18 mm above the
     bottom), then 1, 2, 3 and 4 mm; the lowest layer at 4 mm below
     (14 mm) reaches 3 mm past its contour, with round corners; beyond
     that the rest of the stock, to its edges, is cleared to 5 mm
     below (13 mm). The outermost step is 1 mm, 3 mm outside the
     drawn contour.

     *Worked example, going down.* The same stock and settings with
     Invert on and Rest *Cleared to the bottom*. The land is a level,
     since the band shows it: six levels, 1 mm apart. A band 3 mm wide
     round the shoreline stands at the Top (18 mm); the shoreline
     layer is 1 mm below, then 2, 3, 4 and 5 mm at the deepest
     (13 mm). The whole stock clears the rest round the band to 5 mm
     below (13 mm): the lake stands as a dish with a 3 mm rim. With
     the default Rest, *Left at the Top*, nothing is cleared round the
     band and it is the board itself: a lake carved into the board,
     the band no different from the rest.

     **The regions list** shows each height region in stacking order,
     bottom first: a swatch (the fill colour), its name (the colour's
     hex, the group name, the path id or the file name), how many loops
     and its area, **Include**, and its height, read-only, as **Below
     top** (how far below the stock top, as Top is measured). Rows can
     be dragged into another order, and **Reverse order** turns the
     list over (for files listed top first). Order says which region
     covers which; Invert keeps the order and turns the heights over.
     A region left out is as if it were not drawn: what is beneath
     shows through.

     **Custom heights (advanced).** Folded under the list, **Custom
     heights** makes each row's Below top editable, and the Rest's, as
     a last row *Rest of the stock*. Editing one turns the
     model from even to custom spacing; **Space evenly** turns it
     back. A custom height belongs to its region, not its place: it
     follows the region when rows are reordered, and a region left
     out and included again comes back at its own height. A height
     typed beyond the Top or the bottom extends the range: Top or
     Depth reads back the new end, and the other rows keep their
     heights.

     **When Top, Depth or Invert change after custom heights.** Each
     custom height is kept as its place in the range, from 0 at the
     Top to 1 at the bottom. So a new Top moves every height by the
     same amount; a new Depth **scales** every height in proportion,
     about the Top; and Invert turns the range over, each place `p`
     becoming `1 − p`, so the shape is kept upside down. Depth's field
     help says so: *Custom heights scale with the Depth.* Invert's:
     *Custom heights turn over with it.*

     **Editable after import.** Every setting, Group by, Top, Depth,
     Invert, Band margin, Rest, the order, Include, custom heights,
     Space evenly, Width and Fit to stock, is in the model's Properties after it is added,
     and on the command line (181). Each change is one undo step and
     recalculates the toolpaths, as any edit.

175. **Steps, cut as terraces; slopes later.** Between regions the
     surface is **stepped**: each region a flat floor at its height
     with a vertical wall at its edge, true to the drawing.

     *Cut by a Surface Rough alone.* A Surface Rough adds a level at
     every **flat** of its models wide enough for its bit (the Surface
     Rough chapter, "Levels and flats"). A mesh's flats are its level
     faces; until now a heightmap had none (`rough.rs:205`). A contour
     heightmap's flats are its terraces: each height at which the
     visible parts of the regions have, together, the least area a
     flat needs today (`π r²` for the bit's radius `r`). So the rough's
     levels fall exactly on the terrace heights, with its step-down
     levels between them where a wall is taller than a step, whichever
     its Order (by area or by level). Each level is cleared by the
     Pocket code (`crate::pocket::level`), keeping the bit's radius,
     and the Leave across, off the section above it, and that section
     is worked out from the regions themselves, not contoured from a
     grid: the visible regions higher than the level, united. So with
     an end mill and Leave 0, the rough leaves every floor flat at its
     height and every wall upright where it is drawn, its inside
     corners as round as the bit, which is the finished cut, as for a
     tray. Nothing is set for it: it is the rule a mesh's flats
     already follow. A terrace too narrow for the bit is warned of
     (`surface_floor_collapsed`) and left, as a mesh's is. The band is
     a terrace like any other, and the Rest, when cleared, is the
     rough's floor; with *The whole stock* the rough clears it to the
     stock's edges at that floor.

     *What a Surface Finish adds.* Nothing on the floors of a stepped
     model cut by an end mill. It is needed for **Slopes** (below); for
     a ball-nose look, its rounded edges and scallops; or after a rough
     that leaves a skin, where its cleanup of the terraces' walls and
     floors (146) takes the skin off. The book says: *a stepped contour
     heightmap is roughed and done; finish it only for slopes or a
     rounded look.*

     *Slopes* (each band a ramp from one contour to the next, never
     leaving the range of its two heights; a region with no contour
     inside it flat at its own height) is an optional later slice
     (44); the slices before it do not depend on it. A sloped model
     has no flats but its flat regions, and is finished as any relief.
     A picture heightmap's Smoothing and Curve work on pixels and do
     not apply: a contour heightmap has neither.

176. Withdrawn (2026-12-10): heights are computed from the vectors
     (171); there is no cell to set.

177. **Size and units.** The size comes from the SVG's `width` and
     `height` with their units and its `viewBox`, as the SVG import
     reads it today; a size in px or none is read at 96 per inch and
     the facts line says so. **Width** (Height locked to the drawing's
     proportions unless unlocked) scales the model, and **Fit to
     stock** scales it to the stock's inside, proportions kept. Heights
     are not scaled by the plan size.

178. **What is read, and what is refused.** Read: every closed shape
     with a fill, after transforms, `use` and CSS. Listed in a note and
     left out: text, images, unfilled shapes, and any part of a region
     outside the page. Problems (each named, inline; the model is not
     added while an error stands):

     | Problem | Kind | When |
     | --- | --- | --- |
     | `contour_region_open` | error | a filled subpath whose ends are more than the join tolerance apart (the fill would close it with a straight line nobody drew); names the path and the gap |
     | `contour_no_regions` | error | nothing filled and closed is left, or every region is left out |
     | `contour_too_many_regions` | error | more than 256 height regions, more than 200,000 loops, or more vertices than an import may have (5,000,000) |
     | `contour_depth_out_of_stock` | error | S31 |
     | `contour_files_page_differs` | error | 173 |
     | `contour_depths_equal` | warning | two regions that meet are at the same height: their edge will not show |
     | `contour_region_new` | warning | 179: a region an update added, at a height DreamCarve chose |

     A path that crosses itself is read by its fill rule, which
     defines it exactly. A file the SVG reader refuses today is
     refused here with the same message: compressed, entities or an
     internal DTD subset, nesting or attribute counts over the limits
     (`xml_limits.rs`).

179. **Update from the file.** A contour heightmap's source is its file
     or files (136). Update (138) reads them again and keeps Group by,
     the order, Include, Top, Depth, Invert, Band margin, Rest and any
     custom heights when the regions still **match**: the same keys (colour, group,
     path id or file) in the same stacking order. Geometry may change
     freely, and the update's line says *regions changed: 3 of 8*.
     When the keys differ, a key still present keeps its Include and
     its custom height; a new key is placed where the file puts it
     and, with even spacing, spaced with the rest; with custom
     heights, given the height of the region beneath it and raised as
     `contour_region_new` until its height is edited or confirmed; a
     key gone is listed. Automatic following (139) applies an update
     only when the keys match; otherwise it offers it.

180. **Part of the model flow.** A contour heightmap is not a separate
     import, mode or wizard: it is what the model entry points make of
     an SVG. *Add model* on the Design step, **File ▸ Add Model to
     Project…**, **New from model…** on the start screen, and
     `dreamcarve model add` take `.svg` beside meshes and pictures, one
     file or several. The sheet is the model sheet of 128, in place
     with no OK/Cancel form; for an SVG it shows the 3D preview and
     beside it the plan tinted by height with the footprint's edge
     dashed, Group by, Top, Depth, Invert with its caption, Band
     margin, Rest, the regions list of 174 with Custom heights folded
     under it, Width and Fit to stock, and a facts line (size,
     regions, loops, vertices). Each Problem stands under the row or
     field it is about, and *Add* is disabled with the first error as
     its reason. Once added, the same controls are in the model's
     Properties under its Source, edited in place as a picture
     heightmap's settings are.

     The preview and the Simulate step's Model layer draw the model as
     its own solid, worked out from the regions, not from samples:
     each visible part of a region a flat top at its height, its
     outline's edges walls down to the model's bottom, the rectangle's
     sides and a flat underside (the amendment of 2026-12-06 to
     ADR-0003: a heightmap is drawn as the solid under its surface),
     the band among them; the solid ends at the footprint, and the
     rest is not drawn as model.
     Where two parts meet, the lower one's wall is hidden by the
     higher, so every step is drawn as an upright wall exactly where
     the drawing has its edge. A top is triangulated with its holes;
     a model of 300,000 vertices is about a million triangles, drawn
     as a mesh of that size is.

     **The entry point decides, never the file.** An SVG is also what
     the 2D import reads. The 2D entry points are unchanged and keep
     making shapes: **File ▸ Add Drawing to Project…**, **New from
     drawing…**, and `dreamcarve init` on an SVG. A dropped SVG is
     still a drawing, as before; its sheet gains *Add as a model
     instead…*, exactly as a dropped PNG's does (132). Nothing changes
     for an existing SVG import.

181. **On the command line.** `dreamcarve model add <project> <file>…`
     with `--group colour|layer|path|file`, `--top`, `--depth`,
     `--invert`, `--margin`, `--rest bottom|top`, `--below-top
     d1,d2,…` (custom heights, bottom first, included regions only,
     then the Rest's), `--leave-out n,…` (1-based, in stacking
     order), `--reverse`, `--width`. `model list` prints the regions table with each key,
     Include and Below top, and whether the spacing is even or custom.
     `model set <project> <model>` takes `--top`, `--depth`,
     `--invert` / `--no-invert`, `--margin`, `--rest` and
     `--space-evenly` as for the model,
     and `--region <n>` with `--below-top <d>`, `--include` or
     `--exclude` for one row. An error stops the command with its name
     and message, as validation does.

### Heights from the vectors

How 171's height is worked out, and what it costs. No setting.

- **Visible parts, once.** When the model is read, and again only when
  Group by, the order, Include or the source change, each included
  region's visible part is worked out: its area, clipped to the
  rectangle, less the union of the included regions painted over it
  (`dc_geometry::difference` and `union`). The band's part is the
  drawing's outer edge offset by the margin less the drawing
  (`dc_geometry::surround`), with the enclosed undrawn areas; it is
  worked out again when the margin changes. The parts are disjoint
  and together are the footprint, each with a height; beyond it every
  point is at the Rest. Top, Depth, Invert, Rest and custom heights
  change only the heights, not the parts. This is the flat
  map every reader uses; nothing finds a topmost region at a point
  any more.
- **An index of edges.** The parts' edges go into a uniform grid of
  buckets about 1 mm across (capped at 4096 a side), each bucket
  listing the edges that reach it and each edge carrying its part's
  height, as the kept outline's index does today
  (`dc_cam::surface::kept::Outline`).
- **Height at a point:** the height of the part that holds it, found
  by counting the edges a ray to the right crosses in the point's row
  of buckets, by part. Consecutive points along one row, as
  `HeightGrid::from_fn` asks them, reuse that row's sorted crossings,
  so after the first each costs a binary search.
- **Highest over a cell**, what the surface grids, the fine tiles and
  the simulation ask: the height at the cell's middle, raised to the
  height of every part with an edge that reaches more than a
  billionth of a cell into the cell. Exact for a stepped surface:
  every part that reaches into a cell either holds its middle or has
  an edge inside it. Never below the surface, and never above it by
  any amount, unlike a picture's blend.
- **A section at a level** (a Surface Rough's, a Waterline's): the
  visible parts higher than the level, united, thinned within the
  operation's tolerance as a mesh's section is. Built once for all
  levels from the highest part down, each one more part united to the
  last.

**What it costs.** A large map, 300 regions, 3,000 loops and 300,000
edges on an A3 page (297 × 420 mm), and a horizontal line crossing
150 to 300 of them: a row of buckets 1 mm high then holds 300 to 600
edges.

- A point asked alone costs that row: a few hundred edge tests.
  Asked naively at every fine cell a Parallel finish can reach,
  78 million of 0.04 mm on A3, that would be some 10¹⁰ tests, tens of
  seconds. That is why rows are reused: per row of fine cells the
  crossings are sorted once, a few hundred, and each cell then costs
  a lookup and the few edges in its own bucket. A tile of 64 × 64 fine
  cells costs about 64 × 500 + 4,096 ≈ 36,000 steps, and the 19,000
  tiles of an A3 page together about 7 × 10⁸, under a second on one
  core, if a finish reaches every one. That is of the order a picture
  heightmap's exact `highest_over` costs today, a few tens of steps a
  cell.
- A coarse surface grid of the 4 million cells allowed
  (`MAX_SURFACE_CELLS`) is some 2,000 rows of a few thousand steps:
  tens of milliseconds. The simulation's kept surface is the same.
- The visible parts: one difference and one union a region, a few
  seconds at most for 300 regions of 1,000 edges each, done when the
  regions change and not when a height does.
- Memory: 300,000 edges at two `f64` points and a height, under
  10 MB with the index; the picture of the 2026-12-08 draft was
  25 MB for A3 at its default cell, and lost the edges.

The slice's benchmark (acceptance 211) holds these figures; a build
more than twice as slow on the reference machine is a finding to fix,
not a test that fails on a busy CI runner.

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

## ADR-0003

A stepped contour heightmap has one height over each point of the
plan, so it is a heightfield and fits the decision. The ADR does not
assume a model is gridded: its decision is about the simulated stock,
which stays a grid, and its amendment of 2026-12-06 says a heightmap
"is drawn as the solid under its surface, flat underneath", which 180
does from the regions. The visible parts are 2D booleans of outlines,
which the amendment of 2026-12-02 already counts as kept material
("outlines and heights"), not solid modelling. **No amendment is
needed.** If the maintainer wants the kinds named, one line under the
amendment of 2026-12-06 would do:

> A heightmap's surface is given by a picture's pixels or, for a
> contour heightmap, by filled regions each at one height; either is
> one height a point of the plan, and neither needs CSG.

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
- Any change to how the surface operations cut a mesh or a picture
  heightmap, to the simulation's stock, or to G-code. The rough's
  levels at terraces (175) are the rule meshes already follow.

## Acceptance tests

Numbered from 208. Every drawing is generated by the test (the test
part, below), so every height has a closed-form answer.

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
211. **Heights from the vectors** (171, "Heights from the vectors").
     At 10,000 random points more than 0.01 mm from any drawn edge,
     the height equals the closed-form height to within 10⁻⁹ mm, for
     stacked sheets and nested shapes, one file and per-file input;
     in the band, the band's level; beyond the footprint, on the page
     and off it, the Rest. For 10,000 random cells of 0.04 to 2 mm, the
     highest over the cell equals the oracle's highest (the highest of
     every band the cell reaches into), and never less than the height
     at any of 1,000 points of the cell. A wall lies within 0.01 mm of
     the formula on every row. A benchmark of the large map of
     "What it costs" (generated) records the coarse grid, the fine
     tiles of a whole A3 page and the visible parts against the
     figures there.
212. **Up or down, Top, Depth, and the table** (174). Five nested
     regions with nothing round them get six levels spaced evenly
     from Top over Depth: going up the Rest lowest, going down the
     land at the Top; stacked sheets covering the page get five, the
     Rest no level. With the defaults in either direction the
     outermost contour is a step of one level. Rest follows Invert
     until set. Invert turns them over and keeps Top and Depth;
     Reverse order changes which region covers which and Invert does
     not. Leaving one out shows the one beneath and spaces the rest.
     With custom heights: Top moves all by one amount; Depth 10 → 15
     scales every custom height by 1.5 about the Top; Invert maps each
     place `p` to `1 − p`; a custom height follows its region through
     a reorder and back through leave-out and include; a height typed
     past the bottom extends Depth; Space evenly restores even
     spacing. **Band margin** (174): for 0, 0.5, 3 and 20 mm, on a
     drawing with an undrawn island, a concave notch and a sharp
     corner, the footprint equals the drawing's outer edge offset by
     the margin with round corners (`dc_geometry::surround`) within
     the boundary tolerance, the island inside it at the band's
     level; the band's level is the lowest drawn level going up and
     the Top going down; a negative margin is refused in its field.
     Each change is one undo step, in Properties and through
     `model set`.
213. Withdrawn (2026-12-10): heights are computed from the vectors;
     there is no cell.
214. **Slopes** (175, slice 44 only). Between two concentric circles
     the height along a radius is linear within 0.01 mm; the inner
     pool is flat; no point leaves its two neighbours' range.
215. **Problems and refusals** (178, 187). Each Problem of 178 is
     raised by the smallest drawing that should raise it and by no
     fixture that should not; text, images, unfilled shapes and a
     region's part off the page go to the note; an open path, too many
     regions, a compressed SVG and an SVG with an internal subset are
     refused with the project unchanged; an EPS and a DXF given as a
     model are refused naming the route, nothing read past the name;
     the same DXF given to the 2D import reads as before.
216. **Update** (179). The SVG regenerated with one curve moved keeps
     Top, Depth, Invert and every custom height and offers the update
     with *regions changed: 1 of 5*; with a region added, it is placed
     by the file's order (spaced with the rest when even, with
     `contour_region_new` when custom); with one removed, it is
     listed; with *Update automatically* on, the first applies and the
     second waits.
217. **The terraces are cut flat** (171, 175). For the test part:
     the Surface Rough's levels include every terrace height (plus
     Leave down) and no other level that is not a step-down or the
     floor, whichever its Order; each level's protected section equals
     the union of the visible parts above it within the thinning
     tolerance; with a 1/4 in end mill and Leave 0, the simulated
     floors are at their heights within 0.001 mm wherever the bit
     reaches, and the walls within 0.01 mm plus the bit's radius in
     inside corners. The same terraces given as a generated extruded
     mesh get the same levels and grids within 10⁻⁶ mm. A terrace
     narrower than the bit raises `surface_floor_collapsed`. A Surface
     Finish after the rough cuts nothing below the terraces (gouge
     check clean). **Clearing the rest:** the two worked examples of
     174 (18 mm stock, Top 0, Depth 5, five layers, Band margin 3 mm),
     roughed with *The whole stock*: every simulated cell beyond the
     footprint and on the stock is at 13 mm (5 mm below the top)
     within 0.001 mm wherever the bit reaches; the band at 14 mm going
     up and 18 mm going down; going down with Rest *Left at the Top*,
     nothing beyond the footprint is cut. With *To the model's edge*
     only a ring one pass wide round the footprint is cut to the Rest;
     with *Inside shapes*, only within the shapes. With the footprint
     reaching past the stock's edge, no cutting move's footprint
     reaches outside the stock grown by the bit's radius, and the
     safety pass finds no move outside the operation's domain.
218. **Programs** (171, S23–S27, S31). The test part exports on all six
     post-processors; every program passes the safety pass; a Top or
     a Depth or a custom height that puts any level past the stock
     refuses export.
219. **The model flow, the drawing and the CLI** (180, 181). Through
     the accessibility tree: an SVG chosen by *Add model* and by *New
     from model…* opens the model sheet with Group by, Top, Depth,
     Invert and its caption, the regions list with Include, Below top,
     Reverse order and Custom heights folded, each Problem under its
     row, *Add* disabled with its reason; the added model's Properties
     show the same controls. The drawn solid's tops are at the
     regions' heights and its walls on their outlines within 0.01 mm,
     with no triangle off the rectangle. The same SVG through *Add
     Drawing to Project…*, *New from drawing…* and a drop makes shapes
     as before, byte-equal to the project the last release makes.
     `model add`, `list` and `set` give the app's project file.
     Pictures of every state are in `docs/specs/phase-7/review/`.

## Safety requirements

S1–S30 apply unchanged: the model is a heightmap, so S23 (never below
the stock bottom or the floor), S24 (the cutter stays out of the
model), S25 (kept material), S26 (descents as plunges) and S27 (no
silent update) cover it as they cover a picture. New:

- **S31 A typed height stays in the stock.** A contour heightmap's
  heights are typed by the user (Top, Depth, custom heights), unlike a
  mesh whose shape comes from its file. A level, the Rest's included,
  above the stock top or below the stock bottom is an error
  (`contour_depth_out_of_stock`, naming the region and its height)
  that stops export; it is never clamped. Clamping would cut two
  different heights as one terrace without a word, and a height past
  the stock is almost always a typing slip or a unit mistake. This is
  stricter than a picture heightmap, whose Top above the stock is a
  warning (the decision of 2026-12-08, open question 5). Checked in
  validation and on the Export step, and on the written programs by
  the existing safety pass (acceptance 218).

The Safety chapter's 3D section gains one paragraph: a terraced relief
has vertical walls, which an end mill leaves upright with inside
corners as round as the bit, and a ball nose leaves rounded by its
radius.

## Test part

**A generated layered pond.** A drawing DreamCarve's own generator
writes, 200 × 140 mm: five nested closed curves, each
`r(θ) = Rₖ (1 + 0.15 cos 3θ)` about one centre, `Rₖ` from 65 to 15 mm,
plus one circular island 8 mm across inside the second band, and the
page rectangle. Written as SVG (curves as cubic Béziers within
0.001 mm of the formula) as stacked sheets (each layer the page
rectangle with the curve inside cut out, `evenodd`, deepest first;
read with Invert off) and again as nested shapes painted largest first
(read with Invert on); in one file and one file per region; in
millimetres and in inches. Height at a point: by the polar test
`|p − c| < r(θ)`, the band of the innermost curve containing it, the
island's ring excepted. Top 0, Depth 7.5 mm: bands 1.5 mm apart. The
generator lives with the importer's test support and `tools/`; no
outside drawing is used. A mountain fixture is the same curves read
the other way up.

Cut in MDF: Surface Rough with a 1/4 in end mill, Leave 0, alone;
then, on a second blank, the same rough and a Surface Finish Parallel
with a 1/8 in ball nose; then the mountain fixture going up with Band
margin 3 mm and *The whole stock*. Success: the rest of the blank is
cleared flat one step below the lowest layer, the band's edge 3 mm
outside its contour within 0.5 mm; each terrace floor measures within
0.2 mm of its height; each wall stands within 0.5 mm of where it is
drawn; the island stands. A tester may carve a design of their own at
the bench; only the generated pond is in the repository, and no
purchased design is committed, pictured or named.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Layered pond (rough alone) | | | |
| Layered pond going up, Band margin 3 mm, *The whole stock* | | | |
| Layered pond (rough and finish) | | | |
| Layered pond (slopes), if slice 44 is built | | | |

## Documentation deliverables

- Quick start: **Carve a layered map** (the generated pond, SVG to cut
  part with a Surface Rough alone: Top, Depth, and Invert if the
  preview is upside down).
- User guide, Models chapter: a section **Contour heightmaps** (which
  files work, Group by, up or down and why up is the default, Top and
  Depth as for a picture, even spacing and custom heights and what
  happens to them when Depth or Invert change, Band margin and Rest
  with the two worked examples, which boundary clears what, accuracy to the
  drawing, one file per layer, updating, why the model entry points
  read SVG and the drawing entry points make shapes, and how to save
  an EPS or DXF as SVG).
- Surface Rough chapter: a contour heightmap's terraces are flats, so
  a rough alone cuts them; *The whole stock* clears the rest to the
  Rest level.
- Updated: Importing (the dropped SVG's *Add as a model instead…*),
  Linked models, Safety, The project file, the CLI reference.
- `CONTEXT.md`: **Contour Heightmap** and **Height Region** (below);
  **Model** and **Heightmap** revised to name the new kind.

Proposed entries:

> **Contour Heightmap**: A heightmap made from an SVG's closed, filled
> regions, grouped into height regions, each at one height; the
> surface at a point is the height of the topmost region over it, the
> band (Band margin wide, as an Inlay's) round the drawing at the
> outermost layer's level, and the Rest beyond; worked out from the
> regions themselves, never from a picture. Set by Top, Depth and Invert as a picture heightmap
> is, Invert saying whether a region painted on top stands lower;
> spaced evenly unless custom heights are set. Added and linked like
> any model.
> _Avoid_: Layered relief, vector heightmap, layer (a DXF's, or the
> Viewport's display toggles), level (a Surface Rough's), band (an
> Inlay's)
>
> **Height Region**: One row of a contour heightmap's table: the
> regions that share a key (a fill colour, a group, a path, a file),
> their place in the stacking order, whether they are included, and
> their height below the stock top.
> _Avoid_: Layer, tier, step

## Exit criteria

- [ ] Acceptance tests 208–219 (209 and 213 are withdrawn; 214 only
      with slice 44) green on macOS, then on all three platforms in
      CI.
- [ ] S31 has tests in validation and on written programs for all six
      post-processors.
- [ ] The layered pond cut and its rows filled.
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
| 37 | **Generated layered pond**: the SVG generator (stacked sheets and nested shapes, one file and per-file, mm and inch), the mountain fixture, the large map for the benchmark, closed-form height oracle | — |
| 38 | **SVG regions**: paint, fill rule and group reaching the importer (182); the DOCTYPE test (183); regions in paint order, Group by | 37 |
| 39 | Withdrawn (DXF, 2026-12-08). | |
| 40 | **Heights from the regions**: the contour model kind in `dc-project` and the project file (regions as vectors, Top, Depth, Invert, even or custom heights, Band margin, Rest); the visible parts, the band and the footprint as the model's outline, the edge index, the height at a point and the highest over a cell; every reader of a heightmap taking it (`dc-cam`'s targets, the simulation's kept surface, the top view, validation); S31 in validation; the benchmark | 38 |
| 41 | **SVG in the model flow**: the model sheet and Properties for an SVG, Top, Depth and Invert, Band margin and Rest, the footprint drawn, the regions list and Custom heights, Problems inline, the drawn solid (180), *Add as a model instead…* on a dropped SVG, `model add/list/set`, and EPS and DXF named (187) | 40 |
| 42 | **One file per region and Update**: several sources, match by key, `contour_region_new`, following | 41 |
| 43 | **Terraces for the rough** (175): a contour heightmap's flats and its sections from the regions, so a Surface Rough levels at every terrace; the Rest as its floor and the clearing checks of 217 with each boundary; the Surface Rough chapter's paragraph. Was *EPS and DXF named*, moved into 41 (2026-12-10) | 40 |
| 44 | **Slopes** (175), optional, after `v0.7.1` if not by then | 40 |
| 45 | **Release `v0.7.1`**: the pond cut, the book, review pictures, exit audit | 37–43 |

## Open questions

Decided by the maintainer on 2026-12-08 and in their reviews of
2026-12-10.

| # | Question | Decided |
| --- | --- | --- |
| 1 | **EPS**: read it? | No EPS reader. An `.eps` given as a model is refused by name, with the route to SVG (187). See "Not in this sub-phase". |
| 2 | **DXF**: read layered maps from DXF? | Not for now: this sub-phase reads SVG only, and a `.dxf` given as a model is refused by name (187). Ordinary 2D DXF import is unchanged. See "Not in this sub-phase". |
| 3 | Steps or slopes by default, and are Slopes built? | Steps by default; Slopes an optional later slice (44). |
| 4 | Layers laid out side by side in one file: supported? | No. |
| 5 | A height past the stock (S31): error or clamp? | An error that stops export, never clamped. |
| 6 | Two layers sharing a DXF colour. | Withdrawn (DXF, 2026-12-08). |
| 7 | **Release.** | A point release after `v0.7.0`: `v0.7.1`. Not part of `v0.7.0`'s exit. |
| 8 | **The term**, and how it is reached. | **Contour Heightmap** and **Height Region**. It is part of the existing model flow, not a separate import or wizard: the model entry points make one from an SVG, its settings live in the model's Properties, and the 2D entry points keep making shapes (180). |
| 9 | Default **Base**. | The shallowest region's depth (2026-12-08), for a lake. With up and down both first-class (2026-12-10) the base became the **Rest** and the band (174; see 12): going down the land at the Top, which is that decision. |
| 10 | Default **Cell**, and is it shown? | Withdrawn (2026-12-10): heights are computed from the vectors; there is no cell (176). |
| 11 | **Up or down by default.** | **Up** (Invert off), for the reasons in 174 (agreed 2026-12-10). |
| 12 | **What stands round the drawing.** | Both of the maintainer's answers (2026-12-10): a **Band margin**, as an Inlay's, by which the outermost layer reaches past the drawing (default 0, round corners); and the rest of the stock cleared by the existing boundary *The whole stock*, down to the **Rest**: going up, one even step below the lowest layer (the bottom); going down, the Top unless set to the bottom. A separate clear-to depth was not added: the Rest's custom height is one (174). |
| 13 | **Smoothing for a contour heightmap.** | None: Smoothing and Curve work on pixels and do not apply; softened walls are what Slopes (44) are for (agreed 2026-12-10). |
| 14 | **Rest going down: left at the Top by default?** | **Yes** (agreed 2026-12-10), so a lake is carved into its board and nothing round it is cut unless asked; *Cleared to the bottom* with a Band margin makes the dish with a rim of the worked example. The alternative, cleared by default in both directions, cuts away the land round every lake. |
