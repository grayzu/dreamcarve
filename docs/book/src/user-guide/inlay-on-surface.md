# Inlay into a carved relief

An [Inlay](inlay.md) can go into a relief you have already carved: a
star into a lens, a name into a curved panel. The relief is carved
first, the pocket is cut into its surface in the same setup, and the
plug is cut from a male board whose face is the surface turned over.
After you glue the plug in, the relief's own rough and finish run again
over it, so it ends flush with the surface. [Inlay a star into a
lens](../quick-start/carved-inlay.md) walks through a whole job.

<!-- TODO(v0.7.1 pictures): the star inlaid into the lens: the female's
pocket in Preview over the finished relief. -->

## The order of the work

1. **Rough and finish the relief**, with a [Surface
   Rough](surface-rough.md) and a [Surface Finish](surface-finish.md).
2. **Cut the female**, in the same setup, so the pocket follows the
   surface as the machine cut it.
3. **Cut the male** on its own board: the relief's surface turned over
   is carved into the board's top, and the plug is cut from it.
4. **Glue the plug in**, let it cure, and saw its back down to the stock
   top. This is the **glue-up**, a stop between programs.
5. **Flush it up**: the relief's rough and finish run again over the
   plug.

## Set it up

1. Add the Inlay after the relief's Surface Finish, as in
   [Inlay](inlay.md#add-one), with its four values and the male board's
   thickness.
2. Turn on **On the model's surface**, in a group of its own. With one
   model in the project it carves that one; with more, tick the models
   under the design in the **Models** list.
3. Leave **Flush up** on, so the relief is finished again over the plug.

The group's other rows:

- **Raise**: how much of the male board is left under the plug's
  deepest floor, 6 mm to start with.
- **Surface margin**: how far past the band the plug's face is
  finished. Off, it is the relief finish cutter's diameter.
- **Clean-up pass**: runs the male's clearing passes again this much
  lower, to take off the ridge a tapered ball nose leaves at the foot of
  each wall, so the plug seats.

Leave the male board's **Board width** and **Board height** empty, and
DreamCarve works out the board the plug needs.

<!-- TODO(v0.7.1 pictures): the Inlay's On the model's surface group
open, with its four lines; the Operations list with the Glue-up
divider; Simulate stopped at the glue-up. -->

## What the group tells you

Under the rows stand what working out the Inlay found, in the project's
units:

- *pocket floor 3.2 mm to 10.75 mm below the stock top*: where the floor
  lies under the design;
- *steepest slope under the design 32° (the bit follows up to 70°)*, in
  red past the limit;
- *male board at least 60 mm × 58 mm × 13.8 mm*, in red when the board
  set is thinner;
- *the plug's back stands 4.25 mm above the stock top once seated*, once
  the male board's thickness is set.

A refusal stands under the row it is about: off the model, too steep or
before the finish under the switch, a male board too thin under its
thickness, too small under its width.

**Keep the design off steep parts.** The bit follows the surface only
where it is less steep than the bit's flank: 70° for a 30° V-bit, 40°
for a 90° one. A narrower bit follows a steeper surface, and keeps the
walls true on a slope.

## The glue-up

In the Operations list a **Glue-up** divider follows the Inlay. What is
below it, such as the part's cut-out Profile, is cut after the glue-up;
dragging an operation past the divider moves it to the other side of
the stop.

The programs are three setups, in order: the stock before the glue-up,
the male board, and the stock after it. Between the male board's
programs and the glued ones, the export lists the step:

> Glue the plug in and let it cure. Leave the stock clamped if you can.
> Saw the plug's back down to the stock top or below. If the stock came
> off, put it back against the same stops and set Z zero on its uncut
> top.

If the stock comes off for the glue-up, any error in putting it back
shows as a step at the plug's edge after the flush-up.

## Check it

On the **Simulate** step, playback cuts the stock's programs, stops once
at the glue-up with the step to do there, the plug filling its footprint
to the stock top, and **Play** goes on with the flush-up. After it the
surface is whole again.

<!-- TODO(v0.7.1 pictures): Simulate paused at the glue-up, the plug in
the male board's wood color filling the star to the stock top; and the
lens after the flush-up, the star's outline showing on the surface. -->

The messages you are most likely to see:

- The design is over a slope too steep for the bit: move it, or use a
  narrower bit.
- The Inlay comes before the finish that carves its surface: drag it
  below the Surface Finish.
- The male board is too thin or too small: use the size the group
  shows.
- With **Flush up** off and nothing after the Inlay, the plug's back is
  left as sawn.

## From the command line

| In the app | Command |
| --- | --- |
| The stock's programs before the glue-up | `dreamcarve export <dcv> --glue-up before` |
| The stock's programs after the glue-up | `dreamcarve export <dcv> --glue-up after` |
| The male board alone | `dreamcarve export <dcv> --board male` |

Everything is still built and checked whichever part you write. Every
setting, with its file key, and how the surface, the glue-up and the
flush-up are cut is in [An inlay in a carved
surface](../reference/operations/inlay.md#an-inlay-in-a-carved-surface).
