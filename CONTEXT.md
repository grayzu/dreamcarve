# DreamCarve

The domain language for DreamCarve, a CAD/CAM application for CNC hobbyists.
Where a term differs from the PureCutCNC reference implementation, the upstream
name is listed so porting work can map between them.

## Language

### Design

**Project**:
The single document a user works on: stock, features, tools, operations, and
machine setup. Saved in DreamCarve's own file format.
_Avoid_: Document, file, job, .camj

**Stock**:
The block of material the project is machined from. Defines the material
bottom below which no cut may go.
_Avoid_: Workpiece, material block, blank

**Feature Definition**:
The canonical, untransformed shape shared by one or more feature instances:
its outline (`profiles`, what is cut) and, for a shape drawn in the app, how
the outline was made (`shape`).
_Avoid_: Shape, definition, template
_PureCutCNC_: FeatureDefinition

**Feature Instance**:
A placed copy of a feature definition with its own position, rotation, depth,
visibility and lock state. Every row in the design tree is one.
_Avoid_: Copy, object, element
_PureCutCNC_: FeatureInstance

**Slot**:
A closed shape made of two parallel lines joined by semicircular ends,
defined by its two centre points and a width. A drawing primitive in its own
right, not a rounded rectangle.
_Avoid_: Obround, stadium, rounded rectangle, keyhole
_PureCutCNC_: `slotProfile`, creation shape `slot`

**Linked Copy**:
A second feature instance sharing the same feature definition, so editing the
shape updates both. *Duplicate*, *Paste*, an array and a kept mirror make
linked copies while the **Linked Copies** option is on, its default; off,
each copy has a definition of its own. An Alt-drag always makes a linked
copy, and the Array and Mirror tool bars can choose for one array or
mirror.
Linked copies also share their sizes when one is resized, their top and
bottom, the operations that cut them, their tabs and their construction
mark; each keeps its own place, turn, mirror side, name, visibility, lock
and group. *Make Unique* gives one a definition of its own, and it keeps
the operations and tabs it has. (Amended 2026-12-01, after the
maintainer's request, and 2026-12-02 for the Alt-drag and the bars; a
pasted shape was never linked; phase 6, capability 127a.)
_Avoid_: Reference copy, clone, component

**Parametric Shape**:
A feature definition that keeps the sizes it was drawn with in its `shape`
(format 29): a Rectangle, Circle, Ellipse, Polygon, Slot, Gear or Text. Its
sizes are edited in Properties; its `profiles` are generated from them and
are what is cut (ADR-0006). Not edited node by node until it is converted to
a path.
_Avoid_: Primitive, smart shape, object
_PureCutCNC_: canned shape

**Path**:
A feature definition edited node by node: an imported outline, a drawn Line,
Arc or Spline, or a parametric shape after *Convert to Path*. Its `profiles`
say everything unless it has a curve, which lives in `shape` (kind `path`).
_Avoid_: Polyline (the geometry type), vector, sketch
_PureCutCNC_: composite, polygon, spline feature kinds

