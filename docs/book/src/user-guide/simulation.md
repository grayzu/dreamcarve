# Simulation

The **Simulate** step shows the stock as the machine will leave it. It
cuts every operation's toolpath into a block of your stock's size, with
the shape of each tool, and draws the result in 3D. You can turn it over
in your hands, watch it being cut from the first move to the last, and
ask where material is left that the shapes meant to remove.

The step sits between Operations and Export on the rail. **Continue** on
Operations opens it, and its key is Ctrl 5 (⌘5 on macOS). Nothing waits
for it: you can export without ever opening it, and what it shows
changes no program. It reads the same toolpaths that **Export G-code**
writes, in the same order.

A simulation is geometry. It does not know your clamps, your machine,
the wood, or how sharp the bit is. A clean result is no reason to skip
the checks of the [Safety](safety.md) chapter.

## What you see

The stock is a block of its width, height and thickness, standing on the
**bed**: a flat surface at the stock's bottom that reaches a little past
it. Where a cut goes through the stock, the bed shows. Tabs stand where
the Profile left them.

The stock is one color, lit from two sides so that walls, floors and
slopes read at a glance, and a little darker the deeper it is cut.
Nothing is drawn as wood grain.

![The Simulate step with the plaque finished: the stock in 3D on its bed, the operations and Result in the panel at the left, the views at the top left, Color at the top right and the transport at the bottom](figures/app/sim-finished.png)

The simulation is made when you open the step, and made again a moment
after any change to the project. While it is being made, the last result
stays on screen, dimmed, and the status bar says *Simulating… 42 %* with
**Stop**. After a change, only the operations from the first changed one
are cut again, so a change to the last operation of a long job is quick.

| The step's summary says | Meaning |
| --- | --- |
| *5 operations · 3 min 33 s* | What is shown: the enabled operations, and how long their moves take |
| *Waiting for the toolpaths…* | The toolpaths are being worked out; the simulation follows them |
| *Simulating… 42 %* | The simulation is being made |
| *Simulation stopped* | You pressed Stop. **Simulate again** makes it |
| *1 error blocks the simulation. The stock is shown uncut.* | The project has an error that stops every toolpath. The Warnings drawer says which |
| *Nothing to simulate: no operation is enabled.* | Tick an operation on the Operations step |

An operation with an error of its own has no toolpath. The rest are
simulated, and the panel says *1 operation is left out: it has an
error*, with **Show** to open the Warnings drawer.

The time is that of the moves at their feeds, with rapids at the rate
set in [`config.toml`](configuration.md), or taking no time when it is
not set. It leaves out the spindle's spin-up and the tool changes, which
the Export step's estimate counts.

## Looking around

| To | Do |
| --- | --- |
| Turn the stock | Drag |
| Slide it | Drag with the right or the middle button, or hold Shift and drag |
| Zoom | Turn the wheel, or pinch: the point under the pointer stays put |
| See all of it | **Fit**, or press F |

The pill at the Viewport's top left has four views and **Fit**.

