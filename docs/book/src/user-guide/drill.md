# Drill

A **Drill** plunges the bit straight down at the center of each circle:
dowel holes, screw holes, pilot holes. The bit never moves sideways, so
the hole comes out the size of the bit. For a hole bigger than the bit,
use a [Bore](bore.md), which spirals an end mill down to the size you
drew. To open a cone round the top of a hole for a screw head, add a
[countersink](#countersink).

![The sign's Hanging holes Drill in the Inspector: Targets 2 shapes, Tool 1/8 end mill (T2), Cycle Simple, Depth 12 mm; the Depth group open with Retract height 1 mm and Through-cut allowance 0.2 mm; the Strategy group open with Dwell 0 s and Allow tool wider than hole unticked; and the Heights group open with Safe Z 15 mm](figures/app/op-drill.png)

## Add one

1. Draw each hole as a circle the size of the bit you will drill it
   with, so the drawing shows what you will get.
2. Select the circles on the **Design** step.
3. On the **Operations** step, click **Add ▸ Drill**. The menu offers
   **Drill** only when every selected shape is a circle.
4. Check the **Tool**: a twist drill or a flat end mill.
5. Set the **Depth**. For a hole right through, click **Through** under
   the field ([Depths](../concepts/depths.md)).

The new Drill drills each hole in one plunge, starting 1 mm above the
stock. Its tool needs a plunge rate: every move a Drill cuts is a
plunge.

## Settings that matter

- **Cycle** (Setup): **Simple** drills each hole in one plunge. **Peck**
  drills in steps and lifts between them. **Countersink** opens a cone
  with a V-bit.
- **Depth**: how deep the hole goes, from the stock top.
- **Through-cut allowance** (Depth group): how far a hole drilled
  through goes past the stock bottom, into the spoilboard.
- **Peck depth** (Strategy group, with Peck): how much deeper each peck
  goes. Leave it empty to use the tool's step-down.
- **Dwell** (Strategy group): seconds to wait at the bottom of each
  plunge. A short dwell, 0.2 to 0.5 s, cleans up the bottom of a
  flat-bottomed hole drilled with an end mill.

## Simple or peck

**Simple** suits shallow holes, and holes in wood with a brad-point or
twist drill that clears its own chips.

**Peck** suits deep holes. Choose how the bit lifts between pecks with
**Retract**:

- **Full** lifts all the way out, so the chips leave with the bit. Use
  it for deep holes, and for materials that pack chips, such as MDF and
  aluminum.
- **Chip break** lifts only the **Chip-break gap**, such as 0.5 mm, to
  snap a long chip. Use it in metals and plastics that make stringy
  chips.

## Holes smaller than the bit

A Drill never cuts a hole larger than you drew it. A circle smaller than
the bit is skipped, with a warning, and the other holes are still
drilled. You have three choices:

- Cut it to size with a [Bore](bore.md) and an end mill smaller than the
  circle: a 5 mm circle bores with a 3.175 mm (1/8 in) end mill.
- Drill it with a smaller drill.
- Tick **Allow tool wider than hole** (Strategy group) to drill it at the
  bit's size anyway, for example a clearance hole drawn at the screw's
  size. Each such hole still warns, so the program tells you.

## Countersink

A **countersink** is a cone round the top of a hole, so a flat-head
screw sits flush. It is a Drill of its own, usually on the same circles
as the Drill that made the holes, and placed after it.

1. Select the same circles and click **Add ▸ Drill**.
2. Set **Cycle** to **Countersink** and choose a V-bit as the **Tool**.
   A 90° bit matches metric countersunk screws.
3. Set the **Mouth diameter**: the width of the cone at the top of the
   hole, at most the V-bit's diameter.
4. For holes in the floor of a pocket, set **Start depth** (Strategy
   group) to the floor's depth.

You never type a countersink's depth: the **Depth** row reads
*derived:* and shows how deep the tip goes, worked out from the mouth and the
bit's angle. A hole at least as wide as the mouth has no seat to cut,
and is skipped.

The floor a countersink starts on must be one the project cuts: a Pocket
or a V-Carve floor earlier in the list that holds the whole V-bit at
every hole. If another program, or hand work, cleared it, tick **Start
plane cleared externally**. DreamCarve then counts the bit's flank from
the stock top, so the whole depth must still fit within the bit's cone.

## Check it

On the **Simulate** step, check that every hole is drilled. The holes
are drilled nearest first, starting from the first one drawn. The
messages you are most likely to see:

- A target is not a circle: it is not drilled. Draw a circle, or remove
  the target.
- A hole is smaller than the bit: it is not drilled. See [Holes smaller
  than the bit](#holes-smaller-than-the-bit).
- A peck reaches the bottom in one go: the hole is drilled in one
  plunge. Use a smaller peck, or **Simple**.
- A countersink would engage the bit deeper than its cone: use a smaller
  mouth or a wider bit, or clear the start plane with an earlier Pocket.

## If something goes wrong

| You see | What to do |
| --- | --- |
| A hole is missing | Check it is a circle at least the bit's size, or tick **Allow tool wider than hole** |
| The hole is the wrong size | A Drill cuts the bit's size: use a Bore for any other |
| Chips pack the hole, or the bit burns | Use **Peck** with **Full** retract |
| The screw head stands proud | Widen the countersink's **Mouth diameter** |

Some controllers can write a whole hole in one line, a canned cycle.
They are off by default; [Post-processors](post-processors.md#canned-cycles)
says which controllers have them and how to turn them on.

## From the command line

No command adds a Drill: add it in the app, or by hand in the project
file. In a two-sided project, `dreamcarve sides holes <dcv>` adds
alignment holes and a Drill for them.

| In the app | Command |
| --- | --- |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, the cycles, canned cycles and every
message, is in the [Drill settings](../reference/operations/drill.md)
reference.
