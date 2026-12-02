# Surface Finish operation

A **Surface Finish** follows the surface of one or more
[models](models.md) with the bit's own shape, so the bit touches the
surface and never enters it. It usually follows a [Surface
Rough](surface-rough.md), which has cleared the stock to an even skin
above the model; the finish takes that skin off in one pass.

This build lays its passes one way, **Parallel**: straight passes at an
angle, rising and falling over the surface. **Waterline** (level rings,
for steep sides) and **Constant scallop** are coming; the editor shows
them as *Not available yet*.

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

![The Surface Finish's editor beside the relief's toolpaths: the tool 1/8 ball nose, Parallel chosen with Waterline and Constant scallop marked Not available yet, and the closed groups' summaries](../quick-start/figures/app/relief-03-finish.png)

## Settings

| Group | Row | Default | Field | Means |
| --- | --- | --- | --- | --- |
| **Setup** | **Targets** | the selected models, or the only one | `targets` | Instances of models, cut as one surface |
| | **Tool** | none chosen | `tool` | Ball nose, tapered ball nose, end mill or V-bit |
| | **Strategy** | Parallel | `strategy` | `"parallel"`. `"waterline"` and `"constant_scallop"` are refused by this build |
| **Depth** | **Stock to leave** | 0 | `leave_mm` | Material left on the surface for a second, finer finish |
| **Strategy** | **Scallop height** | empty | `scallop_height_mm` | The ridge a ball leaves between passes. Set, it sets the spacing, shown under the field. Only for a bit with a ball |
| | **Stepover** | the tool's | `step_over_fraction` | The spacing as a fraction of the bit's diameter, where no scallop height sets it. Absent while one does |
| | **Angle** | 0° | `angle_deg` | The passes' direction, counter-clockwise from the X axis: 0 runs them along X, 90 along Y |
| | **Direction** | Conventional | `direction` | `"conventional"` or `"climb"` cuts every pass the same way and lifts to come back; `"both_ways"` cuts there and back, which halves the travel |
| **Boundary** | **Boundary** | Around the model | `boundary` | Where it cuts ([below](#boundary)) |
| **Heights** | **Safe Z** | the project's | `safe_z_mm` | Retract height above the stock top |

`step_down_mm`, `adaptive` and `cleanup` belong to strategies this
build does not cut yet; leave them as a new operation has them.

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
to their foot. Where the model stands in a recess a Pocket cut, the
finish keeps the recess's walls: its bit stays inside the Pocket's area.

A finish cuts in one pass, so wherever its bit goes the stock above
must already be gone. When it reaches past what the Surface Roughs
before it clear, or no rough comes before it, it is warned of
(`surface_finish_outside_rough`), with how far and how deep the stock
it would meet is. What a Pocket before it cleared to the finish's floor
counts as cleared. The finish's toolpath is the same either way; the
warning is so you do not bury a 1/8 in ball in a full-depth cut.

## The slope range

`slope_min_deg` and `slope_max_deg` will limit a finish to where the
surface is steeper or shallower than a slope, from 0° (flat) to 90°
(vertical), to pair a Waterline on the steep parts with a Parallel on
the rest. This build checks them (`surface_slope_invalid` for a range
outside 0–90° or upside down) but does not cut them yet: a finish with
either set is refused by name, *sets a slope range …, which this build
of DreamCarve cannot cut yet; clear it*. The editor does not show the
two rows. Leave both `null`.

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
about 0.07 mm on slopes up to 45°; on steeper slopes and beside a
vertical wall a point of the bit's edge stands a little further off, as
any sampled surface does. Nothing of this has been measured on a
machine yet: your machine's own accuracy and the wood's movement are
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
