# Models and heightmaps

A drawing gives DreamCarve outlines: flat shapes to cut to a depth. A
**model** gives it a surface: a height at every point, for a relief, a
dish, a map or a spoon. Surface operations carve that surface; a Profile
can cut round its outline like any shape.

## Three kinds of model

- **A mesh** is the triangles of an STL, OBJ or 3MF file from a 3D
  modeling program. It has whatever shape you modeled.
- **A heightmap** is a grayscale picture whose brightness is height: a
  terrain tile, a depth chart, a relief someone painted.
- **A contour heightmap** is made from a drawing of filled regions, each
  at one height, such as a layered map of a lake. DreamCarve works the
  surface out from the regions themselves, so each floor is flat and
  each wall stands exactly on its drawn line.

The project keeps its own copy of every model, so the project file
alone is enough to cut it on another computer. It also remembers the
file the model came from, so when you change the design in your
modeling program, DreamCarve can offer to update the model, keeping
where you placed it.

## Seen from straight above

DreamCarve cuts with three axes, from above. What it can cut of a model
is what you see looking straight down. Under an overhang, such as the
underside of a mushroom's cap, the bit cannot reach, so that part is
left standing as a wall down to the stock below it. Turn the model so
the face you want is up, or cut it from [two sides](two-sided.md).

Seen from above, a model also has an **outline**: what it covers. The
Viewport draws it, the handles move it, and a Profile cuts round it.
The outline is made from the model, so you change it by changing the
model, never node by node.

<!-- TODO(diagram): a mushroom-shaped model in section, the stock round
it; the hatched area under the cap left as a wall; the outline marked
on the plan view above it. -->

## Where a model sits in the stock

A model is placed like a shape in plan: move it, and its outline moves.
Its height in the stock is set by **Top**: how far the model's highest
point is below the stock top. Top 0 puts the highest point at the stock
top, which is where a new model lands.

A heightmap adds two more settings, because a picture has no size of
its own in height:

- **Depth** is how deep the relief is, from its highest point to its
  lowest. On an 18 mm board, Top 0 and Depth 5 carve from the stock top
  down to 5 mm below it.
- **Invert** says which way brightness goes. Off, white is highest, as
  in a terrain tile. On, white is lowest, as in a chart that draws deep
  water light.

A contour heightmap uses the same three. Its levels are spaced evenly
over the Depth, and Invert says whether a region painted on top of
another stands higher (*Regions go up*) or deeper (*Regions go down*).
You can also type a height for any region.

Change Top, and the model moves and keeps its depth. Change Depth, and
the top stays and the bottom moves. When you change the stock's
thickness, each model keeps its top where it was, so a relief stays at
the surface of the board you measured.

A mesh has its own height, from the file and the **Units** you choose.
An STL or OBJ file has no unit, and DreamCarve never guesses one: you
say whether its numbers are millimeters, inches or another unit.

## Beside the model

A surface operation usually cuts a little past the model's outline, so
it needs to know what the surface is out there. DreamCarve continues it:

- **beside a heightmap**, flat at the height of the nearest point of
  the picture's edge;
- **beside a mesh**, at its **rim**: the height the model has, seen from
  above, at the nearest point of its outline.

The rim is what keeps the stock round a part standing. A block with
upright sides has its rim at its top, so nothing is cut round it. A
spoon or a dome has its rim at its widest line, so the cut goes down to
there and no lower. Either way, the part is still joined to the board,
and a Profile with tabs cuts it out after the finish.

A surface operation's **boundary** says where it cuts. *To the model's
edge*, the default, works as above. *Around the model, down to its
base* cuts the ring round it down to the model's bottom. *The whole
stock* cuts to the stock's edges. *Inside shapes* cuts only inside
shapes you draw, and out of others: that is how a large relief is cut
coarsely overall and finely in its detail.

## Rough, then finish

A model is carved in two stages, usually with two bits:

- **Surface Rough** clears the stock above the model in level steps
  with an end mill (or a ball nose), and leaves a thin skin.
- **Surface Finish** follows the surface with the bit's own shape,
  usually a ball nose, so the bit touches the model and never cuts into
  it.

How fine the finish comes out depends on the bit and the spacing of
its passes; the [Surface Finish](../user-guide/surface-finish.md) page
explains the choices.

## What it means for you

- Add a model on the Design step, and choose its units before anything
  else: [Models](../user-guide/models.md).
- Set Top, Depth and Invert so the relief fits your board.
- Keep a model that should follow its file linked: [Linked
  models](../user-guide/linked-models.md).
- Rough, finish, then cut the part out with a Profile and tabs.
- Simulate the job to see what the bits reach:
  [Simulation](../user-guide/simulation.md).

## See also

- [Models](../user-guide/models.md), for every setting in the app.
- [Carve a relief](../quick-start/relief.md), [Carve a lake from a
  picture](../quick-start/lake.md) and [Carve a layered
  map](../quick-start/layered-map.md).
