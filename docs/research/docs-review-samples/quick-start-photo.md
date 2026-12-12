<!--
Sample for docs/research/docs-review-2026-12.md, not part of the book.
Rewrite of quick-start/photo.md to the quick-start template: the window
first, the command line in one closing block. Every fact is taken from
the current quick-start/photo.md, user-guide/photo-v-carve.md ("In the
app") and user-guide/images.md ("In the app"). Links keep today's paths.

The command-line block keeps every `doc-test` step and every phrase
`quick_start::photo_quick_start_runs` looks for, so this file could
replace quick-start/photo.md without changing the test. The window
steps would need an `app-test` table and new pictures (see the CHECK
comments).
-->

# Carve a photo

A **Photo V-Carve** carves a picture as rows of parallel grooves: deep
where the picture is dark, shallow where it is light. From a step back,
the shadows in the grooves show the picture.

This quick start uses a small test picture, `gradient.png`, so that you
can check every number. Once it works, do the same with your own
picture.

## What you need

- The DreamCarve app. See [Installing](installing.md#the-app).
- The picture,
  [`gradient.png`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/photo/gradient.png).
  It runs from black at the left to white at the right, with a white
  square in the dark half and a black square in the light half.
- For the cut: a board of a light, even-grained wood (maple, birch,
  poplar) or MDF, at least 120 × 70 mm and about 12 mm thick; a 60°
  V-bit, 6.35 mm (1/4 in) across; and a router controlled by grblHAL.
  Any V-bit works.

## 1. Start a project from the picture

1. On the start screen, click **New from picture…** and choose
   `gradient.png`.
2. In the sheet, type **Width** `100`. The height follows the picture's
   proportions: 50 mm.
3. Click **Create project**.

![The New project from picture sheet: a preview of the picture, Width and Height joined by a link, and Create project](../../book/src/user-guide/figures/app/import-picture-sheet.png)

<!-- CHECK: the pictures in this sample are of landscape.png, from
today's chapters. The rewrite needs new ones of gradient.png from
dreamcarve-app's tests/book.rs. -->

The stock is the picture plus 10 mm all round: 120 × 70 mm. The picture
is stored inside the project, so the project file is all you need from
now on.

## 2. Set the thickness

The project opens on the **Stock** step. Measure your board and type it
into **Thickness**: this example uses `12`.

A photo is carved into the top only, so the thickness only has to be
close enough that no cut reaches the bottom.

## 3. Add the V-bit

On the **Tools** step, click **New tool** and set:

| Field | Value |
| --- | --- |
| **Type** | V-bit |
| **Angle** | 60 |
| **Feed** | 1000 |
| **Plunge** | 300 |
| **RPM** | 18000 |

<!-- CHECK: that New tool on the Tools step makes a project tool
directly; app.md makes tools in the Tool Library and adds them. -->

These are example values for a 60° 6.35 mm V-bit in hardwood, not
defaults. Use the feeds your bit's maker gives, or the ones you already
cut with. If your bit is not 60°, type its angle.

## 4. Add the Photo V-Carve

1. On the **Design** step, click the picture's row under **Pictures**.
2. On the **Operations** step, click **Add** and choose **Photo
   V-Carve**. It takes your V-bit.
3. Type **Max depth** `1.5`.

![The Photo V-Carve in the Inspector with Max depth set, and the grooves across the picture on the Viewport](../../book/src/user-guide/figures/app/photo-editor.png)

**Max depth** is how deep black is carved. 1.5 mm suits any common
1/4 in V-bit from 15° to 90°. Deeper gives more contrast and wider
grooves; a 90° bit can go no deeper than 3.175 mm.

The status bar now sums up the carve: how many grooves, how wide a
groove is at the full depth, and the depth.

<!-- CHECK: for gradient.png it should read "Photo V-Carve 1 · 45
grooves 1.732 mm wide, to 1.500 mm" (the command line prints 45
grooves 1.732 mm wide). -->

The grooves run at 22.5°. They are spaced 1.1 times a full-depth
groove's width, so a thin ridge stays between even the darkest two.

## 5. Look at the depths

Click **By depth** at the Viewport's top right. Each groove is pale
where it is shallow and dark where it is deep, so the picture shows
again:

![The grooves coloured by depth, pale where the picture is light and dark where it is dark, with the depth legend](../../book/src/user-guide/figures/app/photo-by-depth.png)

The left end is darkest. The white square is not carved at all; the
black square is carved to the full depth.

## 6. Export

1. Save the project: **File ▸ Save**, as `gradient`.
2. Click **Export** in the rail, then **Export G-code**.

DreamCarve writes `gradient.nc`. **Run instructions** says what to do
first: fit the V-bit and set work zero with it.

## 7. Cut

1. Clamp the board outside the program's extents: the bit's edge
   reaches 6.825 to 113.175 mm in X and 6.825 to 63.175 mm in Y.
2. Fit the V-bit. Set X and Y zero at the front-left corner of the
   stock, and Z zero on the top of the board.
3. Do an air cut, with Z zero 20 mm above the board.
4. Set Z zero back on the board and run `gradient.nc`.
5. Brush the dust out of the grooves and sand lightly, along the
   grooves, to take off the fuzz.

> **Warning:** Touch the V-bit's tip off gently. A tip set too low cuts
> every groove too deep and too wide.

The left end should be darkest, with the grooves nearly touching, and
the right end uncut.

## Next steps

- **Your own picture.** Crop it, make it grayscale and raise its
  contrast first: see [Images](../user-guide/images.md#choosing-a-picture).
- **A dark wood.** On walnut a cut shows lighter than the surface. Turn
  on **Invert** (`invert` in the file): white is then carved deepest.
- **More detail, or less time.** See
  [Photo V-Carve](../user-guide/photo-v-carve.md#detail-and-time).

## From the command line

<details>
<summary>The same carve with <code>dreamcarve</code>, step by step</summary>

Make an empty folder, put `gradient.png` in it, and run each command
from that folder.

```sh
mkdir photo
cd photo
```

Make the project. `--width 100` sets the picture's width on the stock:

<!-- doc-test: run -->
```sh
dreamcarve init gradient.png --width 100
```

`init` adds the 60° V-bit and the Photo V-Carve for you, and lists the
values only you can set. The depth is one of them:

<!-- doc-test: contains gradient.dcv -->
```json
      "max_depth_mm": null,
      "start_depth_mm": 0.0,
```

Open `gradient.dcv` in a text editor and set the same example values as
steps 2 to 4:

<!-- doc-test: edit gradient.dcv -->
```json
"thickness_mm": 12.0,
"feed_mm_min": 1000.0,
"plunge_mm_min": 300.0,
"rpm": 18000,
"max_depth_mm": 1.5,
```

Check it, and draw the grooves to a picture you can open in a browser:

<!-- doc-test: run -->
```sh
dreamcarve check gradient.dcv --preview gradient.svg
```

The first line is the carve in one line:

```text
Photo V-Carve op1 `Photo V-Carve`: picture `gradient` (b1), 100.000 mm by 50.000 mm at (10.000 mm, 10.000 mm), 45 grooves 1.732 mm wide at the full depth of 1.500 mm.
```

Write the program:

<!-- doc-test: run -->
```sh
dreamcarve export gradient.dcv
```

It writes `gradient.nc` and prints the extents and what to do before you
start, as the app's **Run instructions** do.
[Command-line reference](../user-guide/overview.md#dreamcarve-init-svgdxf)
has every option.

</details>
