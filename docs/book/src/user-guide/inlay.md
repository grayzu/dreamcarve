# Inlay

An **Inlay** sets a design in one wood flush into another. One
operation cuts both boards with one V-bit or one [tapered ball
nose](tapered-ball-nose.md):

- the **female** cuts the design as a **pocket** in the project's stock,
  with walls that slope at the bit's angle;
- the **male** cuts the design, mirrored, as a **plug** standing on a
  second board, the **male board**, with walls that slope the other way.

Turned over, the plug fits the pocket: the walls meet along their whole
height, and the plug's face stops a little short of the pocket's floor,
leaving room for glue. You glue it in, saw off the plug's board, and
plane flat. Because both boards are cut with the same bit, every corner
of the design can be sharp. [An inlay pair](../quick-start/inlay.md)
walks through a whole job; [Inlay into a carved
relief](inlay-on-surface.md) sets an inlay into a curved surface.

![The inlay pair's DC Inlay in the Inspector: Targets 2 shapes, Tool 1/4 60 degree V-bit with "one bit for both boards · cone height 5.49 mm" under it, Inlay depth 4 mm, Glue gap 1 mm and Plug depth 2 mm; the closed Depth group; the Male board group open with Board thickness 12 mm and "base under the band 7 mm (at least 6 mm)" under it, Board width "same as stock: 110" and Board height "same as stock: 80"; and the closed groups Strategy, Cut-out "1/8 end mill, holding tabs", Order and Heights "Safe Z 10 mm"; on the Viewport the stock with the letters DC and, at its right, the Male board with the mirrored plug](figures/app/op-inlay.png)

## Add one

Draw the design as it should read in the finished board, closed
outlines only, and never mirror it yourself: DreamCarve mirrors the
male. Set the stock's **Thickness** to the female board's measured
thickness on the Stock step.

1. Select the design's shapes on the **Design** step.
2. On the **Operations** step, click **Add ▸ Inlay**.
3. Check the **Tool**: a V-bit, 60° to start with. See [Choosing the
   bit](#choosing-the-bit).
4. In Setup, type the **Inlay depth**, the **Glue gap** and the **Plug
   depth**. Each says **Required** until you do.
5. Open **Male board** and type the **Board thickness**: the male
   board's own measured thickness. Until it is set, only the female is
   cut.
6. Open **Depth** and type the **Band margin**, such as 8 mm.

The Viewport draws the male board to the right of the stock, with the
design mirrored and the male's toolpaths, as the board will lie on the
machine. Clicking a shape on it selects the Inlay.

## The four values

One Inlay holds them for both boards, so the two always agree.

| Value | What it sets | Start with |
| --- | --- | --- |
| **Inlay depth** | How deep the pocket is. A deeper inlay survives more planing | 2.5 mm decorative, 6 mm for a cutting board |
| **Glue gap** | The gap under the seated plug. The value you change to adjust the fit | 0 or 0.25 mm |
| **Plug depth** | How far the plug's board stands above the surface once seated: the room you saw through | 1.3 to 1.8 mm |
| **Band margin** | How far beyond the design the band round the plug reaches: the room to cut it free | 5 to 7.5 mm; 8 mm is easy to saw |

## Choosing the bit

A V-bit cuts only with its cone. The male engages it deeper than the
female, by the inlay depth less the glue gap plus the plug depth, and
DreamCarve refuses values that would need more than the cone. The
**Derived** lines in the Depth group show how deep the flank engages.

- A **60°** 6.35 mm (1/4 in) bit takes the usual values as they are.
- A **90°** 6.35 mm bit has a 3.175 mm cone, so lower the values: for
  example a depth of 2 mm, a glue gap of 0.25 mm and a plug depth of
  1.25 mm. Or use a 90° bit 12.7 mm (1/2 in) across.
- A **30°** or **15°** bit makes deeper walls, which glue better, but
  turns a small sideways error into a larger one in height. Set the
  project's units to millimeters before you export with one.

A tapered ball nose carves deeper still: see [Tapered ball
nose](tapered-ball-nose.md#inlay-with-it).

## Clear the floor and cut the plug free

Both boards have a flat floor: the pocket's, and the band round the
plug. **Clearing passes** (Strategy group) clear it with end mills
before the V-bit, much faster than the V-bit's own rings. Click **Add
pass** for each end mill, largest first. On the male, the first pass
that fits the band also cuts its outer edge upright. Keep **Floor
stepover** at 10 %.

The plug must come out of its board before the test fit. Turn on
**Cut-out** to have the machine do it with an end mill, after the
carve:

1. Choose the **Cut-out tool**: a flat end mill whose flutes are at
   least the male board's thickness, plus the allowance, plus 2 mm.
   DreamCarve cannot check a tool's flute length.
2. Leave **Holding tabs** on, so the plug stays put, or turn it off and
   hold the board down with double-sided tape.
3. Set the **Cut-out allowance**: 0.2 mm is usual.

Without a cut-out, saw round the plug through the band with a bandsaw
or a scroll saw.

## The boundary

By default the band round the plug is the design grown by the **Band
margin**. To give it another shape, such as an oval round a word or a
rectangle round a motif, draw a closed shape round the design, as it
reads, and choose it as the **Boundary** in the Depth group. When
several shapes draw the band together, select them and choose
**Selected shapes**.

A boundary replaces the band margin and the outline rounding: their
rows turn off and say **Set by the boundary**. Choose **None (use the
band margin)** to use them again. The male board draws the boundary's
edge dashed, mirrored with the design. The freed plug comes out smaller
than the boundary by the cut-out tool's width all round, so draw it
that much larger when its size matters.

## Export the two boards

**Export G-code** writes the female board's programs, then the male
board's, each named after its board. The first program of each board
says to set work zero, since each board is set up on its own. The
Export step's **Boards** row has a tick for the **Female board** and
one for the **Male board**: untick one to write the other alone.

The plug is glued in face down. Turn it over **left to right**, like
turning a page, so its top edge stays at the top. Pencil "top" on each
board's back edge before you cut it.

## The fit

Find the fit by testing: cut the female, cut the male, free the plug,
and press it into the pocket dry.

- **It seats with no gap at the surface**: the fit is right. Glue it.
- **A gap at the surface all round**: raise the **Glue gap** by 0.25 mm
  and cut a new male.
- **The plug will not go in**, or stops well short: lower the **Glue
  gap** by 0.25 mm and cut a new male.

Only the male changes, so untick **Female board** under **Boards** and
export the male alone. Once you have found the value for a bit, a pair
of woods and your machine, keep it.

## Glue and plane

1. Spread glue on the plug's walls and in the pocket.
2. Turn the plug over left to right, seat it, and press it home with a
   clamp and flat cauls until glue squeezes out all round. Leave it to
   dry as the glue says.
3. Saw off the backing through the gap between the male's band and the
   female's surface.
4. Plane or sand the board flat, down to the female's surface.

## Check it

On the **Simulate** step, check both boards. The messages you are most
likely to see:

- The male would engage the bit deeper than its cone: lower the values,
  or use a narrower angle.
- The male board's thickness is not set: only the female is cut.
- The cut-out has no room: raise the **Band margin**, or use a narrower
  end mill.
- Two parts nearly touch: both boards cut them as one shape. Move them
  apart in the drawing if they should stay apart.
- The design is mirrored on the male: a note, so you turn the plug the
  right way.

## From the command line

`dreamcarve init` makes the project from the drawing; no command adds
an Inlay. Add it in the app, or by hand in the project file.

| In the app | Command |
| --- | --- |
| **Export G-code**, both boards | `dreamcarve export <dcv>` |
| **Boards**: the male alone | `dreamcarve export <dcv> --board male` |
| See both boards' toolpaths | `dreamcarve check <dcv> --preview <svg>` |

Every setting, with its file key, how both boards are cut, and every
message, is in the [Inlay settings](../reference/operations/inlay.md)
reference.

<details><summary>A drawn boundary in the project file</summary>

The [inlay pair quick start](../quick-start/inlay.md) makes `dc.dcv`,
whose drawing has a 90 × 60 mm `frame` that nothing cuts: instance `i3`.
Make it the boundary of the Inlay with this edit, which empties the
margin and the rounding the boundary replaces:

<!-- doc-test: edit dc.dcv -->
```json
"margin_mm": null,
"outline_rounding_mm": null,
"boundary": [ "i3" ],
```

Then check and export as before:

<!-- doc-test: run -->
```sh
dreamcarve check dc.dcv
dreamcarve export dc.dcv
```

The male's line in the report names the boundary and the
narrowest band. [The boundary](../reference/operations/inlay.md#the-boundary) in
the reference says how it is cut.

</details>
