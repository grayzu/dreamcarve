# Models

A **model** is a 3D shape in the project: the part you mean to carve,
seen from above. It is either a **mesh**, the triangles of an STL, OBJ
or 3MF file from a modeling program, a **heightmap**, a grayscale
picture whose brightness is height, or a [contour
heightmap](#contour-heightmaps), an SVG's stacked filled regions each at
one height. A Surface Rough and a Surface
Finish cut models ([Surface Rough](surface-rough.md), [Surface
Finish](surface-finish.md)); a Profile can cut round a model's outline
as round any shape, with tabs.

The project keeps its own copy of every model, so a `.dcv` file opens
and cuts on a computer that has never seen the file the model came
from. It also remembers that file, so a model can follow its file when
you change the design ([Linked models](linked-models.md)).

[Carve a relief](../quick-start/relief.md), [Carve a lake from a
picture](../quick-start/lake.md) and [Carve a layered
map](../quick-start/layered-map.md) take a model from file to programs.

## Adding a model

| From | In the app | From the command line |
| --- | --- | --- |
| A new project | **New from model…** on the start screen, or **File ▸ New Project from Model…** | `dreamcarve init <file>` |
| An open project | **Add model** on the Design step, or **File ▸ Add Model to Project…** | `dreamcarve model add <project> <file>` |
| A dropped file | Drop an STL, OBJ, 3MF or TIFF on the window | |

The file's extension says what it is:

| File | Read as |
| --- | --- |
| `.stl` (binary or text), `.obj`, `.3mf` | A mesh |
| `.tif`, `.tiff` | A heightmap: 8- or 16-bit gray, or 32-bit floating-point or signed heights |
| `.svg` | A [contour heightmap](#contour-heightmaps). Dropped on the window, or given to the drawing entry points, an SVG is a drawing |
| `.eps`, `.ps`, `.dxf` | Refused by name: save a layered map as SVG ([below](#eps-postscript-and-dxf)) |
| `.png`, `.jpg`, `.jpeg` | A picture: a backdrop or a Photo V-Carve ([Images](images.md)). As a model only when you ask: **Add as a model instead…** at the foot of the picture sheet, **New from model…**, or on the command line `--depth` |

Both kinds open the **model sheet**: the file, a line of facts (*STL ·
2 432 triangles · 1 body · 60 × 60 × 8 mm*), the model in 3D as it will
stand, and what the file does not say. Drag the preview to turn it; a
mesh is drawn as it is, so you can turn it over and look at its
underside. Its one
button says what it adds: *Add 1 model*, *Add 2 models*, or *Create
project*. It is off, with the reason as its tooltip, until everything
it needs is set.

![The model sheet on the relief's STL: the file, the line of facts, the shaded tile, and How it stands with Units Millimeters, Up Z and Flip over](../quick-start/figures/app/relief-01-sheet.png)

A new model lands with the file's origin at the stock's bottom-left
corner and its highest point at the stock top. You can add it before
you set the stock's thickness, as you add a drawing: until there is a
thickness the stock top is taken at the stock's bottom, and when you
set the thickness on the Stock step the model rises with the top, so
its **Top** is what you left it at. Nothing is generated until the
thickness is set; the Stock step's Thickness field says so. *New from
model…* and `init` size the stock round the model, with a 10 mm margin,
and make it as thick as the model is tall.

## Units and up

An STL and an OBJ hold numbers with no unit. DreamCarve does not guess
a size: **Units** is outlined in the sheet until you choose one of
**Millimeters**, **Centimeters**, **Meters**, **Inches** and **Feet**,
and `model add` and `init` refuse such a file without `--units`:

| Units | `--units` | Each number of the file is |
| --- | --- | --- |
| Millimeters | `mm` | 1 mm |
| Centimeters | `cm` | 10 mm |
| Meters | `m` | 1000 mm |
| Inches | `inch` | 25.4 mm |
| Feet | `ft` | 304.8 mm |

A 3MF states its unit, and the sheet shows *From the file*. Look at
the facts line, which gives the size the unit you chose comes to: a
part 3.2 units wide is likely inches, one 80 units wide millimeters,
and one 0.32 units long, from a program that models in meters, is
320 mm. When the size comes to less than 1 mm or more than 3 m on its
longest side the sheet says so under Units; it is a hint that the unit
is wrong, and the model can still be added. A project `init` makes
round a mesh in inches or feet is shown in inches, and round the
others in millimeters.

**Up** is which of the file's axes points out of the stock: Z, as
DreamCarve's is, or Y or X for a file that comes in lying on its side.
Many programs that work with Y up export that way. **Flip over** turns
the model upside down, so its underside is carved. On the command line
these are `--up z|y|x` and `--flip`.

## Several bodies

A 3MF can place several objects, or one object several times. Each of
its build items is a **body** and becomes a model of its own (an STL or
an OBJ is read as one body), the bodies keeping
their places relative to each other, the highest at the stock top; they
are added as a group. The sheet's button counts them (*Add 3 models*).
One model is one body, so each can be cut by its own operations.

## Placing a model

A model is placed like a shape: select it on the Design step and move
it with the arrow keys, a drag, or **X** and **Y** in its Properties. Its
outline from above is what the Viewport draws, tinted by height, and
what the handles hold. What is not like a shape is in its own
Properties section, **Model** for a mesh and **Heightmap** for a
picture:

![A model's Properties: Size X, Y and Z with the lock, Top with the bottom's depth under it, Turn X and Turn Y with their quarter-turn buttons and Reset, Units, Up, Flip over, and Source with its buttons and Update automatically](../quick-start/figures/app/relief-02-properties.png)

| Row | Does | Command line |
| --- | --- | --- |
| **Size X**, **Size Y**, **Size Z** | The model's size along its own axes. With the lock closed the whole model scales with any of them. Open the lock and **Size Z** changes the height alone, which is how a relief too deep for your board is made shallower; X or Y then scale the plan together and leave the height. The top stays where it is | `model set --size-x`, `--size-y`, `--size-z`, with `--unlock` |
| **Top** | How far the model's highest point is below the stock top; 0 puts it at the stock top. The model moves in Z and keeps its height. The depth of its bottom is shown under it | `--top` |
| **Turn X**, **Turn Y** | A turn about X and then Y through the middle of the model, in degrees, with −90° and +90° buttons, for a model that came in lying on the wrong face. **Reset** puts both back to 0 | `--turn-x`, `--turn-y` |
| **Units**, **Up**, **Flip over** | As in the sheet | `--units`, `--up`, `--flip true\|false` |
| **Source** | The file and its state ([Linked models](linked-models.md)) | `model list` |

A top above the stock top is allowed: what stands above the stock is
air and is not cut, and a warning says so (`model_above_stock`). So is a
bottom below the stock bottom (`model_below_stock`): no operation cuts
below the stock bottom, so that part of the model is not made.

In a project cut from [two sides](two-sided.md) both are errors
(`model_outside_stock`), since both faces of the model are cut: the
model must lie inside the stock. Its Properties then add, under the
bottom's depth, **Center in thickness**, which moves the model up or
down so that as much stock is left above it as below it, and a line that
reads back the stock above the model and below it
([Placing a model in the thickness](../reference/two-sided.md#placing-a-model-in-the-thickness)).
A heightmap is its own flat base when seen from the bottom side.

When you change the stock's thickness on the Stock step, each model
keeps its top where it is. A hand edit of `thickness_mm` in the file
does not: models are placed from the stock's bottom, so run `dreamcarve
model set <project> <model> --top 0` after one.

## Heightmaps

A heightmap's brightness is its height. Its settings, in the sheet and
in its Properties:

![A heightmap's Properties beside its picture on the Design step: Width and Height with their link, Top, Depth, Invert, Curve, Smoothing, and Source](figures/app/model-heightmap-properties.png)

| Setting | Default | Means | Command line |
| --- | --- | --- | --- |
| **Width**, **Height** | none: Width is needed | The picture's size on the stock. With the link closed one follows the other by the picture's proportions | `--width`, `--height` |
| **Top** | 0 | How far the model's highest point is below the stock top. 0 is the stock top; below 0 stands above the stock, which is air and is warned of. Changing it moves the model and keeps its Depth | `--top` |
| **Depth** | none: needed | How deep the relief is, from its highest point to its lowest: above 0. Changing it keeps the Top and moves the bottom. On an 18 mm stock, Top 0 and Depth 5 carve from 18 mm down to 13 mm | `--depth` |
| **Invert** | off | Off, white is the highest point and black the lowest, as for a terrain tile; on, white is the lowest, as for a depth chart that draws deep water light. The model stays where it is | `--invert` |
| **Curve** | 1 | How brightness becomes height: 1 is a straight line, as a measured chart wants. From 0.1 to 10, a gamma, for a picture drawn to look even | `--gamma` |
| **Smoothing** | 0 | A blur before brightness becomes height, as a radius in the picture's pixels, 0 to 50. For a noisy scan, or to hide the steps between an 8-bit picture's 256 levels | `--smoothing` |

**Beside the picture** the surface continues flat at the picture's
edge height: each point outside takes the height of the nearest point
of the picture's edge, and beyond a corner the corner pixel's. So a
surface operation round the model finishes the margin round the
picture at the edge's height rather than cutting it down to the
model's bottom, and the simulation counts the margin a finish reaches
as model, except where another operation, a cut-out or a Pocket, cuts
it on purpose. A
mesh continues the same way, at its rim, for a surface operation whose
boundary is *To the model's edge*, the default ([Surface
Rough](surface-rough.md#boundary)); with the other boundaries its
outline is where it ends.

The stored picture is never changed: the curve and the smoothing are
applied whenever the model is read. A 16-bit picture has 65,536 levels
and needs little smoothing; an 8-bit one may show terraces on a gentle
slope without it.

A TIFF of 32-bit floating-point or signed heights, as elevation data
often is, is spread from its least value (black) to its greatest
(white). The sheet and Properties show that range, *Values −14.2 to 0
in the file*, so you can tell what black and white stand for. A
cell marked as having no data (the file's no-data value, or not a
number) is taken as the lowest, and the sheet counts them. A float or
signed TIFF stored white-is-zero is refused.

A color picture is converted to gray by luminance, and the sheet says
so.

## Contour heightmaps

A **contour heightmap** is a heightmap made from an SVG's filled
regions: a layered map drawn as stacked filled shapes, one height a
layer, such as a lake chart or a mountain. DreamCarve keeps the regions
as vectors and works out the height at every point from them, so each
floor is exactly its height and each wall stands where the drawn line
is, within 0.01 mm. [Carve a layered map](../quick-start/layered-map.md)
takes one from file to program.

### Adding one

The model entry points read an SVG as a contour heightmap: **Add model**
on the Design step, **File ▸ Add Model to Project…**, **New from
model…**, and `dreamcarve model add`. The drawing entry points keep
reading it as shapes: **File ▸ Add Drawing to Project…**, **New from
drawing…**, `dreamcarve init`, and an SVG dropped on the window. A
dropped SVG's sheet has **Add as a model instead…** at its foot, which
opens the model sheet on the same file.

The model sheet shows the model in 3D as it will stand, drawn from its
regions, and a line of facts: how many files, the page's size, and how
many regions, loops and vertices the drawing has. A file with no physical size (`px` or none)
is read at 96 per inch, and the facts line says so. Shapes with no fill,
text and pictures are listed in a note and left out.

<!-- TODO(v0.7.1 pictures): the model sheet on the generated pond, going
up, with Regions and heights folded. -->

| Setting | Default | What it does |
| --- | --- | --- |
| **Width** | the page's | The page's width on the stock; the height follows the drawing's proportions. |
| **Top** | 0 | How far the highest level is below the stock top, as a picture heightmap's. |
| **Depth** | 6 mm | From the highest level to the lowest. The levels are spaced evenly over it. |
| **Invert** | off | Off, *Regions go up*: each region painted over another stands higher. On, *Regions go down*: each stands deeper. |
| **Group by** | see below | How the filled shapes are told apart into regions. |
| **Band margin** | 0 | How far the outermost layer reaches past the drawing's outer edge, with round corners. |
| **Rest** | going up *Cleared to the bottom*, going down *Left at the Top* | What stands beyond the model's outline. |

**Why up by default.** The file does not say whether a region painted
on top is higher or deeper, so the sheet guesses up and shows it at
once: a lake drawn as stacked sheets, lowest first, and a mountain
drawn either way read right. A lake drawn as nested shapes, largest
first, comes out as a hill: turn **Invert** on.

**Group by.** *Color* makes one region of each fill color (after CSS
classes and styles), *Layer* one of each top-level group (an Inkscape
layer; shapes outside any group are *No layer*), *Shape* one of each
shape, and *File* one of each file. The sheet starts at *File* for
several files; for one, *Color* when the drawing has more than one
fill color, else *Layer* when it has more than one group, else
*Shape*.

**Band margin and the Rest.** With a margin over 0 the outermost layer
reaches that far past the drawing, its corners round, as an Inlay's
band does. Beyond that the surface stands at the **Rest**: cleared to
the model's bottom, or left at its Top. With the defaults the outermost
contour is always a step: going up the Rest is one level below the
lowest layer, and going down the land round the drawing is one level
above the outermost layer. A Surface Rough's boundary decides how much
of it is cut: *To the model's edge* cuts a ring one pass wide round
the outline down to the Rest, and **The whole stock** clears all of the
rest of the board to it ([Surface Rough](surface-rough.md)).

*Going up.* An 18 mm board, Top 0, Depth 5, five nested layers, Band
margin 3 mm, Rest cleared, roughed with *The whole stock*: six levels
1 mm apart, the summit at the stock top, the lowest layer 4 mm down
reaching 3 mm past its contour, and the rest of the board cleared to
5 mm down.

*Going down.* The same with Invert on and Rest *Cleared to the bottom*:
a band 3 mm wide round the shoreline at the stock top, the layers 1 to
5 mm down, and the rest cleared to 5 mm down: a dish with a rim. With
the default Rest, *Left at the Top*, nothing round the lake is cut.

### Regions and heights

Under the settings, a line says how many regions there are and whether
they are spaced evenly. **Regions and heights**, folded until you open
it, lists each region in stacking order, bottom first: its swatch, its
name, how many loops and how large it is, **Include**, and its height
**Below top**. The arrows move a region up or down the stack; **Reverse
order** turns the stack over, for files listed top first. Order says
which region covers which; Invert keeps the order and turns the heights
over. A region left out is as if it were not drawn: what is beneath it
shows, and the levels are spaced again. The last region cannot be left
out.

Typing a height in **Below top** turns **custom heights** on: every
region keeps the height it had, and the one typed moves. The Rest has a
row of its own, *Rest of the stock*. A height typed past the Top or the
bottom extends the range, Top or Depth reading back the new end, and
the others keep their heights. **Space evenly** turns custom heights
off again.

A custom height belongs to its region, not to its place: it follows
the region through a reorder, and a region left out and included again
comes back at its own height. It is kept as a place in the range, from
0 at the Top to 1 at the bottom, so a new **Top** moves every height by
the same amount, a new **Depth** scales them about the Top, and
**Invert** turns them over. Changing **Group by** spaces the levels
evenly again.

### After it is added

Every setting is in the model's Properties under the same names, each
change one undo step that the toolpaths follow. **Regions and heights**
is folded there too. A level that would stand above the stock top or
below its bottom is an error that stops export
(`contour_depth_out_of_stock`), named at the field or the region's row;
it is never moved into the stock. The Viewport and Simulate draw the
model as the solid its regions make: each terrace flat at its height,
each wall upright on its drawn line, the outline's sides down to a flat
base.

<!-- TODO(v0.7.1 pictures): Properties of the pond with Regions and
heights open, a custom height typed; the pond in Simulate. -->

A contour heightmap is a heightmap in every other way: it is placed and
linked to its file as any model is, cut by a Surface Rough and a Surface
Finish, and in a [two-sided](two-sided.md) project it is its flat base
from below and carries no model tabs.

### One file a layer

A map that comes as one file a layer is one model: choose every file at
once with `dreamcarve model add <dcv> L1.svg L2.svg …`. The files are
taken in natural name order (`L2` before `L10`), one region a file,
Group by *File*; reorder them in **Regions and heights**. Every file
must be on the same page, within 0.01 mm, or it is refused naming the
two pages (`contour_files_page_differs`). Each file is a source of the
model.

### EPS, PostScript and DXF

DreamCarve reads layered maps as SVG only. An `.eps`, `.ps` or `.dxf`
given to a model entry point is refused by its name, before it is
read. Most layered maps also come as SVG. If yours does not, open it in
a free vector program you run, such as Inkscape (**File ▸ Open**, then
**File ▸ Save As… ▸ Plain SVG**), and add the SVG. A DXF given to **Add
Drawing** is read as shapes, as always.

## Limits

DreamCarve refuses, with the reason, rather than read a file too large
to handle:

| | Limit |
| --- | --- |
| A mesh | 2,000,000 triangles |
| A 3MF's model part | 192 MB, checked before it is unpacked; XML nested more than 128 deep, an element of more than 96 attributes, and a document type declaration are refused |
| A picture | 8192 pixels a side |

A 3MF that uses extensions DreamCarve does not read, and does not
require them, is read as meshes, and the sheet lists what was left out
(colors, materials, the extensions by name). A 3MF that *requires* an
extension DreamCarve does not read is refused, as the 3MF specification
says, since such a file cannot be read correctly without it:
DreamCarve reads the core specification only, none of the extensions
(materials, production, slice, beam lattice and the others). The
refusal names the extension, the prefix the file uses and its
namespace, *the 3MF file requires the production extension (prefix
`p`, namespace …), which DreamCarve does not read*. Save it again without that extension in the program
that made it, or as STL. A
text STL that is not closed, a binary STL of the wrong length and a 3MF
with no model part are refused as unreadable.

## What a model cannot be

DreamCarve cuts from above, with three axes. What is cut of a model is
what can be seen from straight above; ADR-0003 records why. What is
*drawn* is the whole model: the preview and the
[Simulate step](simulation.md#the-model-layer) show its underside and
its overhangs as they are, so you can see what the cut will not reach.

- **Overhangs are cut as walls.** Whatever is under an overhang, the
  underside of a mushroom's cap or the space under a bridge, cannot be
  reached from above and is left standing to the stock below it. The
  sheet says *Parts of this model are hidden from above and will be cut
  as walls*. Turn the model so the face you want is up, or cut it from
  [two sides](two-sided.md): the bottom side cuts what is seen from
  below. What neither face can see is still left as walls.
- **Holes in the skin.** A mesh with missing faces is cut as it is seen
  from above, and where a level's outline does not close the whole
  outline is kept, so nothing is cut into the model; more is left than
  on a sound mesh. The sheet says *This mesh has holes in its skin*, and
  the operation warns `surface_open_mesh`. Repair it in the modeling
  program and update.
- **A model is not a shape.** Its outline is made from the model, so it
  cannot be node-edited, joined, offset, filleted or used in a boolean;
  those commands are off on it, with the reason. To cut round a model
  with a margin, draw a shape round it.
- **Flat files are refused**: a mesh with no height.

## The command line

`dreamcarve model add`, `list`, `set`, `update` and `relink`, and
`dreamcarve init` on a model, are in the [command
reference](overview.md#dreamcarve-model). How a model is stored in the
project file is in [The project file](project-file.md#models).
