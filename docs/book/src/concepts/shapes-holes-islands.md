# Shapes, holes and islands

A drawing is a set of outlines. A machine needs more than that: it needs
to know which side of each outline is material you keep. DreamCarve
works this out from how the outlines sit inside one another, so a ring
cuts as a ring and a letter O keeps its middle.

## Parts and holes

Count how many other outlines surround a shape:

- **none, or an even number**: it is a **part**, material you keep;
- **an odd number**: it is a **hole** cut out of the part around it.

A circle inside a circle is a ring: one part with one hole. Put a third
circle inside the hole, and it is a part again, standing in the hole.
That inner part is an **island**.

![Three circles: an outer part, a hole inside it, and an island inside the hole](../user-guide/figures/nesting/island.svg)

A part and its holes go together. A hole belongs to the smallest part
around it, wherever it comes in the drawing, so the order you drew
things in never changes which shapes are holes. Nor does the direction
you drew an outline in.

What a hole and an island mean depends on the operation:

- A **Profile** cut *outside* runs round the outside of each part, and
  *inside* runs round the inside of each hole. A ring cut outside is
  cut on its outer edge and inside its hole, so the ring comes out whole.
- A **Pocket** clears the area inside an outline and leaves each island
  standing at full height. A shape inside an island is pocketed again.
- A **V-Carve** carves the area inside its outlines, and leaves an
  island (the middle of an O, say) standing.

The rules apply to the outlines one operation cuts. A shape that an
operation cuts on its own has nothing around it there, so it is a part.
That is why a part and its holes are best cut by one operation.

## Two rules your drawing must follow

**Shapes must not cross.** Two outlines must either be apart (touching
is fine) or one wholly inside the other. Where two outlines cross, there
is no telling which area is material, so DreamCarve stops and names both
shapes. Merge them into one outline, or move them apart.

**A shape must not cross itself.** A bowtie or a figure 8 has no clear
inside. DreamCarve stops and gives the point where the outline crosses.
Redraw it as two shapes.

A shape drawn twice in the same place is cut once: DreamCarve keeps the
first copy, drops the second and tells you.

## Open paths

An outline that does not close (a line, an arc, a signature) has no
inside, so it is never a part or a hole. It can still be cut:

- an **Engrave** follows it with the bit's center on the line;
- a **Profile** *on the line* cuts a slot along it, and *left* or
  *right* cuts beside it;
- every other operation skips it and tells you.

Left and right are as you look along the path from where you started
drawing it.

## Shapes you draw, shapes you import

A shape you draw in the app, such as a rectangle or a circle, keeps the
sizes you gave it; DreamCarve cuts the outline those sizes make. A shape
you import is a path of points and curves. Either way, what is cut is
the outline, and the rules above apply the same.

Some shapes are drawn but never cut: **construction geometry**, such as
a center line you snap to. It shows dashed, and no operation can cut it.

## Models are not shapes

A 3D model has an **outline** too: what it covers seen from straight
above. DreamCarve works the outline out from the model, and a Profile
can cut round it. You cannot edit a model's outline node by node; change
the model instead. See [Models and heightmaps](models-and-heightmaps.md).

## The order shapes are cut in

Within one operation, the first shape drawn is cut first. After that,
the bit goes to the nearest uncut shape, so scattered parts take a short
route. One rule beats nearness: a shape inside another is always cut
before the shape around it. Holes come before their part's outline, and
an island before the hole it stands in, so no part is cut while it sits
in waste that is already loose. [Operations and their
order](operations-and-order.md) says more.

<!-- TODO(diagram): a frame with a coaster inside its opening, numbered
1 (the coaster), 2 (the opening), 3 (the frame's outline), whichever was
drawn first. -->

## What it means for you

- Draw each hole inside its part, and cut the part and its holes in one
  operation: [Shapes, holes, and islands](../user-guide/shapes-and-holes.md).
- Fix crossing shapes in the drawing, or clean the drawing first with
  [Preparing artwork](../user-guide/preparing-artwork.md).
- Use an island in a Pocket to leave a raised shape:
  [Pocket](../user-guide/pocket.md).
- Mark helper lines as construction geometry:
  [Groups and construction geometry](../user-guide/groups-and-construction.md).

## See also

- [Shapes, holes, and islands](../user-guide/shapes-and-holes.md), with a
  picture for every rule.
- [Machining order and cut order](../user-guide/machining-order.md).
