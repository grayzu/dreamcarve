<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Modeller fixtures

Files exported by real modelling programs, for capability 141 and
acceptance 174 of phase 7 (`docs/specs/phase-7/functional.md`): for each
program the phase names, a file it exported imports at the size its
design gives, and a second export of the changed design updates the
model. The test is `each_modellers_file_imports_at_its_size_and_updates`
(`crates/dreamcarve/tests/modellers.rs`).

**There is no fixture here yet.** Slice 14 was built on a machine with
none of the programs installed (`openscad`, `blender`, `FreeCADCmd`,
`freecadcmd` and `solidcraft-cli` were looked for and not found), and a
fixture is never downloaded or written by hand: it must be the
program's own output. The test skips each program below by name, prints
what is missing, and passes. The recipes are written from each
program's documentation and **have not been run**; correct one here
when you run it.

| Program | Formats | State |
| --- | --- | --- |
| SolidCraft | 3MF | to export |
| FreeCAD | 3MF, STL | to export |
| Blender | STL, OBJ | to export |
| OpenSCAD | 3MF, STL | to export |
| Fusion (personal use) | STL, 3MF where offered | to export |

## The design

One part, DreamCarve's own, so that every file here is DreamCarve's
work under the Apache License, Version 2.0, and none is a sample that
came with a program or from a model library:

- **First export, the tray:** a block 60 × 40 × 12 mm with a corner at
  the origin, and a pocket 40 × 20 mm, 6 mm deep, in the middle of its
  top.
- **Second export, the changed design:** the same block 16 mm tall, the
  pocket 10 mm deep. Its outline is the same and its height 4 mm more.

Up is Z, units are millimetres.

## A fixture folder

`tests/fixtures/modellers/<program>-<version>/`, the program's name in
lower case first (`solidcraft-`, `freecad-`, `blender-`, `openscad-`,
`fusion-`), holding:

- the exported files, named `tray-1.<ext>` and `tray-2.<ext>` for each
  format;
- the program's own source of the design where it has one that is text
  (`tray.scad`, `make.py`), so the export can be made again;
- `README.md`: the program's exact version and system, the exact export
  steps or command used, and the statement *This design and these files
  are DreamCarve's own, made for this repository, under the Apache
  License, Version 2.0*, with the DreamCarve header;
- `pairs.json`, which the test reads:

  ```json
  {
    "pairs": [
      {
        "first": "tray-1.3mf",
        "second": "tray-2.3mf",
        "units": null,
        "first_size_mm": [60, 40, 12],
        "second_size_mm": [60, 40, 16]
      },
      {
        "first": "tray-1.stl",
        "second": "tray-2.stl",
        "units": "mm",
        "first_size_mm": [60, 40, 12],
        "second_size_mm": [60, 40, 16]
      }
    ]
  }
  ```

  `units` is `null` for a file that states its unit (a 3MF) and `"mm"`
  or `"inch"` for one that does not (an STL, an OBJ): what you would
  choose in the model sheet.

Then run `cargo test -p dreamcarve --test modellers -- --nocapture` and
change the program's row above to the version checked.

## Recipes

### OpenSCAD (3MF, STL)

`tray.scad`:

```scad
height = 12;
pocket = 6;
difference() {
    cube([60, 40, height]);
    translate([10, 10, height - pocket]) cube([40, 20, pocket + 1]);
}
```

```sh
openscad -D height=12 -D pocket=6  -o tray-1.3mf tray.scad
openscad -D height=16 -D pocket=10 -o tray-2.3mf tray.scad
openscad -D height=12 -D pocket=6  -o tray-1.stl tray.scad
openscad -D height=16 -D pocket=10 -o tray-2.stl tray.scad
```

Note the version from `openscad --version`. A build without lib3mf
cannot write 3MF: say so in the folder's README and keep the STL pair.

### FreeCAD (3MF, STL)

`make.py`, run as `FreeCADCmd make.py` (`freecadcmd` on some systems):

```python
import FreeCAD, Part, Mesh

for name, height, pocket in (("tray-1", 12, 6), ("tray-2", 16, 10)):
    doc = FreeCAD.newDocument(name)
    block = Part.makeBox(60, 40, height)
    hole = Part.makeBox(40, 20, pocket + 1, FreeCAD.Vector(10, 10, height - pocket))
    part = doc.addObject("Part::Feature", "tray")
    part.Shape = block.cut(hole)
    doc.recompute()
    Mesh.export([part], name + ".3mf")
    Mesh.export([part], name + ".stl")
```

Note the version from `FreeCADCmd --version`.

### Blender (STL, OBJ)

`make.py`, run as `blender -b --python make.py`. Blender 4.1 or later
(`bpy.ops.wm.stl_export`); an earlier one exports STL with
`bpy.ops.export_mesh.stl`:

```python
import bpy

def box(size, at):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at)
    made = bpy.context.active_object
    made.scale = size
    bpy.ops.object.transform_apply(scale=True)
    return made

for name, height, pocket in (("tray-1", 12, 6), ("tray-2", 16, 10)):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    block = box((60, 40, height), (30, 20, height / 2))
    hole = box((40, 20, pocket + 1), (30, 20, height - pocket + (pocket + 1) / 2))
    cut = block.modifiers.new("pocket", "BOOLEAN")
    cut.operation = "DIFFERENCE"
    cut.object = hole
    bpy.context.view_layer.objects.active = block
    bpy.ops.object.modifier_apply(modifier="pocket")
    bpy.data.objects.remove(hole)
    block.select_set(True)
    # Blender's own axes on the way out: Z up, Y forward, 1 unit a mm.
    bpy.ops.wm.stl_export(filepath=name + ".stl", up_axis="Z", forward_axis="Y")
    bpy.ops.wm.obj_export(filepath=name + ".obj", up_axis="Z", forward_axis="Y",
                          export_materials=False)
```

Note the version from `blender --version`. If the files come out with Y
up, say so in the folder's README and in `pairs.json`'s sizes; the
model sheet's *Up* is how a user stands such a file.

### SolidCraft (3MF)

In the window, since `solidcraft-cli` was not found: a new design in
millimetres; a rectangle 60 × 40 on the ground plane with a corner at
the origin, extruded 12; a rectangle 40 × 20 centred on its top face,
cut 6 deep; export the body as 3MF, `tray-1.3mf`. Change the extrusion
to 16 and the cut to 10 and export `tray-2.3mf`. Write the menu
commands as the program names them, and its version, in the folder's
README. This is the pair the quick start will use (capability 141).

### Fusion, for personal use (STL, 3MF where offered)

In the window: a new design in millimetres; sketch a 60 × 40 rectangle
on the XY plane from the origin and extrude it 12; sketch a 40 × 20
rectangle centred on the top face and extrude it −6, cutting. Right-click
the body, *Save As Mesh*: format STL (binary), unit millimetre,
`tray-1.stl`; again as 3MF if the licence offers it, `tray-1.3mf`.
Edit the two extrusions to 16 and −10 and save `tray-2` the same way.
Write the version (Help ▸ About) and whether 3MF was offered in the
folder's README.