| View | Key | Looks from |
| --- | --- | --- |
| **Home** | Home | The front right, above |
| **Top** | 7 | Straight above, with +Y up the screen, as the other steps draw the stock |
| **Front** | 1 | The operator's side |
| **Right** | 3 | The right |
| **Bottom** | 9 | Straight up at the underside, as the stock lies turned over. Only in a project cut from two sides ([below](#a-two-sided-project)) |

The view is in perspective, and it cannot go under the bed, except
while it shows a model ([the Model layer](#the-model-layer)), or the
stock of a two-sided project: then a drag takes it on down, as far as
straight below.

When the pointer is over the stock, the read-out at the bottom left
gives the X, Y and Z of the surface under it, measured from the origin
in the project's units, and the name of the operation that cut there:
`X 64.2  Y 51.8  Z -4.0 · Pocket`.

## Playing the cut

The transport at the bottom of the Viewport plays the job.

| Control | Key | Does |
| --- | --- | --- |
| **Play** or **Pause** | Space | Cuts the stock as the tool reaches each move. At the end of the job, Play starts again from uncut stock |
| **Previous operation**, **Next operation** | [ and ] | Shows the stock as the operation before, or the next one, leaves it |
| The scrubber | | Drag it, or click on it, for the stock at any moment of the job, backwards as well as forwards. The ticks are where each operation ends |
| *03:10 / 14:20* | | The time into the job, and its length |
| **Speed** | - and = | 1×, 5×, 25×, 100× or 500× the programmed feed. A job opens at the speed that plays it in about half a minute |

The comma and full stop keys step one cutting move back and forward, and
ten with Shift.

Playing stops once where an operation is marked [Stop after](operations.md#stop-after-an-operation),
and the list shows what to do there, with your note. Press **Play** to go
on.

Opening the step shows the finished stock, not the start.

## Operation by operation

The panel lists the enabled operations in cut order, each with its
color, its tool and the time its moves take. Click a row for the stock
as that operation leaves it, with every operation before it cut. The
rows the playback has not reached are dimmed, and the row being cut
shows how far through it is.

![The plaque as its third operation leaves it: two rows dimmed in the list, the scrubber part-way along, and the tool drawn over the stock](figures/app/sim-part-way.png)

An operation with more than one tool run, such as a V-Carve with a
clearing pass or a male Inlay with its cut-out, lists its runs under its
row (*Clearing · 1/4 in End Mill*). A run can be clicked as an operation
can.

With an Inlay in the project, **Stock** and **Male board** at the top of
the panel choose which board is shown. Each is cut by its own toolpaths.
The male board is shown as it is cut, face up.

## Cutter shapes

Each tool cuts with its own shape.

| Tool | Cuts as |
| --- | --- |
| End mill | A cylinder with a flat end |
| Ball nose | A hemisphere under a cylinder |
| V-bit | A cone of its angle, up to the tool's diameter, with a cylinder above |
| Tapered ball nose | Its ball, its cone and its cutting diameter |
| Drill | A cylinder with a flat end |
| Engraving bit | A cylinder with a flat end |

The project holds no point angle for a drill and no shape for an
engraving bit, so both are cut as plain cylinders, and **Result** says
so. The bottom of a drilled hole is not flat on the machine.

## Result

**Result** gives the facts of the finished stock: the deepest cut and
the operation that made it, whether and how much of the stock is cut
through, and the volume removed. The command line's `dreamcarve
simulate` prints the same lines
([Overview](overview.md#dreamcarve-simulate-dcv)).

### Uncut material

Tick **Uncut material** to see where the finished stock still stands
above what the shapes ask for. Those places are tinted in the warning
color on the stock and listed by operation:

*Square recess · 4 places · 8.7 mm² · up to 6.0 mm*

Click a line to see its places from the top.

What it finds, among others: the corners a round bit leaves in a Pocket
or an inside Profile, a Pocket too narrow for its tool, and ridges
between passes. It is not a warning, and it is off until you turn it on:
most projects have some, and a square corner that a round bit cannot
reach is often what you want. Tabs are not uncut material.

![The plaque with its square recess cut without corner relief: an amber patch in each corner of the recess, and under Result the line Square recess, 4 places, with their area and height](figures/app/sim-uncut.png)

**More than** is how far the stock must stand above the shapes' depths
to count: 0.3 mm unless you change it, from 0.05 to 5 mm.

A place narrower than about two cells is not found. The sliver a 1/8 in
bit leaves in the corner of a hexagon is a quarter of a millimeter wide,
and no quality shows it on a large stock.

In a project with a model, a Surface Finish asks for the model's surface
inside its boundary, raised by its stock to leave, so uncut material
also shows where a finish did not reach the model: the foot of a steep
wall a ball could not get into, a groove narrower than the bit, or the
model's edge beside a tab the finish stayed above. A Surface Rough asks
for nothing: it leaves its skin on purpose.

### Gouges

A **gouge** is the opposite: a cut into material that was meant to
stay. It is looked for in a project with a model that is not hidden:
every place the finished stock is lower than a model's surface, or than
the stock top over a shape a surface operation keeps out of, by more
than the threshold. The places are tinted in the error color on the
stock and listed under **Gouges**, by the operation that cut them:

*Square recess · 1 place · 648.8 mm² · up to 6 mm*

![The plaque with a block model standing across half of its square recess: the recess's Pocket has cut into the block, tinted red on the stock; under Result, Gouges lists Square recess, 1 place, 648.8 mm², up to 6 mm, and the step's summary line ends with 1 gouge in red](figures/app/sim-gouges.png)

Click a line to see its places from the top. The count is at the end of
the step's summary line, *· 1 gouge*, where it cannot be missed; a clean
job says *No gouges.* under Gouges and nothing in the summary line.

**Deeper than** is the threshold: 0.1 mm unless you change it, from
0.02 to 2 mm; a value outside that is refused in the field. Beside a
steep wall the model's height is taken as the lowest within one cell, so
a wall that is true to within a cell is not a gouge, and nor is the
cell along a model's own edge; the panel says so. What it finds: a 2.5D
operation, a Pocket or a Profile, that crosses a model, or a later
operation cutting what a finish left. A Surface Rough does not gouge:
each level keeps out of the model.

Beside a heightmap the surface continues at its picture's edge height
([Models](models.md#heightmaps)). That margin counts as model where a
Surface Finish of the heightmap reaches, except where another operation
asks it lower on purpose, a cut-out or a Pocket; farther out it is
stock, as beside a mesh.

Like uncut material, a gouge is not a warning and does not stop export:
it is for you to read. `dreamcarve simulate` reports the same, and
`--gouge-over <MM>` sets its threshold
([`dreamcarve simulate`](overview.md#dreamcarve-simulate-dcv)). A
project with no model has nothing to gouge, and the checks that run
before export already refuse an operation that cuts outside its own
material.

### The Model layer

**Layers ▸ Model** draws the project's models, pale, together with the
cut stock: what you are about to carve, to compare with what the cut
leaves. A model is drawn as it is, with its underside and its
overhangs, not as the cut will leave it: the stock beside it still
shows the wall the cut leaves under an overhang.

The stock hides what it covers. At a **Stock opacity** of 100 % a model
shows only where the cut has reached it, or gone below it: a finished
surface turns pale, and material still to come off stays the stock's
color. So on a job that has not cut down to the model yet, turning
**Model** on may change nothing you can see, and the row says so under
it: *The stock hides the model where it has not been cut: lower Stock
opacity to see through it*. Lower **Stock opacity** and the stock becomes a veil with the
whole model inside it. Stock that stands within a cell and a half of the
model is drawn as the model, since the grid cannot tell them apart. The
gouge and uncut-material tints stay on the stock; where a gouge has cut
below a model, the model stands through the stock there.

While **Model** is on you can drag the view under the bed and look at
the model, and the stock, from below.

A project with no enabled operation shows its models standing in the
outline of the stock, so a model can be looked at, from every side,
before any operation exists.

## A two-sided project

A project cut from [two sides](two-sided.md) is simulated as the
machine cuts it: the top side's operations from above, then the
stock turned over and the bottom side's from below, into the same
stock. What is shown is what is left between the two faces, open
where the two sides' cuts meet or pass each other.

![The Simulate step of the two-sided spoon stopped at the turn: the scrubber's knob on the mark "Turn the stock over", the top side's three operations cut, the turn's row in the list, the bottom side's two rows dimmed, and Result's Top side, Bottom side and Both sides together](figures/app/simulate-two-sided-turn.png)

![The finished spoon from the Bottom view: its rounded underside up, the cut round it open through but at its four tabs, and the four alignment holes](figures/app/simulate-two-sided-bottom.png)

- **The list** has the top side's operations, then a row with the turn
  (*Turn the stock over, left to right, and put it back in the same
  place. Keep X and Y zero; set Z zero again.*), then the bottom
  side's.
- **The turn.** The scrubber has a mark where the top side ends, with
  the label *Turn the stock over*. Playing stops there once, with the
  stock as the top side leaves it; **Play** goes on with the bottom
  side. Click the label for the stock at the turn. Scrubbing back
  before the turn shows the bottom face uncut again.
- **The side switch** over the step follows the playback: it reads
  **Top** while the top side is being cut and **Bottom** while the
  bottom side is. Pressing it moves the playback: **Top** to the turn,
  **Bottom** to the end of the job.
- **The view.** **Bottom** on the switch, or the playback reaching the
  bottom side, takes the view to the **Bottom** view, looking straight
  up at the underside, and **Top** puts back the view you had. Once you
  turn, slide or zoom the view yourself, or choose a view, the playback
  leaves it where you put it until you next press the switch. The
  bottom side's tool is drawn coming from below.
- **The underside** is lit as if the stock lay turned over, colored by
  the bottom side's operations, and tinted by its own uncut material
  and gouges. The read-out reads the top face, and says nothing while
  the view looks from below.
- **Result** is a side at a time: the facts, the uncut material and
  the gouges under *Top side* and *Bottom side*, each measured from the
  face that is up on that side and checked against the models as that
  side sees them, then *Both sides together*: where the stock is open
  through, the thinnest it is left between the two faces where it is
  not open (a web, a tab), and the wood removed with each bit counted
  once. A click on a bottom-side place takes the Bottom view and frames
  it.

The command line's `dreamcarve simulate` reports the same, a side at a
time, and writes a picture a side
([Overview](overview.md#a-two-sided-project)).

## Display

| Setting | Does |
| --- | --- |
| **Quality** | How finely the stock is divided: **Draft**, **Standard** or **Fine**, 512, 1024 or 2048 cells along its longer side. The cell size is shown under it |
| **Color** | **Material**: one color. **By operation**: each cut place takes the color of the operation that cut it last. **By depth**: each cut place takes its depth's color, from the stock top to the deepest cut. The uncut top keeps the material's color in all three |
| **Stock opacity** | How solid the stock is drawn, from 10 % to 100 % (the default), in steps of 5 %. Below 100 % the toolpath, the tool, the bed and the origin show through the stock, and so do the models while **Model** is on. Drag the slider or click along it; with the keyboard on it, the arrow keys step it |
| **Layers** | What is drawn besides the stock: the tool, the toolpath of the operation being shown, its rapids, the bed and the origin; and **Model**, the project's models as they are ([above](#the-model-layer)) |

The stock is divided into square **cells**, each holding one height. A
wall's position is true to within one cell, and a depth is true at a
cell's center. A finer quality shows smaller things and takes longer to
make.

To follow a toolpath that the stock hides, the path at the bottom of a
deep, narrow cut or one under stock not yet cut, turn on **Layers ▸
Toolpath** and lower **Stock opacity**. Only the stock's nearest surface
is laid over what is behind it, so the stock reads as one veil, not a
tangle of walls seen through one another. The colors and the uncut
material highlight are drawn at the same opacity.

![The plaque colored by depth: pale blue near the top, dark blue at the cut-out, the walls shading down their height, and the depth legend at the top right with a tick for each operation](figures/app/sim-by-depth.png)

These settings, the Model layer, the thresholds of uncut material and
gouges, and the speed you last chose, are remembered between sessions in
the app's preferences (`[simulation]` in `gui.toml`: `model`,
`uncut_mm`, `gouges_mm`). The project file holds nothing of the
simulation.
