# User guide

DreamCarve turns a 2D drawing into a G-code program for a CNC router. It
is an app, a window you work in ([The app](the-app.md)), and a command
line tool that drives the same engine from a terminal or a script. Both
work on the same project file and write the same G-code, so what this
guide says about a setting holds in either. **Profile** cuts along closed outlines, to cut a
part out or a hole through ([Profile](profile.md)); **Pocket** clears the
material inside a closed outline to a depth ([Pocket](pocket.md));
**Engrave** follows lines, open or closed, with the bit's center on the
line ([Engrave](engrave.md)); **Drill** plunges at the center of circles,
or countersinks them with a V-bit ([Drill](drill.md)); **Bore** cuts circles bigger than the bit to size,
spiralling down inside them ([Bore](bore.md)). **V-Carve** carves
lettering and signs with a V-bit or a tapered ball nose ([V-Carve](v-carve.md),
[Tapered ball nose](tapered-ball-nose.md)), **Inlay** cuts
a design into one board and its mirrored plug from another, with either
bit ([Inlay](inlay.md)), and **Photo V-Carve** carves a picture as V-bit
grooves whose depth follows its shades ([Photo
V-Carve](photo-v-carve.md)). For a 3D **model**, a mesh from a modeling
program or a picture of heights ([Models](models.md)), **Surface Rough**
clears the stock above it in levels ([Surface Rough](surface-rough.md))
and **Surface Finish** follows its surface with the bit's own shape
([Surface Finish](surface-finish.md)). A project holds any number of
them, cut in the order listed.

## The workflow

Draw your part in the app ([Drawing shapes](drawing-shapes.md); the
quick start [Your first design](../quick-start/first-design.md) draws
one from nothing), or draw it in Inkscape or any SVG editor and save it
as SVG, or in a CAD program and save it as DXF. Then, in the app, the
job is the six steps in its rail:

1. **Design**: **Draw from scratch** opens a blank project to draw in;
   **New from drawing…** makes a project round a drawing.
2. **Stock**: type the material's thickness, and say where work zero is.
3. **Tools**: add the bits from your [tool library](tool-library.md), or
   make them.
4. **Operations**: select shapes, **Add** an operation, and set its depth
   ([Operations in the app](operations.md)). The Viewport shows the
   toolpath as you go.
5. **Simulate**: see the stock as the cuts leave it, in 3D, and play
   the job through ([Simulation](simulation.md)). This step is there to
   look; nothing waits for it.
6. **Export**: read the warnings, then **Export G-code**.

Then air cut, and cut.
[From SVG to G-code in the app](../quick-start/app.md) walks through this
once, end to end.

From the command line the same job is:

1. Draw your part, as above.
2. `dreamcarve init part.svg` (or `part.dxf`) writes a **project file**,
   `part.dcv`, with one Profile of every closed shape.
3. Edit `part.dcv` in a text editor: the stock, the tools and their feeds,
   and the operations. `dreamcarve tools add` copies a tool from
   your [tool library](tool-library.md) instead of typing it in, and
   `dreamcarve tabs place` places [tabs](tabs.md) on the part.
4. `dreamcarve check part.dcv` reports problems without writing anything.
5. `dreamcarve export part.dcv` writes the G-code program, `part.nc`.
6. Air cut, then cut.

To carve a picture, start from the picture instead: `dreamcarve init
photo.jpg --width 100` writes a project with the picture on the stock and
one Photo V-Carve of it ([Images](images.md)). To inlay a logo or line
art, clean the drawing first: `dreamcarve image-prep logo.svg` writes
`logo-inlay.svg`, with strokes made areas and specks dropped, ready for
`init` ([Preparing artwork](preparing-artwork.md)).

[Your first cut from an SVG](../quick-start/first-cut.md) walks through this
once, end to end, for one Profile. [A pocketed plaque from
DXF](../quick-start/plaque.md) does it again with two tools and every
kind of operation.

## Terms

- **Stock**: the block of material you cut from.
- **Work zero**: the point on the stock the machine treats as X0 Y0 Z0. You
  set it on the machine; the project says where it is on the stock.
- **Toolpath**: the path the center of the bit follows.
- **Feed rate**: how fast the bit moves while cutting. **Plunge rate**: how
  fast it moves straight down.
- **Safe Z**: the height above the stock at which the bit moves between
  cuts.
- **Post-processor**: the definition of the G-code dialect a controller
  reads.

Coordinates follow the machine: X to the right, Y away from you, Z up.
Every length in the project file is in millimeters.

## The commands

### `dreamcarve init <svg|dxf>`

