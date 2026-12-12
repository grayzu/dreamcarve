<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Tapered ball nose

A **tapered ball nose** is a narrow cone capped at its tip by a small
ball. It carves where a V-bit carves: a [V-Carve](v-carve.md) and an
[Inlay](inlay.md) take one in place of a V-bit, with the same settings.
Its sides are steep, a few degrees from the axis where a V-bit's are 15°
to 45°, so it cuts deep and narrow. Its tip is a ball, stronger than a
V-bit's point and better at clearing chips, which makes it a good choice
for inlays.

Near the tip the ball cuts, so a groove has a round bottom, a flat floor
meets its walls in a small fillet, and below the surface the bit cannot
follow a corner sharper than its ball. [Carving and inlaying with a
tapered ball nose](../quick-start/tapered-ball-nose.md) does it all on
a test piece.

## The bit

Four numbers describe the bit, and DreamCarve fills none of them in: a
wrong taper or tip cuts the wrong shape.

- **Tip diameter**: the ball's diameter, twice the tip radius makers
  usually give. A bit sold as "0.015 in radius" has a 0.762 mm tip.
- **Taper per side**: the angle from the bit's axis to one flank.
- **Flute length**: how far up the bit the flutes go.
- **Diameter**: the cutting diameter, the widest the bit cuts, where the
  taper becomes a cylinder: 6.35 mm for a 1/4 in bit. Not the tip.

> **Warning:** Type the taper **per side**. Bits are sold by either
> figure: a bit listed as 6.7° may be 6.7° across both sides, which is
> 3.35° per side. A taper entered double or half carves every depth
> wrong.

The deepest the bit's flank may cut is its **cutting height**: the lower
of its flute length and the height where its taper reaches its cutting
diameter. It takes the place of a V-bit's cone height.

## Entering one

Make the tool on the **Tools** step, or in the **Tool Library** to keep
it for other projects:

1. Click **New tool**, and choose **Tapered ball nose** in **Type**.
   Three fields appear under it.
2. Type the **Tip diameter**, the **Taper per side** and the **Flute
   length**. Under the taper the app says the included angle your
   number comes to, as you type: check it against the packet.
3. Type the **Diameter**: the cutting diameter.
4. Type the **Feed**, **Plunge** and **RPM** from your bit maker, for
   your wood.

![A tapered ball nose just made on the Tools step: Type Tapered ball nose; Tip diameter, Taper per side and Flute length outlined in red and saying Required; Diameter 6.35 mm; Feed, Plunge and RPM saying Required too; and a red dot on the tool's row](figures/app/tools-tapered-unset.png)

Each value says **Required** until you type it. The Tools step's row
then reads `6.35 mm · tip 0.762 mm · 6.7°/side`, so the two diameters
and the angle are never misread. A Fusion 360 tool library's tapered
mills with a ball tip import as tapered ball noses: see [Tool
library](tool-library.md#tapered-mills).

## Measuring the taper

Catalog numbers are rounded, and a bit's real cut differs from them. If
the maker gives no taper, or you want to check it, two plunge holes
measure it:

1. In a flat offcut, plunge the bit straight down at two depths well
   apart, say 2 mm and 12 mm.
2. Measure each hole's diameter at the surface with calipers.
3. The taper per side is `atan((D₂ − D₁) / (2 × (d₂ − d₁)))`, for
   diameters D₁ and D₂ at depths d₁ and d₂.

Measure carefully, and drill a third hole to check the other two. The
holes measure the cone, not the tip: leave the tip diameter at the
catalog's.

## Carving with it

Choose the tapered ball nose as a V-Carve's **Tool**. Under the row the
app shows its cutting height. Everything [V-Carve](v-carve.md) says
holds, with two differences:

- **Depth grows fast with width.** A 1.5 mm stroke is carved 3.5 mm deep
  with a 0.762 mm tip at 6.7°; a stroke much over 5 mm wide needs more
  than the flutes. Most carves with a tapered ball nose use a **Flat
  depth**.
- **Corners are soft below the surface.** At the surface every corner is
  cut as drawn; below it the walls meet in a round valley the shape of
  the tip. DreamCarve warns you once, with the radius that would let the
  bit follow the corners. Round them in the drawing if you want them cut
  as the taper would.

## Inlay with it

Both boards of an Inlay are cut with the one bit, and its steep taper
lets an inlay go deep: 6 mm, as a cutting board needs, fits a 1/4 in
tapered ball nose comfortably. The ball changes three things:

- **The design is rounded for the bit**, the same on both boards, so
  the plug seats: its points and its inward corners. DreamCarve warns
  you with the radius. A part or a gap too narrow to round is refused:
  widen it, make the inlay shallower, or use a finer tip.
- **Keep the Glue gap and the Plug depth above the ball**, where it
  meets the taper: 0.337 mm for a 0.762 mm tip at 6.7°. Below that the
  plug stands proud, and DreamCarve warns you by how much.
- **Small errors move the seat.** A steep taper turns a small error in
  the bit's numbers into a large one in height. The **Derived** lines of
  the Inlay's Depth group show how far the seat moves:

![The tapered ball nose test part with its Inlay in the Inspector: Tool "0.762 mm tip tapered ball nose" with "one bit for both boards · cutting height 19.05 mm" under it, Inlay depth 6, Glue gap 0.85, Plug depth 2, Board thickness 19; under Depth, Depth passes Even and Derived: "male start plane 5.15 mm · band floor 7.15 mm below the board top", "flank engagement 7.15 mm of the tapered ball nose's 19.05 mm cutting height" and "seat: moves 0.55 mm per 0.5° of taper, 0.76 mm per 0.05 mm of tip radius; test-fit before gluing"](figures/app/tapered-inlay.png)

So cut a coupon first: no hole measured with calipers pins the bit down
as closely as a test fit does.

1. Draw a 20 mm square with 3 mm rounded corners, and inlay it at the
   real inlay's depth, glue gap and plug depth, with the same bit.
2. Start the **Glue gap** at the ball's height plus 0.5 mm: 0.85 mm for
   a 0.762 mm tip at 6.7°.
3. Cut both boards, free the plug and press it in dry.
4. A gap at the surface all round: raise the **Glue gap** by 0.25 mm.
   The plug will not go in, or stops short: lower it by 0.25 mm, but not
   below the ball's height. Cut the male board again alone.
5. When it seats flush, use that glue gap for the inlay.

A bit close to its numbers seats within one or two tries. A coupon that
needs a glue gap far from its starting value points at the bit's
numbers: measure the taper again.

## Check it

The messages you are most likely to see:

- A value of the bit is out of range, or not set: correct it, from the
  maker or measured.
- The flank would cut past the cutting height: set a flat depth or a
  shallower one, or use a bit with longer flutes.
- A Photo V-Carve or a countersink with a tapered ball nose: those need
  a V-bit.

## From the command line

| In the app | Command |
| --- | --- |
| **Add from library…** on an operation's **Tool** row | `dreamcarve tools add <dcv> <tool>` |
| The tools and their four numbers | `dreamcarve tools list` |
| A Fusion 360 tool library | `dreamcarve tools import <file>` |
| The **Derived** seat line | `dreamcarve check <dcv>` |
| Cut the male board again alone | `dreamcarve export <dcv> --board male` |

The bit's values in the file, how DreamCarve models it, the rules for
carves and inlays, and every message are in the [Tapered ball nose
settings](../reference/operations/tapered-ball-nose.md) reference.
