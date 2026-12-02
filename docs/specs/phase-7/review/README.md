<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Phase 7's review pictures (slices 7 and 14: the window, models and links)

The window with a model in it, as the build draws it. The pictures are
written by the app, through wgpu, not drawn:

```sh
cargo test -p dreamcarve-app --test review phase7_review -- --ignored
```

34 scenes, each twice (`-dark-1x.png`, `-light-1x.png`), in a
1440 × 900 window (`a` to `e`) or a 1440 × 1100 one (`f`, so the whole
of a model's Properties shows). The mesh in them is the start screen's relief
(`tests/fixtures/relief.dcv`), written out as an STL for the sheet to
read; the picture of heights is `tests/fixtures/photo/radial.png`.

| Scenes | Show |
| --- | --- |
| `a1` | The start screen: *New from model…* in a row of its own under the four buttons of phase 5, and the Relief example as a fourth card |
| `b1` to `b3` | The model sheet on an STL: before its units are chosen (Units outlined, the reason under it, *Add 1 model* off), after, and standing with Y up and flipped |
| `b4`, `b5` | A 3MF of two build items (*Add 2 models*, units from the file), and one whose extensions were ignored, with its notes |
| `b6` | A file that cannot be read: the reader's message |
| `b7` | A dropped PNG: still the Add picture sheet, with *Add as a model instead…* at its foot |
| `b8`, `b9` | The heightmap's sheet: waiting for a width, and ready, with its preview |
| `c1` to `c3` | The Design step with a mesh selected: its picture on the Viewport and its Properties; the lock opened and Z typed alone; and raised above the stock, Top marked with the warning |
| `c4`, `c5` | A heightmap's Properties, and the relief example as it opens |
| `d1` | The Shape menu and the tool strip with a model selected: the commands that change an outline are off |
| `e1`, `e2` | Simulate with the relief's one operation turned off: the model, from Home and from the top, and nothing to play |
| `e5`, `e6` | Simulate on the relief example: the stock its cut-out leaves, and the Model layer on |
| `e3`, `e4` | The plaque with a model standing in it: the cut stock, and the Model layer on |
| `f1`, `f1b` | Links (slice 14). A model's file has changed: the change line at the top of the Design step's panel, *tray.stl has changed* with **Update** and **Ignore**, the mark on the model's row, and *Changed* with **Update** under Source in Properties. Then ignored: no line and no mark, Source still *Changed*, and the status bar still counts S27's warning |
| `f2` | After **Update**: the line reads what changed (*tray.stl: Z 12.0 → 16.5 mm · outline changed*) with **Undo**; Source is *Up to date* |
| `f3`, `f3b` | A file of several bodies: one it gained is offered (*1 new body*, **Add**, **Dismiss**), and two it lost are listed, their models left as they are |
| `f4` to `f7` | Source in each state: *Up to date*; *Not found* (nothing to show or open); *Not followed*, a network path, with the reason, *Update from file…* and the switch off; and a model with no file, with *Relink…* alone |
| `f10` | A project that records a program (`tray.command`) as a model's file: *Cannot be read*, **Open** off, *Show in folder* on |
| `f8`, `f9` | *Update automatically* waiting: the Export step's warning that the file has changed and is taken when the step is left, and the same warning's row in the Warnings drawer |

## What was looked at

Slice 7 was built by an agent, which read ten of these pictures (`a1`
light; `b1`, `b9`, `c3`, `d1` and `e1` dark; `c1`, `c2`, `e4` and `e6`
light) and checked the rest of the window's behaviour through the
accessibility tree (`crates/dreamcarve-app/tests/models.rs`). In those
ten:

- **The sheet reads in the Add picture sheet's idiom.** One line of
  facts, the preview, the choices, one primary button that says what it
  adds. Units' outline and its reason are in `status.error`, and the
  reason is under the control it is about. `b1`.
- **The preview is the model, lit as the Simulate step lights a
  stock**, in `sim.model`. `b1`, `b9`.
- **A mesh on the Viewport is its picture, tinted by height**, inside
  its outline, with the selection's handles on the outline. A heightmap
  is its own gray. `c1`, `c2`.
- **Properties fit the Inspector** at its docked width: the three sizes
  with their lock and its bracket, Top with Bottom under it, the two
  turns with their quarter-turn buttons, Reset, and how the mesh
  stands, above the placement fields. `c1`, `c3`.
- **The start screen holds five buttons and four cards** inside the
  Viewport's card. The first row is as it was: a size typed after
  *Draw from scratch* is laid towards the pointer, which rests on that
  button, and moving the button turned the book's first rectangle
  round. *New from model…* is under it. `a1`.
- **The Model layer** shows the model alone, pale, on the bed. `e4`,
  `e6`.

### Slice 14

Slice 14 was built by an agent too. It read `f1`, `f6` and `f9` light
and `f2`, `f3`, `f3b` and `f10` dark, and checked the behaviour through
the accessibility tree (`tests/models.rs`: the change line's two
statuses inside the step panel, never a dialog; **Update**, **Ignore**,
**Undo**, **Add**; the eight seconds; each state's words under Source;
which buttons are off; the switch; what was asked of the file system).
In those seven:

- **The change line is a `status.info` strip in place** above *Add
  drawing*, its primary button the one it is there for. The row's mark
  is the same `info` glyph, right of the name. `f1`.
- **After an update the strip holds what changed and Undo**, and wraps
  in the panel at its least width. `f2`.
- **Source sits under how the mesh stands**, above the placement
  fields: the path in the mono face, the state on one line with its
  glyph (a check, the info glyph, or the warning triangle), two rows of
  two buttons, the switch. A long reason wraps to two lines. `f1`,
  `f6`, `f10`.
- **The Export step's warning** is the warning banner between the
  readiness card and what blocks export. `f9`.

## What a person still has to look at

- The other 34 pictures, and every one of them against
  `experience.md`'s review checklist: the agent read pictures, it did
  not measure spacing, radii or contrast in them.
- **The relief is faint.** Its three-by-three of rises is 6 mm over
  60 mm, and reads weakly both in the 2D tint and in 3D. Whether the
  example should be a bolder shape is a matter of taste.
- **The sheet's preview while it is dragged**: turning is by a drag,
  which no still shows. The preview does not turn by itself (design,
  "Visual design").
- **Hovers**: the reason on a disabled Shape command, on the tool
  strip's buttons and on the Model layer with no model is a tooltip,
  checked by a test for the status bar's line and for the disabled
  state, not seen.
- **A model's picture while its instance is dragged** now follows the
  drag, as the outline does (fixed with slice 14, with a test of where
  the quad is placed): no still shows it. A corner handle now scales a
  model as a whole while its sizes' lock is closed.
- **Slice 14's pictures**: the 17 not read above; the strip's and the
  Source rows' spacing against `experience.md`; whether *Update
  automatically*, which wraps to two lines in the label column, should
  be worded shorter; and the S27 warning's text in the window, which is
  `check`'s and names `dreamcarve model update`.
- **Nothing that moves**: the change line appearing two seconds after
  the file is written, the line going after eight seconds, a change
  taken automatically. The tests step the window's clock; no person
  has watched it.
- **Open and Show in folder** were never run against a real file
  manager: the tests record what would be handed over. On Windows and
  Linux the commands were written from documentation, not run.
- **Windows and Linux**, which CI renders when the branch reaches
  `main`.