Creates a project from an SVG or a DXF drawing, told apart by the file
extension. Each path (SVG) or shape (DXF) in the drawing becomes a shape;
closed shapes are targeted by one Profile operation. The defaults are
listed in the [quick start](../quick-start/first-cut.md#2-create-the-project).
DXF has a chapter of its own: [Importing DXF](importing-dxf.md).

On a PNG or JPEG picture (`.png`, `.jpg`, `.jpeg`), `init` writes a
project to carve it with a [Photo V-Carve](photo-v-carve.md): the
picture, stored in the project as a bitmap, 10 mm in from the stock's
edge, a 60° V-bit and one Photo V-Carve. Give the picture's size on the
stock with exactly one of `--width <MM>` or `--height <MM>`; the other
side follows its proportions. See [Images](images.md).

| Option | Meaning |
| --- | --- |
| `-o`, `--output <DCV>` | Where to write the project. Default: the drawing's name with `.dcv`. |
| `--post <ID>` | Post-processor to use, at its latest version: `grblhal` (default), `grbl`, `linuxcnc`, `mach3`, `uccnc` or `generic`. Its settings are the defaults, with your [configured](configuration.md) ones on top. |
| `--units <mm\|inch>` | Units the G-code is written in. Default `mm`. For a DXF, also the units the drawing is in: required when the file does not say, and overriding it when it does. |
| `--join-tolerance <MM>` | DXF only. Join open segments whose ends are within this distance, and close a chain whose ends meet. Default `0.01`. |
| `--layer <NAME>` | DXF only. Import only this layer; repeat the option for several. |
| `--width <MM>`, `--height <MM>` | Picture only, and exactly one is required: the picture's width, or height, on the stock; the other side follows its proportions ([Images](images.md)). |

`init` leaves the values only you can know unset (`null`): the stock
thickness, the cut depth, and the tool's feed rate, plunge rate and spindle
speed. It then lists each one with its line and column in the file, as
`coaster.dcv:10:21: stock.thickness_mm is not set (mm)`. See
[Finding a value](project-file.md#finding-a-value).

`init` never overwrites a file: if the project already exists, it stops.
Remove the old one or choose another name with `-o`.

SVG lengths are converted to millimeters from the units the drawing
declares (`mm`, `cm`, `in`, `pt`, `pc`; plain numbers and `px` are 96 per
inch). Circles stay circles: a `<circle>`, an `<ellipse>` whose two radii
are equal, the rounded corners of a `<rect>` with equal `rx` and `ry`, and
a path's arc command (`A`) with equal radii are imported as exact arcs,
and written as `G2`/`G3` where the post-processor allows. That holds under
moves, rotations, uniform scaling and mirroring; a drawing stretched more
one way than the other turns a circle into an ellipse. Every other curve
(ellipses, elliptical arcs, Bézier curves, and circles under such a
stretch) is imported as arcs that meet smoothly, each within 0.01 mm of
the drawing, the way an ellipse drawn in DreamCarve is: an oval comes in
as a few dozen arcs, not a hundred or more short lines, with no corner
where the drawing has none and a corner wherever the drawing has one.
Coordinates are
rounded to 6 decimal places of a millimeter (a micrometer), in SVG and DXF
alike; arcs keep their exact shape, and a closed shape stays closed. Text, images, clip
paths and masks are ignored with a warning: convert text to paths before
you save.

A drawing is refused if its page is larger than 6000 mm (6 m) on a side or
any path reaches more than 6000 mm from the page's bottom-left corner.
`init` also refuses a drawing whose stock, with the 10 mm margin, would be
larger than 6000 mm on a side. See
[the project file](project-file.md#coordinates) for why the limit exists.

### `dreamcarve export <dcv>`

Generates the toolpaths and writes the program. When the enabled
operations use more than one tool, it writes one program per tool run, by
default ([Projects with more than one tool](post-processors.md#projects-with-more-than-one-tool)).

| Option | Meaning |
| --- | --- |
| `-o`, `--output <NC>` | Where to write the program. Default: the project's name with the post-processor's extension (`.nc`). With one program per tool run, its stem and extension name them: `-o job.nc` writes `job-1-T1.nc`, `job-2-T2.nc`, … With an Inlay, every program is named after its board: `job-female-1-T2.nc`, …, `job-male-1-T2.nc`, … ([Inlay: programs](../reference/operations/inlay.md#programs)). |
| `--post <ID>` | Switch the project to the latest version of this post-processor, keeping the settings you changed where it can use them, save the project with it, then export. A setting it cannot use is reset and named ([Switching keeps your settings](post-processors.md#switching-keeps-your-settings)). With the project's own id, it upgrades to the latest version and changes nothing else ([Versions](post-processors.md#versions)). The project is checked against the new post-processor, not the old one. |
| `--reset-settings` | With `--post`: take every setting from the new post-processor's defaults, with your [configured](configuration.md) ones on top, instead of keeping yours. |
| `--programs-per-tool` | One program per tool run, whatever the project's `tool_change_mode` says. Not saved to the project. |
| `--one-program` | One program with `T<n> M6` tool changes, whatever the project's `tool_change_mode` says; an error on a post-processor without `M6` (every one but grblHAL). Not saved to the project. Cannot be combined with `--programs-per-tool`. |
| `--board <female\|male>` | With an Inlay: write one board's programs only, the stock's (`female`) or the male board's (`male`), to cut that board again. Not saved to the project ([Inlay: cutting one board again](../reference/operations/inlay.md#cutting-one-board-again)). |
| `--side <top\|bottom>` | In a two-sided project: write one side's programs only. Both sides are still built and checked. Not saved to the project ([Programs by side](post-processors.md#programs-by-side)). |
| `--glue-up <before\|after>` | With an Inlay on the model's surface: write the stock's programs from before the glue-up only, or from after it (the flush-up and what follows). Everything is still built and checked. Refused for a project with no glue-up. Not saved to the project ([Inlay: the glue-up](../reference/operations/inlay.md#the-glue-up)). |
| `--preview <SVG>` | Also write a picture of the toolpaths to this `.svg` file, with the programs ([Toolpath preview](#toolpath-preview)). In a two-sided project the picture is of the top side, with the bottom side's cuts drawn where they are in the stock, seen from the top. |

Export writes nothing unless every step succeeds. It refuses a project with
any error, including a tool with no feed rate, plunge rate or spindle speed
(the speed is optional when the router is switched by hand), and one whose
cut would leave the stock. After the file is written it lists each
operation, prints the program's extents and
[estimated run time](configuration.md#estimated-run-time), names the bit to
fit and set work zero with before you start, then lists every place the
program stops. The
extents are in machine coordinates, the numbers your controller shows once
work zero is set: first where the center of the bit goes on each axis (Z
min is the deepest cut), then where its edge reaches in X and Y. Place
clamps from them ([Safety](safety.md#before-every-cut)). The coaster, with
one bit and the default automatic spindle control, does not stop:

```text
Extents (machine coordinates, mm, tool center): X 6.825..103.989, Y 6.825..103.175, Z -12.000..5.000
  The cutter's edge reaches X 3.650..107.164, Y 3.650..106.350; keep clamps outside that.
Estimated time: 46 s (cutting 43 s, dwells 3 s); 21 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Before you start: fit T1 Set me and set work zero with it.
```

With [manual spindle control](post-processors.md#manual-spindle-control)
the list shows the "Turn the router ON" and "Turn the router OFF"
pauses, under "Pauses and tool changes". A project with more than one bit
lists its programs in the order to run them, with what to do before each,
then each program's extents and pauses. With
[one program with M6](post-processors.md#one-program-with-m6) (grblHAL
only), the list shows each tool change instead, such as
`Fit T2 3 mm downcut. Set Z zero, then resume.`

### `dreamcarve check <dcv>`

Runs everything `export` does except writing the file, and prints every
error and warning. It also lists open paths that no operation cuts,
and warns when the order of the operations cuts inside a part an earlier
operation has already cut free or left held only by tabs, or fits a tool
more than once. Each
warning starts with its code, as in `warning: cut_inside_freed_part: …`;
the [Warnings](warnings.md) chapter lists them all. Warnings do not fail
`check`; only errors do.
Each message about one value starts with its file, line and column, and
every value still unset is reported in the same run. When the program
could be built, it prints the program's extents as `export` does, for each
program when there is one per tool run.

| Option | Meaning |
| --- | --- |
| `--preview <SVG>` | Write a picture of the toolpaths to this `.svg` file, when every operation generates its toolpath, whatever the warnings ([Toolpath preview](#toolpath-preview)). No program is written. |

### Toolpath preview

`--preview part.svg`, on `check` or `export`, draws every enabled
operation's toolpath over the stock and the shapes, seen from above with Y
up as drawn, at 1:1 in millimeters: open it in a web browser or a vector
editor.

```sh
dreamcarve check coaster.dcv --preview coaster-preview.svg
```

- The dashed gray rectangle is the stock; the thin black lines are the
  shapes.
- Each operation has its own color, listed with its id and name in the
  legend at the top left.
- Cuts are solid lines; rapids, the moves above the stock, are dashed gray.
- A stretch where the bit rises over a tab is drawn again, heavy: one mark
  for each tab on each pass that rises over it. Only a cut that leaves
  tabs has them: a Profile, and an Inlay's cut-out.
- Each pass starts at a circle the size of the bit, with a tick one bit
  diameter long pointing the way the cut goes. This is where `at_distances`
  tabs are measured from ([Tabs: at distances along the outline](../reference/operations/tabs.md#at-distances-along-the-outline)).
  A V-Carve, an Inlay's carve and a Photo V-Carve change depth all along
  their cut, so they have a circle where the bit comes down into the
  work and none where the cut only goes deeper: a Photo V-Carve has one
  at the start of each groove.
- A Drill draws a circle the size of the bit at each hole.
- With an [Inlay](../reference/operations/inlay.md#programs) that cuts its male, the male board
  is drawn to the right of the stock, 10 mm apart, their bottom edges
  level, with its own dashed outline, the mirrored design and the male's
  toolpaths; each board has a mark at its work zero, and the legend
  marks the male's runs "(male board)".

It shows the toolpath DreamCarve generated, not the program: the arcs
export fits to runs of short moves ([Arc fitting](project-file.md#arc-fitting))
do not show, and neither do the moves between operations.

The path must end in `.svg`. DreamCarve refuses to write it over the
project, over a program the same command writes, or over an existing file
that is not an earlier preview, such as the drawing the project came from.
`export` writes the preview with the programs, all or none; `check` writes
it only when every operation generated its toolpath.

### `dreamcarve simulate <dcv>`

Cuts the project's toolpaths into its stock, as the machine would, and
says what is left: how deep the deepest cut is and which operation made
it, where the stock is cut through, how much was removed, and where
**uncut material** still stands above what the shapes ask for, such as
the corners of a square pocket that a round bit cannot reach. It reads
the same toolpaths `export` writes and changes nothing.

```sh
dreamcarve simulate plaque.dcv --out plaque-stock.png
```

```text
Simulated the stock, 170.000 mm × 120.000 mm × 11.800 mm, as 1024 × 723 cells of 0.166 mm.
5 operations in 5 tool runs, 3 min 33 s of moves.
Deepest cut: 11.800 mm by `Cut out` (op4).
Cut through: 3077.3 mm² by `Screw holes` (op3), `Cut out` (op4).
Removed: 64.17 cm³.
No uncut material: nowhere is the stock more than 0.300 mm above what the shapes ask for.
```

The stock is divided into square **cells**, each holding one height. A
wall's position is true to within a cell and a depth is true at a cell's
center, so a finer quality finds smaller things and takes longer. The
time is that of the moves at their feeds; it leaves out the spindle's
spin-up and the tool changes that `export`'s estimate counts. A drill and
an engraving bit are cut as plain flat cylinders, and the report says so:
the project holds no point angle for them.

A simulation is geometry. It does not know your clamps, your machine,
the wood or how sharp the bit is, and a clean report is no reason to
skip the checks of the [Safety](safety.md) chapter.

| Option | Meaning |
| --- | --- |
| `--out <PNG>` | Write the finished stock to this `.png` file as a 16-bit grayscale heightmap, one pixel a cell: white is the board's top and black its bottom. It is written over nothing but a heightmap this command wrote before. A two-sided project gets a picture a side ([below](#a-two-sided-project)). |
| `--quality <QUALITY>` | `draft`, `standard` (the default) or `fine`: 512, 1024 or 2048 cells along the board's longer side, the cell never under 0.02 mm. |
| `--cell <MM>` | The cell size in millimeters instead of a quality. A size that would need more than 16.8 million cells is refused, with the smallest that fits. |
| `--board <BOARD>` | `female`, the stock (the default), or `male`, an Inlay's male board. |
| `--side <top\|bottom>` | In a two-sided project: report one side only, and write its picture alone ([below](#a-two-sided-project)). |
| `--until <OPERATION>` | Stop after the operation of this id: the stock as it is then. The check for uncut material is left out. |
| `--uncut-over <MM>` | How far the stock must stand above what the shapes ask for to be listed, from 0.05 to 5 mm (the default is 0.3). A place narrower than about two cells is not found. |
| `--gouge-over <MM>` | How far below a model the stock must be cut to be listed as a gouge, from 0.02 to 2 mm (the default is 0.1). It changes the report and never the picture. |

A project `check` refuses is refused with `check`'s lines. Uncut
material is not an error: `simulate` exits 0 whatever it lists.

For a project with a model the report ends with its **gouges**: the
places where the finished stock is lower than a model's surface, or
than the stock top over a shape a surface operation keeps out of, by
more than the threshold, under the operation that cut them, or *No
gouges*:

```text
Gouges, more than 0.100 mm below what must stay:
  `Across` (o1): 1 place, 166.7 mm², up to 1.480 mm
```

A model's height is taken as the lowest within one cell, so a wall that
is true to within a cell is not a gouge. A hidden model is not checked.
Like uncut material, a gouge is not an error and `simulate` still exits
0; with `--until`, neither check is made. A project with no model has no
such lines.

#### A two-sided project

The stock of a two-sided project is cut from the top and then, turned
over, from the bottom. The report has a part for each side, with the
turn between them, and then what is left between the two:

```text
Simulated the stock, 100.000 mm × 100.000 mm × 6.000 mm, cut from both sides, as 512 × 512 cells of 0.195 mm a face.
Top side, the stock as set up:
1 operation in 1 tool run, 37 s of moves.
Deepest cut: 6.000 mm by `Cut out` (o1).
Cut through: 947.5 mm² by `Cut out` (o1).
Removed: 6.42 cm³.
No uncut material: nowhere is the stock more than 0.300 mm above what the shapes ask for.
Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.
Bottom side, the stock turned over left to right:
1 operation in 1 tool run, 59 s of moves.
Deepest cut: 3.000 mm by `Pocket` (o2).
Not cut through anywhere.
Removed: 4.48 cm³.
Uncut material, more than 0.300 mm above what the shapes ask for:
  `Pocket` (o2): 4 places, 5.2 mm², up to 3.000 mm
A place narrower than about two cells (0.391 mm) is not found.
Both sides together:
Open through the stock: 947.5 mm².
Thinnest left between the two sides: 2.000 mm.
Removed from both sides, counted once: 10.91 cm³.
```

Under a side's heading everything is measured from the face that is up
on that side: a depth is below that face, and *Cut through* is where
that side's own cuts reach the bed the stock then lies on. Uncut
material and gouges are checked for each side against the shapes and
the models as that side sees them, a model from below for the bottom.

*Both sides together* is what neither side can say alone. The stock is
**open** where the two sides' cuts meet or pass each other, or where
one side cuts through by itself. *Thinnest left* is the least
thickness still standing between the two faces where the stock is not
open: a web between two pockets, a tab. The last line counts each bit
of wood once, so where both sides cut the same place it is less than
the two sides' own volumes added up.

`--out part.png` writes two pictures, `part-top.png` and
`part-bottom.png`, and no `part.png`. Each shows the stock as the
machine sees it with that side up: white is the face that is up and
black the bed, so the bottom's picture is mirrored against the top's,
as the stock is once turned over. `--side top` or `--side bottom`
reports that side alone and writes its picture alone; the lines for
both sides together are then left out. `--until` takes an operation of
either side. `--board male` has no side: an Inlay's male board is
never turned over.

### `dreamcarve posts`

Lists the bundled post-processors.

### `dreamcarve tools`

Manages your [tool library](tool-library.md): `tools list`, `tools import
<file>` (a DreamCarve library or a Fusion 360 `.tools` or `.json`
library), `tools export <file>`, `tools add <project.dcv> <tool>` to copy
a library tool into a project, and `tools remove <tool>`.

### `dreamcarve image`

Adds pictures to a project and lists them ([Images](images.md)): `image
add <dcv> <picture> --width <MM>` (or `--height <MM>`, with `--at <X,Y>`
for its bottom-left corner and `--name <NAME>`) stores a PNG or JPEG in
the project as a bitmap a Photo V-Carve can carve, and `image list <dcv>`
shows each bitmap's id, name, size in pixels and on the stock, position,
and the Photo V-Carves that carve it. `add` saves the project.

### `dreamcarve model`

Adds models to a project, lists them, changes them and updates them
from their files ([`models` in the project file](project-file.md#models)). A model is a
mesh (STL, OBJ or 3MF) or a picture of heights (PNG, JPEG or TIFF, a
32-bit TIFF of measured heights included). The project keeps its own
copy and records where the file is, relative to the project when the
file is beside or below it.

- `model add <dcv> <file>` puts the model on the stock with the file's
  origin at the stock's bottom-left corner and its highest point at the
  stock top. A stock with no thickness yet has its top at its bottom: the
  command says so, and after you set the thickness, `model set <dcv>
  <model> --top 0` puts the model at the top. A mesh takes `--units
  mm|inch`, `--up z|y|x` (which of the file's axes points out of the
  stock) and `--flip`. An STL or an OBJ does not say what its units are,
  and DreamCarve does not guess a size: without `--units` it is refused.
  A 3MF states its own. A file of several bodies becomes a group with
  one model a body. A picture of heights takes `--width <MM>` (and
  `--height <MM>` to stretch it) and `--depth <MM>`, how deep the relief
  is from its highest point to its lowest, and optionally `--top <MM>`
  (how far its highest point is below the stock top, 0 unless given),
  `--invert` (white is the lowest point, not the highest), `--gamma
  <G>` and `--smoothing <PX>`. The old `--white-at` and `--black-at`
  are refused with a message naming these. `--name <NAME>` names the model.
  An SVG, or several, is a [contour
  heightmap](models.md#contour-heightmaps): several make one model, one
  region a file, in natural name order. It takes `--top`, `--depth`
  (6 mm, 1/4 in in an inch project, or half the stock's thickness if
  less, unless given), `--invert` (regions go down), `--width`, and
  `--group color|layer|path|file`, `--margin <MM>` (the Band margin),
  `--rest bottom|top`, `--leave-out n,…` (regions to leave out by their
  place in the stack, 1 the bottom), `--reverse` (the stack turned over)
  and `--below-top d1,d2,…` (custom heights below the stock top, one
  for each included region bottom first, then the Rest's). An `.eps`,
  `.ps` or `.dxf` is refused by its name before it is read.
- `model list <dcv>` shows each model's id, name, kind, size as placed,
  depth of its top below the stock top, source file, and the state of
  that file: `same` when it holds what the model was made from,
  `changed` when it holds something else, `not found`, or `unreadable`.
  A missing file is not a problem: the project has its own copy. A
  path DreamCarve will not open by itself reads `network path, not
  followed`, `device path, not followed` or `outside the project's
  folder, not followed` (see below). Under the table, each contour
  heightmap's regions: `N KEY NAME INCLUDE BELOW_TOP_MM`, bottom of the
  stack first, then `rest`, under a line that says how they are grouped
  and whether they are spaced evenly or custom.
- `model set <dcv> <model> …` changes one, named by its id or its name:
  `--size-x`, `--size-y` and `--size-z <MM>` scale the whole model, and
  with `--unlock` `--size-z` changes the height alone, which is how a
  relief is made shallower; `--top <MM>` is how far its highest point is
  below the stock top; `--units`, `--up`, `--flip true|false`, `--turn-x`
  and `--turn-y <DEG>` stand a mesh another way; `--width`, `--height`,
  `--depth <MM>` (the top stays, the bottom moves), `--invert
  true|false`, `--gamma` and `--smoothing` are a heightmap's; `--name` renames it; `--follow on|off` is the
  app's *Update automatically* switch, which the CLI records and never
  acts on. In a [two-sided](two-sided.md) project `--center` is the
  app's *Center in thickness*: each instance of the model moves up or
  down, keeping its height, so that as much stock is left above it as
  below it. It cannot go with `--top`, and is refused, by name, for a
  model taller than the stock and in a project with one side. A contour
  heightmap also takes `--group`, `--margin`, `--rest`, `--reverse`,
  `--space-evenly`, `--depth` and `--invert true|false`, and `--region
  <N|rest>` with `--below-top <MM>` (a custom height), `--include` or
  `--exclude`. Each is the app's edit of the same name, and a value that
  cannot be used is refused with nothing written.
- `model update <dcv> [model]` reads again every model file that has
  changed and replaces the models made from it. What you did to a model
  stays: where it is, its top, its turns, units and up axis, and every
  operation that cuts it. It keeps its scale, so a tray made 4 mm deeper
  in the modeling program is 4 mm deeper on the stock, grown down from
  its top. Each change is printed (`Z 12.000 → 16.000 mm · outline
  changed`). A heightmap keeps its width, depths, curve and smoothing. In
  a file of several bodies each model is matched to its body by its place
  in the file; a body that is new is reported, and `--add-new` adds it as
  a model standing as the file's others do; a body that has gone is
  reported and its model left alone. With a model named, only that
  model's file is read. When nothing has changed it says so and writes
  nothing; a file that is not found is noted and skipped; a file that no
  longer reads, or that is now a picture where it was a mesh, fails the
  command with nothing written. A contour heightmap is read again from
  each of its files that changed; the line says `regions changed: 1 of
  6`, and the keys added and gone
  ([Linked models](linked-models.md#contour-heightmaps)).
- `model relink <dcv> <model> <file>` points a model at another file,
  for one that was moved or renamed; `--none` instead of a file forgets
  it. The model is not changed. It still remembers what it was made
  from, so if the new file holds something else `model list` says
  `changed` and `model update` takes it.

A project file can come from someone else, and `check`, `export`,
`model list` and `model update` look at the files it records without
being asked. So a recorded path is only followed when it is safe to:
a file below the project's folder, or an absolute path on this
computer, and only when it is an ordinary file. A network path
(`\\server\share\tray.stl`, `//server/…`) and a device path are never
opened unasked, because opening one can sign your computer in to a
server you did not choose; nor is a relative path that climbs out of
the project's folder with `..`. Such a model is listed as *not
followed*, is never reported as changed, and is left alone by `model
update`. A file you name yourself is read wherever it is: `model add`
and `model relink` take any file, and `model update <dcv> <model>
--from <file>` updates that model from the file you give, leaving the
recorded path as it is. That is how a model kept on a network share is
updated.

`add`, `set`, `update` and `relink` save the project. `check` and
`export` warn when a model's file has changed and has not been taken
([`model_source_changed`](warnings.md#models)); the
program is always made from the model the project holds, so a script
runs `dreamcarve model update` before `dreamcarve export`. `dreamcarve init <file>` on a mesh or
a TIFF, or on a PNG or JPEG given `--depth`, starts a
project from the model instead: the stock is sized round it with the
10 mm margin a drawing gets, and is as thick as the model is tall. The
operations that carve it, Surface Rough and Surface Finish, are added to
the project file by hand ([Carve a relief](../quick-start/relief.md)) or
in the app.

### `dreamcarve image-prep <svg|dxf>`

Makes a drawing easy to inlay before `init`, and changes nothing else
([Preparing artwork](preparing-artwork.md)): it reads one SVG or DXF and
writes one SVG of filled shapes, strokes made areas, fills resolved,
specks dropped and jagged runs smoothed, then prints a report of the
design's thinnest piece and narrowest gap. `-o <SVG>` names the result
(default: the drawing's name with `-inlay` added, beside it); it never
overwrites a file. `--regions` makes the spaces between the lines of line
art the shapes to inlay. `--min-detail <PCT>` and `--smooth <PCT>` set its
two thresholds as a percentage of the design's height. It takes no tool,
stock or size.

### `dreamcarve tabs`

Places, lists and removes the project's [tabs](tabs.md): `tabs place
<dcv> <op> --count N` (or `--at d1,d2,…`, or neither for the operation's
own tab request) puts tabs on the outlines a Profile cuts, `tabs list
<dcv>` shows every tab and the Profiles that cut round it, and `tabs
clear <dcv>` removes all of them, those one Profile cuts round (`tabs
clear <dcv> <op>`, which names any part a through cut then frees with no
tab), or the ones named with `--tab <id>`. `place`
and `clear` save the project.

In a [two-sided](two-sided.md#tabs-on-a-model) project, a model has
tabs of its own, which both sides leave. `tabs add <dcv> <shape> --at
<X,Y>` adds one to the model's shape (its id, `i1`, or its name), at the
point of the outline nearest X, Y in the model's own coordinates, as the
project file stores it; `--profile <N>` picks another of its outlines,
`--width <MM>` (default 10) and `--thickness <MM>` (default 6) size it.
It is what the app's Tab tool does on a model, refused in the same words:
in a project with one side, on a drawn shape, on an outline the model has
not, and on the edge of a hole. A width or a thickness that cannot be
cut is saved, and `check` says so (`model_tab_size`), as the app shows it
at the field. `tabs list` lists a project's model tabs after its other
tabs, each with its id, instance, outline, point, width and thickness;
`tabs clear --tab <id>` removes one, and `tabs clear <dcv>` removes them
with the rest.

### `dreamcarve sides`

Arranges a [two-sided](two-sided.md) project. Each makes the change the
app's own control makes, by the same code, refuses what the app refuses
in the app's words, and saves the project.

| Command | What it does |
| --- | --- |
| `sides set <dcv> two [--flip left-to-right\|front-to-back]` | Cut the stock from two sides, turned over as `--flip` says: by default as it is already, or left to right. The Stock step's **Sides** and **Turned over**. |
| `sides set <dcv> one` | Back to one side. Refused, naming it, while anything needs two: an operation or a Profile's tab on the bottom side, a model tab, or a *Past the edge line* that is not 0. |
| `sides move <dcv> <op> top\|bottom` | Move an operation to a side, every setting kept; a Profile takes the tabs only it cuts round. An operation row's *Move to the bottom side* (or *top*). |
| `sides copy <dcv> <op> [--unlinked]` | Make `<op>`'s [twin](two-sided.md#twins) at the end of the other side's list, with the same name and a new id; a Through Profile or Pocket and its twin both become To the middle. With `--unlinked`, a plain copy on the other side that is not its twin. Prints, for example, *Made `op7` (Rough) on the bottom side of job.dcv, the twin of `op2`.* Refused for a one-sided project, a V-Carve, an Engrave, an Inlay or a Photo V-Carve, an operation that already has a twin, and a rest Pocket whose Pocket has none. An operation row's *Copy to the other side*. |
| `sides link <dcv> <op> <other>` | Make two operations on opposite sides, of one kind and with no twin, twins: `<other>` takes `<op>`'s settings and keeps its own name, on/off, place and tabs. Prints what changed. *Link to…* on `<op>`'s row. |
| `sides unlink <dcv> <op>` | End `<op>`'s twin link; both keep their settings. Also ends a link the file has broken. *Unlink*. |
| `sides holes <dcv> [--diameter <MM>] [--tool <ID>] [--allowance <MM>]` | Add pairs of [alignment holes](two-sided.md#alignment-holes), each hole and its mirror image across the flip line, clear of every model and shape, in a group *Alignment holes*, and one Drill on the top side through the stock for them, after the top side's last operation. `--diameter` is your dowels' (default: the Drill's tool's diameter, else 6.35 mm); `--tool` the Drill's tool (default: the project's first end mill or drill), `--allowance` its through-cut allowance (default 0). The Stock step's **Add alignment holes**. |

A command that would change nothing (`sides set two` on a two-sided
project with the same flip, `sides move` to the side the operation is
on) says `nothing to change` and exits 1, writing nothing. So does one
that names an operation or a tool the project has not. `sides move`
refuses a twin: *it is linked to `<name>` on the bottom side: unlink it
first*.

### `dreamcarve config path`

Prints where the user config file and the tool library live on this
machine, and whether each exists ([Configuration](configuration.md)).

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success. |
| 1 | The project has an error, a file could not be read or written, or the drawing could not be imported. |
| 2 | Bad arguments (including `--one-program` with `--programs-per-tool`), or an unknown post-processor id. |

When the program reading the output stops early, as `head` does in
`dreamcarve check big.dcv | head`, or when you quit `less`, DreamCarve
stops printing, finishes the command (a file it writes is still written)
and exits with the command's own code: `check` still exits 1 when the
project has errors. Any other failure to print, such as a full disk when
the output goes to a file, exits 1 with `error: cannot write to standard
output: …`.

No command, and nothing in the app, reads a file larger than 256 MiB: a
drawing, a project, a picture or a tool library that size is not one, and
reading it would only fill the computer's memory. It is refused with its
size, as in `error: cannot read backup.img: it is 4294967296 bytes, more
than the limit of 268435456 bytes`. A Fusion 360 tool library is at most
64 MiB, zipped or not.

## Chapters

- [The app](the-app.md): the window, the six steps, selecting and
  editing.
- [The project file](project-file.md): every field of `.dcv`.
- [Importing drawings and pictures](importing.md): starting a project in
  the app, or adding to one.
- [Importing DXF](importing-dxf.md): entities, units, layers and stitching.
- [Placing shapes](placing-shapes.md): moving, resizing, turning,
  copying, hiding, locking and deleting shapes in the app.
- [Stock, origin and heights](stock-and-origin.md): the material, work
  zero, and how high the bit travels.
- [Preparing artwork](preparing-artwork.md): the checks `init` prints, and
  `image-prep` for logos and line art to inlay.
- [Shapes, holes, and islands](shapes-and-holes.md): how DreamCarve decides
  what is a part and what is a hole.
- [Operations in the app](operations.md): the Operations step, the
  editor, targets, and values the tool gives.
- [Profile operation](profile.md): side, depth, passes, direction, entry,
  leads, corner relief.
- [Tabs](tabs.md): holding the part in place.
- [Pocket operation](pocket.md): offset and raster clearing, islands,
  stock to leave, rest machining.
- [Engrave operation](engrave.md): following lines at a fixed depth.
- [Drill operation](drill.md): simple, peck and dwell cycles,
  countersinks, canned cycles.
- [Bore operation](bore.md): holes bigger than the bit, cut to size along
  a helix.
- [V-Carve operation](v-carve.md): lettering and signs carved with a V-bit
  or a tapered ball nose, flat depths, clearing passes, and choosing a bit
  angle.
- [Inlay operation](inlay.md): a design in one wood set into another,
  from a female pocket and a mirrored male plug cut with one V-bit or
  tapered ball nose.
- [Tapered ball nose](tapered-ball-nose.md): entering the bit, measuring
  its taper, how it carves and inlays, the coupon fit, and what refuses
  it; the [quick start](../quick-start/tapered-ball-nose.md) does it on a
  test piece.
- [Images](images.md): choosing and preparing a picture, `init` on a
  picture, `dreamcarve image`, and pictures in the project file.
- [Photo V-Carve operation](photo-v-carve.md): a picture carved as
  V-bit grooves, its settings, and choosing a bit and a depth.
- [Machining order and operation order](machining-order.md): the order
  shapes and operations are cut in.
- [Post-processors](post-processors.md): the six controllers, more than
  one tool, and routers you switch on by hand.
- [Configuration](configuration.md): the user config file and where it
  lives.
- [Tool library](tool-library.md): your tools, and importing Fusion 360
  libraries.
- [Warnings](warnings.md): every warning code, its message, and what to do.
- [Keyboard shortcuts](keyboard.md): the app's shortcuts.
- [Safety](safety.md): what DreamCarve checks, and what it cannot.
