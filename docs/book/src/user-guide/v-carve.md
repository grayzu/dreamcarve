# V-Carve

A **V-Carve** carves a closed shape with a V-bit: the bit runs along the
middle of the shape, shallow where it is narrow and deep where it is
wide, and rises to the surface at every corner. The cut is exactly the
shape you drew, with walls that slope at the bit's angle and corners
and serifs that come out sharp. It is how signs and lettering are
carved.

![The sign's Lettering V-Carve in the Inspector: Targets 10 shapes, Tool 1/4 90 degree V-bit with "cone height 3.17 mm" under it, Flat depth off, and under Clearing passes "No clearing passes: the V-bit clears the floor itself" with an Add pass button; the Strategy group open with Strategy Medial and Floor stepover showing "tool's: 40 %"; and the closed groups Depth, Order and Heights; on the Viewport the lettering's carve lines run along the middle of each letter](figures/app/op-v-carve.png)

## Add one

1. Select the closed shapes on the **Design** step: the letters, or a
   frame round them as well to carve the background away.
2. On the **Operations** step, click **Add ▸ V-Carve**.
3. Check the **Tool**. The new V-Carve takes the project's first V-bit
   or [tapered ball nose](tapered-ball-nose.md), and shows the bit's
   cone height under it: the deepest it can carve.

There is no depth to set: the width of the shape and the bit's angle
decide how deep the bit goes. Put the V-Carve before the Profile that
cuts the part out.

A shape inside another is an island, left standing: the middle of the
letter O stays, and a frame drawn round lettering, with the letters
selected too, carves the background and leaves the letters raised.

## Settings that matter

- **Tool**: the V-bit's angle sets how deep a given width is cut. See
  [Choose the bit](#choose-the-bit).
- **Flat depth** (Setup): stop at a depth and cut the wide parts flat.
  See [Carve a background](#carve-a-background).
- **Clearing passes** (Setup): end mills that clear a flat floor before
  the V-bit, which is much quicker on a large floor.
- **Floor stepover** (Strategy group): how far apart the V-bit's rings
  are on a flat floor. Keep it at 10 %.
- **Start depth** (Depth group): carve the floor of a pocket instead of
  the stock top. See [Carve in a pocket](#carve-in-a-pocket).

## Choose the bit

The bit cuts its full width at its **cone height**. Without a flat depth
no part of a shape may be wider than the bit, or the shank would cut,
and DreamCarve refuses the carve. For common 6.35 mm (1/4 in) bits:

| Angle | Cone height | A 5 mm wide stroke is cut |
| --- | --- | --- |
| 90° | 3.175 mm | 2.5 mm deep |
| 60° | 5.5 mm | 4.33 mm deep |
| 30° | 11.8 mm | 9.33 mm deep |

- **90°** is the usual sign bit: shallow, wide cuts.
- **60°** carves the same lettering deeper, with steeper walls that
  catch more shadow. Good for lettering 10 to 25 mm tall.
- **30°** and **15°** are for small, fine lettering. Their cuts get deep
  fast: check the deepest cut against your stock.

Lettering wider than the bit anywhere, such as a large bold face, needs
a flat depth, a wider bit, or a larger angle.

## Carve a background

A **flat depth** stops the carve at that depth below the surface. The
walls slope down to it, the wide parts get a flat floor, and the corners
are still sharp. This is how a sign's background is cut away to leave
raised letters or a raised panel.

1. Turn on **Flat depth** in Setup and type the depth, such as 2.5 mm.
2. Click **Add pass** under **Clearing passes**. It adds a pass with the
   next smaller end mill of the project.
3. Add a smaller end mill as a second pass for corners the first cannot
   reach, if you like. Drag the passes by their grips so the largest end
   mill is first.

Each clearing pass cuts only what the ones before it could not reach,
and the V-bit then traces the edge of the floor and clears what is left.
Each pass is a separate tool run, so you change bits between them.

Without clearing passes the V-bit clears the floor itself, in rings. A
pointed bit leaves a small ridge between rings, as tall as the **Floor
stepover** times the flat depth: at 10 % and 2.5 mm, 0.25 mm, which
sanding removes. A V-bit floor is slow over a large area: use an end
mill there.

[The sign in the app quick start](../quick-start/app.md#the-sign-a-v-carve)
has a picture of a V-Carve with a flat depth and one clearing pass.

## Carve in a pocket

To carve the floor of a pocket, cut the pocket first with a
[Pocket](pocket.md) earlier in the list, and set **Start depth** (Depth
group) to its depth. The flat floor of an earlier V-Carve works the same
way. If another program, or hand work, cleared the floor, tick **Start
plane cleared externally**.

## On a carved relief

A V-Carve can follow a surface you have already carved, such as a name
on a curved panel. Turn on **On the model's surface** and choose the
models under the design. Every depth is then measured down from the
surface the last [Surface Finish](surface-finish.md) cut, and the carve
never cuts the relief outside the design.

The V-Carve must come after that Surface Finish, in the same setup. A
surface steeper than the bit's flank can follow is refused; a narrower
bit follows a steeper surface.

## Check it

The Viewport shows the carve lines along the middle of each shape. The
status bar's message is the selected carve in one line, such as
`Lettering · deepest cut 1.658 mm, no flat depth`; click it for the full
note in the Warnings drawer. The messages you are most likely to see:

- The carve engages the bit deeper than its cone: set or lower a flat
  depth, or use a wider bit or a larger angle.
- A carve with clearing passes has no flat depth: set one, or remove the
  passes.
- An open path is skipped: carve lines at a fixed depth with an
  [Engrave](engrave.md).
- A start depth with no floor under it: add the Pocket first, or tick
  **Start plane cleared externally**.

## From the command line

No command adds a V-Carve: add it in the app, or by hand in the project
file.

| In the app | Command |
| --- | --- |
| The status bar's deepest cut | `dreamcarve check <dcv>` |
| See the toolpath | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how the carve is worked out, and
every message, is in the [V-Carve settings](../reference/operations/v-carve.md)
reference.
