# The project file

A DreamCarve project is one `.dcv` file. It holds the shapes, the stock,
the tools, the operations, and which post-processor to use, with your
settings for it. The tools are copies that travel with the project, and a
post-processor version never changes once released, so a DreamCarve
upgrade never changes what a saved project exports.

The file is JSON. `init` writes it; you edit it in a text editor.

DreamCarve writes the settings you edit first and the shapes last, so every
value you must fill in is in the first screen or two of the file. You may
reorder, reindent or reformat the file as you like: any layout of the same
JSON reads the same, and the line numbers DreamCarve reports follow your
layout.

## Rules for editing

- Every field must be present. A field DreamCarve does not know is an
  error, so a typo in a name is caught instead of ignored.
- An unset value is `null`, never left out. The exceptions are a
  definition's `model` and the fields of a two-sided project
  ([Two sides](#two-sides)), which are left out when they say nothing,
  so that a project with one side is the file it always was.
- A number in a length or a feed is in the unit in the field's name:
  millimeters for `depth_mm`, millimeters per minute for `feed_mm_min`,
  even in an inch project. To use another unit, write the value as a
  string with its unit; see [Values with units](#values-with-units).
- JSON has no comments, and no comma after the last item in a list or
  object.
- Run `dreamcarve check` after each edit. It names the field and the value
  it does not accept, and where it is in the file (see
  [Finding a value](#finding-a-value)).

## Values with units

Any length (a field ending `_mm`) or feed (ending `_mm_min`) may be written
as a string with its unit, whatever the project's `display_units`:

```json
"depth_mm": "0.5 in",
"step_down_mm": "1/8 in",
"safe_z_mm": "5 mm",
"feed_mm_min": "60 in/min",
"plunge_mm_min": "500 mm/min",
```

- The number is a decimal (`0.5`, `-2`, `.25`), a fraction (`1/4`) or a
  whole number and a fraction (`1 1/4`). No exponent, no space around the
  `/`.
- A length takes `mm` or `in`; a feed takes `mm/min` or `in/min`. The space
  before the unit is optional. A length unit on a feed, or a feed unit on a
  length, is an error.
- A bare number is still in the field's unit: `"depth_mm": 12.7` and
  `"depth_mm": "12.7 mm"` are the same. A string without a unit is an
  error.
- Inches are converted to millimeters when the file is read (`× 25.4`),
  then rounded to 6 decimal places for a length and 3 for a feed, so the
  value is the exact decimal: `"0.5 in"` is 12.7 mm, `"3/16 in"` 4.7625 mm
  (not 4.762499999999999), `"1/64 in"` 0.396875 mm, and `"60 in/min"` 1524
  mm/min. Every check and every program is the same as with those
  numbers. A value in `mm` is kept exactly as you wrote it.
- Fields in other units take numbers only: `angle_deg`,
  `step_over_fraction`, `rpm`, `dwell_s`, and the vertices of the shapes.
- A tool library file takes units in its tools' fields too.

A command that saves the project, `export --post` or `tools add`, writes the
millimeter numbers back: `"0.5 in"` becomes `12.7`. Keep a copy if you want
your inch values.

An older DreamCarve does not read a value with a unit: it stops at that
field, naming its line and column.

## Finding a value

`init`, `check` and `export` start each message about one value with the
file, the line and the column of that value:

```text
coaster.dcv:10:21: error: stock.thickness_mm is not set (mm)
coaster.dcv:31:22: error: tools[t1].feed_mm_min is not set (mm/min) for tool `Set me`
```

Line 10, column 21 is where the value starts, here the `null` to replace.
Lines and columns count from 1, and a tab counts as one column. Most
editors and terminals open the file at that spot when you click the
`coaster.dcv:10:21` part, or from the command line, as `code -g
coaster.dcv:10:21` or `vim +10 coaster.dcv`.

The field after the location says the same in words: `stock.thickness_mm`
is `thickness_mm` inside `stock`, and `tools[t1].feed_mm_min` is
`feed_mm_min` in the tool whose `id` is `t1`. `init` lists every value you
still have to set, and `check` and `export` report all of them in one run,
so you can fix them all in one edit. A message about no one value, such as
a tool id used twice, has no location.

A file DreamCarve cannot read at all, because a field is misspelled,
missing, or of the wrong kind, stops at the first such field. The message
names where it is, as keys and list positions counted from 0, and its line
and column:

```text
error: cannot load coaster.dcv: file does not match the project format at `operations[0].tabs.placement` (line 53, column 32): unknown field `bogus`, expected `count`
```

A missing field is reported at the object it belongs in, here
`post_processor`:

```text
error: cannot load coaster.dcv: file does not match the project format at `post_processor` (line 80, column 21): missing field `spindle_on_dwell_s`
```

## Coordinates

Project coordinates follow the machine, seen from above: X to the right, Y
away from you, Z up. The stock occupies X from 0 to `width_mm`, Y from 0 to
`height_mm`, and Z from 0 (the stock bottom) to `thickness_mm` (the stock
top). Heights such as a tab's height are measured up from the stock bottom.
Depths are measured down from the stock top.

No coordinate may lie more than 6000 mm (6 m) from the origin, after an
instance's transform is applied, and no stock side may be longer than
6000 mm. Each of the six transform numbers must also be between −6000 and
6000. The limit is there to catch typing mistakes, such as `1e12` for `12`,
and to keep the arithmetic exact; it is far larger than any hobby machine.
It is not your machine's travel: set that with soft limits on the
controller.

## Top level

The fields, in the order DreamCarve writes them:

| Field | Meaning |
| --- | --- |
| `version` | Format version. This build writes `34`. |
| `name` | The project name, written at the top of the program. `init` uses the drawing's file name. |
| `display_units` | `"mm"` or `"inch"`: the units of the G-code (`G21` or `G20`), and of the depths `export` prints. A bare number in this file stays in millimeters either way; write `"0.5 in"` to give a value in inches ([Values with units](#values-with-units)). |
| `flatten_tolerance_mm` | How far, at most, short straight moves may stray from a curve: more than 0 and at most 0.1. Default 0.01. `init` uses it when it imports the drawing; export uses it for the ramps of smooth tabs on curves. |
| `arc_fit_tolerance_mm` | How far, at most, an arc written in place of a run of short straight moves may stray from their corners. `init` writes 0.01; `null` turns arc fitting off. See [Arc fitting](#arc-fitting). |
| `stock` | The block of material. |
| `origin` | Where work zero is on the stock. |
| `heights` | The clearance, tool-change and park heights, each `null` until you set it. See [`heights`](#heights). |
| `tools` | The tools. |
| `operations` | The operations, in cutting order. |
| `tabs` | The project's placed tabs. See [`tabs`](#tabs). |
| `model_tabs` | The tabs on models, in a two-sided project. Left out when there are none. See [Two sides](#two-sides). |
| `groups` | The Shapes list's groups (from format version 29). `[]` until you make one in the app. See [`groups`](#groups). |
| `instances` | Placed copies of the shapes. |
| `bitmaps` | Pictures placed on the stock, each stored in the file, for a Photo V-Carve to carve (from format version 27). `[]` in a project made from a drawing. See [`bitmaps`](#bitmaps). |
| `models` | The models, each stored in the file: meshes and heightmaps (from format version 33). `[]` until you add one. See [`models`](#models). |
| `post_processor` | Which bundled post-processor and version, and your settings for it. See [`post_processor`](#post_processor). |
| `definitions` | The shapes, keyed by id. Last, because it is most of the file. |

## Arc fitting

Circles and circular arcs in an SVG or DXF are imported as arcs and cut
as arcs ([Overview](overview.md#dreamcarve-init-svgdxf)). Other curves,
such as ellipses, Bézier curves and DXF splines, are imported as arcs
too, within `flatten_tolerance_mm` of the curve. Outlines that are many
short straight edges (a project saved before 2026-12-01, when such curves
were imported as straight edges, or a drawing made of short lines)
become many `G1` moves. With `arc_fit_tolerance_mm` set, `export` looks
for runs of straight cutting moves, at one depth and one feed, whose
corners all lie on one circle within that distance, and writes each run
as `G2`/`G3` arcs instead: a 90 mm circle drawn as Bézier curves, 160
edges a lap, becomes 9 arcs.
Each arc sweeps at most 90°, starts and ends exactly on corners of the
run, and passes within the tolerance of every corner between and of
every straight move it replaces, along the whole move: a square's four
corners lie on one circle, but its sides are far from it, so a square
stays four lines. Curves flattened at `flatten_tolerance_mm` no coarser
than `arc_fit_tolerance_mm` have edges close enough to fit. Rapids,
plunges, moves that change depth, and arcs the toolpath already has are
left as they are, and the post-processor must write arcs
(`arc_interpolation`); a definition that cannot gets the straight moves.

A fitted arc is checked twice. Before it is written, DreamCarve rounds its
numbers as the post-processor will and runs the controller's own arc test
on them (GRBL and grblHAL reject an arc whose start and end are not the
same distance from its center, beyond 0.005 mm). To pass that test,
DreamCarve may move the center it writes by a unit or two in the last
place, so it then checks the arc as written against the straight moves
again, allowing the tolerance plus one unit in the last place, and checks
that the arc still stands for at least three straight moves the program
would write (a move too short to write doesn't count). An arc
that fails any of these checks is not written, and its whole run goes out as the
original straight moves, with the warning `arc_fit_fallback` naming the
operation and how many runs. After the program is written, the safety pass reads every arc back
and refuses the export unless it follows the toolpath's corners as above
(rule 8 in [Safety](safety.md)).

`init` writes `0.01`. Set it to `null` to export the straight moves as
they are; the program is then exactly what earlier versions wrote. A
larger value fits more freely but lets the cut stray further from the
drawing's corners, so leave it at or below `flatten_tolerance_mm`.

## `stock`

```json
"stock": {
  "width_mm": 110.0,
  "height_mm": 110.0,
  "thickness_mm": 11.8
}
```

| Field | Meaning |
| --- | --- |
| `width_mm` | Size along X. |
| `height_mm` | Size along Y. |
| `thickness_mm` | Size along Z. **Required.** Measure your material and enter the real value. |
| `sides` | Left out for a stock cut from one side. `{ "two": { "flip": "left_to_right" } }` for one cut from both. See [Two sides](#two-sides). |

`init` sizes the stock to the drawing plus 10 mm on each side. It rounds
the size and the shapes' placement up to 0.01 mm, so the file holds
`110.0`, not `110.0000025`. It cannot know your material, so it leaves
`thickness_mm` as `null`, and export refuses until you set it. Set the
operation's `depth_mm` with it: to cut through, the thickness, and the
cut goes the operation's `through_cut_allowance_mm` below the stock.

## `origin`

Work zero: the point you set as X0 Y0 Z0 on the machine.

```json
"origin": {
  "xy": "bottom_left",
  "z": "stock_top"
}
```

`xy` is one of:

| Value | Work zero in X and Y |
| --- | --- |
| `bottom_left` | The corner at X 0, Y 0: front left. The default. |
| `bottom_right` | Front right. |
| `top_left` | Back left. |
| `top_right` | Back right. |
| `center` | The center of the stock. A file that says `centre`, as version 33 and earlier wrote it, reads the same. |
| `custom` | Any point, written as an object: `{ "custom": { "x_mm": 20.0, "y_mm": 5.0 } }`. |

`z` is `"stock_top"` (the default) or `"stock_bottom"`. With
`"stock_top"`, cutting moves have negative Z.

## `heights`

Where the program crosses between parts, changes tools and ends. `init`
writes all three as `null`, and a project with all three `null` exports
as it did before format version 12.

```json
"heights": {
  "clearance_mm": 20.0,
  "tool_change_machine_z_mm": -5.0,
  "park": { "x_mm": 0.0, "y_mm": 0.0 }
}
```

| Field | Meaning |
| --- | --- |
| `clearance_mm` | Millimeters above the stock top. Moves between parts and between operations, a tool change, and the end rise to it; moves between the passes of one part stay at the operation's `safe_z_mm`. At least every enabled operation's `safe_z_mm`, or `check` reports `clearance_below_safe_z`. `null`: each operation's `safe_z_mm`, as before. |
| `tool_change_machine_z_mm` | Millimeters, machine coordinates. Before each tool-change stop and at the end of each program, the program lifts to it with `G53 G0 Z…`. Below 0 (`machine_z_not_below_home`), and only on a post-processor that documents `G53`: grblHAL, GRBL and LinuxCNC (`machine_z_needs_g53` on Mach3, UCCNC and generic). Needs a homed machine. |
| `park` | `{ "x_mm": …, "y_mm": … }`, project coordinates. Where the program ends, at the clearance height (or the highest safe Z), before the lift. `null`: the program ends over the last cut. |

See [Post-processors](post-processors.md#heights-clearance-tool-change-and-park)
for what the program does with them and how to choose the machine Z.

## `definitions` and `instances`

A **definition** is a shape as it was drawn. An **instance** places a
definition on the stock. `init` makes one of each per SVG path or DXF shape, and moves
the instances so the drawing sits 10 mm in from the stock's bottom-left
corner.

```json
"d1": {
  "id": "d1",
  "name": "coaster",
  "shape": null,
  "profiles": [
    {
      "vertices": [
        { "x": 95.0, "y": 50.0, "bulge": -1.0 },
        { "x": 5.0, "y": 50.0, "bulge": -1.0 }
      ],
      "closed": true
    }
  ]
}
```

(Numbers shortened here; the file holds them in full, with the few
millionths of a millimeter the SVG reader's rounding leaves. The coaster's
circle is two half-circle arcs, clockwise.)

DreamCarve writes each vertex on one line, as above, to keep a drawing
short; the numbers keep their full precision. A vertex spread over several
lines, as other JSON tools write it, reads the same.

A definition's `profiles` are its outlines. Each vertex has `x` and `y` in
millimeters and a `bulge`: 0 for a straight line to the next vertex, or the
tangent of a quarter of the arc's sweep angle, positive for
counter-clockwise. `closed` says whether the outline returns to its start;
Pocket and an Inside or Outside Profile cut only closed outlines, an On
line Profile and an Engrave cut open ones too, and a Left or Right
Profile cuts only open ones.

A definition's `shape` is `null` for an outline that came from a drawing,
as every shape `init` makes is. A shape drawn in the app with sizes to keep
has a `shape` that says how its outline was made, so the app can change it
by those sizes (from format version 29):

| `kind` | Its sizes |
| --- | --- |
| `"rectangle"` | `width_mm`, `height_mm`, and `corner`: `"square"`, `{ "rounded": { "radius_mm": 5.0 } }` or `{ "chamfered": { "distance_mm": 5.0 } }`, at most half the shorter side. |
| `"circle"` | `diameter_mm`. |
| `"ellipse"` | `width_mm`, `height_mm`: its full extent along X and Y. |
| `"polygon"` | `sides`, 3 to 50; `radius_mm`; and `measured`, `"corners"` or `"flats"`, saying what the radius reaches. |
| `"slot"` | `length_mm`, from one end's center to the other's, and `width_mm`. |
| `"gear"` | `teeth`, 6 to 200; `outside_diameter_mm`; `pressure_angle_deg`, 10 to 35; `flanks`, `"involute"` or `"straight"`; `whole_depth_mm`; `root`, `"rounded"`, `"flat"` or `"sharp"`, and `root_fillet_mm`; `crest`, `"flat"` or `"rounded"`, and `crest_radius_mm`; `bore_diameter_mm`, or `null` for no bore. |
| `"text"` | `text`; `font`, its `family` and `style`; `height_mm`, a capital letter's height; `letter_spacing_fraction` and `line_spacing_fraction`; `align`, `"left"`, `"center"` or `"right"` (`"centre"`, from an earlier file, reads as `"center"`). |
| `"path"` | `paths`: one list of `nodes` per outline, for an outline with curves. Each node has `x`, `y`, a `span` to the next node (`"line"`, `{ "arc": { "bulge": … } }` or `{ "cubic": { "handle_out": …, "handle_in": … } }`) and `smooth`. |

**What is cut is always `profiles`.** No operation, check or program reads
`shape`: it is how the app edits the outline, and the app writes `profiles`
from it whenever a size changes. If you edit one by hand and not the
other, the cut follows `profiles`. A size that cannot be (a width of 0, a
polygon of two sides) is an error at that field.

A definition that places a model has a `model`, the model's id (`"m1"`;
from format version 33), after its `profiles`, which are then the model's
outline seen from above. A shape's definition has no `model` at all: it
is the one field DreamCarve leaves out instead of writing `null`. A
`model` that names no model is the error `model_unknown`, and a model's
definition with a `shape` the error `model_in_shape_command`: a model's
outline is made from the model. See [`models`](#models).

| Instance field | Meaning |
| --- | --- |
| `id` | The id operations use to target it. |
| `definition` | The id of the definition it places. |
| `transform` | Six numbers `[a, b, c, d, e, f]` that move a point (x, y) to (a·x + c·y + e, b·x + d·y + f). `[1, 0, 0, 1, e, f]` moves the shape by `e` in X and `f` in Y. |
| `name` | Shown in messages. |
| `visible`, `locked` | For the app: whether the shape is drawn, and whether it can be moved ([Placing shapes](placing-shapes.md#hiding-and-locking)). Neither changes a cut. |
| `construction` | `true` for construction geometry: a shape drawn to snap to and measure from, never cut (from format version 29). An enabled operation that targets one is the error `construction_targeted`, and nothing is exported. `false` for every shape `init` makes. |
| `group` | The id of the group the shape is in, or `null` (from format version 29). See [`groups`](#groups). |
| `z_top_mm`, `z_bottom_mm` | The top and bottom, mm above the material bottom. On a shape nothing uses them: `null` means not set, which is how `init` writes them, and when both are set, `z_bottom_mm` above `z_top_mm` is an error. An instance of a [model](#models) needs both, the top above the bottom (`model_without_heights`): they are where the model's highest and lowest points are in the stock. A top above the stock top or a bottom below the stock bottom is a warning (`model_above_stock`, `model_below_stock`), and in a two-sided project an error (`model_outside_stock`; [Two sides](#two-sides)). |

To move a shape on the stock, change `e` and `f`. In the app, drag it or
type its **X** and **Y** ([Placing shapes](placing-shapes.md)).

## `tools`

```json
{
  "id": "t1",
  "name": "Set me",
  "vendor": null,
  "product_id": null,
  "number": null,
  "cutter": "end_mill",
  "diameter_mm": 6.35,
  "flutes": 2,
  "feed_mm_min": 1500.0,
  "plunge_mm_min": 500.0,
  "rpm": 18000,
  "step_down_mm": 4.0,
  "step_over_fraction": null
}
```

| Field | Meaning |
| --- | --- |
| `id` | The id operations use. |
| `name` | Your name for it, shown in messages and the program. `init` names it "Set me". |
| `vendor` | Who makes the tool, such as `"IDC Woodcraft"`, or `null`. [Fusion import](tool-library.md#fusion-360-tool-libraries) fills it in; `init` writes `null`. No program uses it. |
| `product_id` | The vendor's part number for it, such as `"DC-14"`, or `null`. Fusion import fills it in; `init` writes `null`. No program uses it. |
| `number` | The tool's number, for `T<n>` in programs and `-T<n>` in file names: a whole number of 1 or more, or `null` for the tool's position in this list (the first tool is 1). `init` writes `null`. Two tools used by enabled operations that end up with the same number are an error; so is 0. Set it to match your machine's tool table: with `5`, programs write `T5` (with [`tool_numbers`](post-processors.md#tool-numbers) `"as_numbered"` in a program that changes tools: `M61 Q5` or the first tool's `T5 M6`, `T5 M6`, the `( Tool 5: … )` comment, `Fit T5`) and, with one program per tool run, name its programs `<stem>-<k>-T5.nc`. |
| `cutter` | `"end_mill"`. Also accepted: `"ball_nose"`, `"engraver"`, `"drill"`, and `{ "v_bit": { "included_angle_deg": 60.0 } }`, but an Outside, Inside, Left or Right Profile, a Pocket, and a V-Carve's clearing pass, cut only with `"end_mill"`: they offset by half the diameter, which is wrong for any other bit. A V-Carve, an Inlay and a Photo V-Carve cut with a `v_bit` (a V-Carve and an Inlay also with a tapered ball nose, below), whose `included_angle_deg` (above 0, below 180) sets its depth and its cone height, `diameter_mm / (2 × tan(angle / 2))`. On line, Drill and Engrave allow any cutter. From format version 28 a tool may also be a tapered ball nose, `{ "tapered_ball_nose": { "tip_diameter_mm": 0.762, "taper_angle_deg": 6.7, "flute_length_mm": 19.05 } }`: the ball's diameter (above 0), the taper **per side**, half the included angle as the vendor gives it (above 0, at most 45), and the fluted length (past where the ball meets the taper); its `diameter_mm` is the cutting diameter, wider than the tip. Each of the three may be `null` until you set it; `check` lists it as `tool_value_unset` once an operation uses the tool, and `export` refuses until it is set. A V-Carve and an Inlay take one in place of a V-bit ([V-Carve](v-carve.md), [Inlay](inlay.md), [Tapered ball nose](tapered-ball-nose.md)); a Photo V-Carve and a countersink do not. |
| `diameter_mm` | Cutting diameter. Profile and Pocket offset the path by half of it. Above 50 mm is a warning. |
| `flutes` | Number of flutes. Not used yet. |
| `feed_mm_min` | Feed rate while cutting. **Required.** At most 20 000. |
| `plunge_mm_min` | Feed rate straight down, and onto and off square tabs. **Required.** At most 20 000; above `feed_mm_min` is a warning. |
| `rpm` | Spindle speed. **Required**, except with [manual spindle control](post-processors.md#manual-spindle-control), where it is only shown in the pause message. Above 60 000 is a warning. |
| `step_down_mm` | Depth per pass, used when the operation sets none. **Required** when an enabled operation that uses the tool sets none (a Profile, Pocket or Engrave without its own `step_down_mm`, or a peck Drill without `peck_depth_mm`); `init` leaves it `null`. Corner relief also steps down at this value: with it unset the relief is skipped, with a warning. |
| `step_over_fraction` | Greater than 0 and at most 1, used when the operation sets none. For an end mill, the step-over of a Pocket, or of a V-Carve's clearing pass, as a fraction of the diameter. For a V-bit, the step-over of a V-Carve's or an Inlay's floor rings, as a fraction of the bit's cut width at the flat depth: the ridges it leaves are this times the flat depth high, so 0.1 suits a V-bit better than an end mill's 0.4 ([V-Carve: the V-bit floor](../reference/operations/v-carve.md#the-v-bit-floor)). `init` leaves it `null`. |

DreamCarve has no default feeds. A tool that an enabled operation uses and
that has an unset feed rate, plunge rate or (with automatic spindle control)
spindle speed is an error in `check`, and `export` refuses until it is set.
So is an unset `step_down_mm` when an enabled operation using the tool sets
no `step_down_mm` of its own; it is reported once, at the tool.
A tool no enabled operation uses is a warning instead, and its unset values
are not reported; enable an operation that uses it and they are errors
again. The limits above also apply only to a tool an enabled operation
uses; see [Values that look wrong](../reference/operations/profile.md#values-that-look-wrong).

## `operations`

A list of operations, cut in order. `kind` says which: `"profile"`,
`"pocket"`, `"drill"`, `"bore"` (from format version 18), `"engrave"`,
`"v_carve"` (from format version 20), `"inlay"` (from format version
22), `"photo_v_carve"` (from format version 27), or `"surface_rough"` or
`"surface_finish"` (from format version 33). `init` on a drawing
writes one Profile, and `init` on a picture one Photo V-Carve:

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

From format version 34 the `depth_mm` of a Profile, a Pocket, a Drill
(not a countersink), a Bore or an Engrave is a number (or a length
with its unit, `"12.7 mm"`), `null` while unset, or a depth from the
stock ([Operations in the
app](operations.md#depth-a-number-through-leave-or-to-the-middle)):
`"through"`, `"middle"` (two-sided projects only, and not an Engrave),
or `{ "leave_mm": 0.5 }`, whose value takes a unit too (`{ "leave_mm":
"1/32 in" }`). The words are lower case; any other string is refused at
the field.

From format version 34 every operation may hold `stop_after`, which
ends the program after it, with an optional `note`: `"stop_after": {
"note": "Pin the stock through the four holes" }`. It is absent when
off, and a version 33 file that holds it is refused ([Stop
after](../reference/operations/index.md#stop-after)).

Each field is explained in [Profile operation](profile.md). `side` is
`"outside"`, `"inside"` or `"on_line"`, or, from format version 10,
`"left"` or `"right"`, which cut beside open paths (see
[Left and right](../reference/operations/profile.md#left-and-right)). A Profile's
`tabs` is a **tab request**: tabs to place on every outline it cuts, or
`null` for none. It is cut as the tabs it places, and the first
`dreamcarve tabs` command that saves the project writes them into the
project's [`tabs`](#tabs) list and sets the request to `null`
([Tabs: tab requests](../reference/operations/tabs.md#tab-requests)). `tabs.on_holes` came with
format version 9: `false`
leaves the holes among the operation's outlines without tabs, which is
what `init` writes; a project upgraded from version 8 gets `true`, so its
holes keep their tabs. `tabs.avoid_corners` came with format version 14:
`true`, as `init` writes it, slides each tab off a corner of the bit's
path; a project upgraded from version 13 gets `false`, so its tabs stay
where they were ([Tabs: tabs off corners](../reference/operations/tabs.md#tabs-off-corners)). `init` leaves `depth_mm` as `null`; export refuses until
you set it. It also leaves `step_down_mm` as `null`, so the operation uses
the tool's depth per pass; set it only to override the tool's.

`depth_passes` (from format version 32) says how a Profile, a Pocket
or an Engrave shares its depth among its passes, and a V-Carve or an
Inlay the depth of its clearing passes and an Inlay's cut-out: `"even"`,
as `init` and the app write it, cuts every pass the same depth, no
deeper than the step-down (12 mm at 4.5 mm per pass is three passes of
4 mm); `"full_steps_first"` cuts full step-downs and the remainder last
(4.5, 4.5 and 3 mm). It sits after `step_down_mm`, or after a carve's
`clearing`. See [Profile: depth and passes](../reference/operations/profile.md#depth-and-passes).

`machining_order`, `entry`, `lead` and `corner_relief` came with format
version 8 and are shared with the other kinds; `last_pass`, Profile only,
came with format version 13, and `start`, Profile only, with version 14. This build reads and checks them all, and a
Profile cuts them as set:

| Field | Values |
| --- | --- |
| `machining_order` | `"full_depth_first"` (each shape to full depth before the next) or `"pass_first"` (each pass across every shape before the next, deeper pass). |
| `entry` | How the tool reaches each pass depth: `"plunge"`, `{ "ramp": { "angle_deg": 15.0 } }` (angle greater than 0 and at most 45), or `{ "helix": { "diameter_fraction": 0.8, "angle_deg": 5.0 } }` (fraction greater than 0 and at most 1, same angle range). A helix needs material the cut removes, so it is an error on an On line, Left or Right Profile. `init` writes the 15° ramp; a project upgraded from version 7 keeps `"plunge"`, so it cuts as before. See [Entry](../reference/operations/profile.md#entry). |
| `lead` | `null`, or `{ "radius_mm": 2.0, "sweep_deg": 90.0, "lead_out": true, "overcut_mm": 0.0 }`: an arc tangent to the cut on the way in and, with `lead_out`, out. Radius greater than 0; sweep greater than 0 and at most 180; overcut 0 or more. Profile only; not cut On line, Left or Right. See [Leads](../reference/operations/profile.md#leads). |
| `corner_relief` | `"none"`, `"dogbone"` or `"t_bone"`: a notch in each internal corner a round tool cannot reach. Pocket and Profile. Steps down at the tool's `step_down_mm`, so that must be set. See [Pocket: corner relief](../reference/operations/pocket.md#corner-relief) and [Profile: corner relief](../reference/operations/profile.md#corner-relief). |
| `last_pass` | `null`, or `{ "stock_to_leave_mm": 0.5, "thickness_mm": null, "reverse": false }`: every pass but the last leaves `stock_to_leave_mm` on the wall (more than 0, at most a third of the bit's diameter), and the last pass cuts to size at full depth. `thickness_mm` is `null` for the usual last pass, or how deep the last pass cuts (more than 0, at most `depth_mm`); It may be no thicker than the step-down in effect. `reverse` cuts the last pass the other way round. All three keys are needed. Inside, Outside, Left and Right Profiles; not On line. `init` writes `null`, and a project upgraded from version 12 gets `null`, so it cuts as before. See [Last pass](../reference/operations/profile.md#last-pass). |
| `start` | `"auto"`, `"first_vertex"` or `{ "near": { "x_mm": 0.0, "y_mm": 0.0 } }`: where each closed outline's cut starts, at the point of the bit's path nearest the outline's first vertex as drawn or nearest that project point. Tabs a request lays are measured from there, a lead arrives there or is dropped, and an entry with no room there falls back rather than moving. Open paths ignore it. `init` writes `"auto"`, and a project upgraded from version 13 gets `"auto"`, so it cuts as before. Profile only. See [Start point](../reference/operations/profile.md#start-point). |

A Pocket, Drill, Bore or Engrave has `kind`, `id`, `name`, `enabled`, `targets`,
`tool`, `depth_mm`, `through_cut_allowance_mm` and `safe_z_mm` with the
same meaning, plus its own fields:

| Kind | Own fields |
| --- | --- |
| `"pocket"` | `strategy`: `"offset"` or `{ "raster": { "angle_deg": 45.0 } }` (0 or more, less than 180); `wall_pass`: `"last"`, `"first"` or `"none"`; `step_down_mm` and `step_over_fraction` (`null` for the tool's); `direction`; `stock_to_leave_mm` (0 or more, material left on the walls); `rest_of` (`null`, or the id of an earlier enabled Pocket with the same `targets`, whose leftovers this one clears); `entry`; `corner_relief`; `machining_order`. The tool must be an `"end_mill"`. |
| `"drill"` | `cycle`: `"simple"` or `{ "peck": { "peck_depth_mm": 2.0, "retract": "full" } }`, where `peck_depth_mm` may be `null` for the tool's `step_down_mm` and `retract` is `"full"` or `{ "chip_break": { "gap_mm": 0.5 } }` (greater than 0); `dwell_s` (0 or more; 0 is none); `retract_mm` (0 or more, above the hole top); `allow_tool_wider_than_hole` (`false` skips a circle smaller than the bit, with a warning; `true` drills it at the bit's size; from format version 17, `false` on upgrade). A cutter other than `"drill"` or `"end_mill"` is a warning. From format version 21 `cycle` may also be `{ "countersink": { "diameter_mm": 6.0, "start_depth_mm": 0.0, "start_plane_cleared_externally": false } }`: a V-bit opens a mouth `diameter_mm` wide (above 0, at most the bit's diameter) at each circle, `start_depth_mm` (0 or more) below the stock top, to a depth its angle gives, so `depth_mm` is not used and may be `null`, and `allow_tool_wider_than_hole` has no effect. A start depth above 0 needs an earlier Pocket or V-Carve floor that holds the whole bit at each hole, or `start_plane_cleared_externally`, as a V-Carve's does. A countersink is always written as plain moves, never a canned cycle. See [Drill: holes smaller than the bit](drill.md#holes-smaller-than-the-bit) and [Drill: countersink](drill.md#countersink). |
| `"bore"` | `pitch_mm` (how far the helix goes down a turn; `null` for the tool's `step_down_mm`, and no more than it); `direction`; `stock_to_leave_mm` (0 or more, material left on the wall). The tool must be an `"end_mill"`. From format version 18. See [Bore](bore.md). |
| `"engrave"` | `step_down_mm` (`null` for the tool's); `alternate_direction` (`true` or `false`); `machining_order`. Any cutter; a V-bit deeper than its cone is tall is a warning. |
| `"v_carve"` | No `depth_mm`: the depth follows the shape and the bit's angle. `strategy`: `"medial"` or `{ "offset": { "step_over_mm": 0.5, "direction": "climb" } }` (step-over greater than 0); `clearing`: a list of clearing passes, each `{ "tool": "t2", "strategy": "offset", "direction": "climb", "entry": "plunge" }` with a Pocket's `strategy`, `direction` and `entry`, `[]` for none; `flat_depth_mm` (`null`, or greater than 0, within the bit's cone height); `start_depth_mm` (0 or more); `start_plane_cleared_externally` (`true` or `false`); `step_over_fraction` (`null` for the tool's; greater than 0 and at most 1); `machining_order`. The tool must be a V-bit or a tapered ball nose; each clearing pass's tool an `"end_mill"`. From format version 20. See [V-Carve](v-carve.md). |
| `"inlay"` | An inlay cut with a V-bit or a tapered ball nose, both its boards: the female (the pocket) on the stock and the male (the plug) on its male board. `male_board` (from format version 25, after `tool`): `{ "width_mm": null, "height_mm": null, "thickness_mm": null }`, the board the male is cut from; width and height `null` for the stock's, or greater than 0; `thickness_mm` the male board's own, greater than 0, and until it is set only the female is cut (warning `inlay_male_board_unset`); every Inlay that cuts its male names the same male board. `depth_mm`, the female pocket's depth (greater than 0); `glue_gap_mm`, the gap left under the seated plug (0 or more, below `depth_mm`; the male starts `depth_mm − glue_gap_mm` below the male board's top); `plug_depth_mm`, how far below that the male's surround is cut flat (greater than 0); `margin_mm`, how far beyond the design the male's surround reaches (greater than 0, needed once the male is cut; the female ignores it); `outline_rounding_mm` (from format version 24), `null` or the radius, greater than 0, the male's band is rounded by: its inward curves no tighter, gaps between shapes narrower than about twice it filled (the female ignores it); `boundary` (from format version 26), `[]` or a list of instance ids such as `["i3"]` (after `outline_rounding_mm`): shapes whose closed outlines, united, are the male band's outer edge in place of `margin_mm` and `outline_rounding_mm` (which are then ignored, with a warning, and `margin_mm` is not needed); the design must lie strictly inside them, and they are not targets; empty keeps the margin's band (the female ignores it); `clearing`, as a V-Carve's (on a male, the first pass whose end mill fits the band's flat floor also cuts the band's outer edge upright); `step_over_fraction`; `machining_order`. The first three are always needed; `null` until set. The tool must be a V-bit or a tapered ball nose (from format version 28), and the flank's depth from each board's top, `depth_mm` for the female and `depth_mm − glue_gap_mm + plug_depth_mm` for the male, must fit its cone, or the tapered ball nose's cutting height; with a tapered ball nose both boards round the design for the bit ([Tapered ball nose](tapered-ball-nose.md#inlay-with-it)). A male leaving less than 6 mm of the male board under its surround warns. No start depth. `cut_out` (from format version 23), the male's (the female ignores it): `null`, or `{ "tool", "tabs", "through_cut_allowance_mm" }`, a flat end mill that frees the plug, run last, along the outer edge of the band's flat floor, rounded as the band is, from the floor down through the male board, with tabs as a Profile's tab request (or `null`); the floor must be at least the end mill wide. From format version 22. See [Inlay](inlay.md). |

A Photo V-Carve carves a picture, not shapes, and its depth is its own,
so it has `kind`, `id`, `name`, `enabled`, `tool`,
`through_cut_allowance_mm` and `safe_z_mm` with the same meaning, but no
`targets` and no `depth_mm`:

| Kind | Own fields |
| --- | --- |
| `"photo_v_carve"` | `image`, the id of the bitmap it carves (after `enabled`); `max_depth_mm`, how deep black is carved below the start plane (greater than 0, within the bit's cone height; `null` until set, and never defaulted); `start_depth_mm` (0 or more) and `start_plane_cleared_externally` (`true` or `false`), as a V-Carve's; `line_angle_deg`, the grooves' direction (0 or more, less than 180); `line_spacing_fraction`, their spacing as a fraction of a groove's width at `max_depth_mm` (greater than 0; below 1 warns `photo_lines_overlap`); `strategy`: `"raster"` or `"hatch"`; `invert` (`true` carves white deepest); `sample_mm`, the step along a groove at which the picture is read (greater than 0); `stepover_retract_mm`, the lift above the start plane between grooves (greater than 0). The tool must be a V-bit. From format version 27. See [Photo V-Carve](photo-v-carve.md). |
| `"surface_rough"` | Clears the stock above models in level steps. `targets` are instances of [models](#models). No `depth_mm` and no `through_cut_allowance_mm`: it cuts down to its models and never below the stock bottom. `step_down_mm` and `step_over_fraction` (`null` for the tool's); `clearance`: `"offset"` or `{ "raster": { "angle_deg": 45.0 } }`, as a Pocket's `strategy`; `direction`; `order`: `"by_area"` or `"by_level"`; `leave_radial_mm` and `leave_axial_mm` (0 or more), the skin left on the models' sides and above them for the finish; `entry`, as a Pocket's; `boundary` (below); `rest_of` (from format 34, left out when not set: the id of an earlier enabled Surface Rough with the same `targets` on the same side, whose leftovers this one cuts; [Rest roughing](surface-rough.md#rest-roughing)). |
| `"surface_finish"` | Follows the models' surface with the tool's own shape. `targets`, and no depth, as a Surface Rough. `strategy`: `"parallel"`, `"waterline"` or `"constant_scallop"`; `scallop_height_mm`, the ridge a ball leaves between passes (`null`, or above 0 and below the ball's radius; `surface_scallop_out_of_range` otherwise); `step_over_fraction` and `step_down_mm` (`null` for the tool's); `angle_deg`, the direction of Parallel passes, counter-clockwise from +X; `direction`: `"conventional"`, `"climb"` or `"both_ways"`; `leave_mm` (0 or more); `slope_min_deg` and `slope_max_deg`, each `null` or from 0 (flat) to 90 (vertical), the least no greater than the greatest (`surface_slope_invalid`); `adaptive`, `true` or `false`; `cleanup`: `null` (off) or `{ "walls": true, "floors": true }`, either `false` to leave that pass out; `boundary`. |

A surface operation's `boundary` is where it cuts: `"to_model_edge"`, the
models' outline and a margin for the tool, the margin no lower than the
models' rim (the default in the app); `"around_model"`, the same margin
cut down to the models' bottom; `"whole_stock"`; or `{ "shapes":
{ "within": ["i3"], "keep_out": [] } }`, inside the closed shapes of
`within` and out of those of `keep_out` (`boundary_shape_open` for a
shape with an open path). Enabled, a surface operation must name a model
(`surface_no_targets`), every target must be a model's instance
(`surface_target_not_model`), and its `leave_axial_mm` or `leave_mm` may
not be more than a target is tall (`surface_leave_exceeds_model`).

Both are cut and exported on every post-processor, held by the safety
pass to rule 17 ([Safety](safety.md)). A Surface Finish whose
`direction` is `"both_ways"` with a strategy other than `"parallel"`,
or whose `cleanup` asks for a pass its tool cannot cut (walls take an
end mill or a ball nose, floors an end mill), is refused when the
operation is generated. See [Surface Rough](surface-rough.md) and [Surface
Finish](surface-finish.md).

Each kind has a chapter of its own: [Pocket](pocket.md), [Drill](drill.md),
[Bore](bore.md), [Engrave](engrave.md), [V-Carve](v-carve.md),
[Inlay](inlay.md) and [Photo V-Carve](photo-v-carve.md).

## `tabs`

The project's placed tabs: short stretches of material left uncut on a
part's outline to hold it in the stock. `init` writes an empty list, `[]`; `dreamcarve
tabs place` fills it. Each tab names one outline of one instance and a
point, and every enabled Profile that cuts that outline rises over it:

```json
"tabs": [
  {
    "id": "tab1",
    "instance": "i1",
    "profile": 0,
    "x_mm": 84.0648714595208,
    "y_mm": 15.935129303418655,
    "width_mm": 8.0,
    "height_mm": 3.0,
    "shape": "rect",
    "holds_slug": false
  }
]
```

| Field | Meaning |
| --- | --- |
| `id` | The tab's id, used by `tabs clear --tab`. Two tabs may not share one. |
| `instance` | The id of the instance whose outline holds the tab. It must exist. |
| `profile` | Which of that instance's definition's `profiles`, counted from 0. It must exist. |
| `x_mm`, `y_mm` | The tab's point, in the definition's coordinates, before the instance's `transform`: the tab moves with the instance. A Profile centers the tab at the point of its tool path nearest this point. |
| `width_mm` | Length of the tab along the outline. More than 0. |
| `height_mm` | Height of the tab top above the stock bottom. More than 0. |
| `shape` | `"rect"` (square shoulders) or `"smooth"` (a triangle). |
| `holds_slug` | Whether the tab is meant to hold the slug of the hole it is on: `true`, `false` or `null`. It changes no cut, only the `tab_on_hole` warning. `tabs place --on-holes`, and a tab request with `on_holes`, write `true` for each tab they put on a hole, and `check` and `export` then do not warn for it; every other tab they place gets `false`, and a `false` tab on a hole warns on every `check` and `export`. `null` is what a project upgraded from version 14 gets: such a tab warns as it did before, unless it lies on the bit's path round the hole of the Profile that cuts it, where only placing with `on_holes` put one. Set it to `true` by hand to keep a hole's slug without the warning. See [Tabs: parts with holes](../reference/operations/tabs.md#parts-with-holes). |

[Tabs](tabs.md) explains placing, listing and removing them.

## Two sides

A project cut from both faces of one stock holds four things more.
Each is left out of the file when it says nothing, so a project with
one side has none of them and is the file it was before they existed.

[Two-sided machining](two-sided.md) says what each of them does; this
section says how the file holds them. `export` writes one set of
programs a side ([Programs by side](post-processors.md#programs-by-side)).

**The stock's `sides`**, after its `thickness_mm`:

```json
"stock": {
  "width_mm": 60.0,
  "height_mm": 60.0,
  "thickness_mm": 26.0,
  "sides": {
    "two": {
      "flip": "left_to_right"
    }
  }
}
```

`flip` is how the stock is turned over between the sides:
`"left_to_right"`, about its center line that runs front to back, or
`"front_to_back"`, about the one that runs left to right. A stock with
one side has no `sides`; `"sides": "one"` is read, and saved as nothing.
Two sides need the stock's `thickness_mm` (`two_sided_needs_thickness`),
and in a two-sided project a model must lie within the thickness: a top
above the stock top or a bottom below the stock bottom is an error
there (`model_outside_stock`), where with one side it is a warning.

**An operation's `twin`**, after its `face`: the id of its
[twin](two-sided.md#twins) on the other side, `"twin": "op7"`, on each
of the two; absent when it has none. Twins are two operations of one
kind on opposite sides that each name the other, and their shared
settings are equal; a file that breaks any of it is read, and gets
`twin_broken`, `twin_kind_refused` or `twin_differs` (from format version
34).

**An operation's `face`**, after its `enabled`: `"bottom"` for an
operation cut once the stock is turned over. An operation of the top
side has no `face`. A Photo V-Carve is cut from the top side only
(`photo_on_bottom_side`). A placed tab has a `face` too, after its
`holds_slug`, when the Profiles it is for are on the bottom side.

```json
{
  "kind": "surface_finish",
  "id": "o5",
  "name": "Finish the bottom",
  "enabled": true,
  "face": "bottom",
```

**A surface operation's `past_edge_mm`**, after its `boundary`: how far
below the models' edge line, the line where a model is widest, the
operation cuts round them. Left out when 0, where the two sides meet at
that line; more overlaps them; less than 0 stops short and leaves a
band. It is read with the boundary `"to_model_edge"` alone
(`past_edge_needs_model_edge`), and goes no further than the tool's
`flute_length_mm` where it has one, or the stock's thickness, nor
further back than the thickness (`past_edge_out_of_range`).

**`model_tabs`**, after `tabs`: the tabs on models. A model's tab is a
bridge of stock from the model to the stock standing round it, which
the surface operations of both sides leave, so it has no `face`.

```json
"model_tabs": [
  {
    "id": "tab1",
    "instance": "i1",
    "profile": 0,
    "x_mm": 5.0,
    "y_mm": 5.0,
    "width_mm": 6.0,
    "thickness_mm": 6.0
  }
]
```

| Field | Meaning |
| --- | --- |
| `id` | The tab's id. No two tabs share one, of `tabs` and `model_tabs` together. |
| `instance` | The id of an instance of a model, or of a drawn shape (`model_tab_not_on_model` for one that does not exist). |
| `profile` | Which of that instance's definition's `profiles`, counted from 0. It must exist. |
| `x_mm`, `y_mm` | The tab's point, in the definition's coordinates, as a placed tab's: the tab stands at the point of the outline nearest it, and moves with the instance. |
| `width_mm` | The tab's width along the outline. More than 0 (`model_tab_size`). |
| `thickness_mm` | How thick the bridge is, half above the edge line and half below (a drawn shape's: the middle of the stock's thickness). More than 0 and at most the stock's thickness. |
| `shape` | A drawn shape's tab only, as a placed tab's: `"smooth"`, or absent for `"rect"`. |

A tab on a drawn shape is one of these in a two-sided project, never a
`tabs` entry: one in `tabs` that a file written before 2026-12-13
holds is read as one, as thick as its `height_mm` was, and the load
says so ([Tabs settings: two sides](../reference/operations/tabs.md#two-sides)).

A surface operation of either side leaves each tab of its models
standing as a straight bar: `width_mm` wide, square to the line between
the two ends of its stretch of the outline, from the model outward
across the whole cut, and `thickness_mm` thick about the edge line
where it stands, whatever the operation's boundary. The cutter rides
over it at its top and comes no nearer its sides than its own radius,
so the tab is left a little wider than asked, never narrower. A surface
operation is not cut, with an error that names the tab, when one of its
models' tabs is as wide as its whole outline, or stands where the model
has no edge line (a heightmap has none).

A project with one side may hold none of these: an operation or a tab
on the bottom side, a model tab, or a `past_edge_mm` other than 0 is an
error there (`bottom_side_in_one_sided`), which names the first it
finds.

## `bitmaps`

The pictures a project holds (from format version 27), each placed on
the stock, for a [Photo V-Carve](photo-v-carve.md) to carve. `init` on a
picture writes one, and `dreamcarve image add` adds one
([Images](images.md)); a project made from a drawing has `[]`. The
picture's pixels are in the file, so the project stays one file:

```json
"bitmaps": [
  {
    "id": "b1",
    "name": "gradient",
    "width_px": 64,
    "height_px": 32,
    "x_mm": 10.0,
    "y_mm": 10.0,
    "width_mm": 100.0,
    "height_mm": 50.0,
    "visible": true,
    "locked": false,
    "opacity_fraction": 1.0,
    "png_base64": "iVBORw0KGgo…"
  }
]
```

| Field | Meaning |
| --- | --- |
| `id` | `"b1"`, `"b2"`, …, unique among the bitmaps (`duplicate_bitmap_id`). A Photo V-Carve's `image` names it (`photo_unknown_bitmap` when none has it). |
| `name` | Your name for it. `init` and `image add` use the file's name. |
| `width_px`, `height_px` | Its size in pixels: at least 1 (`bitmap_empty`) and at most 8192 (`bitmap_too_large`), and the PNG's own size (`bitmap_pixels_mismatch`). |
| `x_mm`, `y_mm` | Its bottom-left corner on the stock, in project millimeters. Its top row of pixels is at `y_mm + height_mm`, the highest Y. |
| `width_mm`, `height_mm` | Its size on the stock: greater than 0 (`bitmap_footprint_positive`), and in the picture's proportions, `width_mm / height_mm` equal to `width_px / height_px` (`bitmap_footprint_aspect`, which gives the size that fits). Like every coordinate, within 6000 mm. |
| `visible`, `locked` | For the GUI: whether it is drawn, and whether it can be moved. Neither changes a cut. |
| `opacity_fraction` | How strongly the app shows the picture, from 0.1 to 1 (from format version 29): fade a picture to draw over it. It changes nothing that is carved. |
| `png_base64` | The picture: an 8-bit grayscale PNG (`bitmap_not_grayscale_8` otherwise), base64-encoded with padding, written on one line however long. Only its header is read when the project is opened; its pixels when a Photo V-Carve needs them. Text that is not base64, or not a PNG, is `bitmap_unreadable`. Do not edit it: add the picture again with `image add`. |

`init` and `image add` store any picture as 8-bit grayscale ([Images: how
a picture is read](images.md#how-a-picture-is-read)), so a bitmap they
wrote passes every check; the codes above come from a hand edit, or a
file damaged in transit.

## `models`

The models a project holds (from format version 33): meshes and
heightmaps, each stored in the file, so a project opens and cuts on a
computer that has never seen the file a model came from. A model is
placed like a shape, by an instance of the definition whose `model`
names it; the instance's `transform` places and scales it in plan, and
its `z_top_mm` and `z_bottom_mm` in height.

```json
"models": [
  {
    "id": "m1",
    "name": "Block",
    "source": {
      "path": "models/block.stl",
      "bytes": 684,
      "fnv1a_64": "0123456789abcdef",
      "body": 0,
      "follow": false
    },
    "shape": {
      "kind": "mesh",
      "units": "mm",
      "up": "z",
      "flipped": false,
      "turn_x_deg": 0.0,
      "turn_y_deg": 0.0,
      "data": {
        "vertices_base64": "AAAAAAAAAAAAAAAAAACgQQAA…",
        "triangles_base64": "AAAAAAIAAAABAAAAAAAA…"
      }
    }
  },
  {
    "id": "m2",
    "name": "Terrain",
    "source": null,
    "shape": {
      "kind": "heightmap",
      "width_mm": 20.0,
      "height_mm": 20.0,
      "white_is_high": true,
      "gamma": 1.0,
      "smoothing_px": 0.0,
      "value_range": null,
      "picture": {
        "png_base64": "iVBORw0KGgo…"
      }
    }
  }
]
```

| Field | Meaning |
| --- | --- |
| `id` | `"m1"`, `"m2"`, …, unique among the models (`duplicate_model_id`). A definition's `model` names it. |
| `name` | Your name for it. |
| `source` | Where the model came from, or `null`: the file's `path` (relative to the project file, with `/`, when the file is beside or below it; absolute otherwise), its length in `bytes`, the FNV-1a hash of its contents as 16 hex digits (`fnv1a_64`), which `body` of the file the model is, and `follow`, whether the model is updated without asking when the file changes. Nothing that is cut reads it. A `path` on a network (`\\host\…`, `//host/…`), a device path, or a relative one that leaves the project's folder is never opened unless you name the file: the warning `model_source_not_followed`. |
| `shape` | What the model is: `kind` is `"mesh"`, `"heightmap"` or `"contour"` (from format 34), with the fields below. |

A mesh's fields:

| Field | Meaning |
| --- | --- |
| `units` | `"mm"` or `"inch"`: what the stored numbers are. Inches are multiplied by 25.4. |
| `up` | Which of the file's axes points out of the stock: `"z"`, `"y"` or `"x"`. |
| `flipped` | `true` turns the model upside down. |
| `turn_x_deg`, `turn_y_deg` | A turn about X and then about Y, in degrees, through the middle of the model's box. A positive turn about X carries +Y towards +Z, and one about Y carries +Z towards +X. |
| `data` | The file's own vertices and triangles: `vertices_base64` holds three little-endian 32-bit floats a vertex, and `triangles_base64` three little-endian 32-bit unsigned integers a triangle, each an index into the vertices; both base64-encoded with padding, each on one line however long. At most 2,000,000 triangles. Buffers that do not decode, an index past the vertices or a number that is not finite is the error `model_unreadable`. |

The units, Up, the flip and the turns are applied whenever the model is
read, in that order, and the model is then rested with its lowest point
at height 0; the stored numbers are never rewritten.

A heightmap's fields:

| Field | Meaning |
| --- | --- |
| `width_mm`, `height_mm` | The picture's size in millimeters, each above 0. Its top row of pixels is at the highest Y. |
| `white_is_high` | `true`: white is the model's top and black its bottom. `false`: the reverse. The instance's `z_top_mm` and `z_bottom_mm` say where top and bottom are. |
| `gamma` | The curve: a pixel's brightness, from 0 to 1, raised to this power. From 0.1 to 10 (`heightmap_gamma_range` otherwise); `1.0` is linear. |
| `smoothing_px` | The radius, in pixels, the picture is smoothed by before it is read (the standard deviation of a Gaussian), from 0 to 50 (`heightmap_smoothing_range` otherwise). `0.0` is none. |
| `value_range` | `null`, or `[lowest, highest]`: the values black and white stood for in a source of measured heights. For you to read; it changes no height. |
| `picture` | `png_base64`: an 8- or 16-bit grayscale PNG (`heightmap_not_grayscale` otherwise), base64-encoded with padding, on one line. At most 8192 pixels a side (`model_unreadable`). Smoothing and the curve are applied when it is read; the stored picture is never changed. |

A contour heightmap's fields (format 34; [Models](models.md#contour-heightmaps)):

| Field | Meaning |
| --- | --- |
| `width_mm`, `height_mm` | The drawing's page as placed, in millimeters, each above 0. |
| `group_by` | `"color"`, `"layer"`, `"path"` or `"file"`: how the drawing's paths are told apart into regions (`"colour"` reads as `"color"`). |
| `inverted` | `true`: each region painted over another stands deeper (*Regions go down*). |
| `margin_mm` | The Band margin, 0 or more. |
| `rest` | `"bottom"`, `"top"`, or `null`, which follows `inverted`: the bottom going up, the Top going down. |
| `custom` | `true`: each row's `place` is its height; `false`: the levels are spaced evenly. |
| `rows` | The regions in stacking order, bottom first: each a `key` (the color, group, path id or file name), `include`, and `place`, its custom height from 0 at the Top to 1 at the bottom, kept while it is left out. |
| `rest_place` | The Rest's place under custom heights, as a row's. |
| `more_sources` | The files after the first, for a model of one file a layer, each as `source`. |
| `drawing` | The paths as read, in paint order, each with its file, id, fill color, group and fill rule, and its closed loops in millimeters. Never rewritten by an edit. |

The instance's `z_top_mm` and `z_bottom_mm` are its Top and Depth, as a
heightmap's are. A level they put above the stock top or below its
bottom is the error `contour_depth_out_of_stock`.

## `groups`

The groups of the Shapes list, made in the app (from format version 29);
`[]` in a project made by `init`
([Groups and construction geometry](groups-and-construction.md#groups)):

```json
"groups": [
  { "id": "g1", "name": "Holes", "together": true }
]
```

| Field | Meaning |
| --- | --- |
| `id` | `"g1"`, `"g2"`, …, unique among the groups (`duplicate_group_id`). An instance's `group` names it (`dangling_group` when none has it). |
| `name` | Your name for it. |
| `together` | The group's **Select Together**: `true` when a click on one of its shapes on the Viewport selects them all, as for every group the app makes until that is turned off; `false` for a group that only files its shapes in the list. |

A group holds no list of its own: its shapes are the instances whose
`group` names it, in the order of `instances`. Groups do not nest, and
nothing that is cut reads them.

## `post_processor`

Which bundled post-processor the project uses, and your settings for it:

```json
"post_processor": {
  "id": "grblhal",
  "definition_version": 4,
  "file_extension": "nc",
  "spindle_control": "automatic",
  "spindle_on_dwell_s": 3.0,
  "tool_change_mode": "separate_programs",
  "decimal_places": {
    "mm": 3,
    "inch": 4
  },
  "use_canned_cycles": false,
  "first_tool": "set_current",
  "tool_numbers": "in_cut_order",
  "max_tool_number": null
}
```

The definition itself, the controller's dialect, is built into DreamCarve,
one unchanging file per version. To switch to another post-processor, or to
the latest version of this one, run `dreamcarve export <dcv> --post <id>`
rather than editing `id` or `definition_version`. Each field is explained in
[Post-processors](post-processors.md#settings).

## Versions

`version` is the format version. When this build of DreamCarve opens an
older file, it upgrades it in memory; the file on disk changes only when
DreamCarve saves it (`export --post`, `tools add`, or a `tabs` command
that changes the project). A file from a newer DreamCarve is refused.

| Version | Change |
| --- | --- |
| 0 | Before the first release. |
| 1 | Adds `flatten_tolerance_mm`, set to 0.01 on upgrade. |
| 2 | Adds `post_processor.feed_speed.spindle_control`, set to `"automatic"` on upgrade. |
| 3 | Writes `origin.xy` and each tool's `cutter` as a plain string (`"bottom_left"`, `"end_mill"`), or as a one-key object when the choice carries values (`{ "custom": { "x_mm": 20.0, "y_mm": 5.0 } }`). Older files tagged them with `kind`, as in `{ "kind": "bottom_left" }`; the upgrade rewrites them. |
| 4 | Lets `stock.thickness_mm` and each operation's `depth_mm` be `null` (not set), which is how `init` writes them. The upgrade keeps the values an older file holds. |
| 5 | Adds `post_processor.tool_change.mode`, set to `"separate_programs"` on upgrade: a project with more than one tool exports one program per tool run. Set `"m6"` (grblHAL only) for the one program with `M6` that older versions wrote. See [Post-processors](post-processors.md#projects-with-more-than-one-tool). |
| 6 | Lets each instance's `z_top_mm` and `z_bottom_mm` be `null` (not set), which is how `init` writes them. The upgrade keeps the values an older file holds, so a file `init` wrote before keeps its placeholder `z_top_mm` of 12.0 until you change it. Phase 1 ignores both. |
| 7 | `post_processor` names a bundled post-processor and its version, and holds only your five settings, instead of a full copy of the definition. The upgrade keeps your settings, and works only when the rest of the copy is exactly version 1 of the bundled definition; otherwise the file is not loaded, and the message lists each difference and the block to paste instead. See [Post-processors](post-processors.md#files-from-before-version-7). |
| 8 | Phase 2. Adds `arc_fit_tolerance_mm` (set to 0.01 on upgrade), each tool's `number` (`null`), each Profile's `machining_order` (`"full_depth_first"`), `entry` (`"plunge"`), `lead` (`null`) and `corner_relief` (`"none"`), and `post_processor.use_canned_cycles` (`false`): the values that make an upgraded project cut exactly as before. Adds the `"pocket"`, `"drill"` and `"engrave"` operation kinds. |
| 9 | Adds `on_holes` to each Profile's `tabs`, set to `true` on upgrade (#109). A Profile now cuts its holes without tabs unless `on_holes` is `true`; before, every outline it cut had tabs, so the upgrade keeps them. See [Tabs: parts with holes](../reference/operations/tabs.md#parts-with-holes). |
| 10 | Adds the `"left"` and `"right"` values of a Profile's `side` (#207), which cut beside open paths. An older file holds neither, so the upgrade changes nothing else; an older DreamCarve refuses a version 10 file rather than misread a side it does not know. See [Left and right](../reference/operations/profile.md#left-and-right). |
| 11 | Adds `tabs`, the project's placed tabs, empty on upgrade (#105). A Profile's `tabs` setting stays as a tab request: it is cut as before, and the next `dreamcarve tabs` command that saves the project places it. See [Tabs](tabs.md). |
| 12 | Adds `heights` after `origin`, with `clearance_mm`, `tool_change_machine_z_mm` and `park` all `null` on upgrade (#283), so the project exports as before. See [`heights`](#heights). |
| 13 | Adds each Profile's `last_pass`, `null` on upgrade (#284), so every pass cuts on the part's path as before. See [Last pass](../reference/operations/profile.md#last-pass). |
| 14 | Adds `avoid_corners` to each Profile's tab request, `false` on upgrade, and each Profile's `start`, `"auto"` on upgrade (#285), so the tabs are laid and each cut starts where it did. See [Tabs: tabs off corners](../reference/operations/tabs.md#tabs-off-corners) and [Profile: start point](../reference/operations/profile.md#start-point). |
| 15 | Adds `holds_slug` to each placed tab, `null` on upgrade (#302): whether a tab on a hole is meant to hold its slug. A version 14 file did not record it, so `null` keeps the warnings it gave, and the program does not change. See [`tabs`](#tabs). |
| 16 | Adds each tool's `vendor` and `product_id` after its `name`, `null` on upgrade: who makes the tool and the maker's part number, which Fusion import fills in. No program uses them, so the project exports as before. See [`tools`](#tools). |
| 17 | Adds `allow_tool_wider_than_hole` to each Drill, `false` on upgrade. A Drill now skips a circle smaller than its bit, with the warning `drill_hole_too_small`, where an older build drilled it at the bit's size: an upgraded project with such holes gives a different program. Set it to `true` to drill them as before. See [Drill: holes smaller than the bit](drill.md#holes-smaller-than-the-bit). |
| 18 | Adds the `"bore"` operation kind, which cuts circles bigger than the bit to size. An older file holds none, so the upgrade changes nothing else; an older DreamCarve refuses a version 18 file rather than misread a kind it does not know. See [Bore](bore.md). |
| 19 | Renames `allowance_mm` to `stock_to_leave_mm` in each Pocket, each Bore and each Profile's `last_pass` (#394): the material they leave on the wall is their stock to leave, and `through_cut_allowance_mm` is the only allowance. The upgrade keeps each value, so the project exports as before; saving writes the new name. |
| 20 | Adds the `"v_carve"` operation kind, with its `clearing` passes, flat depth and start depth ([V-Carve](v-carve.md)). An older file holds none, so the upgrade changes nothing else; an older DreamCarve refuses a version 20 file rather than misread a kind it does not know. This build also refuses a `flatten_tolerance_mm` above 0.1 mm, in a file of any version. |
| 21 | Adds the `"countersink"` Drill cycle, `{ "countersink": { "diameter_mm": …, "start_depth_mm": …, "start_plane_cleared_externally": … } }`, which opens a mouth with a V-bit at each circle. An older file holds none, so the upgrade changes nothing else; an older DreamCarve refuses a version 21 file rather than misread a cycle it does not know. |
| 22 | Adds the `"inlay"` operation kind, then one side of a V-bit inlay, with its `side`, `depth_mm`, `glue_gap_mm`, `plug_depth_mm` and `margin_mm`. An older file holds none, so the upgrade changes nothing else; an older DreamCarve refuses a version 22 file rather than misread a kind it does not know ([Inlay](inlay.md)). |
| 23 | Adds each Inlay's `cut_out`, after its `safe_z_mm`, `null` on upgrade: the male's end-mill pass that frees the plug from its board, with its `tool`, `tabs` and `through_cut_allowance_mm`. With `null` the plug is sawn free as before, so the project exports as before ([Inlay: cutting the plug free](../reference/operations/inlay.md#cutting-the-plug-free)). |
| 24 | Adds each Inlay's `outline_rounding_mm`, after its `margin_mm`, `null` on upgrade: the radius the male's band is rounded by. In the same release the male's band changed: when a clearing pass fits the band's flat floor, its end mill cuts the band's outer edge upright and the cut-out runs along the wider floor's outer edge, where an older build cut a V wall there. An upgraded male with such a pass gives a different program, the same as the project written at version 24 ([Inlay: the band's outer edge](../reference/operations/inlay.md#the-bands-outer-edge)). |
| 25 | One Inlay cuts both boards (#498): each Inlay's `side` is replaced, in its place, by `male_board`. A `"female"` Inlay gets `{ "width_mm": null, "height_mm": null, "thickness_mm": null }`, so it exports the female programs it did, warning `inlay_male_board_unset`. A `"male"` Inlay gets its stock's width, height and thickness, so it exports the male programs it did, byte for byte; and it now also cuts the female on the stock, which `check` and `export` print as a `note:`. In a project with an Inlay every program is now named after its board, `<stem>-female-<k>-T<n>` and `<stem>-male-<k>-T<n>` ([Inlay: projects from before format 25](../reference/operations/inlay.md#projects-from-before-format-25)). |
| 26 | Adds each Inlay's `boundary`, after its `outline_rounding_mm`, `[]` on upgrade (#449): the shapes that draw the male band's outer edge. Empty, the band is `margin_mm` and `outline_rounding_mm` as before, so a version 25 file exports the same programs, byte for byte. A male that lists one is cut inside it, mirrored with the design ([Inlay: the boundary](inlay.md#the-boundary)). |
| 27 | Adds `bitmaps`, after `instances`, `[]` on upgrade (#644): the pictures a project holds, and with them the `"photo_v_carve"` operation kind that carves one ([Images](images.md), [Photo V-Carve](photo-v-carve.md)). A version 26 file holds neither, so it exports the same programs, byte for byte; an older DreamCarve refuses a version 27 file rather than misread a kind it does not know. A version 26 file that already holds `bitmaps` or a `"photo_v_carve"` is refused. |
| 28 | Adds the `"tapered_ball_nose"` cutter (#677), with its `tip_diameter_mm`, `taper_angle_deg` (per side) and `flute_length_mm`. A version 27 file holds none, so the upgrade changes only the version and the file exports the same programs, byte for byte; an older DreamCarve refuses a version 28 file rather than misread a cutter it does not know. A version 27 file that already holds one is refused. |
| 29 | Adds what drawing in the app saves: each definition's `shape`, after its `name`, `null` on upgrade (a plain outline, which every older shape is); each instance's `construction` (`false`) and `group` (`null`), after its `locked`; `groups`, after `tabs`, `[]`; and each bitmap's `opacity_fraction`, after its `locked`, `1.0`. Nothing that is cut reads any of them, so a version 28 file exports the same programs, byte for byte; an older DreamCarve refuses a version 29 file rather than drop a shape's sizes. |
| 30 | Adds where an Engrave's bit enters and leaves each path: `enter_fraction` and `leave_fraction`, after its `alternate_direction`, both `null` on upgrade, an end of the path as every older Engrave was cut ([Engrave](../reference/operations/engrave.md#where-the-bit-enters-and-leaves)). A project with no Engrave gains only the version. |
| 31 | Replaces an Engrave's `enter_fraction` and `leave_fraction` with `enter` and `leave`, in their place, which also take a distance from either end of the path or a point near which ([Engrave](../reference/operations/engrave.md#where-the-bit-enters-and-leaves)). On upgrade `null` becomes `"auto"` and a number `f` becomes `{ "fraction": { "length_fraction": f } }`, so a version 30 file exports the same programs, byte for byte; an older DreamCarve refuses a version 31 file rather than drop where an Engrave enters. A version 30 file that already holds `enter` or `leave` is refused. |
| 32 | Adds `post_processor.first_tool`, `tool_numbers` and `max_tool_number`, last in the block, set to `"set_current"`, `"as_numbered"` and `null` on upgrade: a program that changes tools starts with `M61 Q<n>` and writes each tool's own number, with no limit, as every older one did, so a version 31 file exports the same programs, byte for byte. `"tool_change"` starts it with a `T<n> M6` stop instead ([The first tool](post-processors.md#the-first-tool)); a new project numbers its tools in cut order, `"in_cut_order"` ([Tool numbers](post-processors.md#tool-numbers)). A version 31 file that already holds any of them is refused. It also adds `depth_passes` to every Profile, Pocket and Engrave, after `step_down_mm`, and to every V-Carve and Inlay, after `clearing`, set to `"full_steps_first"` on upgrade: full step-downs and the remainder last, as every older operation cut, so the programs stay the same; a new operation's is `"even"`. A version 31 file whose operation already holds it is refused. |
| 33 | Adds `models`, after `bitmaps`, `[]` on upgrade: the meshes and heightmaps a project holds ([`models`](#models)), and with them a definition's `model` and the `"surface_rough"` and `"surface_finish"` operation kinds. An older file holds none of them, so the upgrade adds the empty list and changes nothing else; an older DreamCarve refuses a version 33 file as newer. Version 33 also holds the fields of a two-sided project ([Two sides](#two-sides)), each left out when it says nothing, so a project with one side saves the same file with or without them. |
| 34 | Lets an operation's `depth_mm` be `"through"`, `"middle"` or `{ "leave_mm": n }` besides a number ([Operations in the app](operations.md)), adds an operation's `twin` on the other side of a two-sided project ([Two-sided machining](two-sided.md)), and adds the `"contour"` model kind, a contour heightmap made from an SVG's filled regions ([`models`](#models)). An older file holds none of them, so the upgrade changes nothing but the version; a version 33 file that already holds any of them is refused, and an older DreamCarve refuses a version 34 file as newer. |

## What `check` reports

Errors stop export. Warnings do not.

| Errors | Warnings |
| --- | --- |
| Two tools, instances, operations or tabs with the same id | An operation is disabled |
| An id that refers to nothing, or a tab on an outline its instance does not have | An open path that no enabled Engrave or On line, Left or Right Profile targets |
| A value you must set that is `null`: the stock's `thickness_mm`, an operation's `depth_mm` (not a countersink's, which is derived), and for a tool an enabled operation uses, its `feed_mm_min` and `plunge_mm_min`, and its `rpm` unless spindle control is manual | A tool no enabled operation uses (its unset values are not reported) |
| A size, depth, rate, safe Z, or tab size that is 0 or less where it must be more | |
| A value that is not a number | Any [toolpath warning](warnings.md#toolpath-generation): a shape the tool does not fit, an entry or lead that does not fit, a duplicate shape, tabs that overlap or do nothing, a tab on a hole or one no enabled Profile cuts round |
| A coordinate, transform number or stock side beyond 6000 mm (see [Coordinates](#coordinates)) | |
| `post_processor.tool_change_mode` is `"m6"` but the post-processor has no `M6` (every one but grblHAL) | |
| `post_processor.first_tool` is `"tool_change"` but the post-processor has no `M6` (`first_tool_needs_m6`; every one but grblHAL) | |
| With `tool_numbers: "as_numbered"` in one program with `M6`, a used tool whose number is above `max_tool_number` (`tool_number_above_max`); a `max_tool_number` of 0 | |
| A cut deeper than the stock plus its through-cut allowance | |
| Shapes that cross each other, or a shape that crosses itself | |
| A Profile whose tool does not fit between two lines of one shape, Inside or On line, or that would remove a whole part narrower than the bit On line ([Bands narrower than the bit](../reference/operations/profile.md#bands-narrower-than-the-bit)) | |
| A Left or Right Profile whose cut would cross another of its lines or reach the part side of one, or one whose path ends in a segment too short for the bit, or for the bit plus the last pass stock to leave, on the inside of the turn before it ([Left and right](../reference/operations/profile.md#left-and-right)) | |
| A post-processor `file_extension` that is not 1 to 8 letters or digits, or is `dcv` | |
| A feed or plunge rate above 20 000 mm/min | A step-down deeper than the tool's diameter |
| An Outside, Inside, Left or Right Profile, or a Pocket, whose tool is not an `"end_mill"` | A plunge rate above the feed rate |
| An enabled operation with no `targets` | A spindle speed above 60 000 RPM |
| Two tools used by enabled operations with the same number, set or by position; a tool `number` of 0 | A tool diameter above 50 mm; a stepover that leaves less than 0.02 mm between passes (`step_over_too_fine`, under [Warnings: project values](warnings.md#project-values)) |
| A Pocket's `rest_of` that is not an earlier enabled Pocket with the same `targets`, or a Surface Rough's that is not an earlier enabled Surface Rough with the same `targets` on the same side | A Drill whose cutter is not `"drill"` or `"end_mill"` |
| A `step_over_fraction`, lead, entry, raster angle, dwell, retract, peck or chip-break value outside its range (see [`operations`](#operations)) | `corner_relief` on a tool with no `step_down_mm` (the relief is skipped) |
| A helix `entry` on an On line, Left or Right Profile | An Engrave with a V-bit deeper than the bit's cone |
| A `last_pass` on an On line Profile; a `last_pass.thickness_mm` that is 0 or less, deeper than `depth_mm` or (for an enabled Profile) thicker than its step-down; a `last_pass.stock_to_leave_mm` that is 0 or less or more than a third of the tool's diameter | |
| A Profile with a `last_pass` whose earlier passes cannot follow the drawing: a band, neck, slot, notch or hole that fits the bit but not the bit plus the stock to leave on both sides, a tip so narrow that the last pass would take off more than a third of the bit, or a stock pass that would come within the bit's radius of another part or run inside it; on a Left or Right Profile, a stock pass that would come within the bit's radius plus the stock to leave of another line or the strip it keeps ([Last pass](../reference/operations/profile.md#last-pass)) | |
| `post_processor.use_canned_cycles` is `true` but the post-processor has no drilling cycles (grblHAL, GRBL, UCCNC and generic) | |
| A `flatten_tolerance_mm` above 0.1 | A V-Carve's clearing pass with an end mill wider than the pass before it (`clearing_not_descending`) |
| A V-Carve whose tool is not a V-bit, or a V-bit angle not above 0 and below 180 | An earlier Pocket, or an earlier V-Carve's flat floor, containing a V-Carve's targets, a countersink's whole bit at each hole, or a Photo V-Carve's picture, at a depth other than its start depth (`start_depth_mismatch`) |
| A V-Carve whose flat depth, or a countersink whose derived depth, plus a start depth no earlier Pocket or V-Carve floor clears, is deeper than the bit's cone height (`v_bit_cone_exceeded`) | A countersink with `allow_tool_wider_than_hole` `true`, which has no effect (`countersink_ignores_tool_width`) |
| A countersink whose tool is not a V-bit (`countersink_needs_v_bit`), whose `diameter_mm` is not above 0 (`countersink_diameter_positive`), or whose `diameter_mm` is wider than its V-bit (`countersink_mouth_exceeds_tool`) | |
| A V-Carve with clearing passes and no flat depth, or a pass whose tool is not an `"end_mill"` or does not exist | |
| A `start_depth_mm` below 0, or above 0 with no enabled earlier Pocket or V-Carve flat floor containing the targets (for a countersink, its whole bit at each hole; for a Photo V-Carve, its picture's footprint) and `start_plane_cleared_externally` `false` (`start_depth_uncleared`) | |
| A Photo V-Carve whose tool is not a V-bit, whose `max_depth_mm` is unset or, plus a start depth no floor clears, deeper than the bit's cone height, whose `image` names no bitmap (`photo_unknown_bitmap`), or whose `line_angle_deg`, `line_spacing_fraction`, `sample_mm` or `stepover_retract_mm` is out of its range (`photo_line_angle_range`, `photo_line_spacing_positive`, `photo_sample_positive`, `photo_retract_positive`) | A Photo V-Carve whose `line_spacing_fraction` is below 1 (`photo_lines_overlap`) |
| A bitmap with an id used twice, a size in pixels of 0 or above 8192, a footprint not above 0 or not in the picture's proportions, an `opacity_fraction` outside 0.1 to 1, or a `png_base64` that is not an 8-bit grayscale PNG of its `width_px` by `height_px` (see [`bitmaps`](#bitmaps)) | |
| An enabled operation that targets construction geometry, or an Inlay whose `boundary` lists it (`construction_targeted`) | |
| A `shape` with a size that cannot be: not above 0, a corner past half the shorter side, a polygon's `sides` outside 3 to 50, a gear's `teeth` outside 6 to 200 or `pressure_angle_deg` outside 10 to 35, or gear sizes that cannot be together (teeth deeper than the gear's radius, flanks that cross below the crest, a root fillet or crest radius too large for the tooth spacing, a bore as wide as the roots) | A shape whose `profiles` are not the outline its sizes give (`shape_outline_differs`): the cut follows `profiles` |
| A group id used twice (`duplicate_group_id`), or an instance whose `group` names no group (`dangling_group`) | |
| A model with an id used twice, geometry that cannot be read (`model_unreadable`) or a picture that is not 8- or 16-bit grayscale (`heightmap_not_grayscale`); a heightmap's `smoothing_px` outside 0 to 50 or `gamma` outside 0.1 to 10 (`heightmap_smoothing_range`, `heightmap_gamma_range`); a definition whose `model` names none (`model_unknown`) or that has a `shape` as well (`model_in_shape_command`); an instance of a model without both `z_top_mm` and `z_bottom_mm`, the top above the bottom (`model_without_heights`) (see [`models`](#models)) | A model whose top is above the stock top (`model_above_stock`) or whose bottom is below the stock bottom (`model_below_stock`); a model whose `source.path` is never followed (`model_source_not_followed`) |
| In a project with one side, an operation or a tab on the bottom side, a model tab or a `past_edge_mm` other than 0 (`bottom_side_in_one_sided`). With two sides: no stock thickness (`two_sided_needs_thickness`); a model that reaches out of the stock (`model_outside_stock`); a `past_edge_mm` with a boundary other than `"to_model_edge"` or out of its range (`past_edge_needs_model_edge`, `past_edge_out_of_range`); a model tab that is not on a model's outline, or whose width or thickness is out of range (`model_tab_not_on_model`, `model_tab_size`); an enabled Photo V-Carve on the bottom side (`photo_on_bottom_side`) (see [Two sides](#two-sides)) | |
| An enabled Surface Rough or Surface Finish with no model (`surface_no_targets`), a target that is not a model (`surface_target_not_model`), a boundary shape with an open path (`boundary_shape_open`) or more stock left than a model is tall (`surface_leave_exceeds_model`); a Surface Finish's scallop height or slope range out of its range (`surface_scallop_out_of_range`, `surface_slope_invalid`) | |

The checks in the rows from "A feed or plunge rate" down look only at
enabled operations and the tools they use. See [Values that look
wrong](../reference/operations/profile.md#values-that-look-wrong).
