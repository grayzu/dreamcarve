# Profile settings

How to use it is in [Profile](../../user-guide/profile.md). This page lists
its settings, the fields of the project file, and its messages.

<!-- Copied from user-guide/profile.md in the book's restructure; the
guide page keeps its own copy until it is rewritten. Change both. -->

## Settings

| Field | Meaning |
| --- | --- |
| `id` | The operation's id, shown in messages. |
| `name` | Your name for it, written in the program. |
| `enabled` | `false` leaves the operation out of the program, with a warning. |
| `targets` | The ids of the instances to cut. `init` lists every instance with a closed outline. |
| `tool` | The id of the tool to cut with. |
| `side` | `"outside"`, `"inside"`, or `"on_line"`; for open paths also `"left"` or `"right"`. See [Side](../../user-guide/profile.md#side). |
| `depth_mm` | How deep to cut, measured down from the stock top. **Required:** `init` leaves it `null`, and export refuses until you set it. To cut through, use the stock's `thickness_mm`: the cut then goes `through_cut_allowance_mm` further. |
| `step_down_mm` | The most to cut in one pass. `null`, as `init` writes it, uses the tool's `step_down_mm`; if both are `null`, `check` reports the tool's as not set and export refuses. More than the tool's diameter is a warning. |
| `depth_passes` | `"even"`, as `init` writes it: every pass the same depth, no deeper than the step-down. `"full_steps_first"`: full step-downs, the remainder last, as a project from before format 32 keeps ([Depth and passes](../../user-guide/profile.md#depth-and-passes)). |
| `direction` | `"climb"` or `"conventional"`. See [Direction](../../user-guide/profile.md#direction). |
| `alternate_direction` | `true` cuts an open path's passes back and forth, the last in `direction`; `false`, as `init` writes it, starts every pass at the same end. Closed outlines ignore it. See [Alternate direction](../../user-guide/profile.md#alternate-direction). |
| `through_cut_allowance_mm` | How far below the stock bottom a through cut goes, and the most any cut may. 0 by default. See [Cutting through](../../user-guide/profile.md#cutting-through). |
| `safe_z_mm` | The height above the stock top for moves between cuts. Must be more than 0. |
| `tabs` | A tab request: tabs to place on every outline this Profile cuts, or `null` for none. The project's placed tabs, in its own `tabs` list, hold the part whatever this says: every enabled Profile that cuts a tab's outline rises over it. See [Tabs](../../user-guide/tabs.md). |
| `machining_order` | `"full_depth_first"` or `"pass_first"`. See [Machining order](../../user-guide/profile.md#machining-order). |
| `entry` | How the bit reaches each pass depth: `"plunge"`, a ramp, or a helix. `init` writes a 15° ramp. See [Entry](../../user-guide/profile.md#entry). |
| `lead` | An arc onto the outline at the start of each pass and off it at the end, or `null` for none. See [Leads](../../user-guide/profile.md#leads). |
| `corner_relief` | `"none"` (as `init` writes it), `"dogbone"` or `"t_bone"`: a notch in each corner the round bit cannot reach. See [Corner relief](../../user-guide/profile.md#corner-relief). |
| `last_pass` | `null` (as `init` writes it), or a last pass stock to leave: every pass but the last leaves a thin skin on the wall, and the last pass cuts it off at full depth. Inside, Outside, Left and Right; not On line. See [Last pass](../../user-guide/profile.md#last-pass). |
| `start` | Where each closed outline's cut starts: `"auto"` (as `init` writes it), `"first_vertex"`, or `{ "near": { "x_mm": …, "y_mm": … } }`. See [Start point](../../user-guide/profile.md#start-point). |

### In the project file

```json
{
  "kind": "profile",
  "id": "op1",
  "name": "Profile",
  "enabled": true,
  "targets": [ "i1" ],
  "tool": "t1",
  "side": "outside",
  "depth_mm": 12.0,
  "step_down_mm": null,
  "depth_passes": "even",
  "direction": "climb",
  "alternate_direction": false,
  "through_cut_allowance_mm": 0.2,
  "safe_z_mm": 5.0,
  "tabs": {
    "placement": { "kind": "count", "count": 4 },
    "width_mm": 8.0,
    "height_mm": 3.0,
    "shape": "rect",
    "on_holes": false,
    "avoid_corners": true
  },
  "machining_order": "full_depth_first",
  "entry": { "ramp": { "angle_deg": 15.0 } },
  "lead": null,
  "corner_relief": "none",
  "last_pass": null,
  "start": "auto"
}
```

## Warnings

These still give a safe program. `check` and `export` print each one as
`warning: <code>: operation `op1`: <sentence>`, with lengths rounded to
0.01 mm; the [Warnings](../../user-guide/warnings.md) chapter lists every code.

| Warning says | Meaning |
| --- | --- |
| "... is an open path" | An Inside or Outside target is not a closed outline; it is not cut. See [Open paths](../../user-guide/profile.md#open-paths). |
| "... is a closed outline, and Left and Right are sides of an open path ..." | A `"left"` or `"right"` target is a closed outline; it is not cut. See [Left and right](../../user-guide/profile.md#left-and-right). |
| "tool ... does not fit ..." | The bit does not fit inside the shape; that shape is not cut. |
| "... asks for Alternate direction, but it cuts no open path ..." | `alternate_direction_unused`: the Profile cuts closed outlines only, which are cut one way round. See [Alternate direction](../../user-guide/profile.md#alternate-direction). |
| "... is the same outline in the same place as ..." | Two shapes are the same outline, or the same open path in either direction, in the same place; the second is not cut. |
| "tabs on ...", "the tab top is ...", "tab ... is on ..." | See [Tabs](../../user-guide/tabs.md#warnings). |
| "there is no room for a `helix` entry ...", "the helix entry in ... is ... smaller than ..." | See [Entry](../../user-guide/profile.md#entry), "When it does not fit". |
| "the lead arc on ... is ... smaller than ...", "there is no room for a lead-in arc ..." | See [Leads](../../user-guide/profile.md#leads). |
| "the tool paths of ... and ... cut into each other" | Two shapes are closer than the bit needs to cut between them, so cutting one gouges the other. See below. |
| "corner relief ... is skipped", "the corner of ... is not relieved" | See [Corner relief](../../user-guide/profile.md#corner-relief). |

### Values that look wrong

`check` and `export` also look for values that are allowed but probably a
mistake. They check only enabled operations and the tools those use. Each
finding names the operation or tool and starts with where the value is in
the file, as in `coaster.dcv:31:22:`. DreamCarve never changes the value
for you.

| Message says | Kind | Meaning |
| --- | --- | --- |
| "... cuts ... mm per pass, deeper than the ... mm diameter of tool ..." | Warning | The step-down in effect (the operation's, or else the tool's) is more than the bit's diameter. Passes that deep can break the bit. |
| "... plunges at ... mm/min, faster than it cuts ..." | Warning | The tool's `plunge_mm_min` is above its `feed_mm_min`. They may be swapped. |
| "... is set to ... RPM, faster than the 60000 RPM ..." | Warning | The spindle speed is above 60 000 RPM. GRBL and grblHAL run the spindle at its maximum instead, and with manual spindle control the speed is only a hint, so this does not stop export. |
| "... is ... mm in diameter, larger than the 50 mm ..." | Warning | The tool's `diameter_mm` is above 50 mm. Check it for a typo. |
| "... has a stepover of ... % of its ... mm diameter: ... mm between passes, too fine to cut ..." | Warning | A `step_over_fraction` leaves less than 0.02 mm between passes. A percentage typed as a fraction is the usual cause: 0.0008 is 0.08 %, where 8 % is 0.08. It is `step_over_too_fine` under [Warnings: project values](../../user-guide/warnings.md#project-values). |
| "feed_mm_min is ..., expected a value greater than 0 and at most 20000 mm/min" (or `plunge_mm_min`) | Error | No hobby machine moves faster than 20 000 mm/min, so the value is almost surely a typo. Export fails. |
| "... cuts with tool ..., a V-bit; an Inside, Outside, Left or Right Profile and a Pocket offset the path by half the diameter ..." | Error | With `side` `"outside"`, `"inside"`, `"left"` or `"right"`, Profile needs a flat end mill (`"cutter": "end_mill"`): it offsets the path by half the diameter, so with a V-bit, ball-nose or engraving bit the part comes out the wrong size. Export fails. With `"on_line"` the bit's center follows the line, so any cutter is allowed. |
| "... is enabled but has no targets ..." | Error | The operation would cut nothing. Add targets or set `enabled` to `false`. |

### Shapes too close together

DreamCarve cuts each shape on its own. When two shapes in one operation are
closer than the bit needs to pass between them, the bit cutting one also
cuts into the other. With **Outside** both cuts run in the gap, so the
shapes need at least one bit diameter between them; with **On line** each
cut reaches half a bit past its line, so they need one radius. **Inside**
cuts stay within their own shapes and never warn; a band inside one shape
that is too narrow for the bit is an error instead (see below).

The warning names both shapes and the smallest gap between them, listed in
the order the shapes are cut. It also applies to a part inside another
part's hole: a coaster 1 mm from the wall of a frame's hole warns, and
to an [open path](../../user-guide/profile.md#open-paths) cut **on line**: a line 2 mm from a part,
or crossing it, warns, as do two lines that cross. A part and its own
holes are never compared here, nor a line lying in a part with that
part's lines: cut **outside**, a hole close
to its outline leaves a thin wall, not a gouge, and cut **inside** or **on
line**, a hole too close is an error, and so is a line in a part that runs
too close beside its lines (see below). The program is still
written as drawn. Move the
shapes apart, or use a smaller bit.

### Tabs on nested outlines

When shapes in one Profile are that close, the cut round one shape can
also reach into a [tab](../../user-guide/tabs.md) of the other. Each cut then rises over
every tab its bit reaches, not only the tabs on its own shape, at that
tab's height and shape, so the tab stays standing. Take a ring whose
hole has an island in it, cut outside with tabs on every outline and on
the holes: with a band of 3.6 mm between the hole and the island and a
7.27 mm bit, the cut round the hole runs along the island's edge and
passes the island's tab. It rises over the stretch where its bit
touches that tab, and comes back down past it as it does off its own
tabs. A cut that comes nowhere near another
shape's tab is cut as before. The [warning](../../user-guide/profile.md#warnings) still says the
shapes are too close; the tab is kept, but the bit still gouges the
shape beside the cut everywhere else. (Changed in #362: the cut rose
over its own shape's tabs only, cut the other shape's tab away, and
export refused the program.)

### Bands narrower than the bit

Cut **inside**, a part with an island in it (a ring, a frame around a
round boss) cuts the band of waste between the outline and the island,
and keeps the material beyond both. When that band, or the gap between
two islands, is narrower than the bit anywhere, the cut along one line
would bite into the material beyond the other: a 3 mm band with a
6.35 mm bit gouges the part by 3.35 mm. That is an error, not a warning,
and nothing is exported:

``operation `o1` cuts `Ring` (instance `i1`, profile 0) and `Ring`
(instance `i1`, profile 1), but the band between them is 3.000 mm wide,
narrower than its 6.35 mm tool, ...``

Use a bit no wider than the band, widen the band, or cut the ring with a
[Pocket](../../user-guide/pocket.md), which clears only where the bit fits. A shape the
bit does not fit inside at all is different: it is skipped with the
"tool ... does not fit ..." warning, because nothing is cut there. An
island in such a shape is still an error, since its lap would run
outside the outline.

Cut **on line**, the band between a part's outline and its hole (or
between two of its holes) is the part itself. The bit's center follows
each line and cuts half a bit into the band beside it, so when the band
is narrower than the bit the two cuts together cut right through it,
and the part falls apart there. That is the same error: a 4.5 mm ring
with a 6.35 mm bit is refused, even though neither cut alone reaches the
other line. A band at least as wide as the bit is cut as drawn. To cut a
double line on purpose, use [Engrave](../../user-guide/engrave.md).

The same holds for an [open path](../../user-guide/profile.md#open-paths) drawn in a part. A line
1 mm inside the outline, 3 mm from a hole, or 2 mm from another line in
the part is refused with that error: its cut and the other line's cut
the wall between them away. A line that **meets** another, though, is
cut as drawn: a kerf slot drawn from the part's edge, a saw cut from
edge to edge, a slot from a hole's edge, two slots joined at a corner,
or two crossing. Near the point where they meet (within 1.41 bit
widths, 9 mm for a 6.35 mm bit) the two lines are not compared, so a
slot that meets the edge at 45° or more is fine. Past that the line must
keep a bit's width from the other: a slot from the bottom edge that runs
up 2 mm beside the side edge, turns to run along the bottom edge, or
leaves it at a shallow 10° is refused, and the error gives the narrowest
gap past the meeting point. Lines meet when they touch, cross, or stop
within `flatten_tolerance_mm` of each other; a slot that stops 1 mm short
of the edge leaves a 1 mm wall and is refused. Draw the slot to the edge,
move the line a bit's width away, or cut it with Engrave.

One line can also come too close to **itself**. A U-shaped line in a
part whose legs are 2 mm apart, a spiral whose turns are 4 mm apart, or
an outline with a 3 mm neck between two wider ends (a dumbbell) cut **on
line** with a 6.35 mm bit cuts the part between the two stretches away.
That is the same error, naming the shape twice. Only stretches more than
1.41 bit widths apart along the line are compared, so a smooth curve
and a corner of 90° or more are cut as drawn. A sharper corner is
treated as two lines meeting there: a V of 45° or more is cut, and a
sharper one, such as a 10° spike or the points of a star sharper than
45°, is refused. Only the part counts: a notch narrower than the bit cut
into an outline, or a hole with a narrow neck, has waste between its two
sides, and is cut. Cut a star or a spike **outside** to keep its points.

A part narrower than the bit **everywhere**, such as a round dot of
2.5 mm radius or a 3 mm square cut **on line** with a 6.35 mm bit, is
removed whole: every point of it is within half a bit of its line. That
is an error too, however small the part:

``operation `o1` cuts `Dot` (instance `i1`, profile 0) On line, but the
part is nowhere as wide as its 6.35 mm tool, so the bit would remove the
whole part; ...``

A part a little wider than the bit, a 3.3 mm radius circle, is cut as
drawn. A small **hole** cut on line is fine: its inside is waste. To mark
a dot on purpose, use [Engrave](../../user-guide/engrave.md); to keep the part, cut it
**outside**.

Cut **outside**, a hole close to its outline only leaves a thin wall and
is cut as drawn.

Shapes that cross each other, or a shape that crosses itself, are an error:
DreamCarve cannot tell which side is material, so it cuts nothing. See
[Shapes, holes, and islands](../../user-guide/shapes-and-holes.md), rules 10 and 11.
