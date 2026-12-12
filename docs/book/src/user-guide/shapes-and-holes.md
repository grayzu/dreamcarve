# Shapes, holes, and islands

A drawing is a set of closed shapes. Before DreamCarve can cut them, it
decides which shapes are **parts** (material you keep) and which are
**holes** cut out of a part. That is how a ring cuts as a ring: the outer
circle is cut on its outside, and the inner circle on its inside.

Each group of one part and its holes is a **region**. This page states the
rules, with a picture of each one.

The rules apply to the outlines of one operation's targets. A shape cut by
an operation of its own has nothing around it there, so it is a part.
Holes get no tabs by default, so a part and its holes are best cut in
one operation; see [Parts with holes](../reference/operations/tabs.md#parts-with-holes).

## Checks when `init` reads an SVG

Two of the problems this page describes are drawing mistakes that `init`
notices when it reads an SVG, before any operation exists, and warns about:

- Two shapes that cross (rule 10) are `shapes_overlap`: the message names
  the first pair and where they meet.
- A hole drawn as a filled shape inside another filled shape (rule 1 and 2:
  the inner one is a hole only where an operation targets both) is
  `svg_hole_as_separate_path`. A Pocket of the outer path alone would cut
  across it. An unfilled frame drawn round a design is not reported.

`dreamcarve image-prep` fixes both: it merges paths that cross, and makes a
path wholly inside another a hole of it, the rule this page states. See
[Preparing artwork](preparing-artwork.md#the-checks-init-prints).

## Reading the figures

Every figure on this page is generated from the real code: `nest` runs on
the shapes shown, and the picture draws what it returned. A test fails if a
figure no longer matches the code, so the pictures can't drift from it.

- **Shading** is the material of a region. Each region has its own color,
  matching the `R1`, `R2`, … rows of the legend under the figure.
- **Solid blue** outlines are parts. **Dashed red** outlines are holes.
- The **arrowhead** shows which way the outline runs once nesting is done,
  seen from above with Y pointing away from you. Parts always run
  counter-clockwise (CCW) and holes clockwise (CW). The cutting direction
  (climb or conventional) is worked out from this.
- **`#n`** is the shape's position in the drawing, starting at `#0`. Two
  labels side by side, like `#0, #1`, are two shapes in the same place.
- **Gray dotted** outlines are shapes that aren't cut: a dropped duplicate,
  or every shape when nesting stopped with an error. Warnings and errors
  are listed under the figure, marked **!**. A **red ring** marks where a
  shape crosses itself.

## The rules

### 1. A shape inside nothing is a part

Shapes that don't enclose each other are separate parts, and each becomes
its own region with no holes.

![Two separate rectangles become two regions](figures/nesting/disjoint.svg)

### 2. Count the shapes around it: even is a part, odd is a hole

A shape's depth is the number of other shapes that enclose it. Depth 0 is
a part, depth 1 is a hole, depth 2 is a part again (an island inside a
hole), and so on.

![A circle inside a circle is a ring: one part with one hole](figures/nesting/ring.svg)

![Three circles: part, hole, and an island that is a new part](figures/nesting/island.svg)

![Four nested squares alternate part, hole, part, hole](figures/nesting/four-levels.svg)

### 3. A hole belongs to the smallest part around it

In the four-squares figure, `#3` sits inside both `#0` and `#2`. It's a hole
of `#2`, the smaller one. When there are several parts, each hole goes to
the part it actually sits in, wherever the shapes appear in the drawing:

![Two parts, each with a hole, listed in mixed order](figures/nesting/two-parts-two-holes.svg)

### 4. Curves count by their real shape

Whether a shape is inside another is decided against the true curve, not
the straight line between its end points. A small circle inside the bulge of
a larger circle is a hole. A small circle that falls inside the larger
circle's bounding box but outside the curve is a separate part.

![A small circle in the upper bulge of a circle is a hole](figures/nesting/inside-arc-bulge.svg)

![A small circle beside the curve, inside its bounding box, is a separate part](figures/nesting/outside-arc-bulge.svg)

### 5. The direction you drew a shape in doesn't matter

Parts come out counter-clockwise and holes clockwise, whichever way they
were drawn. Here the outer square was drawn clockwise:

![A clockwise outer square still becomes a counter-clockwise part](figures/nesting/clockwise-input.svg)

### 6. Order follows the drawing

Regions are listed in the order their parts appear in the drawing, and holes
in the order they appear. In the second figure the hole `#0` comes first in
the drawing, yet the regions are ordered by their parts, `#1` then `#2`.

![One part with three holes, listed in drawing order](figures/nesting/several-holes.svg)

![Regions ordered by where their parts appear](figures/nesting/region-order.svg)

The order of the cuts starts from the drawing but does not follow it throughout.
The first shape drawn is cut first; after that the tool goes to whichever
uncut shape starts nearest to where it finished, so parts scattered across
the stock are visited in a short route rather than in the order they were
drawn. Two shapes equally near are taken in drawing order, so the order is
always the same for the same drawing.

One rule overrides nearness: a shape inside another is always cut before the
shape around it. Each part's holes come before its outline, and a part
inside another part's hole (an island) is cut before that hole, at every
depth. Cutting the hole frees the waste inside it, so a part still sitting
in that waste must already be cut out. For a frame with a coaster inside
its opening, the coaster is cut first, then the opening, then the frame's
outline, whichever was drawn first. How the passes of several shapes
interleave is the operation's `machining_order`; see
[Machining order and operation order](machining-order.md).

### 7. Reordering the drawing doesn't change which shapes are holes

Shuffling the shapes changes only the order of the results, never which
shapes are parts and which are holes. The test runs these shapes in four
different orders and gets the same regions each time.

![Three nested circles and a separate square](figures/nesting/order-independent.svg)

### 8. A hole may touch its part's edge

A hole that shares part of an edge with the part around it is still a hole.

![A rectangle sharing the left edge of a square is still a hole](figures/nesting/touching-edge.svg)

### 9. A shape drawn twice is cut once

Two copies of the same shape in the same place, whichever way each was
drawn, are one shape. DreamCarve keeps the first, drops the later copy, and
warns you, so the outline is not cut twice. A duplicate hole is dropped the
same way.

![Two identical rectangles: the second is dropped with a warning](figures/nesting/identical.svg)

### 10. Shapes must not cross

Every pair of shapes must be either apart (touching is fine) or one wholly
inside the other. When two shapes cross, it isn't clear which area is
material, so DreamCarve stops with an error that names both shapes and
cuts nothing. Fix the drawing by moving the shapes apart or merging them
into one outline (in Inkscape, select both and use **Path → Union**).

![Two overlapping circles are an error naming both shapes](figures/nesting/crossing.svg)

DreamCarve decides this from the area two shapes share, measured on the
true curves, so a crossing is caught even when it's tiny. Shapes that only
touch along an edge or at a point, inside or outside, don't count as
crossing.

### 11. A shape must not cross itself

An outline that crosses itself, like a bowtie or a figure 8, has no clear
inside: its loops wind in opposite directions, so DreamCarve can't tell
which side of each edge is material. It stops with an error that names the
shape and gives the point, in the project's millimeter coordinates, where
the outline first crosses, and cuts nothing. `dreamcarve check` lists it as
an error.

![A bowtie outline is an error at the point where its edges cross](figures/nesting/self-crossing.svg)

Fix the drawing by redrawing the outline so no edge crosses another: a
bowtie becomes two triangles, a figure 8 two circles. If the shape is
really several shapes joined into one path, select it in Inkscape and use
**Path → Break Apart**, then check the pieces against rule 10.

The test is on the true curves, so an arc that loops over another edge is
caught too. An outline may still touch itself where two neighboring edges
meet at their shared corner, which is every corner of every shape. Touching
anywhere else counts as crossing, even at a single point, as does an edge
that doubles back over the one before it. A point repeated twice in a row
in the drawing is ignored, and so is a very short edge that runs on the
same way as the next: it doesn't double back, however short it is.

## For contributors

The rules live in `dc_geometry::nest` (`crates/dc-geometry/src/region.rs`),
except rule 11, which `dc_geometry::Contour::new`
(`crates/dc-geometry/src/contour.rs`) enforces on each shape before
nesting. The figures are generated by `tools/doc-figures`. After changing
nesting or `Contour::new`, run `cargo run -p doc-figures` and review the
changed SVGs. The `committed_figures_match_engine_output` test fails until
you do.

| Rule | Figure | Unit test in `region::tests`, unless named |
| --- | --- | --- |
| 1. Separate parts | `disjoint` | `disjoint_shapes_are_separate_regions`, `lone_contour_is_one_region_without_holes`, `no_contours_give_no_regions` |
| 2. Even part, odd hole | `ring`, `island`, `four-levels` | `circle_in_circle_becomes_hole`, `island_in_hole_becomes_its_own_region`, `four_levels_alternate_outer_and_hole` |
| 3. Smallest enclosing part | `four-levels`, `two-parts-two-holes` | `four_levels_alternate_outer_and_hole`, `several_parts_each_get_their_own_hole` |
| 4. Curves by their real shape | `inside-arc-bulge`, `outside-arc-bulge` | `circle_inside_arc_bulge_is_hole`, `circle_outside_arc_bulge_is_separate`, `winding_counts_arc_bulge_not_chord`, `winding_of_rect_is_one_inside_zero_outside` |
| 5. Direction normalized | `clockwise-input` | `clockwise_input_is_normalised` |
| 6. Drawing order | `several-holes`, `region-order` | `several_holes_in_one_outer_keep_input_order`, `regions_follow_input_order_of_outers` |
| 7. Order-independent | `order-independent` | `containment_does_not_depend_on_input_order` |
| 8. Touching edge | `touching-edge` | `hole_touching_outer_edge_is_still_a_hole`, `shapes_touching_from_outside_do_not_cross` |
| 9. Duplicates cut once | `identical` | `identical_shapes_keep_the_first_and_warn`, `duplicate_drawn_the_other_way_is_still_a_duplicate`, `duplicate_hole_is_dropped_and_part_keeps_one_hole` |
| 10. No crossing | `crossing` | `crossing_circles_are_an_error`, `crossing_rects_are_an_error_whatever_the_order` |
| 11. No self-crossing | `self-crossing` | `contour::tests::bowtie_is_rejected_as_self_intersecting`, `contour::tests::figure_eight_with_arcs_is_rejected`, `contour::tests::simple_polygons_are_accepted`; CLI: `cli::self_intersecting_target_fails_check` |
