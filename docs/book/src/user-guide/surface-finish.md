# Surface Finish operation

A **Surface Finish** follows the surface of one or more
[models](models.md) with the bit's own shape, so the bit touches the
surface and never enters it. It usually follows a [Surface
Rough](surface-rough.md), which has cleared the stock to an even skin
above the model; the finish takes that skin off in one pass.

A finish lays its passes one of two ways, its **strategy**:
**Parallel**, straight passes at an angle, rising and falling over the
surface; or **Waterline**, level rings round the model, best on its
steep sides ([below](#strategy)). A **slope range** limits either to
the parts of the surface that are steep or shallow enough, so a
Waterline can finish the steep parts and a Parallel the rest ([The
slope range](#the-slope-range)). **Constant scallop**, a third
strategy, lays passes a spacing apart along the surface, so the ridges
are as high on a slope as on a flat; this chapter does not describe it
yet.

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
| | **Strategy** | Parallel | `strategy` | `"parallel"` or `"waterline"` ([Strategy](#strategy)). `"constant_scallop"` is refused by this build |
| **Depth** | **Step-down** | the tool's | `step_down_mm` | Waterline only: the height between one level's ring and the next. With a ball nose and a scallop height, the scallop height sets it ([Waterline](#waterline)) |
| | **Stock to leave** | 0 | `leave_mm` | Material left on the surface for a second, finer finish |
| **Strategy** | **Scallop height** | empty | `scallop_height_mm` | The ridge a ball leaves between passes. Set, it sets the spacing, shown under the field. Only for a bit with a ball |
| | **Stepover** | the tool's | `step_over_fraction` | The spacing as a fraction of the bit's diameter, where no scallop height sets it. Absent while one does. A Waterline spaces the rings it adds by it |
| | **Angle** | 0° | `angle_deg` | Parallel only: the passes' direction, counter-clockwise from the X axis: 0 runs them along X, 90 along Y |
| | **Direction** | Conventional | `direction` | `"conventional"` or `"climb"` cuts every pass the same way and lifts to come back; `"both_ways"`, Parallel only, cuts there and back, which halves the travel |
| | **Adaptive** | on | `adaptive` | Waterline only: adds rings where the surface between two levels is shallow. Flats and tops get their rings either way |
| | **Slope from**, **Slope to** | empty | `slope_min_deg`, `slope_max_deg` | Cut only where the surface is this steep, 0° flat to 90° upright ([below](#the-slope-range)) |
| **Boundary** | **Boundary** | Around the model | `boundary` | Where it cuts ([below](#boundary)) |
| **Heights** | **Safe Z** | the project's | `safe_z_mm` | Retract height above the stock top |

A row a strategy does not use is not shown: a Parallel has no
Step-down or Adaptive, a Waterline no Angle. Their values stay in the
file and do nothing. `cleanup`, the *After roughing* switch, begins
the finish with a pass along the walls and over the floors of the
terraces the rough before it left; this chapter does not describe it
yet, and `null` leaves it off. Only the passes the tool can cut are
offered: an end mill cleans walls and floors, a ball nose the walls
alone (its pass over a floor would leave scallops), so with a ball
nose there is no Floors switch and choosing one turns Floors off; a
V-bit or a tapered ball nose cleans neither, and has no *After
roughing* switch.

## Strategy

Both strategies follow the surface with the bit's own shape and never
enter it; they differ in how they cover it.

| | Parallel | Waterline |
| --- | --- | --- |
| The passes | Straight lines at an angle, each rising and falling over the surface | Closed rings at level heights, one level a step-down below the last, each ring following the model round at its level |
| Good at | Gentle surfaces, tops and broad slopes: the passes are evenly spaced seen from above | Steep sides and walls: the rings lie close together where the surface is steep, as contour lines on a map do |
| Weak at | Steep sides, above all ones that face along the passes' ends: passes spaced evenly in plan lie far apart across a steep surface, so the ridges between them are higher | Shallow surfaces, where levels a step apart lie far apart in plan. *Adaptive* fills those with added rings, at the cost of time |
| Direction | Conventional, Climb or Both ways | Conventional or Climb |

On the relief of [Carve a relief](../quick-start/relief.md), with the
1/8 in ball at a scallop height of 0.02 mm, a Parallel finish is a
program of about nine minutes; a Waterline over the whole relief takes
about twenty: the pillowed top is shallow, and *Adaptive* fills it ring
by ring. At a scallop of 0.02 mm the two look alike from a
distance; the passes' pattern is what differs. The two from above in
the Simulate step:

![The relief from above in the Simulate step after a Parallel finish: faint straight lines along X across the whole tile; Finish 8 min 45 s](figures/app/surface-finish-parallel.png)

![The same relief after a Waterline finish: faint rings round the pillowed top's crown, each rise and the tile's edge; Finish 20 min 23 s](figures/app/surface-finish-waterline.png)

The usual answer for a model with both steep and shallow parts is
both: a Waterline on the steep parts and a Parallel on the rest, each
limited by a [slope range](#the-slope-range).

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
down further than where the bit's rim is at its level, so beside an
upright wall a flat bit stays at its level.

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
  the model: Climb is clockwise round a rise and anticlockwise inside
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

*Around the model* reaches the bit's diameter past the model's outline
and, for a Waterline, the stand-off further, so the lowest ring goes
round the model's foot.

**Limits.** A Waterline may add 20,000 rings; one that reaches that is
warned of (`surface_refinement_truncated`), and one whose added rings
would take more work than an operation may is spaced wider to fit,
also warned of (`surface_refinement_coarsened`). Both say what to do:
a smaller boundary, or the shallow parts to a Parallel finish with a
slope range.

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
second finish at another angle, or a finer scallop height, evens them.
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

A finish takes the same three boundaries as a rough ([Surface
Rough](surface-rough.md#boundary)). *Around the model* reaches the
bit's diameter past the outline, so a model's sides are finished down
to their foot. Beside a heightmap there is no foot: its surface
continues flat at the picture's edge height, and the finish follows it
there. Where the model stands in a recess a Pocket cut, the
finish keeps the recess's walls: its bit stays inside the Pocket's area.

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
included. Either strategy takes them.

- **Both empty** is no limit: the whole surface is cut.
- **One empty** is that end open: *Slope from* 45 with *Slope to*
  empty cuts everything from 45° up to upright, and *Slope to* 30 with
  *Slope from* empty everything up to 30°.
- **What is measured** is the slope of the bit's path over the
  surface, not of the bare model: a ball rolls over an edge, so the
  slope its centre follows there is rounded off, and a wall it cannot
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
the height the bit touches at. Seen from above, a Waterline's ring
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
