# Design in a 3D modeller

You can design a part in a 3D modelling program, export it as a mesh
file beside your project, and carve it in DreamCarve. When you change the
design, export again over the same file: DreamCarve notices, and one
**Update** takes the new shape while keeping where the model stands and
the operations that cut it. This chapter takes a tray through that round
trip.

DreamCarve does not talk to the modelling program. The file is the only
link between them, so any program that writes STL, OBJ or 3MF works.
[Linked models](../user-guide/linked-models.md) has the details.

Every command here is run by DreamCarve's test suite exactly as written,
with two exports of the tray that the tests make in place of a modelling
program's.

## The design

A tray: a block 60 × 40 mm and 12 mm tall, with a pocket 40 × 20 mm in
the middle of its top, 6 mm deep. Later the pocket becomes 9 mm deep.
Make it in your modeller, in millimetres, with Z up and a corner at the
origin; the [recipes](#recipes) below say how for five programs.

Export it as `tray.stl` into an empty folder, and run every command
below from that folder. If you would rather follow along without a
modeller, download the two exports DreamCarve's tests use,
[`tray-1.stl`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/tray-1.stl)
(save it as `tray.stl`) and
[`tray-2.stl`](https://raw.githubusercontent.com/grayzu/dreamcarve/main/tests/fixtures/book/tray-2.stl),
the deeper one.

## 1. Make the project

<!-- doc-test: run -->
```sh
dreamcarve init tray.stl --units mm
```

<!-- doc-test: prints -->
```text
Wrote tray.dcv: stock 80.00 × 60.00 × 12.00 mm, post-processor grblhal, 1 model(s) from tray.stl.
Added model m1 `tray` to tray.dcv: mesh, 60.000 × 40.000 × 12.000 mm, top 0.000 mm below the stock top, from tray.stl.
Next: add a tool and the operations that cut the model, then run `dreamcarve check tray.dcv`.
```

A 3MF file says its own units; an STL or an OBJ does not, so
`--units` is needed for one. The project records the file as
`tray.stl`, relative to the project, so the folder can be moved as a
whole.

Save the end mill of [Carve a relief](relief.md#3-add-the-tools) as a
library file and add it:

<!-- doc-test: write my-tools.json -->
```json
{
  "version": 3,
  "tools": [
    {
      "id": "lt1",
      "source": null,
      "tool": {
        "id": "lt1",
        "name": "1/4 end mill",
        "vendor": null,
        "product_id": null,
        "number": 1,
        "cutter": "end_mill",
        "diameter_mm": 6.35,
        "flutes": 2,
        "feed_mm_min": 1500.0,
        "plunge_mm_min": 500.0,
        "rpm": 18000,
        "step_down_mm": 2.0,
        "step_over_fraction": 0.4
      }
    }
  ]
}
```

<!-- doc-test: run -->
```sh
dreamcarve tools import my-tools.json
dreamcarve tools add tray.dcv lt1
```

The tray is flats and walls, so a Surface Rough that leaves nothing is
all it needs: it adds a level at every flat wide enough for the bit, so
the pocket's floor is cut at its own height. In `tray.dcv`, replace the
line `"operations": [],` with this, and save:

<!-- doc-test: paste tray.dcv operations -->
```json
"operations": [
  {
    "kind": "surface_rough",
    "id": "op1",
    "name": "Hollow",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "step_down_mm": null,
    "step_over_fraction": null,
    "clearance": "offset",
    "direction": "conventional",
    "order": "by_area",
    "leave_radial_mm": 0.0,
    "leave_axial_mm": 0.0,
    "entry": "plunge",
    "boundary": "around_model",
    "safe_z_mm": 15.0
  },
  {
    "kind": "profile",
    "id": "op2",
    "name": "Cut out",
    "enabled": true,
    "targets": [ "i1" ],
    "tool": "t1",
    "side": "outside",
    "depth_mm": 12.0,
    "step_down_mm": null,
    "depth_passes": "even",
    "direction": "climb",
    "through_cut_allowance_mm": 0.2,
    "safe_z_mm": 15.0,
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
    "lead": { "radius_mm": 3.0, "sweep_deg": 90.0, "lead_out": true, "overcut_mm": 1.0 },
    "corner_relief": "none",
    "last_pass": null,
    "start": "auto"
  }
],
```

<!-- doc-test: run -->
```sh
dreamcarve tabs place tray.dcv op2
dreamcarve check tray.dcv
```

```text
warning: arcs_flattened: operation `op1`: 1 arc(s) written as short straight moves because the controller would reject them once rounded
Extents (machine coordinates, mm, tool centre): X 3.825..73.176, Y 6.824..53.176, Z -12.200..15.000
  The cutter's edge reaches X 0.650..76.351, Y 3.649..56.351; keep clamps outside that.
Estimated time: 3 min 3 s (cutting 3 min 0 s, dwells 3 s); 1.3 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
tray.dcv: 0 error(s), 1 warning(s)
```

The tray stands from the stock's bottom to its top, so *Around the
model* clears the ring round it down to the stock's bottom, except over
the tabs, whose tops every surface operation keeps; the cut-out then
cuts the outline itself. The pocket's corners are round, with the bit's
radius: a model's square inside corner is left as the bit leaves it, and
[uncut material](../user-guide/simulation.md#uncut-material) in the
Simulate step shows where.

## 2. Change the design and export again

You test the cut, and the pocket is too shallow. In the modeller, make
it 9 mm deep and export over the same file, `tray.stl`. (Following
along with the downloads: copy `tray-2.stl` over `tray.stl`.)

<!-- doc-test: copy tray-2.stl tray.stl -->
```sh
cp tray-2.stl tray.stl
```

DreamCarve knows the file by its length and a hash of its contents, not
by its date, so it is not fooled by a copy that keeps the old date:

<!-- doc-test: run -->
```sh
dreamcarve model list tray.dcv
```

<!-- doc-test: prints -->
```text
ID  NAME  KIND  SIZE_MM               TOP_MM  SOURCE    STATE
m1  tray  mesh  60.000x40.000x12.000  0.000   tray.stl  changed
```

Until you take the change, every program is made from the model the
project holds, and `check` and `export` warn that the file has moved on
without it:

<!-- doc-test: run -->
```sh
dreamcarve check tray.dcv
```

```text
warning: arcs_flattened: operation `op1`: 1 arc(s) written as short straight moves because the controller would reject them once rounded
warning: model_source_changed: tray.stl has changed since `tray` was read from it. The program is made from the model in the project, not from the file: run `dreamcarve model update` to take the file's.
Extents (machine coordinates, mm, tool centre): X 3.825..73.176, Y 6.824..53.176, Z -12.200..15.000
  The cutter's edge reaches X 0.650..76.351, Y 3.649..56.351; keep clamps outside that.
Estimated time: 3 min 3 s (cutting 3 min 0 s, dwells 3 s); 1.3 m of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
tray.dcv: 0 error(s), 2 warning(s)
```

## 3. Update

<!-- doc-test: run -->
```sh
dreamcarve model update tray.dcv
```

<!-- doc-test: prints -->
```text
Updated model m1 `tray` in tray.dcv from tray.stl: surface changed.
```

The model now has the deeper pocket. Its place on the stock, its top,
its scale and the two operations are as they were, and the operations
are made again from the new shape. A change of the model's height is
said too (`Z 12.000 → 16.000 mm`); here the outside is the same and only
the surface changed. Run it again and there is nothing to do:

<!-- doc-test: run -->
```sh
dreamcarve model update tray.dcv
```

<!-- doc-test: prints -->
```text
Nothing to update: no model's file has changed.
```

<!-- doc-test: run -->
```sh
dreamcarve simulate tray.dcv --quality draft
dreamcarve export tray.dcv
```

`export` writes `tray.nc`, with the pocket cut 9 mm deep.

A script that turns a re-exported file into programs, with no window,
is these two lines:

```text
dreamcarve model update tray.dcv
dreamcarve export tray.dcv
```

## In the app

Do the same in the window and the change comes to you.

1. **New from model…** on the start screen, or **Add model** on the
   Design step, and choose `tray.stl`; choose **Millimetres**. Add the
   operations as above.
2. Leave the app open, change the design and export over `tray.stl`.
   When the window next has the focus, the Design step's panel says
   *tray.stl has changed* with **Update** and **Ignore**, and the model's
   row is marked. Nothing is changed yet.

   ![The Design step's panel with the line tray.stl has changed and its Update and Ignore buttons above Add drawing, and the tray's row marked](figures/app/tray-01-change-line.png)

3. Click **Update**. The line says what changed, with **Undo**: the
   update is one step, and Undo puts the old model back. The operations
   are made again.

   ![After Update: the line reads tray.stl: surface changed, with Undo](figures/app/tray-02-updated.png)

   **Ignore** hides the offer until the file changes again; the Export
   step and the Warnings drawer still say that the program is not made
   from the file.

4. If you export over the file often, select the model and turn on
   **Update automatically** under **Source** in its Properties: a change
   is then taken without asking, as one undo step, said in the status
   bar. It never happens while the Export step is open: a change that
   arrives then waits until you leave it.

## Recipes

How to export the tray from five programs. **None of these recipes has
been run with the program yet**: the machine they were written on had
none of them installed. Each is written from the program's own
documentation, and is marked until someone runs it; if a step is wrong,
please say so. For every program the design is the one above: millimetres,
Z up, a corner at the origin, the pocket 6 mm deep and then 9 mm.

### OpenSCAD (3MF, STL)

*Not yet verified with OpenSCAD.*

`tray.scad`:

```scad
pocket = 6;
difference() {
    cube([60, 40, 12]);
    translate([10, 10, 12 - pocket]) cube([40, 20, pocket + 1]);
}
```

```text
openscad -D pocket=6 -o tray.3mf tray.scad
openscad -D pocket=9 -o tray.3mf tray.scad
```

The second line is the changed design, written over the same file. A
build of OpenSCAD without 3MF support writes `tray.stl` the same way;
add it with `--units mm`.

### FreeCAD (3MF, STL)

*Not yet verified with FreeCAD.*

In the Part workbench: a box 60 × 40 × 12, and a box 40 × 20 × 7 placed
at (10, 10, 6), cut from it. Select the result and use **File ▸ Export**,
choosing *3D Manufacturing Format (\*.3mf)* or *STL Mesh (\*.stl)*, as
`tray.3mf`. To change it, set the small box's height and Z, recompute,
and export again over the same file.

### Blender (STL, OBJ)

*Not yet verified with Blender.*

Blender's unit is the metre unless you set **Scene Properties ▸ Units**
to millimetres, and it writes no unit in an STL or an OBJ. Model the
tray with one Blender unit a millimetre, then **File ▸ Export ▸ STL**
with *Up* set to Z and *Forward* to Y, over `tray.stl`. Add it with
`--units mm`. A file that comes in lying on its side was exported with Y
up: choose **Up: Y** in the model sheet, or export again with Z up.

### SolidCraft (3MF)

*Not yet verified with SolidCraft.*

A new design in millimetres; a rectangle 60 × 40 on the ground plane
from the origin, extruded 12; a rectangle 40 × 20 centred on its top
face, cut 6 deep. Export the body as 3MF, `tray.3mf`. To change it,
edit the cut to 9 and export over the same file.

### Fusion, for personal use (STL, 3MF where offered)

*Not yet verified with Fusion.*

A new design in millimetres: sketch a 60 × 40 rectangle on the XY plane
from the origin and extrude it 12; sketch a 40 × 20 rectangle centred on
the top face and extrude it −6, cutting. Right-click the body, **Save As
Mesh**: STL (binary) in millimetres, or 3MF if your licence offers it,
as `tray.stl` or `tray.3mf`. Edit the cut to −9 and save over the same
file.

## Next steps

- [Linked models](../user-guide/linked-models.md): files of several
  bodies, a file that moved, and which paths DreamCarve never opens by
  itself.
- [Carve a relief](relief.md) adds a Surface Finish, for a model that is
  not all flats and walls.
