# Surface Finish operation

A **Surface Finish** follows the surface of one or more
[models](models.md) with the bit's own shape, so the bit touches the
surface and never enters it. It usually follows a [Surface
Rough](surface-rough.md), which has cleared the stock to an even skin
above the model; the finish takes that skin off in one pass.

A finish lays its passes one of three ways, its **strategy**:
**Parallel**, straight passes at an angle, rising and falling over the
surface; **Waterline**, level rings round the model, best on its steep
sides; or **Constant scallop**, passes a spacing apart along the
surface, so the ridges are as high on a slope as on a flat
([below](#strategy)). A **slope range** limits any of them to the parts
of the surface that are steep or shallow enough, so a Waterline can
finish the steep parts and a Parallel the rest ([The slope
range](#the-slope-range)). **After roughing** begins the finish with a
pass along the walls and over the floors of the terraces the rough
left ([After roughing](#after-roughing)).

A complete Surface Finish, as [Carve a
relief](../quick-start/relief.md) uses it:

```json
{
  "kind": "surface_finish",
  "id": "op2",
  "name": "Finish",
  "enabled": true,
  "targets": [ "i1" ],
  "tool": "t2",
  "strategy": "parallel",
  "scallop_height_mm": 0.02,
  "step_over_fraction": null,
  "step_down_mm": null,
  "angle_deg": 0.0,
  "direction": "both_ways",
  "leave_mm": 0.0,
  "slope_min_deg": null,
  "slope_max_deg": null,
  "adaptive": true,
  "cleanup": null,
  "boundary": "around_model",
  "safe_z_mm": 15.0
}
```

## In the app

On the Operations step, **Add ▸ Surface Finish**, targeting models as
a [Surface Rough](surface-rough.md#in-the-app) does. The Tool picker
lists ball noses, tapered ball noses, end mills and V-bits; each is cut
with its true shape.

![The Surface Finish's editor beside the relief's toolpaths: the tool 1/8 ball nose, Parallel chosen, Waterline and Constant scallop beside it, and the closed groups' summaries](../quick-start/figures/app/relief-03-finish.png)

## Settings

| Group | Row | Default | Field | Means |
| --- | --- | --- | --- | --- |
| **Setup** | **Targets** | the selected models, or the only one | `targets` | Instances of models, cut as one surface |
| | **Tool** | none chosen | `tool` | Ball nose, tapered ball nose, end mill or V-bit |
| | **Strategy** | Parallel | `strategy` | `"parallel"`, `"waterline"` or `"constant_scallop"` ([Strategy](#strategy)) |
| **Depth** | **Step-down** | the tool's | `step_down_mm` | Waterline only: the height between one level's ring and the next. With a ball nose and a scallop height, the scallop height sets it ([Waterline](#waterline)) |
| | **Stock to leave** | 0 | `leave_mm` | Material left on the surface for a second, finer finish |
| **Strategy** | **Scallop height** | empty | `scallop_height_mm` | The ridge a ball leaves between passes. Set, it sets the spacing, shown under the field. Only for a bit with a ball |
| | **Stepover** | the tool's | `step_over_fraction` | The spacing as a fraction of the bit's diameter, where no scallop height sets it. Absent while one does. A Waterline spaces the rings it adds by it, a Constant scallop its passes along the surface |
| | **Angle** | 0° | `angle_deg` | Parallel only: the passes' direction, counter-clockwise from the X axis: 0 runs them along X, 90 along Y |
| | **Direction** | Conventional | `direction` | `"conventional"` or `"climb"` cuts every pass the same way and lifts to come back; `"both_ways"`, Parallel only, cuts there and back, which halves the travel. Choosing Waterline or Constant scallop for a finish set to Both ways sets it to Conventional |
| | **Adaptive** | on | `adaptive` | Waterline only: adds rings where the surface between two levels is shallow. Flats and tops get their rings either way |
| | **Slope from**, **Slope to** | empty | `slope_min_deg`, `slope_max_deg` | Cut only where the surface is this steep, 0° flat to 90° upright ([below](#the-slope-range)) |
| | **After roughing** | off | `cleanup` | A pass along the walls and over the floors of the rough's terraces before the strategy's passes ([below](#after-roughing)). `null` is off. Not shown for a V-bit or a tapered ball nose, which clean neither |
| | **Walls**, **Floors** | both on | `cleanup.walls`, `cleanup.floors` | Which of the two passes: `{ "walls": true, "floors": true }`. A ball nose has no Floors |
| **Boundary** | **Boundary** | To the model's edge | `boundary` | Where it cuts ([below](#boundary)) |
| | **Past the edge line** | 0 | `past_edge_mm` | In a two-sided project, with *To the model's edge*: how far below the model's edge line the cut goes round the model, to overlap the other side; less than 0 stops short ([Two-sided machining](two-sided.md#past-the-edge-line)). The row is under **Boundary** there, and anywhere else only while it is not 0, so a value that does nothing can be seen and cleared |
| **Heights** | **Safe Z** | the project's | `safe_z_mm` | Retract height above the stock top |

A row a strategy does not use is not shown: a Parallel has no
Step-down or Adaptive, a Waterline no Angle, and a Constant scallop
none of the three. Their values stay in the file and do nothing.

## Strategy

All three strategies follow the surface with the bit's own shape and
never enter it; they differ in how they cover it.

| | Parallel | Waterline | Constant scallop |
| --- | --- | --- | --- |
| The passes | Straight lines at an angle, each rising and falling over the surface | Closed rings at level heights, one level a step-down below the last, each ring following the model round at its level | Curves a spacing apart along the surface, working in from the edge of the area it cuts, as rings close round a dome's middle |
| Good at | Gentle surfaces, tops and broad slopes: the passes are evenly spaced seen from above | Steep sides and walls: the rings lie close together where the surface is steep, as contour lines on a map do | A model with steep and shallow parts in one finish: the ridges between passes are about as high on both |
| Weak at | Steep sides, above all ones that face along the passes' ends: passes spaced evenly in plan lie far apart across a steep surface, so the ridges between them are higher | Shallow surfaces, where levels a step apart lie far apart in plan. *Adaptive* fills those with added rings, at the cost of time | Time: its passes are curves of many short moves, with more links between them than a Parallel's, and it takes longer to work out |
| Direction | Conventional, Climb or Both ways | Conventional or Climb | Conventional or Climb |

On the relief of [Carve a relief](../quick-start/relief.md), with the
1/8 in ball at a scallop height of 0.02 mm, a Parallel finish is a
program of about nine minutes; a Waterline over the whole relief takes
about twenty: the pillowed top is shallow, and *Adaptive* fills it ring
by ring. Working a finish out takes far less time than cutting it: on
a test build on an Apple-silicon Mac, each of the three strategies made
the finish of a larger relief, 150 × 100 mm and 10 mm deep, with the
same ball at a scallop height of 0.05 mm, in three and a half to four
and a half seconds, and exported it in six to eight, since export makes it again and checks
every move. At a scallop of 0.02 mm the three look
alike from a distance; the passes' pattern is what differs. The three
from above in the Simulate step:

![The relief from above in the Simulate step after a Parallel finish: faint straight lines along X across the whole tile; Finish 8 min 45 s](figures/app/surface-finish-parallel.png)

![The same relief after a Waterline finish: faint rings round the pillowed top's crown, each rise and the tile's edge; Finish 20 min 23 s](figures/app/surface-finish-waterline.png)

![The same relief after a Constant scallop finish: faint rings that follow the tile's edge inwards and close round the pillowed top's middle, as even on the rises' sides as on the top](figures/app/surface-finish-constant-scallop.png)

The usual answer for a model with both steep and shallow parts is
both: a Waterline on the steep parts and a Parallel on the rest, each
limited by a [slope range](#the-slope-range).

**Lifting between passes.** A Parallel finish set to Conventional or
Climb cuts every pass the same way and lifts to come back to the start
of the next. When those lifts are a good part of its time, the panel
says so under Direction, from the toolpath it already has: *Lifting
between passes: about 4 min of 12. Both ways links most passes.* The
two numbers are the export estimate's own arithmetic, so they agree
with Program Details. *Both ways* links the passes nearest end first
and lifts only where a pass climbs a steep rim; on the dome of the
both-ways tests it lifted a quarter less often and took about 20 %
less time. The line is not shown for Both ways, Waterline or Constant
scallop, nor when the lifts are a small part of the time.

## Waterline

A Waterline cuts the model at levels: the top of what there is to cut,
then every step-down below it to the operation's [floor](surface-rough.md),
and also the height of every flat of the model wide enough to hold the
bit. At each level the bit goes round the model, as a contour line
goes round a hill: a ring outside a rise, a ring inside a hollow, one
for each separate part. Seen from above a ring is the model's outline
at that level grown by the bit's radius and a stand-off of about
0.07 mm; in height, the bit comes down until it touches the surface,
so a ball on a slope rides on it, a little below the level, rather
than hanging at the level with its tip in the air. A ring is never let
down more than the bit's radius below its level, nor further than
where the bit's rim is at its level, so beside an upright wall a flat
bit stays at its level.

A bit **taller than it is wide**, a tapered ball nose or a V-bit
narrower than 90°, would reach far down a wall on its long flank. Its
ring stands further out instead: where the flank, with the tip at the
ring's height, clears everything of the model above it. So on a steep
side it still cuts a ring a level, a step-down apart, rather than every
ring falling to the foot of the wall. A ball nose, an end mill and a
90° V-bit are not affected.

The rings of one rise are cut from its top down to where it joins the
next, before the next rise is begun, and within a level the added
rings (below) are cut from the inside out, then the level's own ring.
Between two rings the bit stays down where the link clears the surface
and is short, and otherwise lifts to safe Z.

Its settings:

- **Step-down.** The height between levels. Empty takes the tool's
  Step-down. With a **ball nose** or a **tapered ball nose** and a
  **Scallop height**, the scallop height sets it instead: the spacing the scallop height gives (as for
  a Parallel), times the sine of *Slope from*, or of 30° when *Slope
  from* is empty or 0°. For the 1/8 in ball at 0.02 mm that is 0.25 mm, or
  0.36 mm with *Slope from* at 45°. A step-down under 0.01 mm is
  refused by name: raise the scallop height or *Slope from*. The field
  then shows the step-down the scallop height sets, *scallop's:
  0.3552 mm*, and cannot be typed in; its tooltip says why. A value it
  held before is kept for when Scallop height is cleared. A tapered
  ball nose's scallop height counts only while the ridge is inside its
  ball, as for a Parallel; past that the Step-down field or the tool's
  is used, and a warning says so.
- **Scallop height** and **Stepover.** The spacing of the rings
  *Adaptive* adds, as of a Parallel's passes.
- **Direction.** *Conventional* or *Climb*. A ring goes one way round
  the model: Climb is clockwise round a rise and counterclockwise inside
  a hollow, Conventional the other way. *Both ways* is not offered: a
  closed ring has no there and back, so a Waterline set to
  `"both_ways"` in the file is refused, *is a Waterline set to cut both
  ways, which only a Parallel finish can*. Switching a Parallel set to
  Both ways to Waterline sets Direction to Conventional, the default.
- **Stock to leave.** The bit stays that far off the surface, beside
  and above, for a second finish.
- **Flats and tops** are always filled: a flat large enough for the
  bit, and the top of each rise, are cut ring by ring a spacing apart
  to the middle, which the bit touches.
- **Adaptive**, on by default. Levels a step-down apart are close
  together in plan on a steep side and far apart on a shallow one.
  Adaptive adds rings wherever the surface between a level's ring and
  the rings of the level above is wider than the spacing, from the
  lower ring inwards a spacing apart. So no point of the surface is
  further than the spacing, seen from above, from a ring. Off, only the
  levels' rings are cut, with the flats and tops: quick, and right for
  a model of upright walls.
- **Slope from** and **Slope to.** The rings are cut only where the
  surface is that steep ([below](#the-slope-range)).

What a Waterline will not do:

- **No undercuts.** The bit comes from above: what is under an
  overhang is not followed, as for any surface operation.
- **Nothing between the rings but what Adaptive adds.** Off, a shallow
  slope is left in terraces a step-down high.
- **No *Both ways*.**

*To the model's edge* and *Around the model, down to its base* reach
the bit's diameter past the model's outline and, for a Waterline, the
stand-off further. With the second the lowest ring goes round the
model's foot; with the first no ring is below the model's rim outside
its outline.

**Limits.** A Waterline may add 20,000 rings; one that reaches that is
warned of (`surface_refinement_truncated`), and one whose added rings
would take more work than an operation may is spaced wider to fit,
also warned of (`surface_refinement_coarsened`). Both say what to do:
a smaller boundary, or the shallow parts to a Parallel finish with a
slope range.

A level's outline may have up to 50,000 corners. A contour heightmap
traced from a map has many: each curve of the drawing is thousands of
short straight pieces. Over 12,000 corners a level, its outline is
simplified within 0.005 mm, which the rings' gap from the wall already
allows for, so the bit never comes nearer the wall for it. A level
still over 50,000 corners is refused, *cannot cut at Z … mm: its
model's outline there has … corners*, with what to do for the model:
reduce a mesh in the program that made it, smooth a picture or use one
with fewer pixels, or simplify a drawing's curves in the program that
drew it. Any of them can instead carve a smaller part with the
boundary *Inside shapes*.

## Constant scallop

A Constant scallop spaces its passes **along the surface**, where a
Parallel spaces them seen from above. On a slope a Parallel's passes
are further apart along the surface than in plan, and the ridges
between them grow with that; a Constant scallop's passes stay a spacing
apart however steep the surface is, so the ridges are about as high on
the steep parts as on the shallow ones. On DreamCarve's test wedge, in
the simulation, the ridges on its steep and its shallow face were
within 8 % of each other, where a Parallel finish's differed about
fourfold; on a hemisphere within about 12 %, where a Parallel's
differed more than twice. Nothing of this has been measured on a
machine.

The first pass runs round the edge of the area the bit may cut (the
boundary, a hair inside it). Each next pass is a spacing further in
along the surface, so the passes follow the edge's shape inwards and
close round the middle of a dome or a rise. A pass breaks where the
bit may not cut, beside kept material, off the stock or outside a
slope range, and is entered again past it, the bit staying down only
where the link between clears the surface.

Its settings are a Parallel's without Angle, and with two directions:

- **Scallop height** and **Stepover**: the spacing along the surface,
  as of a Parallel's passes ([Scallop height and
  stepover](#scallop-height-and-stepover)).
- **Direction.** *Conventional* or *Climb*: each pass is one curve cut
  one way. Climb goes counterclockwise round a dome's middle, Conventional
  clockwise. A pass that does not close is cut from the same end it
  starts at, so it keeps the direction too. *Both ways* is not offered:
  a Constant scallop set to `"both_ways"` in the file is refused, *is a
  Constant scallop set to cut both ways, which only a Parallel finish
  can*.
- **Stock to leave**, **Slope from** and **Slope to**, **After
  roughing** and **Boundary**, as for any finish. There is no Step-down
  and no Adaptive.

**At the edges.** A boundary's edge is cut, by the first pass. A slope
range's edge is not: the first pass inside a range lies a spacing in
from its edge, as if the pass of the finish on the other side of the
edge were on it, and a Constant scallop can be paired by slope with a
Waterline as a Parallel can ([below](#the-slope-range)).

**More, shorter moves.** A Parallel pass is a straight line in plan;
a Constant scallop pass is a curve, written as many short straight
moves. On a 150 × 100 mm relief it made about a third more moves than
a Parallel at the same spacing, and it takes a little longer to work
out: on a test build on an Apple-silicon Mac, about four and a half
seconds against four, and on a 200 × 150 mm lake bed about nine and a
half against eight. Read the estimate before you choose it for a large
model.

**Its limits.** It samples the surface on a grid of cells an eighth of
the bit's radius or half the spacing across, whichever is finer. A
spacing finer than the cells of a large area can be sampled at is
refused before any work, *spaces its passes … mm apart, finer than its
surface can be sampled*: raise the scallop height or the stepover, or
cut a smaller area with a boundary. So is a finish whose passes or
points would be more than one operation may hold.

## After roughing

**After roughing** (`cleanup`, off by default) begins the finish with
one pass along the **walls** and over the **floors** of the terraces a
Surface Rough left, each at its final level, before the strategy's
passes follow the surface. It is for models that are mostly flats and
walls, a tray or raised lettering, where a rough leaves its skin on
every wall and floor and a finish's passes over them leave steps
along the walls.

After a rest rough ([Surface Rough: Rest
roughing](surface-rough.md#rest-roughing)) the passes follow the
walls and floors the rest rough opened as well as the rough's: the
terraces are the first rough's, and an inlet counts as roughed where
the rough or any rest rough after it reached it. An inlet no rough
reached is still left alone. A Waterline's own rings read no rough,
so they are the same with or without one.

![A Surface Finish of the tray with After roughing on, Walls and Floors ticked, in the Strategy group under Slope from and Slope to; beside it the toolpaths: a ring round the tray's outside, rings round the pocket's walls and over its floor, and the Parallel passes](figures/app/surface-finish-cleanup.png)

**Which tool.** The cleanup is cut with the finish's own tool, and
only the passes it can cut are offered:

| Tool | Walls | Floors |
| --- | --- | --- |
| End mill | Yes | Yes |
| Ball nose | Yes | No: a ball over a floor leaves scallops, which the finish is for |
| Tapered ball nose, V-bit | No | No: neither is offered, and the finish has no *After roughing* |

So with a ball nose there is no Floors switch, and choosing a ball nose
for a finish that cleans floors turns Floors off in the same step. A
file that still asks a tool for a pass it cannot cut shows that switch,
so you can clear it, and the finish is refused until you do: *the
walls take an end mill or a ball nose, the floors an end mill*.

**Where its levels come from.** The terraces are the rough's: those of
the nearest enabled Surface Rough above the finish in the list that
cuts one of the same models, with that rough's step-down, its flats
and its stock to leave. With no such rough they are the levels a rough
with the finish's own tool would cut: the finish's step-down (the
Step-down field of a Waterline, otherwise the tool's) and its own stock
to leave.

- **Walls.** Each wall the rough left is cut once, at the deepest level
  the rough found it, the terrace's final level: the bit's radius and
  the finish's stock to leave from the model, so the rough's skin on
  the wall comes off.
- **Floors.** A terrace's floor is a flat of the model, or the floor
  beside it, where it meets the model. It is cleared in rings from its
  edge inwards, the finish's spacing apart; the edge is not cut again
  where a wall pass runs along it.
- **Heights.** Every pass is at the model's surface at its level, with
  the finish's stock to leave, and rises where the surface asks.
- **What is not cleaned:** the walls of a recess a Pocket cut, and the
  boundary's own edge. A pass never reaches stock the rough did not
  clear.
- **Order.** The levels from the top down; at each level the walls,
  then the floor's rings, the bit staying down between them only over
  that floor and lifting to safe Z between levels. A Parallel set to
  Both ways cuts its cleanup Conventional.

With *After roughing* on, the two boundaries round the model reach as
far past the model as a Waterline's, the bit's diameter and the stand-off. On
DreamCarve's stepped test mesa the cleanup cuts each terrace's wall and
floor once, at its final level, and nowhere else.

## Scallop height and stepover

A ball leaves a small ridge, a **scallop**, between two passes. Its
height depends on the ball's radius `R` and the spacing `s` of the
passes: the spacing that leaves a ridge `h` high on a flat is twice the
square root of `2·R·h − h²`. Set the scallop height you will accept,
and the spacing follows:

| Scallop height | 1/16 in ball (1.5875 mm) | 1/8 in ball (3.175 mm) | 1/4 in ball (6.35 mm) |
| --- | --- | --- | --- |
| 0.01 mm | 0.25 mm apart | 0.36 mm | 0.50 mm |
| 0.02 mm | 0.35 mm | 0.50 mm | 0.71 mm |
| 0.05 mm | 0.55 mm | 0.79 mm | 1.12 mm |
| 0.1 mm | 0.77 mm | 1.11 mm | 1.58 mm |

Halving the scallop height brings the passes about 30 % closer and the
program as much longer. On a slope the ridges between parallel passes
are higher than on a flat, since the passes are spaced in plan; a
second finish at another angle, a finer scallop height, or a
[Constant scallop](#constant-scallop) finish, which spaces its passes
along the surface, evens them.
0.02 to 0.05 mm sands off easily in hardwood.

A scallop height must be above 0 and below the ball's radius
(`surface_scallop_out_of_range`). An end mill and a V-bit have no ball,
so a scallop height does nothing for them and is said
(`surface_scallop_not_used`); they are spaced by the stepover, which
the editor shows instead.

## Stock to leave

`leave_mm` keeps the bit that far off the surface everywhere. Use it
for a first finish with a large ball, followed by a second finish of
the same model with a small one and no leave. It may not be more than
the model is tall.

## Boundary

A finish takes the same four boundaries as a rough ([Surface
Rough](surface-rough.md#boundary)). *To the model's edge*, the
default, and *Around the model, down to its base* both reach the
bit's diameter past the outline. With the first the bit goes no lower
there than the model's rim, the height the model has at its edge seen
from above: a rounded edge is finished round to its widest line, the
stock beside upright sides is not touched below their top, and the
part stays in its stock until a [Profile](profile.md) with tabs cuts
it out. With the second the model's sides are finished down to their
foot, which is through the stock for a model as thick as it. Beside a
heightmap there is no foot with either: its surface
continues flat at the picture's edge height, and the finish follows it
there. Where the model stands in a recess a Pocket cut, the
finish keeps the recess's walls: its bit stays inside the Pocket's area.

In a project cut from two sides, *To the model's edge* finishes round
the model down to its edge line, where the other side's finish meets
it, and **Past the edge line** (`past_edge_mm`) overlaps the two sides
or stops short of the line. At 0 a ball nose leaves a thin fin at the
line, and beside an upright wall a Parallel finish leaves up to 1.5 mm
whatever *Past the edge line* says: finish such a wall with a Waterline,
or *After roughing* ([Two-sided machining](two-sided.md#past-the-edge-line)).

A finish cuts in one pass, so wherever its bit goes the stock above
must already be gone. When it reaches past what the Surface Roughs
before it clear, or no rough comes before it, it is warned of
(`surface_finish_outside_rough`), with how far and how deep the stock
it would meet is. What a Pocket before it cleared to the finish's floor
counts as cleared. The finish's toolpath is the same either way; the
warning is so you do not bury a 1/8 in ball in a full-depth cut.

## The slope range

**Slope from** and **Slope to** (`slope_min_deg`, `slope_max_deg`)
limit a finish to where the surface is at least and at most that
steep, in degrees from 0 (flat) to 90 (upright); both ends are
included. Every strategy takes them.

- **Both empty** is no limit: the whole surface is cut.
- **One empty** is that end open: *Slope from* 45 with *Slope to*
  empty cuts everything from 45° up to upright, and *Slope to* 30 with
  *Slope from* empty everything up to 30°.
- **What is measured** is the slope of the bit's path over the
  surface, not of the bare model: a ball rolls over an edge, so the
  slope its center follows there is rounded off, and a wall it cannot
  stand against is never quite 90°. It is measured on a grid of cells
  about a sixteenth of the bit's diameter across (0.2 mm for a 1/8 in
  ball), and a cell is in the range or out as a whole.
- **A pass or ring breaks** where it leaves the range, and the bit
  lifts and comes down again where it comes back in, unless the link
  between stays inside the range and clears the surface. A range that
  picks out many small patches spends much of its time in those lifts
  and plunges.

**Two finishes that meet.** Give the steep parts to a Waterline and the
shallow ones to a Parallel, with ranges that meet: *Slope from* 45° and
*Slope to* 90° on the Waterline, *Slope from* 0° and *Slope to* 45° on
the Parallel, the same tool and scallop height on both. A cell is
given to one of the two only, so the halves leave no strip between them
uncut and do not cut one twice; where they meet, along the 45° line,
they agree to within about a cell and a half of the slope's grid
(0.3 mm with the 1/8 in ball). A Waterline from 45° also takes its
step-down from 45° rather than 30° when a scallop height sets it, so it
cuts fewer levels. [Carve a relief](../quick-start/relief.md#9-steep-sides-with-a-waterline)
finishes the relief this way, step by step.

**Problems.**

- **An empty range warns.** A range none of the surface inside the
  boundary is in cuts nothing, and says so (`surface_slope_empty`):
  *none of the surface it may cut is from …° to …° steep*. Widen the
  range, or clear both fields.
- **An invalid range is an error** (`surface_slope_invalid`): an end
  below 0 or above 90, or *Slope from* above *Slope to*. Export and
  `check` refuse it, naming the operation and both ends.
- **A range that picks out too many patches** (more than 50,000) is
  refused, with what to do: widen it, smooth the model, or cut a
  smaller area with a boundary.

## Accuracy

The bit never goes into the model. For every point of every pass the
finish finds the lowest the bit's own shape, ball, flat, V or tapered
ball, can be over the model there, on a sampling of the model fine
enough for the bit (about 0.04 mm where the bit comes near the
surface), and it reads that every 0.03 mm along every move, not only
at the move's ends. Before export the safety pass reads the written
program again the same way (S24, [Safety](safety.md) rule 17), allowing
only the rounding of the program's last decimal place.

So the error is all on the high side: the bit rides a little above the
surface, never below it. On DreamCarve's test shapes, a dome, a cone and
a wedge, with each of the four bit shapes, that ride measured up to
about 0.07 mm on slopes up to 45° for a Parallel finish; on steeper
slopes and beside a vertical wall a point of the bit's edge stands a
little further off, as any sampled surface does. A Waterline's rings,
on the same shapes and bits, came within 0.08 mm of the surface
everywhere along them, and its rings on a cone were within 0.05 mm of
the height the bit touches at. A Constant scallop's passes, on the
same shapes and bits, were never below them and at most 0.066 mm off.
Seen from above, a Waterline's ring
stands about 0.07 mm further out than the bit's radius alone would put
it, on purpose; on a PureCutCNC test cone its rings were 0.04 to
0.07 mm outside PureCutCNC's own. Nothing of this has been measured on
a machine yet: your machine's own accuracy and the wood's movement are
larger.

**Descents are fed as plunges.** A move that goes down is slowed so the
bit never descends faster than the tool's plunge rate; a move straight
down is made at the plunge rate. No arc is fitted to a finish: it is
straight lines only.

## Choosing a bit

- **A ball nose** is the usual finishing bit. A smaller ball reaches
  into finer detail and needs closer passes for the same scallop: a
  1/8 in ball on a relief, a 1/4 in ball on a large gentle surface.
- **A tapered ball nose** has a small ball on a strong cone, so it
  reaches fine detail and deep narrow places that a straight 1/16 in
  ball would break in. Its scallop is reckoned on its tip's ball, and
  only up to where the ball meets the cone: a scallop height above that
  is not used, and the warning says where the ball ends. A tapered bit
  records its flute length; a finish that takes the tip deeper below
  the stock top than its flutes are long is warned of
  (`surface_beyond_flute`), since the shank above them may rub on
  stock standing beside the cut. See [Tapered ball
  nose](tapered-ball-nose.md).
- **An end mill** finishes flats and walls cleanly, and leaves steps on
  slopes.
- **A V-bit** gives a fine line on a gentle surface, and wears quickly.

A cutting length limits depth: a bit can only finish as deep as its
flutes reach, whatever the program says.

## Long programs

A finish is many short moves. The 60 mm relief of [Carve a
relief](../quick-start/relief.md) is a 12,000-line program of nearly
nine minutes with a 1/8 in ball at a scallop of 0.02 mm; a 300 × 200 mm
relief can be hundreds of thousands of lines and hours. The estimate
in `check` and on the Export step is shown before you export: read it.
DreamCarve works within limits so a slip in a setting cannot hang it:
more than 100,000 passes, or more points than it can read in reasonable
time, is refused before the work is done, with what to change, usually a
larger scallop height or a smaller boundary.

Making the toolpath of a large finish takes time too, seconds to tens
of seconds, off the window's thread. A long program is a long time for
the machine to run unattended: see [Safety](safety.md#3d-work).

## Problems

Warnings and errors are listed in
[Warnings](warnings.md#surface-operations), each with what to do.
