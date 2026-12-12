# Bore

A **Bore** cuts a round hole bigger than the end mill, to the size you
drew: screw holes, dowel holes, holes for a bolt or a bearing. For each
circle, the bit spirals down inside the hole, close to the wall, then
cuts one full circle at the bottom, so the wall is round and to size and
the floor is flat. A [Drill](drill.md) only plunges, so its hole is
always the bit's size: use a Bore when the hole is bigger than the bit.

![The plaque's Screw holes Bore in the Inspector: Targets 4 shapes, Tool 1/8 end mill (T2), Depth 12 mm; the Depth group open with Pitch showing "tool's: 2 mm", Stock to leave 0 mm and Through-cut allowance 0.2 mm; the Strategy group open with Direction Climb; and the Heights group open with Safe Z 15 mm; on the Viewport the four holes carry blue circles](figures/app/op-bore.png)

## Add one

1. Draw each hole as a circle the size you want it.
2. Select the circles on the **Design** step.
3. On the **Operations** step, click **Add ▸ Bore**. The menu offers
   **Bore** only when every selected shape is a circle.
4. Choose a flat end mill as the **Tool**: a Bore cuts the wall with the
   side of the bit.
5. Set the **Depth**. For a hole right through, click **Through** under
   the field ([Depths](../concepts/depths.md)).

Put the Bore before the Profile that cuts its part out, while the part
is still held all round.

## Choose the bit

A Bore needs room to spiral, and must reach the middle of the hole. So
the hole must be a little wider than the bit, and no more than twice its
width:

| End mill | Holes it bores |
| --- | --- |
| 3.175 mm (1/8 in) | about 3.28 to 6.35 mm |
| 6.35 mm (1/4 in) | about 6.45 to 12.7 mm |

A hole the bit's size is a Drill's job. A hole wider than twice the bit
would leave a round core standing, which comes loose in a through hole
and can be thrown by the bit, so a Bore skips it: clear it with a
[Pocket](pocket.md), or use a bigger end mill.

## Settings that matter

- **Pitch** (Depth group): how far down each turn of the spiral goes.
  Leave it empty to use the tool's step-down; it can be no more. A
  smaller pitch takes more turns, and gives a smoother wall and a
  lighter cut in hard materials or with a small bit.
- **Stock to leave** (Depth group): material left on the wall, so the
  hole comes out that much smaller all round.
- **Direction** (Strategy group): **Climb** is the usual.

For a cleaner wall in a hard material, use two Bores of the same holes:
the first with a **Stock to leave** of about 0.2 mm, the second with 0,
to take the last of it off the wall.

## Check it

The Viewport marks each hole the Bore cuts. Holes it cannot cut are
skipped, with a warning for each, and the others are still cut:

- The hole leaves the bit no room to spiral: use a smaller end mill, or
  a Drill for a hole the bit's size.
- The hole is more than twice the bit: use a Pocket, or a bigger end
  mill.
- The target is not a circle.

## From the command line

No command adds a Bore: add it in the app, or by hand in the project
file.

| In the app | Command |
| --- | --- |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how each hole is cut and every
message, is in the [Bore settings](../reference/operations/bore.md)
reference.
