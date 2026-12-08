<!--
Copyright 2026 The DreamCarve Contributors
SPDX-License-Identifier: Apache-2.0
-->
# Phase 7's review pictures (slices 7, 12, 14 to 18 and 20: the window, models, surface operations, links and gouges; sub-phase 7.7: two sides)

The window with a model in it, as the build draws it. The pictures are
written by the app, through wgpu, not drawn:

```sh
cargo test -p dreamcarve-app --test review phase7_review -- --ignored
```

76 scenes, each twice (`-dark-1x.png`, `-light-1x.png`), in a
1440 × 900 window (`a` to `e`, `g`, `h1`, `i`), a 1440 × 1100 one (`f`, so
the whole of a model's Properties shows) or a 1440 × 1250 one (`h2` to
`h15`, so the whole of an operation's editor shows with every group
open). The mesh in them is the start screen's relief
(`tests/fixtures/relief.dcv`), written out as an STL for the sheet to
read; the picture of heights is `tests/fixtures/photo/radial.png`. The
spoon of `i` is built by the tests (`common::spoon`): a dished bowl and
a handle with a rounded underside.

| Scenes | Show |
| --- | --- |
| `a1` | The start screen: *New from model…* in a row of its own under the four buttons of phase 5, and the Relief example as a fourth card |
| `b1` to `b3` | The model sheet on an STL: before its units are chosen (Units, a dropdown of five since 2026-12-06, reading *Choose the units*, outlined, the reason under it, *Add 1 model* off), after, and standing with Y up and flipped |
| `b4`, `b5` | A 3MF of two build items (*Add 2 models*, units from the file), and one whose extensions were ignored, with its notes |
| `b6` | A file that cannot be read: the reader's message |
| `b7` | A dropped PNG: still the Add picture sheet, with *Add as a model instead…* at its foot |
| `b8`, `b9` | The heightmap's sheet: waiting for a width, and ready, with its preview |
| `c1` to `c3` | The Design step with a mesh selected: its picture on the Viewport and its Properties; the lock opened and Z typed alone; and raised above the stock, Top marked with the warning |
| `c4`, `c5` | A heightmap's Properties, and the relief example as it opens |
| `d1` | The Shape menu and the tool strip with a model selected: the commands that change an outline are off |
| `e1`, `e2` | Simulate with the relief's one operation turned off: the model in the stock's outline, from Home and from the top, and nothing to play (taken again 2026-12-06) |
| `e5`, `e6` | Simulate on the relief example: the stock its cut-out leaves, and the Model layer on. Since 2026-12-06 the layer draws the model with the stock, so `e6` is the uncut slab with the model showing in the cut-out's slot and where its highest point meets the stock's top |
| `e3`, `e4` | The plaque with a model standing in it: the cut stock, and the Model layer on (`e4` taken again 2026-12-06: the block stands through the panel the Pocket cut into it) |
| `f1`, `f1b` | Links (slice 14). A model's file has changed: the change line at the top of the Design step's panel, *tray.stl has changed* with **Update** and **Ignore**, the mark on the model's row, and *Changed* with **Update** under Source in Properties. Then ignored: no line and no mark, Source still *Changed*, and the status bar still counts S27's warning |
| `f2` | After **Update**: the line reads what changed (*tray.stl: Z 12.0 → 16.5 mm · outline changed*) with **Undo**; Source is *Up to date* |
| `f3`, `f3b` | A file of several bodies: one it gained is offered (*1 new body*, **Add**, **Dismiss**), and two it lost are listed, their models left as they are |
| `f4` to `f7` | Source in each state: *Up to date*; *Not found* (nothing to show or open); *Not followed*, a network path, with the reason, *Update from file…* and the switch off; and a model with no file, with *Relink…* alone |
| `f10` | A project that records a program (`tray.command`) as a model's file: *Cannot be read*, **Open** off, *Show in folder* on |
| `f8`, `f9` | *Update automatically* waiting: the Export step's warning that the file has changed and is taken when the step is left, and the same warning's row in the Warnings drawer |
| `g1` | Gouges (slice 20). The plaque with a block standing across half of its square recess, which a Pocket cuts into: Result ▸ **Gouges** with its threshold and the row *Square recess · 1 place · 648.8 mm² · up to 6 mm*, the tint on the stock from Home, and *· 1 gouge* at the end of the step's summary line, in the error colour |
| `g2`, `g3` | The row clicked: its places framed from the Top; and with Uncut material on beside it, the recess's corners off the block in the warning colour and the two over the block, which are both, as gouges |
| `g4` | Layers ▸ Model on (taken again 2026-12-06): the block as it was to stay, with no tint, standing through the stock cut below it; the list and the count stay |
| `g5` | The threshold refusing 5 mm: the field keeps 0.1, outlined in `status.error` with its glyph, and the reason is its tooltip |
| `g6`, `g7` | The wedge with a Pocket across it: its gouge, and at a threshold of 2 mm *No gouges.* and a summary line that says nothing of them |
| `h1`, `h2` | Surface operations (slice 12). The Operations step's *Add* menu: in a project with no model, *Surface Rough* and *Surface Finish* listed, off, each with *needs a model* under it; with a model, both at the head of the menu |
| `h3`, `h4` | A new Surface Rough: no tool yet, the Tool row outlined as required; and its picker open, listing the end mill and the ball nose and saying why the others are not there |
| `h5` to `h7` | The Boundary: *Cut within*'s list open, with a tick on *frame*; the rough with every row a choice can show (Raster and its angle, a ramp and its angle, *Inside shapes* and its two lists); and an open shape taken from the selection, refused at the row, with the reason in its tooltip |
| `h8` to `h10` | A Surface Finish: the Strategy control, *Parallel* chosen, *Waterline* and *Constant scallop* beside it (slices 16 and 17); with a ball nose a Scallop height, the spacing it comes to read back under it, and no Stepover; *Slope from* and *Slope to*, empty (slice 15); *After roughing* off (slice 18). Then *Constant scallop* chosen with *After roughing* switched on, its Walls and Floors under it; and with an end mill a Parallel again, no Scallop height, and the Stepover |
| `h11` | The rough's stock-to-leave offer once a finish follows it: *“Surface Finish 1” follows with 3 mm ball nose…* with **Leave 0.3 mm**, under *Leave down* |
| `h12` | Target editing on the rough: a click on *frame*, which is no model, changes nothing and the bar says why |
| `h13`, `h14` | The finish set to *The whole stock*, past what the rough clears: the warnings' count on its row and in its editor's header, and in the Warnings drawer, on the finish, `surface_frees_model` (since 2026-12-06: the relief is as thick as its stock, and a cut over the whole stock goes round it to the stock's bottom) above `surface_finish_outside_rough`, whose row is the next down the list |
| `h15` | The Export step with the two operations enabled: *Ready to export*, the finish-past-rough warning among its five, an estimated time, and the two programs it writes, one a tool |

| `i1`, `i2` | A model drawn as its own triangles (2026-12-06). The model sheet on a spoon: its preview from above, the bowl dished, and dragged to look from below, the bowl's and the handle's undersides rounded |
| `i3`, `i4` | Simulate with no operation: the spoon standing in the stock's outline, from Home and from under the bed |
| `i5`, `i6` | The spoon with a cut-out round it and Layers ▸ Model on: at 100 % Stock opacity the stock hides the spoon but for its rim and the top of its handle, which lie in the stock's top, and the uncut stock still fills its bowl; at 30 % the whole spoon is seen in the veil |
| `i7`, `i8` | The same from under the bed: through the veil, the spoon's rounded underside; and at 100 % the stock's own underside, with the cut-out's slot through it and the spoon hidden inside |
| `j1`, `j2` | Two sides (sub-phase 7.7), on the test part: DreamCarve's generated spoon as the quick start makes it (`tests/fixtures/book/spoon.dcv`), in a 1440 × 1000 window. The Stock step: Sides *Two* (off, with the reason), Turned over *Left to right* with its diagram, what stays put for work zero at the centre, *Hole diameter* and **Add alignment holes**; then *Front to back* |
| `j3`, `j4` | The Design step with the spoon selected: Properties with *Centre in thickness* and *1.50 mm of stock above the model, 1.50 mm below it*; on the Top side and on the Bottom side (the stock mirrored end for end in its cooler fill, the dashed flip line, the chip and the switch at the bottom right) |
| `j5`, `j6` | A model tab selected from the Bottom view (Width, Thickness, Position, what leaves it standing); the Tab tool armed over the four tabs |
| `j7`, `j8` | The Operations step: the top side's Drill, rough and finish; the bottom side's two, *Finish the bottom* open on its Boundary group with *Past the edge line* 2 mm |
| `j9` | Program Details: the top side's programs, the turn's row, the bottom side's |
| `j10`, `j11` | Simulate at the turn (the knob on the mark, the turn's row, the bottom's rows dimmed), and played on to the end, the view gone to the Bottom view: the spoon's underside, the cut open through but at the four tabs |
| `j12` | The spoon with its tabs taken away: the error strip at the head of *Rough the bottom*, naming the spoon, with **Place tabs** |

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

### A model as its own mesh (2026-12-06)

The agent that built it read `i1` dark, `i2` light, `i3` dark, `i4`
light, `i5` dark, `i6` light, `i7` dark, `i8` light, `e1` dark, `e4`
light, `e6` dark and `g4` light, and the book's `relief-01-sheet`.

- **The underside is there.** `i2` and `i4` show the bowl as the lower
  half of an egg and the handle as a round bar, lit from below so the
  curve reads; `i1` and `i3` show the dish from above. A purchased
  spoon model (not in the repository, and in no picture here: every
  picture is of the generated spoon) was drawn through the same harness: from the Front its
  profile is a shallow S with no flat anywhere, and from below it is
  the back of a spoon.
- **With the stock, the picture is what is left against what was
  wanted.** `i5`: the slot of the cut-out, the stock's grey-blue top,
  and in it the pale rim and handle; `i6`: the spoon whole in a veil.
- **Looks wrong, or might.** In `i5` the edge between the pale rim and
  the stock over the bowl is ragged for a cell or two: there the dish
  falls away from the stock's top through the cell and a half within
  which stock is drawn as the model (design, "Seeing a model"). In
  `e6` the Model layer on a job that only cuts the model out shows
  almost no model, because the uncut slab covers it: true, but a
  person turning the layer on to *see the model* has to lower Stock
  opacity, which the layer's tooltip and the book now say. In `i7`,
  dark, the veil over the dark card is itself dark, and the spoon is
  the only light thing in it. From below the stock's underside is one
  flat shade, since no light of the rig reaches it.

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

### Slice 20

Slice 20 was built by an agent as well. It read every `g` picture in
one theme at least (`g1`, `g3`, `g4`, `g5` and `g7` dark; `g2`, `g5` and
`g6` light) and `e1` dark, `e3` and `e5` light, which changed with it,
and checked the behaviour through the accessibility tree and a rendered
frame (`tests/models.rs`: `the_model_layer_and_the_gouge_list`,
`a_frame_tints_a_gouge_and_the_gouge_wins`). In those:

- **The count is the one coloured thing in the panel's head**, after
  the time, in `status.error`'s text colour; the step's mark on the
  rail is still its tick. `g1`, `g6`.
- **Gouges sits between the facts and Uncut material**: a small
  caption, *Deeper than* with its field, the rows, the note. A row
  wraps to two lines at the panel's least width. `g1`.
- **The tint reads as the error colour on the grey-blue stock in both
  themes**, on floors and on the walls beside them, and is told from
  uncut material's amber where the two meet. `g2`, `g3`.
- **The earlier scenes now say what the check finds**: the plaque with
  the relief standing in its Panel has *Panel · 1 place · 292.3 mm² ·
  up to 3.99 mm* and *· 1 gouge* (`e3`); the relief example has *No
  gouges.* (`e5`, and the same from `dreamcarve simulate` down to a
  threshold of 0.02 mm); the model with no operation has *No gouges.*
  too, nothing being cut (`e1`).

Only the `e` pictures and the new `g` ones were written by this slice:
the run also rewrote 28 of the other pictures (`b`, `c`, `d`, `f`) with
different bytes,
and those were put back as they were committed.

### Slice 12

The window half of slice 12 was built by an agent as well. It read
every `h` picture in one theme at least (`h1`, `h3`, `h4`, `h5`, `h7`,
`h9` to `h12` and `h15` dark; `h2`, `h6`, `h8`, `h13` and `h14`
light), as crops of the panel each is about and not as whole windows,
and checked the behaviour through the accessibility tree
(`tests/surface_ops.rs`). In those:

- **Both editors are the existing Inspector**: Setup, then Depth,
  Strategy, Boundary (a group of its own, new with this slice), Entry
  and leads, Order and Heights, each closed with its summary until
  opened. Nothing in them is a dialog. `h6`, `h8`.
- **A row a choice does not use is not there**: no Raster angle for
  Offset, no ramp or helix values for a plunge, no lists for *Around
  the model*, no Scallop height for an end mill, no Stepover under a
  scallop height. `h3`, `h6`, `h8`, `h10`.
- **Strategy is three cards under its row**, each a diagram over its
  name: lines inside an outline, a map's contours crowded to one side,
  an outline repeated at one spacing. The two that are not built are in
  the disabled colours, say so under their names, and take no click.
  `h8`, `h9`.
- **The offer is the `status.info` strip** the change line uses, under
  the second of the two fields it would set, with one button that
  names the value. `h11`.
- **Surface operations are exported**: with both enabled the Export
  step reads *Ready to export* and names its two programs, and the
  finish's warning is counted on its card, not an error (`h15`). This
  picture was made again when the slice's two halves were joined and
  the safety pass knew a surface operation's material; until then the
  step said, as one error of the project's, that this build did not
  export surface operations, and its picture
  (`h15-export-surface-not-exported`) is gone with the message. The
  joining agent read the new one in the dark theme, whole.

Only the `h` pictures were written by this slice, and only `h15` by
the join; the pictures of the other scenes that the run rewrote with
different bytes were put back as they were committed.

### Slices 15 and 16, taken again

`h8` to `h10` were taken again once the slope range and Waterline were
built, by the agent that brought the book up to them, which read `h8`
and `h10` light and `h9` dark, whole. The Strategy control has
*Waterline* as a card like *Parallel*, only *Constant scallop* in the
disabled colours; *Slope from* and *Slope to* stand empty under
Direction; `h9`'s pointer is on *Constant scallop*, as the scene's
code had it since slice 16, and its tooltip covers the *Depth* heading
below the cards. The end mill's Parallel (`h10`) still breaks its passes
over the relief's rises, with a plunge circle at each new start, but
far fewer than slice 12's picture showed: the Parallel's code changed
in slices 15 and 16, and whether the breaks left are all needed is for
a person to judge. The status bar no longer counts an error. The run's other
pictures were put back as they were committed.

### Slices 17 and 18, taken again

`b5` and `h8` to `h10` were taken again after slices 17 and 18 were
merged, by the merging agent, which read `b5` dark, `h8` and `h10`
light, `h9` dark, `h11` light, `h12`, `h13` and `h14` dark, whole. The
old `h9`, the pointer on *Constant scallop: not available yet*, is gone
with the message: no strategy is unavailable now, and the scene is
`h9-surface-finish-constant-scallop-cleanup`. `b5` shows the
`extensions-declared.3mf` fixture that took the refused file's place
on 2026-12-02: four warnings, *Add 1 model*. In the `h` pictures all
three Strategy cards are live, and *After roughing* is a switch under
*Slope to*. `h6` and `h11` to `h14` changed with them and were kept:
the panel's new cards and switch, and the finish's toolpaths drawn
(the status bar of `h6` no longer counts an error; that picture was
older than the export of surface operations). The run's other
pictures differed only by a few hundred pixels of text antialiasing
and were put back as they were committed.

What looks wrong, or may: in `h9`, switching *After roughing* on for
the 3 mm **ball nose** asks for Walls and Floors, and a ball nose
cleans walls only, so the finish is refused at once
(`surface_cleanup_cutter`: the header's error mark, the row's, *1
error* in the status bar) while neither Floors' checkbox nor the
switch is marked in the panel. Whether the switch should ask for walls
alone with a ball nose, and the refused pass be marked at its row, is
for a person. In `h12` the target-editing bar's refusal reads in the
bar's green, as its instruction did. `h10` still breaks the end mill's
Parallel passes over the relief's rises with a plunge circle at each
start, as noted above.

Fixed after that review, and `h9` and `h12` taken again (read light and
dark, whole): with a ball nose *After roughing* asks for the walls
alone and the panel has no Floors switch, so `h9` shows the finish's
passes and no error (the status bar: 2 warnings, 2 hints); and the
target-editing bar draws a refused click in the error colours, its
tint, rule, `circle-x` and red sentence, in place of the accent's
green. The run's other pictures differed only by antialiasing and
were put back.

### Slice 21, taken again

`h8` to `h15` were taken again at the exit audit (2026-12-02), since
slice 21 changed where the preview marks a finish's start: only where
the finish comes down from a rapid, where every step down a slope was
one before. The agent read `h8` light, `h9` dark, `h10` light, `h13`
dark and `h15` light, whole. The clusters of circles over the relief's
rises in `h9` and `h10` are gone: `h9`'s Constant scallop shows two
starts, and `h10`'s end mill Parallel no longer breaks its passes over
the rises. The column of circles left along the left edge in `h8`,
`h10`, `h13` and `h15` is one start a pass: Direction is
*Conventional*, so every pass is cut from the same end and the bit
lifts and comes down again for each, as the program does. `h11`, `h12`
and `h14` show the same finish beside other panels. The run's other
pictures differed only by antialiasing of text and were put back as
they were committed.

## What a person still has to look at

- **A model as its own mesh (2026-12-06)**: turning the sheet's
  preview and the Simulate view with a real pointer, under the bed and
  back, which no still shows; whether the Model layer at 100 % Stock
  opacity (the stock hides the model: `e6`, `i5`) is the reading wanted
  or the layer should lower the stock's opacity by itself; the ragged
  rim in `i5`; a large file (the tests' largest is 9 120 triangles; the cap is
  2 000 000) for the pause when
  its triangles are first sent; and a GPU other than this Mac's.

- **Slice 12.** Whether the three diagrams read as their strategies at
  40 px, the Waterline's most of all (`h8`). Whether *Not available
  yet* under two of three cards is too loud for a control whose other
  choices arrive within the phase. The Add menu with a model shows
  *Select shapes to add an operation* above two kinds that need no
  shape selected (`h2`): true of the kinds below the divider, odd above
  the two it does not apply to. The refusal's tooltip named the file's
  field (`boundary.shapes.keep_out cannot be set: …`) before the
  reason, with the help stacked under it (`h7`): fixed, the reason
  alone, and `h7` taken again. The target-editing bar's
  refusal replaces its instruction until the next click (`h12`):
  whether both should show. A drag-marquee in target editing, the
  picker's hover states and the lists' keyboard use are not in a still.

- **Slice 20.** Whether the tint is strong enough on a shallow gouge
  seen from Home in the light theme (`g6`), and whether a red patch on
  a wall reads as a gouge of the wall or of the floor beside it (`g2`).
  The threshold's two tooltips, the reason and the label's help, stood
  one under the other over the row below (`g5`): fixed, a marked field
  has one tooltip, its problems, and `g5` taken again. *No gouges.* and the note stand in the field's
  column under the threshold, as uncut material's do (`g7`, `e5`):
  whether the pair should start at the panel's left edge instead.
  Whether a model with no operation should show the Gouges group at
  all (`e1`). A click on a row (the frame eases in the app; the still
  is its end), and the hover on a row, are not in a still.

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

## Sub-phase 7.7 (2026-12-07)

The `j` scenes were added by the agent that finished slice 36, which
read every one of them in one theme at least (`j1`, `j3`, `j5`, `j7`,
`j8`, `j10` dark; `j2`, `j4`, `j6`, `j9`, `j11`, `j12` light) and crops
of `j1` in both. The rest of the run's pictures were not written into
this folder (the run went to a scratch folder, `DC_REVIEW_DIR`).

- **Fixed after the first take:** the flip cards' names ran over their
  cards' borders at the Stock step's narrowest column (*Front to back*,
  and *Left to right* in the medium face). A name that does not fit is
  now set on two lines and both cards grow
  (`widgets::side_switch::tests::each_name_is_inside_its_card`).
- **The two new colour tokens** were measured against the 3:1 rule for
  marks (`experience.md`, section 11): `viewport.flip_line` 4.7:1
  (light) and 7.4:1 (dark) on `viewport.stock.bottom`, and at least
  4.9:1 and 7.5:1 on the flip diagrams' cards. `viewport.stock.bottom`
  is a fill, 1.06:1 and 1.15:1 on the Viewport, as the top's fill is.
- **Looks wrong, or might, not fixed:** in `j11` (both themes) a thin
  dark line stands on the handle at the work zero, on the stock's face
  seen from below: most likely the parked tool drawn through the stock;
  in `j3`, `j4` (and the committed `c1`) Properties head a model with
  *Model* twice; in `j5` a model tab's Position reads the project's
  coordinates from the bottom-left corner (10, 40) on the Bottom side,
  where capability 156 has the read-out in the side's own frame (it is
  not clear 156 covers Properties); the Sides row is off with the first
  reason only (*Finish the top* has Past the edge line set) though the
  bottom side's operations are reasons too; the subtitle *5 operations*
  counts both sides while the list shows one. The underside's lighting
  (`j11`) reads: the bowl's curve shows, the slots are dark (light
  theme: the window behind).
- **For a person:** the pointer shapes on the handles and the sign of a
  rotation's read-out on the mirrored view, the view turning with the
  playback (a still shows its end), the tool from below while it cuts.

## Taken again, 2026-12-06 (after the boundary, the units and the mesh display were joined)

Every scene was written again by `phase7_review`; 102 of the 128
pictures changed and are committed, the other 26 (`b4`, `b5`, `e1`,
`e2`, `e4`, `e6`, `g4`, `i3` to `i8`) came out byte for byte as they
were. What changed in them: the Units dropdown (`b1` to `b3`, `i1`,
`i2`); *Boundary To the model's edge* as a new operation's default
(`h3` to `h12`); the editor's kind heading and the Simulate step's
Stock opacity row from `main` (`c`, `d`, `e3`, `e5`, `f`, `g`, `h`);
and the two warnings of 2026-12-06, `surface_frees_model` and
`surface_no_room`, in the counts of `h6` and `h13` to `h15`. Looked
at, light: `b1`, `b2`, `h3`, `h6`, `h14`, `h15`, `e5`, `g1`, `i1`.
`i1` still catches the status bar's *Checking…* while the sheet is
up, as before.