**Node**:
A point of a path that Edit nodes shows and moves: the end of a line, an arc
or a curve.
_Avoid_: Vertex (the geometry type's word), anchor, point, control point
_PureCutCNC_: anchor

**Curve**:
A cubic Bézier between two nodes, with a handle at each. Saved as the nodes
and handles and cut as the outline flattened to the project's flatten
tolerance. An arc is not a curve: it is saved and cut as an arc.
_Avoid_: Spline (the tool that draws curves through points), Bézier (in
user text)

**Construction Geometry**:
A feature instance marked `construction`: drawn dashed, snapped to and
measured, never cut. No operation may name one.
_Avoid_: Guide, helper line, reference geometry
_PureCutCNC_: `construction` feature operation

**Group**:
A named set of feature instances in the Design Tree, filed together in the
list and, while its *Select Together* is on (as it is when made), selected
together on the Viewport. Groups do not nest. The project file and the
code use the same word (`groups`, an instance's `group`, format 29), and
call its *Select Together* `together`. The first build had folders and
groups as two things; the maintainer's review of 2026-11-23 made them
one, named for what the user sees.
_Avoid_: Folder (a folder is on disk: where a project or its programs
are saved), layer (a DXF's, used only at import), compound, block
_PureCutCNC_: FeatureFolder, a `grouped` folder

**Snap**:
A drawing or editing point taken from nearby geometry or the grid instead of
the pointer: Endpoint, Midpoint, Center, Intersection, On outline,
Perpendicular, Grid. An app preference, not project data.
_Avoid_: Object snap, osnap, magnet
_PureCutCNC_: SnapMode

**Drawing Tool**:
What the Viewport's pointer does while it is armed: Line, Arc, Spline,
Rectangle, Circle, Ellipse, Polygon, Slot, Gear, Text; beside Select, Edit
nodes, the Tab tool, Trim and Measure. A bare **Tool** is a cutting tool.
_Avoid_: Mode, command
_PureCutCNC_: pendingAdd, creation shape

**Tool Bar**:
The bar that floats at the top of the Viewport while a tool other than
Select is armed: the tool's name, what the next click does, its choices
and fields, its readings, and **Done**. Commands that take a value
first (Offset…, Fillet Corners…, Join…, Array…, Set scale…) use it too.
_Avoid_: Options bar, property bar, popover (for these commands)

**Backdrop**:
A bitmap used to draw over: faded by its `opacity_fraction`, sized by two
points, usually locked. A use of a bitmap, not a kind of one.
_Avoid_: Reference image, underlay, tracing image (in the data model)
_PureCutCNC_: BackdropImage

**Model**:
A 3D shape in the project that surface operations machine (format 33,
`models`): a mesh (STL, OBJ or 3MF, one model a body) or a heightmap,
stored in the project with its source. Placed by a feature instance like
a shape, in plan by its transform and in height by `z_top_mm` and
`z_bottom_mm`; its size, Top, turns, units, Up and flip are in its
Properties. Seen from above only: an overhang is cut as a wall. Not a
shape: its outline is made from it, so the commands that change an
outline do not apply.
_Avoid_: STL, mesh (when the model may be a heightmap), relief, 3D object,
part, design surface (worked out from the operations)
_PureCutCNC_: `stl` feature kind, "imported model"

**Heightmap**:
A model defined by a grayscale picture (PNG, JPEG, or TIFF of 8 or 16
bits, or of 32-bit float or signed heights): each pixel's brightness is a
height. Its settings are Width and Height on the stock, Top (how far its
highest point is below the stock top), Depth (the relief's height, top to
bottom), Invert (white is the lowest point), Curve (a gamma) and
Smoothing (a blur in pixels). White at and Black at, two signed depths,
were replaced by Top, Depth and Invert (the maintainer's decision of
2026-12-09). Outside its rectangle the surface continues flat at the height
of the nearest point of its edge. Stored as a 16-bit gray PNG with the value range a float TIFF
stood for. Not a mesh, and not a bitmap.
_Avoid_: Depth map, grayscale relief, bump map, height field (that is the
simulation's internal grid), bitmap (a picture a Photo V-Carve carves)

**Contour Heightmap**:
A heightmap made from an SVG's closed, filled regions, grouped into
height regions, each at one height; the surface at a point is the height
of the topmost region over it, the band (Band margin wide, as an Inlay's)
round the drawing at the outermost layer's level, and the Rest beyond;
worked out from the regions themselves, never from a picture. Set by Top,
Depth and Invert as a picture heightmap is, Invert saying whether a
region painted on top stands lower; spaced evenly unless custom heights
are set. Added and linked like any model.
_Avoid_: Layered relief, vector heightmap, layer (a DXF's, or the
Viewport's display toggles), level (a Surface Rough's), band (an Inlay's)

**Height Region**:
One row of a contour heightmap's table: the regions that share a key (a
fill colour, a group, a path, a file), their place in the stacking order,
whether they are included, and their height below the stock top.
_Avoid_: Layer, tier, step

**Outline**:
A model's outline: what it covers seen from straight above, worked out
from the model and stored as its definition's profiles. What the Viewport
draws and the handles hold, what a Profile cuts round, and what *Around
the model* is grown from. Never edited by hand.
_Avoid_: Silhouette, footprint (a heightmap's footprint is its picture's
rectangle, which is its outline), contour (one level's section)

**Source**:
The file a model was read from, as the project records it: its path
(relative to the project when beside or below it), its length and a hash
of its contents, which body of the file it is, and whether it follows the
file (*Update automatically*). Never read to cut. A network path, a device
path and a relative path that leaves the project's folder are never
followed unasked (`model_source_not_followed`).
_Avoid_: Link (that is a move between cuts), original, import path

**Linked Model**:
A model whose source is a file you go on editing in a modelling program:
when the file changes, DreamCarve offers an update. The file is the only
link; DreamCarve does not talk to the program.
_Avoid_: Linked copy (instances of one definition), live link, reference
model

**Update**:
Taking a changed source into its models: the geometry is replaced and the
placement, Top, turns, scale, a heightmap's settings and the operations
that cut the model are kept. One undo step in the app (**Update** on the
change line, or automatically), `dreamcarve model update` on the command
line; `check` and `export` warn of a change not taken
(`model_source_changed`), and never take it themselves (S27).
_Avoid_: Reload, refresh, re-import (which would lose the placement),
sync

**Bitmap**:
A picture placed on the stock (format 27), `bitmaps`: an 8-bit grayscale
PNG embedded in the project, with an id of its own (`b1`), a name, the
bottom-left corner of its footprint and its width and height in
millimetres, `visible` and `locked`. Not a shape and not an instance: only a
Photo V-Carve can name it, and it cannot be rotated. Its top row is at the
highest Y. `init` on a PNG or JPEG and `image add` place one; a colour
picture is stored by luminance.
_Avoid_: Image (in the data model), photo (that is what it shows), raster,
heightmap (a phase 7 model whose pixels are heights)
_PureCutCNC_: none; _Vectric_: bitmap

**Image Prep**:
Making an SVG easy to inlay before `init` (`dreamcarve image-prep`, opt-in):
strokes become areas, fills are resolved, line art can be turned into the
spaces between its lines, and specks and jagged runs are cleaned up. It reads
an SVG or a DXF and writes an SVG, takes no tool, stock or final size, and
every threshold is a percentage of the design's height. The checks `init`
always runs report the same problems and change nothing.
_Avoid_: Cleanup, vectorize, trace (tracing a picture is a different, deferred
job), repair

**Ink**:
Everything a drawing paints, once strokes are areas and fills are resolved:
the lettering of a logo, or the lines of line art. In regions mode the ink is
subtracted from the art's outline, so it becomes the board left standing
between the pockets.
_Avoid_: Stroke (a stroke is one way ink is drawn), black

**Piece**:
One connected area of Image Prep's result with its holes: what `image-prep`
writes as one path. The report speaks of pieces, holes and the thinnest piece.
(The geometry crate's `Region` is the same thing in code; "region" in
`--regions` means the enclosed spaces between lines.)
_Avoid_: Island (a piece inside a hole), blob

**Speck**:
A piece or hole whose widest point, the diameter of the largest circle that
fits in it, is under `--min-detail` of the design's height. Image Prep drops a
speck piece and fills a speck hole.
_Avoid_: Noise, artifact, dust

### Machining

**Operation**:
A machining strategy applied to one or more feature instances, with a tool,
depth and feeds. The kinds are Profile, Pocket, Drill, Bore, V-Carve, Inlay,
Photo V-Carve and Engrave, with Surface Rough and Surface Finish from phase 7.
_Avoid_: Job, cut, pass (a pass is one depth step inside an operation)

**Profile**:
An operation that cuts along a closed shape's outline, inside, outside or on
the line, optionally leaving holding tabs. On the line it also cuts open
paths, and Left or Right it cuts beside them: one tool radius to the left
or right looking from the path's first vertex to its last.
_Avoid_: Contour, edge route, outline cut
_PureCutCNC_: Edge Route

**Pocket**:
An operation that clears all material inside a closed shape to a depth.
_Avoid_: Clearing (a carve's end-mill passes), area clear
_PureCutCNC_: Pocket Rough, Pocket Finish

**Clearance Strategy**:
How a Pocket removes the material inside its boundary. **Offset** clears with
concentric passes stepping inward from the wall; **Raster** clears with
parallel straight passes at a user-set angle. Both finish with a wall pass
along the boundary.
_Avoid_: Pattern, fill, clearing mode, parallel (use Raster)
_PureCutCNC_: pocketPattern `offset`, `parallel` (with `pocketAngle`)

**Stock to Leave**:
Material a Pocket leaves on its walls and round its islands, or a Bore on
its hole's wall, `stock_to_leave_mm` (0 or more), so a later operation,
often with a smaller tool, can finish them. Fusion's "Stock to Leave"
(radial); VCarve's "Pocket Allowance". Not the Through-cut Allowance,
which is depth below the stock, nor the Last Pass Stock to Leave, which the
same Profile takes off. (changed: maintainer decision 2026-10-25, #394:
was Pocket Allowance, `allowance_mm`)
_Avoid_: Allowance (the Through-cut Allowance is the only allowance),
Pocket Allowance, offset
_PureCutCNC_: stockToLeaveRadial

**Last Pass Stock to Leave**:
Material every pass of a Profile but the last leaves on the wall,
`last_pass.stock_to_leave_mm` (more than 0, at most a third of the bit), so
the last pass, on the part's path at full depth, takes an even skin off the
whole wall and leaves no step marks. The passes before it run on the
**stock path**, the part's path that much farther into the waste.
VCarve's "Last Pass Allowance"; Fusion's radial stock to leave with a
finishing pass. (changed: maintainer decision 2026-10-25, #394: was Last
Pass Allowance, `last_pass.allowance_mm`, and the allowance path)
_Avoid_: Last Pass Allowance, allowance path, finishing pass (it is the
same operation's last pass), Stock to Leave (a Pocket's or a Bore's, left
for another operation)
_PureCutCNC_: none (a separate operation with stockToLeaveRadial)

**Corner Relief**:
A short out-and-back notch a Pocket or Profile cuts into each inside corner
its round tool cannot reach, so a square part fits: a **dogbone** along the
corner's bisector, or a **T-bone** along its longer edge (`corner_relief`).
The pass that cuts the final wall cuts the notches as it goes round, at
every level; a separate notch pass cuts only what that pass cannot reach,
such as a Pocket's corners when it leaves Stock to Leave. VCarve's
"Create Fillets".
_Avoid_: Fillet (a fillet is the rounded corner relief removes), overcut
_PureCutCNC_: cornerRelief

**Rest Machining**:
A Pocket that names an earlier Pocket of the same shapes in `rest_of` and
clears only what that Pocket's tool could not reach (corners and slots
narrower than it, and its Stock to Leave), worked out from that Pocket's
tool and stock to leave, never from its toolpath. A Surface Rough may
rest too (a **rest rough**): it names an earlier Surface Rough of the
same models on the same side and cuts, level by level, only what that
rough's tool could not reach, relying on it for how much it cuts and
never for where it moves (S37).
_Avoid_: Rest pocket, cleanup pass, finishing pass, rest milling
_PureCutCNC_: rest regions (Pocket Finish after Pocket Rough)

**Stepover**:
The sideways distance between adjacent clearance passes, expressed as a
percentage of tool diameter.
_Avoid_: Step-over distance, overlap, pass width

**Drill**:
An operation that plunges a tool at one or more points, optionally pecking,
or countersinks them.
It skips a circle smaller than the tool, unless its
`allow_tool_wider_than_hole` is set, since the hole is always the tool's size.
A hole bigger than the bit is a Bore's.
_Avoid_: Hole, bore (a Bore is its own operation)
_PureCutCNC_: Drilling

**Bore**:
An operation that cuts each circular shape bigger than its end mill to the
drawn size: the bit spirals down a helix inside the hole, `pitch_mm` per
turn, to the depth, then cuts one full circle there so the wall is round
and to size. It skips a hole the bit has no room to spiral in, and one
wider than twice the bit, which would leave a core standing (a Pocket
clears that). Fusion's "2D Bore". (changed: maintainer decision 2026-10-24)
_Avoid_: Helical drill, helix (a helix is also an Entry), counterbore, ream
_PureCutCNC_: Drilling, `helical` drill type

**Countersink**:
A Drill cycle (format 21) that opens a conical seat with a V-bit at each
circle: one plunge at the centre to the depth that makes the cone
`diameter_mm` wide at the hole's top, `start_depth_mm` below the stock
top. The depth is derived from the bit's angle, never set, and it is
always written as plain moves. A circle at least as wide as the mouth is
skipped.
_Avoid_: Chamfer, counterbore (a flat-bottomed step, a Bore or Pocket)
_PureCutCNC_: Drilling, `countersink` drill type

**V-Carve**:
An operation (format 20) that drives a V-bit, or a Tapered Ball Nose,
along the medial lines of a shape so the cut width follows the shape
width, in one pass whatever its depth; or, with the offset strategy, in
rings stepping in from the outline.
_Avoid_: Carve, vcarve, chamfer
_PureCutCNC_: V-Carve

**Flat Depth**:
The depth a V-Carve stops at, `flat_depth_mm` (`null` for none), counted
from the start plane. Where the shape is wider than the bit's flanks reach
at that depth, the bit runs along the **floor boundary**, the shape inset
by the bit's half-width there, and the floor inside it is flat: cleared by
the carve's Clearing passes, and by the V-bit itself where they cannot
reach. The depth must fit the bit's cone. An Inlay's `depth_mm` is the
female's flat depth. VCarve's "Flat Depth".
_Avoid_: Max depth (a Photo V-Carve's `max_depth_mm` is a black pixel's
depth), floor depth, clamp
_PureCutCNC_: `maxCarveDepth` (a clamp with no floor clearing)

**Clearing**:
The end-mill passes that clear a V-Carve's or Inlay's flat floor before
the V-bit runs, `clearing`: a list of **clearing passes**, each a flat end
mill with a Pocket's strategy, direction and entry. Each pass clears what
the ones before it could not reach, worked out from their tools, never
their toolpaths, and is a tool run of its own (`op2 (clearing t1)`). An
empty list leaves the whole floor to the V-bit. A V-Carve's needs a flat
depth. VCarve's "Use Clearance Tools", Corbin's "Clearance" toolpaths.
_Avoid_: Clearance (that is the Clearance Height or Strategy), rough, Pocket
(a Pocket is its own operation), rest pass
_PureCutCNC_: none

**Start Depth**:
How far below the stock top a carve begins, `start_depth_mm` (default 0):
the **start plane**, from which every depth of a V-Carve, a Photo V-Carve or
a countersink counts, and where the bit's flanks meet the outline. Above 0
it is the floor of an earlier Pocket, or of a V-Carve's flat floor, that
holds the carve (`start_depth_mismatch` when its depth differs), or of a
pocket cut by another program, which the operation must state with
`start_plane_cleared_externally`; otherwise export refuses it
(`start_depth_uncleared`). An Inlay has none. VCarve's "Start Depth".
_Avoid_: Top offset, Z offset, surface height
_PureCutCNC_: a band's `topZ`

**Inlay**:
An operation (format 22) that cuts both boards of an inlay of a design
from one project, with one V-bit or Tapered Ball Nose: the **female**, a
flat-bottomed V-carved pocket `depth_mm` deep, on the stock, and the
**male**, a plug of the design mirrored in place, left standing by carving
the band round it, on the Inlay's **Male Board**. The plug is turned over
and glued into the pocket, its sloped walls seating in the pocket's, and
the excess planed off. One design and one set of values make both boards.
With a Tapered Ball Nose the design is first rounded for the bit, the same
on both boards (#681). (changed: maintainer
decision 2026-11-02, #498: was one side per operation, chosen by `side`,
so a pair took two projects)
_Avoid_: Insert, female/male V-Carve, side (of an Inlay)
_PureCutCNC_: none (Corbin's Workshop's method)

**Male Board**:
The board an Inlay's male is cut from (format 25), `male_board`: its width
and height (`null`, the stock's) and its own thickness, which must be set
for the male to be cut. The project's stock is the female board. The male
board shares the stock's bottom-left corner, and the origin preset, safe
heights and safety checks apply to it as they do to the stock. Every male
of a project is cut on the one male board.
_Avoid_: Male stock, second stock, plug blank

**Side**:
One of the two faces a two-sided project's stock is cut from (two-sided
functional spec, capability 155): the **top side** or the **bottom
side**. A project has one side (the top, and every project before
two-sided machining) or two, `stock.sides`. Every operation, and every
tab placed for a Profile, belongs to one side. A side is not a board: a
board is another piece of stock, a side is the same stock from its
other face. In code a side is a `Face`, because `Side` is a Profile's
(inside, outside, on the line), and the field is `face`.
_Avoid_: Face (in prose), setup, board, Side for a Profile's side without
saying so

**Top Side**:
The side that is up when the stock is first set up, and the only side of
a project with one. Project space is the top side's: X, Y and Z are
measured as the machine sees the stock before it is turned over
(ADR-0001).
_Avoid_: Front, first side, side A

**Bottom Side**:
The side that is up once the stock is turned over. Its operations are
drawn and cut as the stock then lies: mirrored about the flip line, with
depths measured from the bottom face. Every kind of operation may be on
it but a Photo V-Carve.
_Avoid_: Back, second side, side B, underside (that is a model's)

**Flip Line**:
The centre line of the stock it is turned over about, `stock.sides.two.flip`:
for *Left to right*, the line `x = width / 2`, which runs front to back;
for *Front to back*, the line `y = height / 2`, which runs left to
right. A point on it is where it was after the turn.
_Avoid_: Flip axis, mirror line, fold line

**Turn**:
Turning a two-sided project's stock over about its flip line, once,
between the top side's programs and the bottom side's: a half turn,
so the part is the same part, seen mirrored in plan. The programs, the
report and the setup sheet say it in one line: *Turn the stock over,
left to right, and put it back in the same place. Keep X and Y zero;
set Z zero again.* Work zero is not moved by it (two-sided functional
spec, capability 157). In code `dc_project::Turn`, the one place its
formulas are written.
_Avoid_: Flip (in prose: a flip is the choice of line, `Flip`), mirror
(the turn is a rotation; only its plan is a mirror), rotate

**Alignment Hole**:
One of a pair of holes, mirror images across the flip line, drilled
through a two-sided project's stock from the top side so that dowels
or screws through them put the stock back in the same place after the
turn (capability 159). **Add alignment holes** makes ordinary circles
in a group and one top-side Drill through the stock; DreamCarve does
not drill them into the board underneath.
_Avoid_: Registration pin, dowel hole (the dowel is the user's),
locating hole

**Glue Gap**:
The gap an Inlay leaves under its seated plug, `glue_gap_mm`, 0 or more and
below `depth_mm` (Corbin's "Inlay Fit Adjustment"). The plug's start plane
is `depth_mm − glue_gap_mm` below the male board's top.
_Avoid_: Fit adjustment, clearance

**Plug Depth**:
How far below the plug's start plane the band round it is cut flat,
`plug_depth_mm`, so the plug's base clears the pocket's surface when the walls
mate. The plug's flank engages `depth_mm − glue_gap_mm + plug_depth_mm` from
the male board's top, which must fit the V-bit's cone.
_Avoid_: Plug height

**Cut-out**:
An Inlay's last tool run on the male board (format 23), `cut_out`: a flat
end mill that frees the plug from its board, On line half `margin_mm` out
from the mirrored design, in the band's flat floor, from the floor through
the board, with tabs. Its tab request is for the cut-out of one plug as a
whole: where the board's edge frees the plug and leaves the cut-out as
several open paths, they share the request (#710).
_Avoid_: Plug cutout, profile (it is part of the Inlay, not an operation)

**Boundary**:
Two uses, both naming shapes the user draws. A surface operation's
`boundary` (format 33) is where it cuts, and how deep outside the models'
outline: *To the model's edge* (the default: the models' outline and a
margin for the tool, the margin no lower than the models' **rim**, the
height they have, seen from above, at the nearest point of their outline;
so nothing is cut round upright sides, a rounded edge is cut round down to
its widest line, and a Profile cuts the part out), *Around the model, down
to its base* (the same margin, cut down to the **Floor**), *The whole
stock*, or *Inside shapes*, within the closed shapes of **Cut within** and
out of those of **Keep out of**. An Inlay's is the edge of its male band:
the closed shapes an Inlay's `boundary` lists (format 26): instances, drawn
by the user round the design, whose union is the outer edge of the male's
band in place of the computed edge (`margin_mm` and `outline_rounding_mm`,
which it replaces). Mirrored with the design on the male board, ignored by the
female. Its narrowest band, the least distance from the design to its edge,
stands in for the margin in the band's rules.
_Avoid_: Outline, frame (the "DC" fixture's frame is a drawing that can be
used as one), plug stock offset (Corbin's computed margin)

**Photo V-Carve**:
An operation (format 27) that carves one Bitmap with a V-bit as parallel
grooves whose depth follows the picture's darkness, up to `max_depth_mm`
for black (`invert` swaps black and white): spaced `line_spacing_fraction`
of a full-depth groove's width apart at `line_angle_deg`, with a second set
at right angles for `hatch`, depth read every `sample_mm`, and the bit
lifted `stepover_retract_mm` above the start plane between grooves. VCarve's
"Photo V-Carve"; RasterCarve's engraving, which is a behaviour reference only
(GPL).
_Avoid_: Photo carve, raster carve, engraving (Engrave is its own
operation), heightmap carve
_PureCutCNC_: none

**Surface Rough**:
An operation on models (format 33) that clears the stock above them in
level steps, each level cleared as a Pocket's floor is, with a level added
at every flat wide enough for the tool, leaving a skin (`leave_radial_mm`,
`leave_axial_mm`) for a Surface Finish. An end mill or a ball nose. No
depth: it cuts to its floor.
_Avoid_: Roughing (in general), 3D rough, waterline rough, adaptive
clearing
_PureCutCNC_: surface roughing

**Surface Finish**:
An operation on models (format 33) that follows their surface with the
tool's own shape (ball, flat, V or tapered ball), so the tool touches the
surface and never enters it. Strategies: Parallel (straight passes at an
angle), Waterline and Constant Scallop. A Slope Range limits it to the
steep or the shallow parts; *After roughing* begins it with a Cleanup.
_Avoid_: 3D finish, raster finish (Parallel is the strategy), profile (a
2D operation)
_PureCutCNC_: surface finishing

**Both Ways**:
Cutting alternate passes in opposite senses, each starting where the
one before ended, so the tool stays down instead of lifting back to the
start. A Parallel Surface Finish's Direction *Both ways* (`"both_ways"`)
links its passes nearest end first; a Profile's *Alternate direction*
(`alternate_direction`) does it for its open paths, the last pass in
its Direction, as an Engrave's does. A Surface Rough's and a Pocket's
raster lines go both ways whatever their Direction.
_Avoid_: zigzag, bidirectional

**Carved Surface**:
The surface a carve *on the model's surface* (a V-Carve's
`surface_models`, an Inlay's `surface`) measures its depths from: its
models' surface as the last Surface Finish before it that names them
cut it, raised by that finish's stock to leave. Depths are measured
straight down from it.
_Avoid_: relief top, model top

**Plug Face**:
The male board's top carved to the Carved Surface turned over (mirrored
and upside down, through the one transform that centres the male on its
board), so the seated plug follows the pocket's floor. Cut by copies of
the relief's own Surface Roughs and Finishes over the male's area.
_Avoid_: inverse model, negative

**Glue-up**:
The stop after an Inlay on the model's surface, between the stock's
programs before it and after it (with the male board's between): the
plug is glued in and its back sawn to the stock top. After it the plug
is solid to the stock top over its footprint, and every program after
it is checked so (S34). The programs after it are named `-glued-`.
_Avoid_: stage, second job

**Flush-up**:
The relief's Surface Roughs and Finishes run again after the Glue-up,
bounded to the plug's footprint grown by the finish cutter's diameter,
the finish on its original lines, so the plug ends flush with the
relief.
_Avoid_: re-finish, planing pass

**Waterline**:
The Surface Finish strategy that cuts closed rings at levels a
step-down apart (`step_down_mm`, or from the scallop height for a ball
nose), and at every flat wide enough for the tool, each ring the model's
outline at its level grown by the tool's radius, let down until the tool
touches the surface, but never more than the tool's radius below its
level; a tool taller than it is wide (a tapered ball nose, a V-bit
narrower than 90°) stands out where its flank clears the model above.
Flats and tops are always filled with rings a spacing apart; *Adaptive*
(`adaptive`, on by default) adds rings where the surface between two
levels is shallow. Best on steep sides. Conventional or Climb, never
both ways. Not a Surface Rough's levels, which clear area.
_Avoid_: Contour finish, Z-level finish, waterline rough (a Surface
Rough)
_PureCutCNC_: waterline (a finish strategy)

**Constant Scallop**:
The Surface Finish strategy (`"constant_scallop"`) that spaces its
passes a spacing apart along the surface, not in plan, working in from
the edge of the area it cuts, so the ridges between passes are about as
high on steep parts as on shallow ones. More, shorter moves than a
Parallel. Conventional or Climb, never both ways.
_Avoid_: Constant stepover, scallop finish, spiral finish, offset finish
_PureCutCNC_: constant scallop (a finish strategy)

**Cleanup**:
A Surface Finish's pass before its strategy's (`cleanup`, the panel's
**After roughing**, off by default): along the **walls** and over the
**floors** of the terraces the nearest Surface Rough before it left,
each at its final level, cut with the finish's own tool. Walls take an
end mill or a ball nose, floors an end mill. A recess's walls and the
boundary's edge are not cleaned.
_Avoid_: Rest machining, pencil finish, cleanup operation (it is an
option of Surface Finish, not an operation)
_PureCutCNC_: surface cleanup (an operation of its own)

**After Roughing**:
The panel's name for a Surface Finish's Cleanup switch.
_Avoid_: Using it for a Surface Rough, or for rest machining in general

**Slope Range**:
A Surface Finish's *Slope from* and *Slope to* (`slope_min_deg`,
`slope_max_deg`): it cuts only where the slope of the tool's path over
the surface is within them, 0° flat to 90° upright, both ends included,
an unset end open. Measured on a grid of whole cells, so two finishes
whose ranges meet (a Waterline 45–90°, a Parallel 0–45°) share the
surface with no gap and no overlap. Empty warns (`surface_slope_empty`);
out of 0–90 or upside down is an error (`surface_slope_invalid`).
_Avoid_: Slope filter, steep/shallow mask, angle limit (the Parallel's
`angle_deg` is the passes' direction)
_PureCutCNC_: finish slope min / max

**Scallop Height**:
The height of the ridge a ball leaves between two passes of a Surface
Finish on a flat. Set, it sets the passes' spacing, `2·√(2·R·h − h²)` for
a ball of radius `R`; only for a tool with a ball, and below the ball's
radius.
_Avoid_: Cusp height, stepover (the spacing itself), surface finish
(the quality)

**Floor**:
The lowest a surface operation cuts: its models' bottom, never below the
stock's bottom, raised to the floor of a Pocket whose area holds the
models (a relief in a recess), by a Surface Rough's `leave_axial_mm`,
over a tab to the tab's top, beside a Heightmap to the height its
picture continues at (its nearest edge's), and with the **Boundary** *To
the model's edge* outside a mesh's outline to its rim, never above the
stock top.
_Avoid_: Bottom (of the stock or a model), depth, base

**Kept Material**:
What a surface operation leaves standing: everything outside its
boundary, the shapes it keeps out of (at the stock top, vertical sides,
the tool's whole body kept out), the models it does not name (by their
outline), a recess's walls, a Profile's tabs, and with the **Boundary**
*To the model's edge* the stock outside the models' outline below their
rim, which holds the part until a Profile cuts it out. Outlines and
heights, no solid modelling (ADR-0003).
_Avoid_: Protected area, mask, keep-out zone, island (a Pocket's)

**Engrave**:
An operation that follows an open or closed path with the tool centre on the
line at a fixed depth. Engraving whose width follows the shape with a V-bit is
V-Carve, not Engrave.
_Avoid_: Follow line, trace, scribe
_PureCutCNC_: Follow Line, Carving

**Toolpath**:
The ordered tool motion an operation produces, in project coordinates, before
any post-processor sees it.
_Avoid_: Path, moves, program

**Machining Order**:
Within one operation, whether each closed outline (with its holes) or open
path is cut to full depth before the next (**Full Depth First**), or each pass
is cut across all of them before the next, deeper pass (**Pass First**). It
changes the order of the cuts, never which cuts are made.
_Avoid_: Cut order (for this setting; the cut order is the whole order a
program cuts in: the operations in list order, and within each the
Machining Order, nearest neighbour and containment rules), depth first,
level first, optimisation
_PureCutCNC_: `machiningOrder`; `feature_first` is Full Depth First,
`level_first` is Pass First

**Depth Passes**:
How an operation divides its depth into passes, each at most the
step-down deeper than the last: **Even** (every pass the same depth, a
new operation's) or **Full Steps First** (whole step-downs, the
remainder last, as every operation cut before format 32). The number
of passes is the same either way. Drill pecks are not depth passes.
_Avoid_: Equal steps, stepdown levels, level mode
_PureCutCNC_: none; its `generateStepLevels` is Full Steps First

**Link**:
The tool motion inside an operation between the end of one cut and the start
of the next: a retract to Safe Z (to the Clearance Height between parts),
a rapid and a plunge, or a move that stays down in material the operation
has already cut.
_Avoid_: Transition, traverse, keep-tool-down

**Entry**:
How a Profile or Pocket takes the tool down to each pass depth (`entry`): a
**plunge** straight down at the plunge rate, a **ramp** zigzagging down at
`angle_deg`, or a **helix** spiralling down at `angle_deg`, always in
material the operation removes. A helix that does not fit falls back to a
ramp, and a ramp to a plunge, with a warning. VCarve's "Ramps", Fusion's
"Ramp Type".
_Avoid_: Lead-in (that is the Lead), approach, plunge strategy, ramp-in
_PureCutCNC_: entryStrategy

**Lead**:
An arc tangent to a Profile's path at the start of each pass (lead-in) and,
with `lead_out`, at its end (lead-out), so the tool takes up and leaves the
cut while moving instead of stopping against the wall (`lead`). The Entry
descends before the lead-in starts. VCarve's "Leads", Fusion's "Lead-In"
and "Lead-Out".
_Avoid_: Entry (that is the descent), approach, lead line (straight leads
are out of scope)
_PureCutCNC_: xyLead

**Start Point**:
Where a Profile's cut starts on each closed outline (`start`): `auto`, or
the point of the bit's path nearest the outline's first vertex as drawn
(`first_vertex`) or nearest a project point (`near`). An explicit start
point wins: a Tab Request's distances count from it, a Lead arrives there
or is dropped, and an Entry with no room there falls back rather than
moving it. VCarve's "Use vector start point" and "Start At"; Fusion's
"Entry Positions".
_Avoid_: Seam (the internal point a path is re-seamed at), entry point
(the Entry ends there, it is not the Entry)
_PureCutCNC_: none

**Tab**:
A short bridge of material left uncut on a Profile so the part stays attached
to the stock.
_Avoid_: Bridge, holding tab, clamp (a clamp is a workholding obstacle)

**Placed Tab**:
A tab as the project holds it: on one outline of one feature instance, at a
point in its definition's space, with its own width, height and shape. Every
enabled Profile that cuts that outline rises over it (ADR-0005). A placed
tab on a hole that the user asked for (`--on-holes`, a request's
`on_holes`) **holds its slug**, the waste the hole would free, and records
it in `holds_slug`, so `tab_on_hole` is not repeated for it (#302).
_Avoid_: Tab footprint, tab rectangle (PureCutCNC's world-space form)
_PureCutCNC_: Tab

**Tab Request**:
A Profile's tab setting (count or distances, size, shape, holes or not):
tabs the operation asks for, which are placed on its targets' outlines
with the layout rules before anything is cut, or written as placed tabs by
`dreamcarve tabs`. It is not cut data. With `avoid_corners` each tab it
lays on a **corner**, where the bit's path turns 30° or more within one
bit diameter of the tab's stretch, slides off it.
_Avoid_: Tab spec, tab setting (in prose), auto tabs

**Model Tab**:
A tab on a model's outline in a two-sided project (`model_tabs`;
two-sided functional spec, capability 163): stock left between the model
and the stock standing round it, as wide as its `width_mm` along the
outline and `thickness_mm` thick, centred on the model's edge line. It
belongs to the model, not to a side: the surface operations of both
sides leave it standing, and it is cut off by hand. A placed tab is a
Profile's and has a height and a side; a model tab has a thickness and
neither. In a two-sided project a drawn shape's tabs are model tabs too
(twins-and-through capability 233, decided 2026-12-13): centered in the
stock's thickness, with a shape, and left by every Profile of either
side that cuts the outline, each up to the tab's top face as seen from
its side. The user's word for either is simply **Tab**.
_Avoid_: Placed tab (for a model's or a two-sided shape's), model
bridge, sprue

**Edge Line**:
Where the two sides of a two-sided project meet round a model
(capability 162): along each stretch of the model's outline, from the
highest and the lowest the model reaches there. On a rounded edge,
where the two are one height, it is the model's widest line; on an
upright wall it is the middle of the stock's thickness wherever the
wall crosses it, and otherwise the end of the wall nearest that middle
(the band rule, settled by the maintainer on 2026-12-07: functional
spec, open question 11). With the boundary *To the model's edge* each
side's surface operations cut round the model down to it. A one-sided
project's surface operations stop at the **rim** instead.
_Avoid_: Parting line, equator, rim (the rim is the one-sided height,
the model's height seen from above at its outline)

**Past the Edge Line**:
How far below the edge line a two-sided project's surface operation
cuts round the model, `past_edge_mm`, 0 by default: more overlaps the
two sides, so no fin is left; less than 0 stops short and leaves a
band of stock between them, a skin. Read only with the boundary *To
the model's edge* in a two-sided project.
_Avoid_: Overlap, overcut, depth past

**Skin**:
A web of stock, round a model in a two-sided project, that the two
sides leave between them when they do not meet (a negative *Past the
edge line*), or that a Profile leaves under its cut (an onion skin).
Like a tab, it holds the part in the stock; the never-loose check
counts a web of 0.2 mm or more (S29).
_Avoid_: Web (in prose, for this), membrane, flange

**Tool**:
A cutter with geometry (diameter, type, angle, flutes) and feeds for a given
material, optionally with its vendor and the vendor's product id. A project
embeds copies of the tools it uses.
_Avoid_: Bit, cutter, end mill (that is one tool type)

**Tapered Ball Nose**:
A tool type (format 28): a cone of `taper_angle_deg` **per side** capped
by a ball of `tip_diameter_mm` tangent to it, with a `flute_length_mm`
past which the shank rubs. Its `diameter_mm` is the cutting diameter, as
for every tool: where the cone reaches it the bit is a cylinder, so its
flank may be engaged no deeper than the lower of the flutes and that
height. Its width at any height is derived from the four.
V-Carve and Inlay cut with it in place of a V-bit; a Photo V-Carve and a
countersink do not. Above its **tangent height**, `tip radius × (1 − sin
taper)`, it cuts as a V-bit of twice its taper whose point lies below the
real tip; below, the ball cuts, so a carve's floor has a fillet and its
corners are soft below the surface, and an Inlay rounds its design for
the bit.
_Avoid_: TBN in user-facing text, tapered mill (Fusion's name, which
includes flat and bull tips), included angle (a V-bit's convention)
_Fusion_: tapered mill with a ball tip (`RE = DC/2`, or in vendors'
libraries `DC` the cutting diameter and the ball `2·RE`); _Vectric_: Tapered
Ball Nose

**Tool Library**:
The user's app-level collection of tools, kept outside any project, from which
tools are picked and copied into a project. Can be populated by importing a
manufacturer or third-party tool database.
_Avoid_: Tool database, tool catalogue, tool list

### Output

**Post-processor**:
The description of how a controller wants its G-code written: header, footer,
comment style, arc support, tool-change and coolant commands. DreamCarve
bundles versioned definitions of them; a project names one by id and
definition version and holds only the user's post-processor settings
(ADR-0004).
_Avoid_: Machine definition, post, driver
_PureCutCNC_: MachineDefinition

**Machine Origin**:
The explicit transform from project coordinates to the controller's
coordinates, including where XY zero and Z zero sit on the stock.
_Avoid_: Datum, zero (alone), offset

**Work Zero**:
The point on the stock where you set X, Y and Z zero on the machine, as the
Machine Origin places it: the user's word for it, in the app and the book
(allowed by the maintainer, 2026-12-13).
_Avoid_: Datum, home (a machine position)

**Through-cut Allowance**:
The explicit, per-operation distance a cut may go below the stock bottom, so
a part can be freed into a spoilboard. Zero unless the user sets it. A depth
of Through goes to the stock bottom and on by it; To the Middle goes past
the middle by it.
_Avoid_: Overcut, extra depth, cut-through

**Through**:
A depth that is the stock's thickness, so the cut goes on to the
through-cut allowance below the far face; it follows the thickness.
_Avoid_: Full depth, cut-through, stock depth

**Leave**:
A depth that stops a set distance above the far face of the stock, a skin,
whatever the thickness.
_Avoid_: Onion skin (the book's word for what it leaves), Stock to Leave (a
wall's)

**To the Middle**:
In a two-sided project, a depth to half the stock's thickness and past it by
the through-cut allowance, so an operation and its twin meet in the middle;
it follows the thickness.
_Avoid_: Half depth, mid-point, meet depth

**Twin**:
One of two operations, one on each side of a two-sided project, whose
settings are kept equal but for each one's side, name, on/off, place in the
list and tabs.
_Avoid_: Linked operation, mirror operation, pair, copy (a copy is not
linked), Linked Copy (instances of one definition)

**Safe Z**:
An operation's height above the stock (`safe_z_mm`) at which rapid moves
between the cuts of one part travel. Without a Clearance Height, moves
between parts and operations travel at it too. Fusion calls it the
retract height.
_Avoid_: not the Clearance Height; not the Retract Height, a Drill's lower plane (retract alone is the per-move lift)

**Clearance Height**:
The project's height above the stock (`heights.clearance_mm`) for moves
between parts, between operations, at a tool change and at the end; at
least every enabled operation's Safe Z (#283). VCarve's Clearance gap (Z1).
_Avoid_: Safe height, rapid height

**Tool-change Machine Z**:
A height in machine coordinates (`heights.tool_change_machine_z_mm`), below
0, that the program lifts to with `G53 G0 Z` before each tool-change stop
and at the end, on grblHAL, GRBL (#283) and LinuxCNC (#306). Needs a homed machine.
_Avoid_: Home Z, tool-change height (that is a sender's setting)

**Park Point**:
Where the program ends in XY (`heights.park`), reached at the Clearance
Height before the Tool-change Machine Z lift (#283). VCarve's Home
position without its Z.
_Avoid_: Home position (VCarve's has a Z), end point

**Retract Height**:
In a Drill, the height `retract_mm` above the stock top, capped at Safe Z,
where each hole's plunge starts and a full-retract peck lifts to. A
canned cycle's `R` plane.
_Avoid_: Retract plane, R plane, clearance
_PureCutCNC_: retractHeight

**Peck**:
One plunge of a Drill that stops short of the hole's depth, followed by a
lift to clear chips: to the Retract Height (full) or by a small gap (chip
break). Peck depths count from the Retract Height, as a canned cycle's
from `R`: peck k ends `k × peck_depth_mm` below it, or at the hole's depth.
_Avoid_: Step, pass (a pass is a depth level of a cutting operation)

**Dwell**:
A timed pause with no motion: at the bottom of a Drill plunge (`dwell_s`),
or while the spindle reaches speed. Written as `G4`.
_Avoid_: Delay, wait

**Canned Cycle**:
A controller's one-line drilling cycle (`G81`, `G82`, `G83`, `G73`) that
stands for a whole hole's moves. Written for a Drill only when the project
sets `use_canned_cycles` and the controller's motion for it is the Drill's
toolpath; otherwise the hole is written as plain moves (Expanded).
_Avoid_: Drill cycle (that is the Drill's `cycle` setting), fixed cycle
_PureCutCNC_: cannedCycles

### The app

**Step**:
One of the six parts of a job in the app, in their fixed order: Design,
Stock, Tools, Operations, Simulate, Export. A step is empty, complete, or needs
attention; the state is computed from the project and its findings, never
stored.
_Avoid_: Stage, phase, page, tab, wizard step (no step is locked); pass (a
pass is a depth level of a cutting operation)

**Rail**:
The column of step buttons at the window's left edge, each with the mark of
its step's state, with Warnings, Appearance and Help pinned under them.
_Avoid_: Sidebar, navigation bar, toolbar

**Step Panel**:
The panel beside the rail that shows the current step's content: the Design
Tree, the stock and origin, the tools, the operations list, the simulation's
rows and result, or the export.
_Avoid_: Side panel, Project Settings, CAM panel (the panels it replaced)

**Inspector**:
The panel at the window's right that edits what is selected in the current
step: a selection's Properties, a tool, or an operation. Absent when nothing
is selected.
_Avoid_: Properties panel (Properties is what it shows for shapes), editor
panel, sidebar

**Start Screen**:
What the Viewport's place shows while the project has no shape, picture or
operation: New from drawing, New from picture, Open, the examples and the
recent files.
_Avoid_: Empty state, welcome screen, home, launcher

**Side Switch**:
The two-way control, **Top** and **Bottom**, shown in a two-sided
project at the right of the Operations, Simulate and Export steps'
titles and over the 2D Viewport, which says which side is being looked
at (capability 156). One state, `App::face`, never saved. On the
Simulate step the playback drives it, and pressing it seeks.
_Avoid_: Face toggle, side tab, flip button

**Design Tree**:
The list of a project's feature instances, tabs and pictures, on the Design
step.
_Avoid_: Layer panel, object list
_PureCutCNC_: FeatureTree

**Viewport**:
The 2D view of the stock from above, with the shapes, the pictures, the
tabs and the toolpaths. On the Simulate step its place is taken by the 3D
view of the simulated stock.
_Avoid_: Canvas, sketch view
_PureCutCNC_: SketchCanvas

**Toolpath Visibility**:
The per-operation and per-move-kind display toggles of the Viewport (cuts,
rapids, plunges, direction arrows, start points, tab marks). View state, not
project data: never saved in the project and never undone.
_Avoid_: Layers (the button that opens the toggles is labelled Layers; the
drawing has no layers of its own)
_PureCutCNC_: ToolpathVisibility

### Simulation

**Simulation**:
The stock as every enabled operation's tool runs leave it, cut in the
order the programs cut them, each with its tool's shape (phase 6). A
reader: it takes the toolpaths export writes and gives nothing back, so no
program depends on it (S22).
_Avoid_: Preview (the toolpath preview is the 2D Viewport's and
`--preview`'s), render, verify (it proves nothing about the machine)
_PureCutCNC_: simulation, "Simulate"

**Heightfield**:
The simulation's stock: a grid of cells over the board, each holding one
height and the tool run that lowered it last. It cannot hold an undercut,
which no operation here makes (ADR-0003).
_Avoid_: Heightmap (a model made from a grayscale image; the picture
`simulate --out` writes is a heightmap *of* the heightfield), mesh, voxels
_PureCutCNC_: HeightfieldGrid

**Cell**:
One square of the heightfield. A wall's position is true to within one
cell, and a depth is true at a cell's centre.
_Avoid_: Pixel (a pixel is a picture's), voxel, sample

**Quality**:
How many cells the stock is divided into: Draft, Standard or Fine, 512,
1024 or 2048 along the board's longer side.
_Avoid_: Resolution (a number of cells, not a named choice), detail (a
V-Carve's and a Photo V-Carve's setting)

**Bed**:
The flat surface the simulated stock stands on, at the stock's bottom,
reaching a little past it. It shows where a cut goes through.
_Avoid_: Spoilboard (the bed is a drawing aid; nothing models the real
spoilboard), table, floor (a floor is a pocket's)

**Playback**:
The simulation shown at a moment of the job: the stock as the moves up to
then leave it, and the tool where it is. The **transport** plays, pauses
and scrubs it.
_Avoid_: Animation, replay

**Design Surface**:
What the operations ask the finished stock to be: for each cell, the
lowest height any enabled operation asks for there, with tabs raised. A
2.5D operation asks for its shapes at its depth; a Surface Finish asks
for its models' surface where it cuts, raised by its stock to leave; a
Surface Rough asks for nothing, since it leaves a skin on purpose (phase
7). Beside it the design holds what must stay: the height of every
visible model, and the stock top over the shapes a surface operation
keeps out of. Built from the project, never saved, and used only to find
uncut material and gouges.
_Avoid_: Model (a model is what the user imports; the design surface is
worked out from the operations), part, target surface

**Uncut Material**:
A place where the finished stock stands above the design surface by more
than a threshold: the corners a round bit leaves in a square pocket, a
pocket too narrow for its tool, and after a Surface Finish the foot of a
steep wall its ball could not enter or a groove narrower than its tool.
Reported, never a warning.
_Avoid_: Rest material (that names what a later tool is meant to remove),
leftover, excess; gouge (the opposite)

**Gouge**:
A place where the finished stock is lower than what must stay, a model's
surface or a shape a surface operation keeps out of, by more than a
threshold (0.1 mm unless changed): a Pocket drawn across a model, a later
operation cutting what a finish left. Named by the operation that cut it.
A model's height is taken as the lowest within one cell, so a wall true
to within a cell is not one. Found only when the simulation is built;
reported in the Simulate step and by `simulate`, never a warning and
never a gate on export (S22).
_Avoid_: Overcut (a through-cut allowance cuts past the stock on
purpose), collision (that is the tool's body or holder, which nothing
models), dig-in, uncut material (the opposite)
