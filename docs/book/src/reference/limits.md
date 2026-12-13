# Accuracy and limits

What DreamCarve can read, how large, and how close its results come.
Figures marked as measured were measured on DreamCarve's own test
parts; your machine, bits and wood add their own errors.

<!-- Copied from the guide pages named in each section in the book's
restructure; those pages keep their copies until they are rewritten.
Change both. -->

## Files

No command, and nothing in the app, reads a file larger than 256 MiB: a
drawing, a project, a picture or a tool library that size is not one, and
reading it would only fill the computer's memory. It is refused with its
size, as in `error: cannot read backup.img: it is 4294967296 bytes, more
than the limit of 268435456 bytes`. A Fusion 360 tool library is at most
64 MiB, zipped or not.

## Drawings

From [Importing DXF](../user-guide/importing-dxf.md#limits); an SVG is
read with the same rules.

A drawing is refused when any shape reaches more than 6000 mm (6 m) from
the origin after conversion to millimeters, when a coordinate is not a
number, or when a block is inserted into itself without end (the first 12
levels are read and a warning names the block). An insert of a block the
file does not define is skipped with a warning. Inserts and arrays may
place at most 500 000 block entities in all; a drawing of arrays nested
in arrays that places more is refused (explode the arrays in the CAD
program, or simplify them). A hatch may have at most 10 000 boundary
loops and 100 000 edges and vertices; a file whose hatch says it has more
is refused before any of them is read. Joining and the removal of
repeated shapes may make at most 100 million comparisons; an ordinary
drawing takes a few for each line, and only one with tens of thousands
of lines ending on a single point, or of different shapes drawn on the
same spot, takes more and is refused (simplify it in the CAD program, or
lower `--join-tolerance`). An ellipse that reaches past the
6 m limit is refused before it is drawn, and one whose minor axis is
longer than its major is skipped and counted as `ELLIPSE (malformed)`. A
spline of a degree above 11, which AutoCAD never writes, is read as its
control points. A file that is cut off or
garbled, so that its codes and values no longer pair up, is refused with
the line (or, in a binary DXF, the byte) where it goes wrong.

## Models

From [Models](../user-guide/models.md#limits).

DreamCarve refuses, with the reason, rather than read a file too large
to handle:

| | Limit |
| --- | --- |
| A mesh | 2,000,000 triangles |
| A 3MF's model part | 192 MB, checked before it is unpacked; XML nested more than 128 deep, an element of more than 96 attributes, and a document type declaration are refused |
| A picture | 8192 pixels a side |

A 3MF that uses extensions DreamCarve does not read, and does not
require them, is read as meshes, and the sheet lists what was left out
(colors, materials, the extensions by name). A 3MF that *requires* an
extension DreamCarve does not read is refused, as the 3MF specification
says, since such a file cannot be read correctly without it:
DreamCarve reads the core specification only, none of the extensions
(materials, production, slice, beam lattice and the others). The
refusal names the extension, the prefix the file uses and its
namespace, *the 3MF file requires the production extension (prefix
`p`, namespace …), which DreamCarve does not read*. Save it again without that extension in the program
that made it, or as STL. A
text STL that is not closed, a binary STL of the wrong length and a 3MF
with no model part are refused as unreadable.

## Pictures

From [Images](../user-guide/images.md#limits).

- A picture is at most 8192 pixels on a side. A larger one is refused
  before it is read; scale it down first.
- The preview `check --preview` writes includes every picture, so a
  preview of a project with a large picture is a large file.
- One picture per Photo V-Carve; several Photo V-Carves may carve one
  picture, or several pictures.
- No rotation, no cropping and no levels in DreamCarve: prepare the
  picture first.

## Simulation

From [Simulation](../user-guide/simulation.md).

The stock is divided into square **cells**, each holding one height. A
wall's position is true to within one cell, and a depth is true at a
cell's center. A finer quality shows smaller things and takes longer to
make.

A place narrower than about two cells is not found. The sliver a 1/8 in
bit leaves in the corner of a hexagon is a quarter of a millimeter wide,
and no quality shows it on a large stock.

## Operations

Each operation's own limits, and its measured accuracy where the guide
gives one, are on its reference page:

- [V-Carve](operations/v-carve.md#rules-and-limits)
- [Inlay](operations/inlay.md#rules-and-limits)
- [Photo V-Carve](operations/photo-v-carve.md#rules-and-limits)
- [Tapered ball nose](operations/tapered-ball-nose.md#rules-and-limits)
- [Two-sided machining](two-sided.md#measured-results), the fin at the
  edge line and what model tabs leave
- Surface Finish: [Accuracy](../user-guide/surface-finish.md#accuracy),
  still on its guide page

The safety check's own slack, how far a written move may differ from
its toolpath, is given with each rule in [Safety rules](safety-rules.md).

## Rest roughing: what a rough left

From [Surface Rough](../user-guide/surface-rough.md#rest-roughing).

**Left unreached.** At each level of a Surface Rough (its chain's first
rough's levels, for a rest rough), what it left is the level's area
less what a disc as wide as its bit and twice its **Leave across** can
sweep inside that area. The skin the leave keeps on a wall counts as
reached. The levels are joined as seen from above: a spot is left when
it is left at any level, and a column of stock counts once, whatever
its depth. A *place* is one connected piece of that; a piece under
0.1 mm² is not counted, in the area or as a place. With several models,
each is taken on its own. The area is shown in whole mm², or in in² to
two decimals when the project's units are inches.

**A bit's share.** For each bit, DreamCarve works out what the rest
rough **Add rest rough** would make with it (the rough's settings, Leave
across and down included) would cut: at each of those levels, its tool
centers, as the rest rough plans them, swept by its bit and leave. The
share is the part of the area left that this sweep reaches, rounded to
a whole percent; it shows 100 % only when nothing would be left. The
list offers the end mills and ball noses smaller than the rough's bit,
the eight largest, from the project and the tool library; a library bit
of the same kind and size as one listed is left out.

**Measured.** On DreamCarve's generated test maps, roughed with a
6.35 mm end mill and 0.3 mm or 0.32 mm left each way (a map with
inlets 0.4, 0.9, 1.5 and 2.5 times the bit wide, channels of those
widths, and a traced shore whose levels' outlines have over 11,000
sides), the area left agreed with a simulation of the rough's own
toolpath to within 1 %. Each bit's share (3.175, 2, 1.5875 and 1 mm end
mills) agreed with building that rest rough and simulating it after the
rough to within 1.5 percentage points. On the traced shore the area
took under a second, and each share under half a second.

**When it is worked out.** Only while a Surface Rough's panel, the
**Add rest rough** list or a rest rough's **Tool** list is open; never
while toolpaths are generated. Up to three are worked out at once, off
the window's thread; one no longer shown is stopped. A result is kept
until the rough, the operations before it, its bits or its models
change. The command line does not report it.
