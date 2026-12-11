# Models

A **model** is a 3D shape in the project: the part you mean to carve,
seen from above. It is either a **mesh**, the triangles of an STL, OBJ
or 3MF file from a modelling program, or a **heightmap**, a grayscale
picture whose brightness is height. A Surface Rough and a Surface
Finish cut models ([Surface Rough](surface-rough.md), [Surface
Finish](surface-finish.md)); a Profile can cut round a model's outline
as round any shape, with tabs.

The project keeps its own copy of every model, so a `.dcv` file opens
and cuts on a computer that has never seen the file the model came
from. It also remembers that file, so a model can follow its file when
you change the design ([Linked models](linked-models.md)).

[Carve a relief](../quick-start/relief.md) and [Carve a lake from a
picture](../quick-start/lake.md) take a model from file to programs.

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
| `.png`, `.jpg`, `.jpeg` | A picture: a backdrop or a Photo V-Carve ([Images](images.md)). As a model only when you ask: **Add as a model instead…** at the foot of the picture sheet, **New from model…**, or on the command line `--depth` |

Both kinds open the **model sheet**: the file, a line of facts (*STL ·
2 432 triangles · 1 body · 60 × 60 × 8 mm*), the model in 3D as it will
stand, and what the file does not say. Drag the preview to turn it; a
mesh is drawn as it is, so you can turn it over and look at its
underside. Its one
button says what it adds: *Add 1 model*, *Add 2 models*, or *Create
project*. It is off, with the reason as its tooltip, until everything
it needs is set.

![The model sheet on the relief's STL: the file, the line of facts, the shaded tile, and How it stands with Units Millimetres, Up Z and Flip over](../quick-start/figures/app/relief-01-sheet.png)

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
**Millimetres**, **Centimetres**, **Metres**, **Inches** and **Feet**,
and `model add` and `init` refuse such a file without `--units`:

| Units | `--units` | Each number of the file is |
| --- | --- | --- |
| Millimetres | `mm` | 1 mm |
| Centimetres | `cm` | 10 mm |
| Metres | `m` | 1000 mm |
| Inches | `inch` | 25.4 mm |
| Feet | `ft` | 304.8 mm |

A 3MF states its unit, and the sheet shows *From the file*. Look at
the facts line, which gives the size the unit you chose comes to: a
part 3.2 units wide is likely inches, one 80 units wide millimetres,
and one 0.32 units long, from a program that models in metres, is
320 mm. When the size comes to less than 1 mm or more than 3 m on its
longest side the sheet says so under Units; it is a hint that the unit
is wrong, and the model can still be added. A project `init` makes
round a mesh in inches or feet is shown in inches, and round the
others in millimetres.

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
bottom's depth, **Centre in thickness**, which moves the model up or
down so that as much stock is left above it as below it, and a line that
reads back the stock above the model and below it
([Placing a model in the thickness](two-sided.md#placing-a-model-in-the-thickness)).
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

A colour picture is converted to gray by luminance, and the sheet says
so.

## Contour heightmaps

A **contour heightmap** is a heightmap made from an SVG's filled
regions, a layered map drawn as stacked filled shapes, one height a
layer. DreamCarve keeps the regions as vectors and works out the height
at every point from them, so each floor is exactly its height and each
wall stands where the drawn line is, within 0.01 mm.

Regions are told apart by their fill colour, their top-level group,
each path, or each file (**Group by**). They are spaced evenly over the
**Depth** below the **Top**, going up (each region painted over another
stands higher) or, with **Invert**, going down. Round the drawing a
**Band margin** lets the outermost layer reach past its contour, with
round corners, and beyond that the **Rest** stands at the model's bottom
or at its Top. A level that would stand above the stock top or below its
bottom is an error that stops export (`contour_depth_out_of_stock`); it
is never moved into the stock.

<!-- TODO(slice 41): Adding one from the model sheet and `model add`, the
regions list, custom heights, one file a layer, and updating; with
pictures of the sheet and the drawn solid. -->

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
(colours, materials, the extensions by name). A 3MF that *requires* an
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
  the operation warns `surface_open_mesh`. Repair it in the modelling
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
