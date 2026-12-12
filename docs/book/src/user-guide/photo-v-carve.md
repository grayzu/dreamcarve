# Photo V-Carve

A **Photo V-Carve** carves a picture with a V-bit, as rows of straight,
parallel grooves whose depth follows the picture's brightness: deep
where it is dark, not cut at all where it is white. A deep groove is
wide and casts a dark shadow; a shallow one is narrow and leaves the
wood's own color, so from a step back the grooves read as the picture.

It carves one picture in the project: [Images](images.md) says how to
choose and prepare a picture and put it in a project. [Carving a
photo](../quick-start/photo.md) goes through it once, end to end.

## In the app

A project made with **New from picture…** has the stock and the
picture, and no tool or operation yet. It opens on the **Stock** step,
and DreamCarve guesses none of the values a carve needs:

| Step | Set | For example |
| --- | --- | --- |
| **Stock** | **Thickness** | 12 |
| **Tools**, a new V-bit | **Type** V-bit, **Angle**, **Feed**, **Plunge**, **RPM** | 60, 1000, 300, 18000 |
| **Operations**, **Add ▸ Photo V-Carve** | **Max depth** | 1.5 |

Those are example values for a 60° 6.35 mm (1/4 in) V-bit. Use your own
bit's angle, and feeds that suit your machine and wood.

![The Operations step of a project made from a picture, before the max depth is set: the picture on the stock with no grooves, the Photo V-Carve 1 row marked with a red cross, and in the Inspector Picture landscape, Tool 60 degree V-bit (T1) with "cone height 5.49 mm", and Max depth outlined in red and saying Required](figures/app/photo-required.png)

## Add one

To carve a picture, in a project made from it or one you added it to:

