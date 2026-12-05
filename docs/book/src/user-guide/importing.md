# Importing drawings and pictures

DreamCarve does not draw. A project starts from a file made elsewhere: a
**drawing** of outlines (SVG or DXF), which the operations cut along or
inside, a **picture** (PNG or JPEG), which a
[Photo V-Carve](photo-v-carve.md) carves as grooves, or a 3D **model**
([Models](#models)). This chapter is
about bringing either into the app. The rules for what is read from a
file are the same from the command line, and have their own chapters:
[Importing DXF](importing-dxf.md) for DXF and SVG drawings, and
[Images](images.md) for pictures.

## New project, or add to this one

There are two things to do with a file, and the app keeps them apart.

| | Starts a new project | Adds to the open project |
| --- | --- | --- |
| A drawing | **New from drawing…** on the start screen; **File ▸ New Project from Drawing…** | **Add drawing** on the Design step; **File ▸ Add Drawing to Project…** (Ctrl I, ⌘I on macOS); a drawing dropped on the window |
| A picture | **New from picture…** on the start screen; **File ▸ New Project from Picture…** | **Add picture** on the Design step; **File ▸ Add Picture to Project…**; a picture dropped on the window |

**A new project** replaces the one that is open (the app asks first if it
has unsaved changes) and sizes the stock round the file: the drawing's or
the picture's bounds plus 10 mm on every side, with work zero at the
stock's bottom-left corner and Z zero on its top. It has no thickness, no
tools and no operations: the app does not add a placeholder for you to
fill in, for a drawing or for a picture.

**Adding** leaves the stock alone. A drawing's shapes are placed as
drawn, with the drawing's own origin at the stock's bottom-left corner. A
picture is placed at the stock's bottom-left corner. Either way the new
shapes or the new picture are selected, so you can move them straight
away, and the whole import is one step for Undo.

A `.dcv` project dropped on the window opens.

## The drawing sheet

Choosing a drawing opens a sheet that shows what the file holds before
anything changes: how many closed shapes and open paths, and a preview of
the drawing alone.

An SVG has no options. A DXF has three:

![The Add drawing to project sheet on plaque.dxf: "DXF · 9 closed, 1 open, 7 layers · units from the file: mm", the Units and Join tolerance options, a list of ticked layers with their counts, a preview, and the button Add 10 shapes](figures/app/import-dxf-sheet.png)

- **Units**: taken from the file when it says what they are. A DXF that
  does not say cannot be imported until you choose millimetres or inches:
  **Units** is outlined in red until you do, and the mark inside it says
  why. DreamCarve will not guess, since a wrong guess is a part 25 times too
  big or too small.
- **Join tolerance**: how close two line ends must be to count as joined
  into one outline. The default is 0.01 mm. Raise it for a drawing whose
  corners do not quite meet.
- **Layers**: untick a layer to leave its shapes out. Each line says how
  many closed shapes and open paths the layer holds, and how many
  entities on it DreamCarve does not read.

Drag any edge of the sheet, or the grip at its bottom right corner, to
make it larger: a wider sheet draws the preview larger, and a taller one
shows more layers at once. The size is kept for next time.

The button at the bottom says what it will do: **Add 10 shapes**, or
**Create project** for a new project. It is off while the file cannot be
imported.

Under the preview the sheet lists what the importer left out, and the
**artwork checks**: what in the drawing would trip a V-Carve or an Inlay,
such as shapes that overlap, lines drawn as strokes, hidden objects, or
specks too small to carve. They are the checks `dreamcarve init` prints,
in the same words, each with its code. An SVG gets all of them; a DXF,
which has no paint, the two that can be read from its shapes, for the
layers you have ticked. A check never turns the button off: you can add
the drawing as it is, and for a cut-out drawn as thin outlines that is
the right thing to do. The app does not clean a drawing itself. When a
check fires, a line under the list says to run `dreamcarve image-prep`
on the file and add the drawing it writes instead, where a V-Carve or an
Inlay needs it;
[Preparing artwork](preparing-artwork.md#in-the-app) shows the sheet and
the steps.

### SVG files that are refused

DreamCarve looks over an SVG before reading it and refuses, saying
why, a file it could not read safely:

- **Nested more than 256 deep**, groups inside groups: *its elements
  are nested more than 256 deep*. Ungroup or flatten the drawing in the
  program that made it.
- **An element with more than 256 attributes.**
- **Its own entity or document type declarations** (a `<!DOCTYPE …
  [ … ]>` with declarations inside, or any `<!ENTITY …>`): *it declares
  its own entities or document type rules, which DreamCarve does not
  read*. Some older Illustrator files declare their namespaces this way.
- **Compressed SVG** (`.svgz`): *it is compressed (SVGZ)*.
- **Markup that is not well-formed**, with the byte where it starts.

For each, save the drawing again as a plain SVG: in Inkscape, **File ▸
Save As…** with the type *Plain SVG*; in another program, its SVG
export. A drawing saved by Inkscape writes no declarations and is well
within the limits.

[Importing DXF](importing-dxf.md) says exactly which entities are read,
how units and layers are handled, and how loose ends are stitched.

### What you get

Each closed shape and each open path becomes a row on the Design step,
named from the file: a DXF's layer names (`holes-1`, `holes-2` for
several on one layer), an SVG's ids. A circle is imported as a true
circle, which is what lets Drill and Bore take it. Every other curve, an
oval, a spline, a Bézier, is imported as arcs that meet smoothly, each
within 0.01 mm of the drawing, as an ellipse drawn in DreamCarve is: it
can be welded, filleted and edited like one, has corners only where the
drawing has them, and is cut with arcs.

Anything the importer has to tell you (entities it did not read,
duplicate shapes it dropped, an SVG object that will not cut as drawn) is
listed in the Warnings drawer after the import, under the file's name,
and marks the Design step with a dot. The artwork checks the sheet
listed are there too: shapes that overlap and features too small to
carve as warnings, which mark the step for as long as the shapes are
that way, and the rest as notes under the file's name.
[Preparing artwork](preparing-artwork.md#in-the-app)
explains the checks and how to fix a drawing that fails them.

An **open path**, one that does not close into an outline, has its own
mark in the list and is drawn dashed. An Engrave, or a Profile on the
line, can cut it; a Pocket, a V-Carve and an Inlay cannot. Until an
operation cuts it the app warns that nothing does (`open_profile`).

## The picture sheet

A picture has pixels, not a size, so the sheet asks how big it is to be
on the stock:

![The New project from picture sheet on a 480 × 320 pixel PNG: a preview, Width 120 mm and Height 80 mm joined by a link, and a note that the picture is in colour and was converted to grayscale](figures/app/import-picture-sheet.png)

Type the **Width** or the **Height**. The other follows the picture's
proportions: a picture is never stretched. The sheet's button is off
until one of them is typed.

A colour picture is converted to shades of grey as it is read, and the
sheet says so. The note is listed in the Warnings drawer afterwards.
[Images](images.md#choosing-a-picture) says which pictures carve well and
how a picture is read.

A picture can also be a 3D model, its brightness read as height: click
**Add as a model instead…** at the foot of the picture sheet, and the
model sheet opens on it ([Models](models.md#heightmaps)).

## Models

STL, OBJ and 3MF meshes and TIFF pictures of heights are **models**,
not drawings: **New from model…** on the start screen, **Add model** on
the Design step, or a file dropped on the window opens the **model
sheet**, which asks what the file does not say (its units, which way is
up, a picture's size and depths). [Models](models.md) has the sheet and
everything after it.

Which sheet a file opens:

| File | Sheet |
| --- | --- |
| `.svg`, `.dxf` | The drawing sheet |
| `.png`, `.jpg`, `.jpeg` | The picture sheet, with **Add as a model instead…** at its foot. Through **New from model…** or **Add model**, the model sheet |
| `.stl`, `.obj`, `.3mf`, `.tif`, `.tiff` | The model sheet |
| `.dcv` | None: the project opens |

## A picture on the stock

A picture is drawn on the Viewport where it will be carved, under the
shapes, and has a row under **Pictures** on the Design step:

![The Design step of a project made from a picture: the landscape under Pictures in the list, the picture on the stock with handles at its corners, and its Properties in the Inspector: Name, X 10, Y 10, W 120, H 80, Pixels 480 × 320 px, Opacity 100 %, Set scale…, Locked, and "No Photo V-Carve carves the selection"](figures/app/import-picture-selected.png)

- **Select** it from its row, or with a click inside it on the Viewport
  where no shape, tab or toolpath is in the way. Pictures are selected on
  their own, not together with shapes.
- **Move** it by dragging it, with the arrow keys, or by typing **X** and
  **Y**, the bottom-left corner of its footprint.
- **Resize** it by dragging a corner handle, or by typing **W** or **H**.
  It keeps its proportions and resizes about its centre.
- **Rename**, **hide**, **lock** and **delete** it as you would a shape.
  A locked picture cannot be moved or resized.

A picture cannot be rotated or flipped.

The Properties show its size in pixels and the Photo V-Carves that carve
it. A Photo V-Carve reads the picture's footprint, so its grooves are
worked out again whenever the picture moves or changes size. Deleting a
picture leaves its Photo V-Carve without one, and the app says so.

To carve the picture, see [Photo V-Carve](photo-v-carve.md#in-the-app): add a
V-bit, then **Add ▸ Photo V-Carve** with the picture selected.
