# Pocket

A **Pocket** clears all the material inside a closed shape down to a
depth, leaving a flat floor: a recess for an inlay, a tray, a lid seat.
Shapes inside the pocket are **islands**, left standing at full height;
a shape inside an island is a pocket again.

![The plaque's Panel Pocket in the Inspector: Targets 2 shapes, Tool 1/4 end mill (T1), Depth 4 mm, Strategy Raster; the Strategy group open with Raster angle 0°, Direction Climb, Wall pass Last, Stepover showing "tool's: 40 %" and Rest of None; and the closed groups Depth, Entry and leads "Helix 80 % 15°", Corners and tabs "Relief none", Order and Heights "Safe Z 15 mm"; on the Viewport the green raster lines fill the panel round its island](figures/app/op-pocket.png)

## Add one

1. On the **Design** step, select the pocket's outline and any islands
   inside it.
2. On the **Operations** step, click **Add ▸ Pocket**.
3. Check the **Tool**: a Pocket cuts with a flat end mill.
4. Set the **Depth**. It says **Required** until you do.
5. Drag the Pocket above the Profile that cuts the part out.

The new Pocket clears in rings from the wall inward, with a last pass
round the wall, and comes down on a 15° ramp. [Shapes, holes and
islands](../concepts/shapes-holes-islands.md) explains which shapes
become islands.

## Settings that matter

- **Depth**: how deep the floor is. A number, or one of the choices in
  [Depths](../concepts/depths.md).
- **Strategy** (Setup): **Offset** cuts rings that step in from the
  wall; **Raster** cuts parallel lines at the **Raster angle**. See
  [How the pocket is cleared](#how-the-pocket-is-cleared).
- **Stepover** (Strategy group): how far apart the rings or lines are,
  as a percentage of the bit's diameter. Leave it empty for the tool's,
  shown in gray. Smaller is slower and leaves a smoother floor.
- **Step-down** (Depth group): the most cut in one pass. Leave it empty
  for the tool's.
- **Wall pass** (Strategy group): **Last**, the usual, cuts round the
  walls and islands after the clearing, cleanly. **None** leaves the
  pocket up to one stepover undersize.
- **Entry** (Entry and leads group): how the bit gets down to each
  pass. A **Ramp** or a **Helix** is easier on the bit than a
  **Plunge**, since few end mills cut well at their center.

## How the pocket is cleared

**Offset** follows the wall all the way in, so the floor shows no
lines. Choose it when the floor will be seen.

**Raster** zigzags across the pocket at the angle you choose: 0° runs
the lines along X, 90° along Y. A rectangle is cut in one zigzag per
pass, with no lift. Each line leaves a
faint ridge on the floor, more visible in soft woods; a smaller
stepover makes them finer.

Either way, the wall pass cuts round the walls and islands at the end,
which cleans up the ends of the lines.

## Rough, then finish

To clear a large pocket quickly and still get a clean wall:

1. Add a Pocket with a large bit, and set **Stock to leave** (Depth
   group) to about 0.5 mm. It clears the pocket and leaves that much on
   every wall.
2. Add a second Pocket of the same shapes with a smaller bit, after the
   first.
3. In the second Pocket, set **Rest of** (Strategy group) to the first.
   It then cuts only what the first left: the band on the walls, the
   corners its bit was too round to reach, and slots too narrow for it.

A rest Pocket with **Corner relief** is the usual way to finish a
roughed pocket with square corners.

## Square corners

A round bit leaves a radius in every inside corner, so a square part,
a hinge leaf or a box-joint tenon does not sit flat in the pocket.
**Corner relief** (Corners and tabs group) cuts a short notch into each
corner as the wall pass goes round it:

- **Dogbone** takes the same small bite out of both walls: the usual
  choice for joints and inlays.
- **T-bone** cuts along the longer wall and leaves the other straight:
  use it to keep a visible face clean.

Circles and rounded corners get no notches, and an island's outward
corners need none.

## Check it

The Viewport shows the rings or lines in the operation's color. On the
**Simulate** step, check the floor and the walls. The messages you are
most likely to see:

- The bit is wider than the pocket: that shape is not cut. Use a
  smaller bit.
- An island is too close to the wall: the bit cannot pass between
  them, and the material there stays. Use a smaller bit, or move the
  island.
- The entry does not fit: in a narrow slot a helix becomes a ramp, and
  a ramp a plunge.
- A later operation cuts inside a freed part: the Pocket comes after
  the Profile that cuts the part out. Drag it above.

## If something goes wrong

| You see | What to do |
| --- | --- |
| Faint lines on the floor | Use **Offset**, or a smaller stepover |
| The pocket is undersize at the walls | Set **Wall pass** to **Last**, and check **Stock to leave** is 0 |
| A square part does not fit | Turn on **Corner relief** |
| Material left between an island and the wall | Use a bit narrower than the gap |
| A mark where the bit went down | Use a ramp or a helix entry |

## From the command line

No command adds a Pocket: add it in the app, or by hand in the project
file.

| In the app | Command |
| --- | --- |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how the pocket is cleared, and every
message, is in the [Pocket settings](../reference/operations/pocket.md)
reference.