1. Add a V-bit on the **Tools** step first ([The Tools
   step](tool-library.md#the-tools-step)).
2. Select the picture, from its row on the **Design** step.
3. On the **Operations** step, click **Add ▸ Photo V-Carve**.
4. Set the **Max depth**. It says **Required** until you do.

The menu grays **Photo V-Carve** out with *A Photo V-Carve needs a
picture* while the project has none. With several pictures and not
exactly one of them selected, it says *Select the picture to carve*.
The new operation is named `Photo V-Carve 1` and takes the project's
first V-bit; with none, its **Tool** reads **No tool** until you pick
one.

## Settings that matter

![The same Photo V-Carve with Max depth 1.5: the Depth and Strategy groups open in the Inspector, blue grooves at 22.5° across the picture on the Viewport with a circle at the start of each, and the status bar reading "Photo V-Carve 1 · 63 grooves 1.732 mm wide, to 1.500 mm"](figures/app/photo-editor.png)

- **Max depth** (Setup): how deep black is carved. Under the **Tool**
  row the app shows the V-bit's cone height, the deepest it can carve;
  the max depth may not be more.
- **Invert** (Depth group): carve white deepest instead of black. See
  [Dark and light wood](#dark-and-light-wood).
- **Strategy** (Strategy group): **Raster** cuts one set of grooves;
  **Hatch** adds a second set across the first, for a denser, darker
  picture, at about twice the time.
- **Line angle** (Strategy group): the grooves' direction; 0° runs them
  along X.
- **Line spacing** (Strategy group): how far apart the grooves are, as a
  share of a groove's width at the max depth. 110 % leaves a thin ridge
  between the darkest grooves; below 100 % they overlap and the darkest
  parts lose contrast.

## Picking a bit and a depth

The bit's angle and the max depth together set how wide the darkest
grooves are, how many there are, and how long the carve takes.

- **Start at 1 to 2 mm deep.** That is enough for a clear picture in a
  light wood, and within every common bit's cone. Deeper gives darker
  shadows and wider grooves, not more detail.
- **A narrow bit (30°, 15°) gives finer grooves**, more of them, closer
  together: more detail, more time. Its fine tip is fragile, so keep
  the feed modest.
- **A wide bit (90°) gives coarse grooves**, fewer and faster: good for
  a large picture seen from across a room. Its cone is 3.175 mm tall, so
  keep the max depth below that.

A Photo V-Carve is cut in one pass, at its full depth. In a hard wood,
keep the max depth modest or slow the feed.

## Dark and light wood

On a light wood (maple, birch, poplar, MDF) a groove reads darker than
the surface, so black is carved deepest and the carving looks like the
picture. On a dark wood such as walnut, or a painted board whose cuts
show the light wood under the paint, the cut reads lighter than the
surface. Tick **Invert**: white is then carved deepest, and the carving
again looks like the picture, not its negative.

## Detail and time

Every setting trades detail against time. A 90° bit cuts fewer grooves
and takes a little over half the time of a 60° one; a 30° bit takes about twice
as long, and so does **Hatch**. Twice the picture's width and height is
about four times the time. The status bar's **Est.** shows the estimate
as you change settings.

**Sample**, under Strategy, sets how finely the picture is read along
each groove, not how many grooves there are. Leave it at 0.25 mm.

## Check it

The picture is drawn on the stock where it will be carved, with the
grooves over it:

- Each **line** is one groove: the path of the V-bit's point. The lines
  are the same width however deep the groove is.
- The **circle** at one end of each line, as wide as the bit, is where
  that groove starts. The grooves are cut alternately each way.
- The status bar's message is the carve in one line, such as *Photo
  V-Carve 1 · 63 grooves 1.732 mm wide, to 1.500 mm*: the number of
  grooves, a groove's width at the max depth, and the max depth. Click
  it for the full note in the Warnings drawer.

To see the depths, click **By depth** at the Viewport's top right:

![The grooves colored by depth with the Inspector closed: pale over the sky and the sun, dark blue over the hills, and a legend from +5 safe Z through 0 stock top to −1.27 Photo V-Carve](figures/app/photo-by-depth.png)

Each groove is pale where it is shallow and dark where it is deep, so
the picture shows again in the grooves. If the wrong parts are dark,
you want **Invert**. The legend's lowest number is the deepest the bit
goes: a picture with no true black never reaches the max depth.

A dark groove at the edge of the picture reaches half its width past
it, so keep the picture a little in from the stock's edge: a picture
placed so close that a groove would run off the stock is refused.

## From the command line

`dreamcarve init` on a picture writes a project with the picture, a
60° V-bit and a Photo V-Carve.

| In the app | Command |
| --- | --- |
| **New from picture…** | `dreamcarve init <png> --width <MM>` |
| Add a picture to a project | `dreamcarve image add <dcv> <png> --width <MM>` |
| The status bar's one line | `dreamcarve check <dcv>` |
| **By depth** | `dreamcarve check <dcv> --preview <svg>` |
| **Export G-code** | `dreamcarve export <dcv>` |

Every setting, with its file key, how the grooves are laid, and every
message, is in the [Photo V-Carve
settings](../reference/operations/photo-v-carve.md) reference.

<details><summary>The carve, and each refusal, with dreamcarve</summary>

Make the project from the synthetic picture
`tests/fixtures/photo/gradient.png`, black at its left edge to white at
its right:

<!-- doc-test: run -->
```sh
dreamcarve init gradient.png --width 100
```

It holds this Photo V-Carve:

<!-- doc-test: contains gradient.dcv -->
```json
    {
      "kind": "photo_v_carve",
      "id": "op1",
      "name": "Photo V-Carve",
      "enabled": true,
      "image": "b1",
      "tool": "t1",
      "max_depth_mm": null,
      "start_depth_mm": 0.0,
      "start_plane_cleared_externally": false,
      "line_angle_deg": 22.5,
      "line_spacing_fraction": 1.1,
      "strategy": "raster",
      "invert": false,
      "sample_mm": 0.25,
      "stepover_retract_mm": 1.0,
      "through_cut_allowance_mm": 0.0,
      "safe_z_mm": 5.0
    }
```

Set the values `init` leaves unset, here for a 60° 6.35 mm V-bit:

<!-- doc-test: edit gradient.dcv -->
```json
"thickness_mm": 12.0,
"feed_mm_min": 1000.0,
"plunge_mm_min": 300.0,
"rpm": 18000,
"max_depth_mm": 1.5,
```

Check it:

<!-- doc-test: run -->
```sh
dreamcarve check gradient.dcv
```

Each change below is refused, or warned, as [When a Photo V-Carve is
refused](../reference/operations/photo-v-carve.md#when-a-photo-v-carve-is-refused)
explains, and is then put back. A step too fine for the move limit:

<!-- doc-test: edit gradient.dcv -->
```json
"sample_mm": 0.001,
```

<!-- doc-test: run, exit 1 -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"sample_mm": 0.25,
```

A start plane nothing clears, then vouching for it:

<!-- doc-test: edit gradient.dcv -->
```json
"start_depth_mm": 1.0,
```

<!-- doc-test: run, exit 1 -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"start_plane_cleared_externally": true,
```

<!-- doc-test: run -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"start_depth_mm": 0.0,
"start_plane_cleared_externally": false,
```

A groove off the stock:

<!-- doc-test: edit gradient.dcv -->
```json
"x_mm": 0.0,
```

<!-- doc-test: run, exit 1 -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"x_mm": 10.0,
```

A depth past the cone:

<!-- doc-test: edit gradient.dcv -->
```json
"max_depth_mm": 6.0,
```

<!-- doc-test: run, exit 1 -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"max_depth_mm": 1.5,
```

Grooves that overlap, a warning only:

<!-- doc-test: edit gradient.dcv -->
```json
"line_spacing_fraction": 0.9,
```

<!-- doc-test: run -->
```sh
dreamcarve check gradient.dcv
```

<!-- doc-test: edit gradient.dcv -->
```json
"line_spacing_fraction": 1.1,
```

</details>
