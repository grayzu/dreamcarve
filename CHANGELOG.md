# Changelog

All notable changes to DreamCarve are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
the rule in the roadmap: `0.N.0` marks the end of phase N, and fixes between
phases bump the patch number. `0.N.0-alpha.K` is a pre-release for testers
before that; its changes are those under Unreleased.

## [Unreleased]

### Added

- **Two-sided machining: carve a part from both faces.** A project's
  stock can now be cut from two sides: set **Sides** to **Two** on the
  Stock step and say how the stock is turned over, **Left to right** or
  **Front to back**. Every operation belongs to the top side or the
  bottom side; the **side switch** (Top, Bottom) on the Operations,
  Simulate and Export steps and over the Viewport shows each side as
  the stock lies on the machine, mirrored across the flip line, and a
  row's menu moves an operation to the other side with its settings.
  Surface Rough and Surface Finish cut a model from above on the top
  side and from below on the bottom side; with *To the model's edge*
  each side cuts round the model down to its **edge line**, where the
  two meet (on an upright wall, the middle of the stock's thickness,
  or the end of the wall nearest it), and **Past the edge line**
  overlaps them or stops short.
  **Tabs on a model** hold the part: bridges of stock, with a width and
  a thickness about the edge line, that every surface operation of
  both sides leaves standing, and that a model keeps through an update
  from its file and on a copy. **The part is never left loose**: a
  model that both sides cut round and that no tab or skin holds is an
  error on the operation that would free it, and nothing is exported
  for either side, with or without `--side`; one tab is the warning
  `part_on_one_tab`, a bottom-side rough listed before the top side's
  finish is `side_order`, and a project with no alignment holes gets
  the hint `no_alignment_holes`, all in `check` and the Warnings
  drawer. In the window
  the Tab tool places a model's tabs on its outline from either side,
  each with its **Width** and **Thickness** in its panel; a surface
  operation's **Boundary** group has **Past the edge line**; and the
  operation that would free a part says so at the head of its editor,
  with **Place tabs**. **Add alignment holes** puts pairs of
  holes, mirror images across the flip line, and a top-side Drill for
  them; **Center in thickness** leaves as much stock above a model as
  below it. `dreamcarve sides set`, `sides move` and `sides holes`,
  `model set --center`, and `tabs add`, `tabs list` and `tabs clear
  --tab` for a model's tabs do the same from the command line (no
  command adds an operation: that is still an edit to the file). The
  Simulate step cuts both faces, stops at *Turn the
  stock over*, looks up at the underside with the **Bottom** view
  (key 9), and lists uncut material and gouges a side, then what is
  open through and the thinnest left between the sides;
  `dreamcarve simulate` reports the same and writes a picture a side
  (`--side` for one). The work zero is set once for both sides, and
  every program says when to turn the stock over and that only Z zero
  is set again. A Photo V-Carve is cut from the top side only, and a
  heightmap is its flat base seen from below. New in the book: the
  chapter *Two-sided machining* and the quick start *Carve a spoon from
  both sides*, on `spoon.stl`, DreamCarve's own generated spoon (250 ×
  60 × 22 mm, in `tests/fixtures/book/`), whose command-line steps run
  as a test and whose project is the sub-phase's test part. Not yet
  checked: parts made only of 2D shapes, and a model whose neighbor in
  the same operation has a tab pointing at it
  ([Two-sided machining](docs/book/src/user-guide/two-sided.md),
  [ADR-0003](docs/adr/0003-heightfield-only-3d.md)).

- **Programs a side: the flat operations cut both faces.** A Profile,
  Pocket, Drill, Bore, Engrave, V-Carve or Inlay on the bottom side of
  a two-sided project is now cut. `export` writes one set of programs a
  side, named `<stem>-top-<k>-T<n>` and `<stem>-bottom-<k>-T<n>`, the
  top side's first; no program holds moves of both sides, and each says
  its side and how the stock lies in its header. A bottom-side program
  is written for the stock turned over about its flip line, from the
  same work zero, with depths from the face that is up; a hole drilled
  from both sides meets itself, and a climb cut stays a climb cut. The
  report says when to turn the stock over and that only Z zero is set
  again. `export --side top|bottom` writes one side's programs. Each
  side's programs are checked against the stock as it lies. A Photo
  V-Carve on the bottom side is refused by name
  ([Programs by side](docs/book/src/user-guide/post-processors.md#programs-by-side)).

- **The project file holds two sides.** The first part of two-sided
  machining: a project's stock can say it is cut from both faces and
  how it is turned over (`stock.sides`), an operation and a placed tab
  can be on the bottom side (`face`), a surface operation can say how
  far past the model's edge line it cuts (`past_edge_mm`), and a model
  can have tabs of its own (`model_tabs`). `check` reports what is wrong
  with them: anything of the bottom side in a project with one side, a
  model that reaches out of a two-sided stock (an error there), a model
  tab that is not on a model or is too thick, a Photo V-Carve on the
  bottom side. The format
  version is still 33, and a project with one side saves the same file,
  byte for byte: each new field is left out when it says nothing
  ([The project file](docs/book/src/user-guide/project-file.md#two-sides)).

- **A model is drawn as it is.** The model sheet's preview and the
  Simulate step draw a mesh as its own triangles, with its underside
  and its overhangs, where they drew what could be seen from above (a
  spoon had a flat bottom). **Layers ▸ Model** now draws the models
  together with the cut stock: an opaque stock hides what it covers, a
  model shows where the cut has reached it, and with **Stock opacity**
  lowered the whole model is seen inside what is left. With no
  operation enabled the models stand in the stock's outline. A view
  that shows a model can be dragged under the bed to look from below.
  What is cut is unchanged, and so is every program: an operation
  still works from a model's height seen from above, and an overhang
  is still cut as a wall
  ([Models](docs/book/src/user-guide/models.md),
  [Simulation](docs/book/src/user-guide/simulation.md#the-model-layer),
  [ADR-0003](docs/adr/0003-heightfield-only-3d.md)).

- **Surface Rough and Surface Finish: carve a 3D model.** A Surface
  Rough clears the stock above one or more models in levels, adding a
  level at every flat, and leaves a skin for the finish; a Surface
  Finish follows the surface with the bit's own shape (ball nose,
  tapered ball nose, end mill or V-bit), spaced by a scallop height or a
  stepover, in one of three strategies: **Parallel**, straight passes at
  an angle; **Waterline**, level rings round the model for steep sides,
  with flats and tops filled and *Adaptive* rings on shallow slopes; and
  **Constant scallop**, passes spaced along the surface so the ridges
  are about as high on steep parts as on shallow ones. **Slope from**
  and **Slope to** limit a finish to the steep or the shallow parts, so
  a Waterline and a Parallel can share a model with no gap and no
  overlap, and **After roughing** begins a finish with a pass along the
  walls and over the floors of the rough's terraces (walls with an end
  mill or a ball nose, floors with an end mill). Both take a boundary (*To the
  model's edge*, the default; *Around the model, down to its base*;
  *The whole stock*; *Inside shapes* with shapes to keep out
  of). **To the model's edge** cuts the model and the margin its tool
  needs round it, and outside the model's outline never below the
  model's rim, the height it has at its edge seen from above: nothing
  is cut round upright sides, a rounded edge is cut round down to its
  widest line, and no surface operation cuts a part out of its stock;
  a Profile with tabs does that. *Around the model, down to its base*
  is the boundary that cuts the margin to the model's bottom. Both
  keep other models, a recess's walls and a cut-out's tabs, and
  export on all six post-processors with no arcs fitted. The safety pass
  reads every written line again: never below the stock bottom or the
  floor, never into the model, never into kept material, and no move
  going down faster than the plunge rate (S23 to S26). A finish that
  reaches past what the roughs before it clear is warned of
  (`surface_finish_outside_rough`)
  ([Surface Rough](docs/book/src/user-guide/surface-rough.md),
  [Surface Finish](docs/book/src/user-guide/surface-finish.md)).
- **Gouges in the Simulate step.** In a project with a model, Result ▸
  **Gouges** tints and lists every place the finished stock is cut more
  than a threshold (0.1 mm; 0.02 to 2 mm) below what must stay, by the
  operation that cut it, and the step's summary line counts them.
  **Layers ▸ Model** shows the models in place of the stock. Uncut
  material now compares a Surface Finish's area with the model.
  `dreamcarve simulate` reports gouges, with `--gouge-over <MM>`. Not a
  warning and not a gate on export
  ([Simulation](docs/book/src/user-guide/simulation.md#gouges)).
- **The book for phase 7.** Three quick starts, *Carve a relief*, *Carve
  a lake from a picture* and *Design in a 3D modeler*, each run by the
  test suite as written; new chapters Models, Linked models, Surface
  Rough and Surface Finish; a 3D section in Safety. The modeler recipes
  have not yet been run with the programs they name.

- **Models in the app.** **New from model…** on the start screen,
  **Add model** on the Design step, the File menu's two model items and
  a dropped STL, OBJ, 3MF or TIFF open the **model sheet**: the file's
  facts, the model in 3D as it will stand (drag to turn it), and what
  the file does not say: units for an STL or OBJ (never guessed:
  millimeters, centimeters, meters, inches or feet, `--units
  mm|cm|m|inch|ft`, with the size the choice comes to and a hint when
  it is under 1 mm or over 3 m), which
  axis is up and a flip, and for a picture of heights its width, Top,
  Depth, Invert, Curve and Smoothing. A PNG or JPEG is a model
  only when asked (*Add as a model instead…*). A file of several bodies
  adds one model a body, as a group. A model's Properties hold its size
  (locked or Z alone), its Top, turns about X and Y, and a heightmap's
  settings; the Viewport draws it shaded and tinted by height, and the
  Simulate step's **Layers ▸ Model** shows it in 3D before any
  operation. A heightmap's surface continues flat at its picture's edge
  height outside its rectangle, so a finish *Around the model* leaves
  the margin at the shore's height. A 3MF that requires an extension
  DreamCarve does not read is refused, naming it, as the 3MF
  specification says; one that only uses one is read, with a note
  ([Models](docs/book/src/user-guide/models.md)).
- **The app notices when a model's file changes.** While a project is
  open the app looks at each model's file when the window gains the
  focus and every two seconds while it has it. A file that has changed
  is offered in place on the Design step, *tray.3mf has changed* with
  **Update** and **Ignore**; Update is one undo step, keeps the model's
  placement and operations, and says what changed. A model's Properties
  gain **Source**: its file's path and state, *Show in folder*, *Open*,
  *Relink…*, *Update from file…* and the *Update automatically* switch,
  which takes a change without asking, never while the Export step is
  open. A network path, a device path and a path that leaves the
  project's folder are never opened unasked and are warned of
  (`model_source_not_followed`); *Open* is offered only for a model
  file the app has read.
- **`dreamcarve model update` and `model relink`: a model follows its
  file.** A model remembers the file it was read from. Export it again
  from the modeling program and `dreamcarve model update <project>`
  replaces the model and keeps what you did to it: its place on the
  stock, its top, its turns, its scale (a tray made 4 mm deeper is 4 mm
  deeper on the stock) and the operations that cut it. It prints what
  changed, reports a body a file has gained (`--add-new` adds it) or
  lost, and writes nothing when nothing changed. `model list` shows
  whether each file is the `same`, `changed` or `not found`; `model
  relink <project> <model> <file>|--none` points a model at a moved
  file or forgets it; `model set --follow on|off` sets the app's
  *Update automatically* switch. `check` and `export` warn of a file
  that has changed and has not been taken (`model_source_changed`): the
  program is always made from the model the project holds. A project
  from someone else cannot make DreamCarve open a file you did not
  choose: a recorded network or device path, or one that leaves the
  project's folder, is never read unasked (`model list` says *not
  followed*), and `model update <project> <model> --from <file>`
  updates such a model from a file you name
  ([Command reference](docs/book/src/user-guide/overview.md#dreamcarve-model)).
- **`dreamcarve model`: add a model to a project.** `model add
  <project> <file>` reads a mesh (STL, OBJ or 3MF) or a picture of
  heights (PNG, JPEG or TIFF) and places it with the file's origin at
  the stock's bottom-left corner and its highest point at the stock top;
  `model list` shows each model's name, kind, size and source file;
  `model set` changes a model's size, its depth below the stock top,
  how a mesh stands (units, up axis, flip, turns) and what a
  heightmap's brightness means. An STL or an OBJ does not say what its
  units are, and DreamCarve does not guess a size: `--units mm|inch` is
  required for one. `dreamcarve init` on a model starts a project with
  the stock sized round it and as thick as the model is tall. A Profile
  can cut round a model's outline, with tabs, as round any shape
  ([Command reference](docs/book/src/user-guide/overview.md#dreamcarve-model)).
- **Models in the project file (phase 7, project format 33).** A
  project can hold models, meshes and heightmaps, each stored in the
  file with where it came from, and two operations that name them,
  Surface Rough and Surface Finish. A format 32 project opens unchanged and saves with an empty
  list of models and nothing else new
  ([The project file](docs/book/src/user-guide/project-file.md#models)).
- **Twins and Through (0.7.1, project format 34).** A depth can now be
  a number, **Through**, **Leave** (what stays under the cut) or **To
  the middle** of a two-sided stock, from the depth field's ⋯ menu or
  typed as words; one resolver gives every operation its depth. An
  operation can have a **twin** on the other side kept equal to it:
  *Copy to the other side*, *Link to…*, *Unlink* and *Delete both* on a
  row's menu, and `sides copy|link|unlink` on the command line. Two To
  the middle cuts overlap by twice the through-cut allowance. The
  never-loose check now covers parts made of drawn shapes in two-sided
  projects (`shape_loose`, S36); a cut-out reaching the stock's edge is
  exempt and a Profile's tab request counts as tabs
  ([Two-sided machining: twins](docs/book/src/user-guide/two-sided.md#twins)).
- **Contour heightmaps (0.7.1).** A model can be made from an SVG's
  filled regions, kept as vectors: each region a terrace at its height,
  with Top, Depth and Invert, evenly spaced heights or a per-region
  table, a band margin and Rest. A Surface Rough's levels land on the
  terraces (S31); the model has its sheet, Properties and CLI, and is
  read again by Update from file. From below in a two-sided project it
  is its flat base. A quick start builds a generated pond
  ([Models: contour heightmaps](docs/book/src/user-guide/models.md#contour-heightmaps)).
- **Both ways (0.7.1).** A Profile's **Alternate direction** cuts an
  open path's passes back and forth, the last pass in its Direction,
  with no lift between. The Surface Finish panel shows how long a
  Parallel finish spends lifting between passes when it is a good part
  of the time, and says that *Both ways* links most of them; Surface
  Rough's and Pocket's Direction now say that raster lines go back and
  forth whatever it is ([Profile](docs/book/src/user-guide/profile.md),
  [Surface Finish](docs/book/src/user-guide/surface-finish.md)).
- **Rest roughing (0.7.1, project format 34).** A Surface Rough can
  rest on an earlier one: with **Rest of** set (`rest_of` in the file,
  left out when unset) it cuts, level by level, only what the earlier
  rough's bit could not reach, with its own smaller bit: inlets
  narrower than that bit and the corners its round leaves, each inlet
  from the top of its material down, by area nearest first. Right-click
  a Surface Rough and choose **Add rest rough** to make one in one step,
  choosing only its bit. Chains work (1/4 in, then 1/8 in, then 1/16
  in). It relies on the earlier rough for how much it cuts, never for
  where it moves: below the stock top every move is a feed inside its
  own areas, which the export safety pass checks (safety rule 26, S37), and its
  programs, the export, the setup sheet and Program Details say which
  rough must be cut first. A finish's *After roughing* passes follow the
  walls a rest rough opened. New: the error `surface_rest_of_invalid`
  and the hint `rest_rough_slots` ([Surface
  Rough](docs/book/src/user-guide/surface-rough.md#rest-roughing)).
- **An inlay in a carved surface (0.7.1).** A V-Carve and an Inlay can
  be cut *on the model's surface*: every depth is measured straight
  down from the relief as its last Surface Finish cut it, the walls stay
  inside the design on a slope (S35), and a design over a slope too
  steep for the bit, off the model, or before the finish is refused by
  name. The Inlay's male carves the relief's surface turned over into
  its board with the relief's own rough and finish (Raise, Surface
  margin, an optional clean-up pass, the board's size worked out), and
  is centered on its board. The stock's programs stop at a **glue-up**
  (glue the plug in, saw its back to the stock top): the programs after
  it are named `-glued-`, say so in their header, and are checked
  against the plug standing solid to the stock top (S34); the
  **flush-up** runs the relief's rough and finish again over the plug,
  the finish on its original lines. Program Details, the export summary
  and the setup sheet print the glue-up's step; Simulate stops once at
  the glue-up with that step and fills the plug to the stock top;
  `export --glue-up before|after` writes one part; Flush up off with
  nothing after is `glue_up_nothing_after`. In the window the Inlay has
  a group of its own, *On the model's surface* (the models, Raise,
  Surface margin, Clean-up pass, Flush up, and lines giving the pocket
  floor, the slope against the bit, the male board needed and where
  the plug's back stands), a V-Carve the switch and the models, each
  refusal under its row, and the Operations list a *Glue-up* divider
  after the Inlay
  ([Inlay: an inlay in a carved surface](docs/book/src/user-guide/inlay.md#an-inlay-in-a-carved-surface)).

### Changed

- **US spelling.** The window, the command line's help and messages,
  the setup sheet and this book are in US spelling: **Color**,
  **Center in thickness**, gray, counterclockwise, millimeters. What a
  file or the command line takes is spelled the US way too, and the
  British spelling still reads: a project writes work zero at the
  stock's center as `"center"` and a text's alignment as `"center"`
  (`"centre"`, which version 33 and earlier wrote, reads the same); a
  contour heightmap writes `group_by` `"color"` and each path's `color`;
  `gui.toml` writes `color` and the `center` alignment and snap kind,
  and reads a file an earlier build wrote; `model set` takes `--center`
  and `--group color`, and `--centre` and `--group colour` still work.
  The warning `image_colour_converted` is now `image_color_converted`.

### Fixed

- **The app no longer aborts on macOS while a file dialog is open.**
  Dragging a file or moving the pointer over the part of the window the
  dialog did not cover, or resizing the window, could stop the app with
  "tried to handle event while another event is currently being
  handled". Every file dialog now runs on a thread of its own, outside
  the window's frame; the window is dimmed and takes no input until the
  dialog closes (#731).
- **SVG import no longer crashes on a deeply nested file.** A file
  nested 100,000 groups deep overflowed the stack and closed DreamCarve,
  and an element with tens of thousands of attributes took seconds to
  minutes to read (60,000 took 7.8 s). Import and image prep now scan
  the file before reading it and refuse, by name, elements nested more
  than 256 deep, an element with more than 256 attributes, a file that
  declares its own entities or document type rules (which could expand
  into a far deeper or larger file), markup that never ends, and a
  compressed SVGZ, which was never read but was inflated and parsed
  before being refused.

## [0.6.0] - 2026-12-02

Phases 3 to 6: V-Carve and Inlay, the desktop app, drawing and editing in
it, and the simulation of the cut. Phases 3 to 5 had no release of their
own; the pre-releases for testers (`0.4.0-alpha.2`, `0.5.0-alpha.1` and
`0.6.0-alpha.1`) recorded their changes under Unreleased, and they are all
here.

### Added

- **Copies are cut as the original is, and linked copies change
  together.** Every kind of copy (Duplicate, Paste, an Alt-drag, an
  array, a mirror that keeps its original) is added to every operation
  that cuts its original, and to an Inlay's boundary that holds it, and
  gets the original's tabs, in the same undo step. A new option,
  **Linked Copies**, on by default, kept in `gui.toml` and found in the
  tool strip's **Sketch options** and in **Shape ▸ Linked Copies**,
  makes Duplicate, Paste, arrays and mirrors make linked copies; off,
  each copy has an outline of its own. An Alt-drag always makes a linked
  copy, and the Array and Mirror tool bars have a **Linked Copies**
  choice for that array or mirror alone, which starts at the option and
  leaves it as it was. Linked copies share a resize (W or H, a handle),
  the operations that cut them, their tabs, their top and bottom and
  **Construction**, each copy keeping its own place, turn, mirror side,
  name, eye, padlock and group; a stretched linked rectangle, circle or
  slot stretches every copy, where it was refused. **Make Unique** keeps
  a copy's operations and tabs. Projects open unchanged; linked copies
  that already differ stay so until one of them is changed. Nothing in
  the project file is new
  ([Copies, arrays and alignment](docs/book/src/user-guide/copies-and-arrays.md#linked-copies)).
- **Stock opacity in the simulation.** The Simulate step's **Display**
  section has a **Stock opacity** slider, 10 % to 100 % in steps of
  5 %, 100 % at first. Below 100 % the stock is a veil over the bed, the
  tool and the Toolpath, Rapids and Origin lines, so a path at the
  bottom of a deep cut, or under stock not yet cut, can be followed;
  only the stock's nearest surface is laid over them. At 100 % the
  picture is as before. It is remembered in `gui.toml` with the other
  Simulate settings; nothing in the project file is new
  ([Simulation](docs/book/src/user-guide/simulation.md#display)).
- **Mirror.** **Arrange ▸ Mirror…** mirrors the selected shapes about a
  line: two points clicked on the Viewport, with snapping, or a point
  and an angle typed in the tool bar, the mirrored shapes previewed as
  the pointer moves. **Vertical** and **Horizontal** mirror at once
  about the line through the selection's origin. **Original** *Keep*
  (the default) adds the mirrored shapes as new linked copies, selected,
  for the other half of a symmetric design; *Move* mirrors the shapes
  themselves. One undo step; arcs stay arcs and a rectangle, circle or
  text keeps its sizes. Locked shapes stay and are named; pictures do
  not mirror. Nothing in the project file is new
  ([Placing shapes](docs/book/src/user-guide/placing-shapes.md#mirroring)).
- **Fillet or chamfer any corner.** **Shape ▸ Fillet or Chamfer
  Corners…** replaces Fillet Corners…: point at a corner of any shape on
  the Viewport and click to pick it, **Shift**-click to pick more on the
  same shape or others, choose **Fillet** with a **Radius** or
  **Chamfer** with a **Distance**, and **Done** cuts them all in one
  undo step, previewed first. With shapes selected it starts on
  **All of selected**, every corner of them, as Fillet Corners… did, for
  several shapes now, not one. A rectangle or another shape that keeps
  its sizes becomes a path in the same step, where Fillet Corners…
  refused it with a hint to convert it first. Corners between lines and
  arcs are cut too, such as where two welded circles cross, the arcs
  keeping their circles and a chamfer measured along them. A corner on a
  curve, or one too small for the size, cannot be picked: it shows grey
  and the tool bar and status bar say why; a picked corner a larger
  size no longer fits stays picked and Done waits, with the reason in
  the bar
  ([Changing shapes](docs/book/src/user-guide/changing-shapes.md#fillet-and-chamfer-corners)).
- **Keep tool shapes.** A tick under Weld, Subtract and Intersect in the
  Shape menu, **Keep Tool Shapes**: ticked, the three replace only the
  first shape you selected and leave the others where they are, still
  cut by their operations, so a shape can be used as a tool and kept.
  Off by default, as before; remembered in `gui.toml` as `[shape]
  keep_tool_shapes`
  ([Changing shapes](docs/book/src/user-guide/changing-shapes.md#keeping-the-tool-shapes)).
- **Even depth passes.** A new Profile, Pocket or Engrave now shares
  its depth equally among its passes, each no deeper than the
  step-down: 12 mm at 4.5 mm per pass is three passes of 4 mm, where it
  was 4.5, 4.5 and a thin 3. The number of passes is the same; a depth
  the step-down divides exactly is cut as before. **Depth passes** in
  each editor's Depth group, `depth_passes` in the project file,
  switches between *Even* (`"even"`) and *Full steps first*
  (`"full_steps_first"`, full step-downs and the remainder last). A
  V-Carve's and an Inlay's setting does the same for their clearing
  passes and an Inlay's cut-out. Drill pecks stay whole pecks. An
  existing project keeps full steps first and exports the same programs,
  byte for byte; `init` and the app's Add write even. Part of project
  format 32. The quick starts now show even passes: the coaster's three
  passes are 3.93 mm each, not 4, 4 and 3.8
  ([Profile: depth and passes](docs/book/src/user-guide/profile.md#depth-and-passes)).
- **First tool: a tool change instead of `M61`.** One program for all
  tools on grblHAL starts with `M61 Q<n>`, which tells grblHAL which bit
  you fitted. The Export step's Post-processor group now has **First
  tool**: *Stop for it, as for later bits (M6)* starts the program with
  the same `T<n> M6` tool change as every later bit instead, for gSender,
  which lists the `M61` line as invalid. grblHAL skips that stop when
  the bit is already its current tool. In the project file it is
  `post_processor.first_tool`, `"set_current"` (the default, as before)
  or `"tool_change"`; project format 32, and an older project exports
  the same programs, byte for byte. Either way the sender must stop at
  `M6`: gSender's default, *Ignore*, does not; set its Tool Changing to
  Pause or a wizard
  ([Post-processors](docs/book/src/user-guide/post-processors.md#the-first-tool)).
- **Tool numbers: in cut order.** grblHAL built with a tool table
  refuses a tool number it has no entry for, and stopped a tester's job
  at `T55` with error 38. A new project's one program for all tools now
  writes T1, T2, … in the order it uses the tools, so the table needs
  only as many entries as the job has tools, and its messages, the
  summary and the setup sheet name each tool's own number beside it
  (`Fit T2 1/4 end mill, numbered 55`). **Tool numbers** in the
  Post-processor group, `post_processor.tool_numbers`, switches back to
  each tool's own number (*As numbered*), which an existing project keeps,
  byte for byte. **Highest tool number**, `max_tool_number`, makes export
  stop, naming the tool, before the controller would refuse a number
  ([Post-processors](docs/book/src/user-guide/post-processors.md#tool-numbers)).
  One program per tool, which writes no tool number to the controller, is
  unchanged. Part of project format 32.
- **The machine new projects start with.** The Export step's
  Post-processor group has **Use for new projects**: it keeps the
  project's controller and settings (spindle control, programs and the
  rest), and New, New from drawing and New from picture start with them,
  at the controller's latest version. Until it is pressed a new project
  starts on grblHAL with Automatic spindle control, as before; a router
  switched on by hand needs Manual, which has the program stop for it.
- **Simulation: the cut in 3D (phase 6).** The app has a sixth step,
  **Simulate**, between Operations and Export. It cuts every enabled
  operation's toolpath into a block of the stock's size, with the shape
  of each tool (end mill, ball nose, V-bit, tapered ball nose), and
  shows the result in 3D: turn it, zoom it, look from the top or a side,
  and read the depth and the operation under the pointer. A transport
  plays the job at 1× to 500× the programmed feed, scrubs to any moment
  and steps operation by operation; a click on an operation shows the
  stock as that operation leaves it. Cut surfaces can be coloured by
  operation or by depth. **Uncut material** highlights and lists where
  the finished stock still stands above what the shapes ask for, such
  as the corners a round bit leaves in a square pocket. The simulation
  reads the toolpaths export writes and changes no program; export never
  waits for it. Ctrl 5 opens the step, and Export is now Ctrl 6. The
  quick start [Check the cut in
  3D](docs/book/src/quick-start/simulate.md) walks through it on the
  plaque, and [Simulation](docs/book/src/user-guide/simulation.md) has
  the rest.
- **`dreamcarve simulate <dcv>`.** Prints what the finished stock is
  like (the deepest cut, where it is cut through, the volume removed,
  uncut material by operation) and, with `--out`, writes it as a 16-bit
  grayscale heightmap PNG. `--quality` or `--cell` set how finely the
  stock is divided, `--board male` simulates an Inlay's male board, and
  `--until <operation>` stops part-way.
- **An Engrave says where the bit enters and leaves.** **Enter at** and
  **Leave at**, each Auto (an end of the path, as before) or a point
  along it: a percentage of its length, a distance from its start or
  back from its end, or its point nearest a point typed or picked on the
  view with *Pick on the view*. A line entered at 25 % and left at 75 %
  is cut 25 → 0 → 100 → 75: the bit plunges a quarter along, cuts back
  to the start, runs the whole line and comes back to the three-quarter
  point to lift. The whole path is still cut; every pass enters and
  leaves at the same points; on a closed path the cut starts where it
  enters and carries on to where it leaves. With several paths each
  takes its own point: the same share or distance along it, or its own
  point nearest the one picked. A distance longer than a path is its far
  end, with the new warning `engrave_point_past_end`. In the file they
  are `enter` and `leave` (`"auto"`, `fraction`, `from_start`,
  `from_end`, `near`), which make it **format version 31**. Version 30,
  which had `enter_fraction` and `leave_fraction`, upgrades to the same
  points and exports the same programs, byte for byte; older projects
  upgrade with both `"auto"` and are cut as they were.
- **Formulas in fields.** Every field that takes a number takes a sum
  and holds what it comes to: type `1.5 + .375 / 2` and the field reads
  `1.6875`. `+`, `-`, `*`, `/` and brackets, with one unit at the end
  for the result (`(1 + 1/2) in`, `100 / 3 %`). Only the number is
  kept: no variables, and nothing of the sum in the project file. A sum
  that cannot be worked out marks the field with the reason.
- **Drawing in the app.** A part can now be designed in DreamCarve with
  no drawing to import. **Draw from scratch** on the start screen opens
  a blank project, and the Viewport has drawing tools: Line, Arc and
  Spline (one path between them), Rectangle (square, rounded or
  chamfered corners), Circle, Ellipse, Polygon (inscribed or
  circumscribed), Slot, Gear and Text. Every point and every size can
  be typed in the tool bar instead of clicked, and the pointer snaps to
  endpoints, midpoints, centres, intersections, outlines and a grid that
  follows the zoom. A drawn shape keeps its sizes, which Properties
  shows and takes. The quick start [Your first
  design](docs/book/src/quick-start/first-design.md) draws a hook plate
  from nothing to G-code, and its values and pictures are read and taken
  by the tests.
- **An origin for a selection.** The Properties panel has an **Origin**
  row: nine points of the selection's box, its corners, the middles of
  its sides and its centre. A typed W or H, a turn, a flip, and a drag
  of a corner or of the rotation handle are made about the one chosen,
  and the Viewport marks it. It is the centre until changed, which is
  what those changes were always about.
- **Text and fonts.** The Text tool sets lettering in a font that comes
  with the app (a sans serif, a serif, a slab, a script, a stencil, and
  the single-line *Simple Stroke* for Engrave) or one you add from a
  `.ttf` or `.otf` file. A project saves a text's outline, so it opens
  and cuts on a computer without the font.
- **Editing shapes.** Edit nodes (move, add and delete nodes, bend an
  arc, shape a curve, break and join paths, fillet and chamfer a
  corner); **Shape ▸ Offset…**, **Fillet Corners…**, **Weld**,
  **Subtract**, **Intersect** and **Join…**; and the Trim tool. An edit
  to a shape an operation cuts marks that operation out of date, and
  export waits until it is cut again.
- **Copies and order.** Make Unique for a linked copy; cut, copy and
  paste, also between projects; Alt-drag to copy; **Arrange ▸ Array…**
  for copies in a grid or round a centre, also a button of the tool
  strip and a row of a shape's menu; Align and Distribute, to each
  other or to the stock; groups in the Shapes list; and
  construction geometry, drawn dashed, snapped to and never cut.
- **Tracing and measuring.** A picture's **Opacity** and **Set
  scale…** (two points and the real distance between them) make it a
  backdrop to draw over, and a locked picture is no longer picked on the
  Viewport. The Measure tool (`K`) reads a distance, its ΔX, ΔY and
  angle, and the length and area of the selected shape. A selection
  shows its size while it is dragged or resized.
- **Project format 29: what drawing in the app saves.** A definition
  gains `shape`: `null` for an outline from a drawing, or the sizes a
  shape drawn in the app keeps (a rectangle's width, height and corners,
  a circle's diameter, a slot's length and width, a polygon, a gear, a
  text, a path with curves). What is cut is still `profiles`, and nothing
  that cuts reads `shape` (ADR-0006). An instance gains `construction`
  (construction geometry: drawn and snapped to, never cut, and an error,
  `construction_targeted`, when an enabled operation targets it) and
  `group`; the project gains `groups`; a bitmap gains
  `opacity_fraction`. A version 28 project upgrades with each of these
  empty and exports the same programs, byte for byte; an older DreamCarve
  refuses a version 29 file.
- **The app is in the releases.** From `v0.4.0-alpha.2` every release has
  an archive of `dreamcarve-app` for Linux, macOS (Intel and Apple
  silicon) and Windows beside the command line program's, with its own
  installer scripts, and `THIRD-PARTY-LICENSES` covers the app's crates.
  The programs are not signed; the Installing chapter says how to get
  past the first launch check for a copy downloaded by hand.
- **The font licences are in the releases.** From `v0.5.0-alpha.1`
  every release archive carries `FONT-LICENSES`, the licence text of
  each font and icon set the programs bundle (the interface's Inter,
  JetBrains Mono and Lucide icons, and the Text tool's fonts), as the
  Open Font License asks.
- **The DreamCarve app.** DreamCarve now has a desktop app,
  `dreamcarve-app`: one window that takes a drawing or a picture to
  G-code without the command line. It works on the same `.dcv` project
  file as the `dreamcarve` command, with the same toolpath generators,
  checks and post-processors, so a project made in one opens in the other
  and exports the same programs, byte for byte. The window walks five
  steps, any of which opens at any time:
  - **Design**: start a project from an SVG or DXF drawing or from a PNG
    or JPEG picture, or add either to an open project; pick a DXF's
    layers and units; move, resize, rotate, flip, duplicate, hide, lock
    and rename shapes, by the Design Tree, by typed values or by their
    handles on the Viewport.
  - **Stock**: units, the stock's size and thickness, *Fit to shapes*,
    and the origin.
  - **Tools**: the project's tools, each with its feeds, speeds and
    shape, and the Tool Library, with its vendor groups, editing in
    place, and the review that imports a Fusion or a DreamCarve library.
  - **Operations**: every kind of operation, Profile, Pocket, Drill,
    Bore, Engrave, V-Carve, Inlay and Photo V-Carve, each with every
    setting of its record in an editor that names what is unset or out
    of range under the field; targets picked on the drawing; tabs placed,
    dragged and added on the outline; clearing passes; an Inlay's male
    board beside the stock, and its drawn boundary.
  - **Export**: the post-processor and its output settings, the programs
    that will be written and why not when one is refused, then the files
    in run order, the run instructions and a setup sheet.

  Toolpaths generate by themselves after each change and draw on the
  Viewport as the program will cut them, by operation or by depth, with
  rapids, plunges, start points, tab marks, direction arrows and the
  program's extents as layers. The Warnings drawer is `check`, always
  current: its errors, warnings and hints open the field or select the
  shape they are about, and an error blocks export as it does on the
  command line. Every change is one undo step. The app never fills a
  feed, a plunge rate, a spindle speed or a depth with a number of its
  own. The book has a quick start, "From SVG to G-code in the app", and
  chapters on the window, importing, stock and origin, the toolpath
  preview, exporting and the keyboard. For now the app is built from
  source (`cargo run --release -p dreamcarve-app`, or
  `tools/bundle-macos.sh` for an unsigned `DreamCarve.app` on a Mac); it
  is not in the release archives, there is no signed installer, and it
  has been run on macOS only.
- **A warning for a stepover too fine to cut, `step_over_too_fine`.**
  `check`, `export` and the app's Warnings drawer now warn when a
  stepover leaves less than 0.02 mm between passes, which is nearly
  always a percentage typed as a fraction: 0.08 typed for 8 % is a
  `step_over_fraction` of 0.0008, 0.005 mm between the passes of a
  6.35 mm bit, and a program that runs for hours over the same wood. The
  warning is at the field that holds the value, a tool's or an
  operation's `step_over_fraction` or a Photo V-Carve's
  `line_spacing_fraction`, and gives the value as a percentage, the
  distance, and what a hundred times the value would be. The distance is
  worked out as the cut itself does it: of the bit's diameter for a
  Pocket, of the width the bit cuts at the flat depth for a V-Carve's or
  an Inlay's floor. Export still works.
- **The app shows the artwork checks.** The checks `init` and `check`
  print for a drawing (shapes that overlap, a hole drawn as a separate
  path, strokes with no fill, hidden objects, text, images and clips,
  features too small to carve) are now in the app, in the same words.
  The drawing sheet lists them before anything is added: all of them
  for an SVG, and for a DXF the two that can be read from its shapes,
  for the layers ticked. They never stop the import. After it,
  `shapes_overlap` and `feature_below_size` are warnings in the Warnings
  drawer of any project, as `check` prints them, for as long as the
  shapes are that way; the overlap's row selects the two shapes, and
  the Design step is marked. The app does not clean a drawing: the
  sheet says to run `dreamcarve image-prep` on the file, and links to
  the *Preparing artwork* chapter, which has a new part on the app.
- **Vendors' tapered ball noses import from Fusion libraries.** A tool
  vendor's Fusion library writes a 1/4 in tapered ball nose with the
  cutting diameter in `DC` (and `SFDM`) and the ball as the corner
  radius `RE`, where Fusion's own tools carry the tip in `DC`. Every
  such tool used to be skipped as "a flat or bull tip". It now imports:
  the tip is twice `RE`, `DC` is the cutting diameter, and the taper
  `TA` and flute length `LCF` are the file's as written. Its import line
  says the tip came from the corner radius and the taper is the file's,
  so both get checked against the bit, and when the file's tip, taper
  and flute length would make the bit more than 5 % wider at the flute
  top than its cutting diameter, it names the numbers: the taper is
  probably wrong. A tapered mill with a real bull tip (a corner radius
  below half of `DC` under a wider shaft) or a flat one is still
  skipped, and the reason now gives the numbers it was judged by.
- **Tapered ball nose chapter, quick start and test part (#683).** The
  user guide has a Tapered ball nose chapter: the bit's four numbers (tip
  diameter, taper per side, flute length, cutting diameter), its cutting
  height, unset values, measuring the taper with two plunge holes, Fusion
  import, how it carves (depth, fillet, scallop, soft corners) and
  inlays (the tangent height, rounding for the bit, the seat line, the
  coupon fit), and every rule that refuses it. The quick start "Carving
  and inlaying with a tapered ball nose" cuts a coupon pair, a carve and
  a 6 mm "DC" inlay with an example pair of bits, and its projects are
  the committed `tests/fixtures/tbn-coupon.dcv` and `dc-tbn.dcv`. The
  Tool library, V-Carve, Inlay, Warnings, Safety and Project file
  chapters, and `CONTEXT.md`, now cover the tapered ball nose (#700).
- **Inlay with a tapered ball nose (#681).** An Inlay now cuts both
  boards with a tapered ball nose. Both boards round the design for the
  bit, its points to `(depth_mm − glue_gap_mm) × tan(taper) + tip radius ×
  cos(taper)` and its inward corners to `tip radius × cos(taper)`, with
  `inlay_rounded_for_bit`; a part or gap the rounding would remove, split
  or join is refused with `inlay_too_narrow_for_bit`. A `glue_gap_mm` or
  `plug_depth_mm` below the bit's tangent height warns
  (`inlay_glue_gap_below_ball`, `inlay_plug_depth_below_ball`). `check`
  prints a seat line, how far the plug's seat moves per 0.5° of taper and
  per 0.05 mm of tip radius, to say why a coupon is test-fitted first.
  The male's engagement is held to the bit's cutting height, and the
  band's edge and the cut-out read the bit's width; the safety pass
  works the rounded design out again from the project. A tapered ball
  nose's cut depths are written on the grid above them and its carves get
  no fitted arcs, so S17 holds them as written. V-bit inlays are
  unchanged.
- **Carving with a tapered ball nose (#679, #680).** A V-Carve now takes a
  tapered ball nose in place of a V-bit. Each depth comes from the bit's
  real profile, its ball near the tip and its cone above: the medial
  carve's depth, the flat floor's inset and its scallop ridge, the
  clearing passes' floor and the offset rings. The bit is held to its
  cutting height, the lower of its flutes and the height where the taper
  reaches the cutting diameter, and `v_bit_cone_exceeded` names which.
  Below the surface the ball cannot follow a convex corner tighter than its
  tip, so the walls meet in a round valley there; `tapered_corners_softened`
  counts those corners once per operation and says how far to round them.
  The safety pass holds the carve to S17 on the same profile, exactly,
  with no sampling. A Photo V-Carve and a countersink still need a V-bit;
  an Inlay takes one from #681 (above). V-bit programs are unchanged, but
  for the last digit of a few ramp feeds in the "DC" inlay's female.
- **Fusion tapered ball nose import (#682).** A Fusion library's
  `tapered mill` with a ball tip (`RE` half of `DC`) now imports as a
  tapered ball nose: `DC` (or twice `RE`) is the tip diameter, `TA` the
  taper per side as written, `LCF` the flute length and the shaft
  diameter `SFDM` the cutting diameter. A missing `TA`, `LCF` or tip
  imports unset, and the import line names each field to set, as a
  DreamCarve library's does. A tapered mill without `SFDM` is skipped,
  saying its shaft diameter is missing; one with a flat or bull tip is
  still skipped, saying DreamCarve does not model it yet.
- **The tapered ball nose tool, format 28 (#677).** A tool may be a
  tapered ball nose, `{ "tapered_ball_nose": { "tip_diameter_mm",
  "taper_angle_deg", "flute_length_mm" } }`: the ball's diameter, the
  taper per side (half the included angle, as vendors give it) and the
  flute length, each `null` until set; its `diameter_mm` is the cutting
  diameter. `check` lists each unset value an operation needs and
  `export` refuses until it is set. The tool library (now version 3)
  imports, lists and adds one, and `tools add` says which values are
  still to set. A V-Carve (#679) and an Inlay (#681) carve with one; a Photo
  V-Carve or a countersink never does. A version 27 project loads and
  exports the same programs, byte for byte.
- **`image-prep` reads DXF (#669).** `dreamcarve image-prep <svg|dxf>`
  now takes a DXF too, so a drawing from a CAD program can be cleaned
  before `init`: it is read in the units its `$INSUNITS` declares, with
  the importer's warnings and its hatches, and its closed shapes go
  through the same steps as an SVG's filled paths (shapes that cross
  merged, a shape inside another made its hole, specks dropped,
  smoothing, `--regions`). The result is an SVG in millimetres that `init`
  imports with no warnings, and the report's `Read:` line names the DXF
  and its unit. Open paths have no width to outline and are left out with
  `dxf_open_path_not_convertible`. The format is the extension, checked
  against the contents (`prep_format_mismatch`, exit 2, when they
  disagree), and a PNG or JPEG is still `prep_not_svg`, now saying it is
  not an SVG or DXF drawing.
- **DXF hatches import as shapes (#668).** A `HATCH` was skipped and
  counted in `dxf_entities_skipped`; drawings that show each pocket as a
  filled area imported without their pockets. `init` now reads a hatch's
  boundary, polyline paths with their arcs and edge paths of lines, arcs
  (clockwise ones too), elliptic arcs and splines, in the hatch's
  coordinate system, and makes one shape of its loops: a pocket with an
  island is a shape with a hole. The fill is ignored. A hatch loop that
  repeats a closed shape drawn on its own, as an associative hatch's
  boundary polyline does, is left out with `dxf_hatch_boundary_duplicate`,
  so the pocket imports once; a hatch whose boundary is open, crosses
  itself or holds an unknown edge type is skipped with
  `dxf_hatch_unreadable`, which names it and the boundary. A hatch
  declaring more than 10 000 loops or 100 000 edges and vertices is
  refused before any is read.
- **DXF curves are bounded before they are built (#668).** A SPLINE's
  sampling stops at the vertex limit instead of being counted after it,
  and a degree above 11 reads the control points; an ELLIPSE reaching
  past the coordinate limit is refused before its curve is made (an axis
  of 1e300 could exhaust memory), and one whose ratio is outside (0, 1]
  is skipped as `ELLIPSE (malformed)`.
- **Photo V-Carve docs (#648).** User guide chapters "Photo V-Carve
  operation" (every setting with its VCarve and RasterCarve name, depth
  from brightness and `invert` for a dark wood, picking a bit and a depth
  against its cone, how the settings trade detail against time, what
  `check` prints, and each refusal with its fix) and "Images" (choosing
  and preparing a picture, `init` on a picture, `image add`, `image
  list`, how a picture is read and stored); a quick start, "Carving a
  photo", on the synthetic `tests/fixtures/photo/gradient.png`; The
  project file at format 27 (`bitmaps`, `"photo_v_carve"`); Warnings
  with every code sub-phase 3.5 added (`photo_*`, `bitmap_*`,
  `duplicate_bitmap_id`, `image_colour_converted`,
  `image_alpha_flattened`, `image_16_bit`) and the picture importer's
  errors; Safety with rule 16 (S19) and a Photo's reading of rules 9 and
  14; Golden corpus with the RasterCarve cases and the GPL boundary. Every
  command in the three chapters runs in the test suite.
- **A Photo V-Carve's messages name its picture (#648).**
  `start_depth_mismatch` now says what the earlier floor holds: "its
  targets", "the whole of its V-bit at each hole" for a countersink, "its
  picture's footprint" for a Photo V-Carve (it said "its targets" for
  all three). A Photo V-Carve's `v_bit_cone_exceeded` from the stock top
  names its `max_depth_mm`, not a flat depth it does not have, and
  `export`'s line for it names its picture instead of "0 target(s)".
- **Pictures in a project: `init` on a PNG or JPEG, `image add`, `image
  list` (#645).** `dreamcarve init photo.jpg --width 100` (or
  `--height`) writes a project holding the picture as a bitmap, the
  stock round it with a 10 mm margin, a 60° V-bit and one Photo V-Carve.
  `dreamcarve image add <dcv> <picture> --width|--height <mm> [--at x,y]
  [--name <name>]` adds a picture to any project, and `image list` shows
  each bitmap and the Photo V-Carves that carve it. PNG (every colour
  type and bit depth) and JPEG (baseline and progressive) are read and
  stored as 8-bit grayscale: colour by luminance
  (`image_colour_converted`), transparency laid on white
  (`image_alpha_flattened`), 16-bit samples by their high byte
  (`image_16_bit`). A picture is at most 8192 pixels on a side. The
  preview draws each picture under the toolpaths.
- **Photo V-Carve cuts (#646).** A Photo V-Carve now carves its picture
  as parallel V-bit grooves, deeper where the picture is dark (lighter
  with `invert`), up to `max_depth_mm`: spaced `line_spacing_fraction`
  times a full-depth groove's width apart at `line_angle_deg`, one
  through the picture's top-left corner, cut alternately each way, a
  second set at right angles with `hatch`. Between grooves the bit rises
  `stepover_retract_mm` above the start plane and crosses at the feed
  rate. `check` and `export` print the picture's footprint, the groove
  count and the groove width. The safety pass gains S19: every groove
  stays inside the picture and above its maximum depth, and every move
  between grooves is fed at the link height. A picture whose grooves
  would leave the stock, or that would take more than two million moves,
  is refused with what to change.
- **Bitmaps and the Photo V-Carve in the project file; format version 27
  (#644).** A project can hold pictures, `bitmaps`, each an 8-bit
  grayscale PNG stored in the file with its place and size on the stock,
  and a `"photo_v_carve"` operation that names one. `check` validates
  both: the V-bit, the maximum depth against the bit's cone, the start
  plane, the line angle, spacing, sample step and retract, and each
  picture's size, proportions and PNG, read from the PNG's header alone.
  A picture is at most 8192 pixels on a side; one that is larger, is not
  8-bit grayscale, or cannot be decoded is refused with a message that
  names it, whatever the file claims. Older files upgrade with
  `"bitmaps": []` and export the same programs.
- **`dreamcarve image-prep` and the import checks (#462, #598, #600, #601).**
  `init` now checks an SVG and prints a warning for each kind of problem
  it finds, changing nothing: overlapping outlines (`shapes_overlap`), a
  hole drawn as a separate path (`svg_hole_as_separate_path`), strokes with
  no fill (`svg_stroke_only_path`), hidden objects (`svg_hidden_object`),
  text, images, clip paths and masks (`svg_object_not_convertible`) and
  specks (`feature_below_size`); `check` repeats the two that a project's
  shapes show. Every import warning has a stable code. `image-prep` reads
  one SVG and writes a clean one of filled shapes (strokes become areas,
  fills are resolved, specks and hairlines dropped, edges smoothed), and
  with `--regions` makes the spaces between the lines the shapes to inlay,
  which is how line art is inlaid. It prints a report of the design's
  height, the thinnest piece and the narrowest gap, and what they become at
  100, 200 and 300 mm tall. It never overwrites a file, takes no machining
  options, and refuses a PNG or JPEG (trace it in Inkscape first). User
  guide chapter "Preparing artwork", updates to Importing, Shapes, holes
  and islands and Warnings (every new code), and a quick start, "From line
  art", on the new `tests/fixtures/prep/compass-art.svg` (the compass
  without its oval; the oval is drawn into the prepared drawing, because a
  line that thin is dropped as a hairline).

- **A drawn boundary for the male Inlay's band; format version 26 (#449,
  #602).** An Inlay can list `boundary`, instances whose closed outlines
  are the band's outer edge in place of `margin_mm` and
  `outline_rounding_mm`. `check` validates it (unknown, open, target,
  crossing or touching the design, empty, holes ignored, margin ignored),
  and the male is cut inside it, mirrored with the design (#603): the
  edge pass, the V wall, the cut-out and the board's clipping read the
  narrowest band the drawn edge leaves; `check` and `export` print
  `band: drawn boundary …` and `--preview` draws the boundary on the male
  board. Older files upgrade with
  `"boundary": []` and export the same programs. Photo V-Carve moves to
  format 27.
- **Inlay chapter: the boundary (#449, #605).** The Inlay chapter of the
  user guide draws, names and explains the boundary: what it replaces,
  the narrowest band and why it decides the edge, mirrored with the
  design, the cut-out's inset (the finished plug is the boundary less the
  tool's diameter), several boundaries and clipping to the board; a
  doc-tested example builds the new fixture `tests/fixtures/dc-boundary.dcv`
  (the quick start's frame as the boundary). The line-art test part's
  synthetic compass and its oval are `tests/fixtures/prep/compass.svg` and
  `compass-regions.svg`, drawn by `tools/parity/compass-fixture.ts`.
- **V-Carve in the project file; format version 20.** A project can hold a
  `"v_carve"` operation, with its strategy, clearing passes, flat depth and
  start depth, and `check` validates it: the tool must be a V-bit, the flat
  depth (plus a start depth no earlier Pocket or V-Carve floor clears) must
  fit the bit's cone, clearing passes need a flat depth and flat end mills,
  and a start depth below the stock top needs a Pocket or a V-Carve's flat
  floor before it, or `start_plane_cleared_externally`. Older files upgrade
  unchanged.
- **V-Carve export.** A V-Carve carves along its shapes' medial lines, or in
  offset rings, to the depth the V-bit's angle gives, with a flat depth
  whose floor the V-bit or one or more end-mill clearing passes clear; each
  clearing pass is a tool run, and a program, of its own. Every program
  holds the V-bit's whole cone to the carved shapes (safety rule 14, S17).
  User guide chapter "V-Carve operation", and a third quick start, "A
  V-carved sign from SVG outlines", on the new `tests/fixtures/sign.svg`.
- **Countersink; format version 21.** A Drill can hold the
  `{ "countersink": { "diameter_mm", "start_depth_mm",
  "start_plane_cleared_externally" } }` cycle: a V-bit plunges once at the
  centre of each circle to `diameter_mm / (2·tan(α/2))` below the start
  plane, opening a mouth `diameter_mm` wide (a 90° bit opens 6 mm at 3 mm).
  `check` validates it: the tool must be a V-bit, the mouth above 0 and no
  wider than the bit, the depth plus a start depth no earlier Pocket or
  V-Carve floor clears must fit the bit's cone, and a start depth below the
  stock top needs an earlier Pocket, or an earlier V-Carve's flat floor,
  that holds the whole bit at every hole, or
  `start_plane_cleared_externally`. A circle at least as wide as the mouth
  is skipped (`countersink_mouth_not_wider_than_hole`), and
  `allow_tool_wider_than_hole` has no effect on a countersink
  (`countersink_ignores_tool_width`). `export` writes a countersink as
  plain moves on every controller, canned cycles on or off, with no
  `canned_cycle_expanded` warning, and states its mouth and depth in the
  summary; the safety pass holds each plunge to the derived depth at a
  hole's centre and the bit's flank to its cone (safety rule 15, S18).
  Older files upgrade unchanged. The Drill chapter has a "Countersink"
  section, and the sign quick start now countersinks its hanging holes on
  the background's floor.
- **Inlay in the project file; format version 22.** A project can hold an
  `"inlay"` operation, one side of a V-bit inlay: `side` (`"female"` or
  `"male"`), `depth_mm`, `glue_gap_mm`, `plug_depth_mm`, `margin_mm` and
  clearing passes. `check` validates it: the depth, glue gap and plug depth
  are needed on either side and the margin on a male, the glue gap must be
  below the depth and the margin above 0, the tool must be a V-bit, and the
  flank's depth from the stock top (`depth_mm` for the female, `depth_mm −
  glue_gap_mm + plug_depth_mm` for the male) must fit the bit's cone; a
  male leaving less than 6 mm of board under its surround warns
  (`inlay_plug_base_thin`). Clearing passes follow the V-Carve's rules.
  Older files upgrade unchanged.
- **Inlay export.** The female carves the design as a V-Carve with a flat
  depth of `depth_mm`; the male carves the surround of the design, mirrored
  left to right about the middle of its targets (`inlay_male_mirrored`)
  and offset by `margin_mm`, from a start plane `depth_mm − glue_gap_mm`
  below the top down to a floor `plug_depth_mm` below that, so the plug's
  walls meet the pocket's when it is turned over. Either side takes
  end-mill clearing passes, each a tool run of its own. Every program holds
  the V-bit's whole cone to its side's material, the male's flank counted
  from the stock top (safety rule 14, S17). User guide chapter "Inlay
  operation", with the method, the four values, choosing the bit, the fit
  procedure and gluing, and a fourth quick start, "An inlay pair", on the
  new `tests/fixtures/star.svg` (since replaced by a lettered example).
- **Inlay cut-out; format version 23.** A male Inlay can hold a
  `cut_out`, `{ "tool", "tabs", "through_cut_allowance_mm" }`, which frees
  the plug from its board with a flat end mill instead of a saw, as the
  operation's last tool run (`op1 (cut-out t2)`): an On line Profile
  round the mirrored design along the outer edge of the band's flat
  floor (since [#461]), from the floor down through the board, with a
  Profile's tabs. `check` refuses it on a female
  (`inlay_cut_out_needs_male`), with a tool that is not a flat end mill
  (`cutter_not_flat`), and where the floor is narrower than the tool
  (`inlay_cut_out_no_room`, naming the margin needed). The safety pass
  holds it to the floor ring, worked out again from the project, and
  round its tabs. Older files upgrade with `"cut_out": null` and export
  the same. The inlay quick start's male now cuts its plug out.
- **A rounded male band; format version 24.** An Inlay can hold
  `outline_rounding_mm`, `null` or a radius above 0 (`inlay_outline_rounding`
  otherwise): the male's band is the design grown by `margin_mm` and
  closed by that radius, so its outer edge no longer copies every notch of
  the design (the dip between two letters, the inside of a C), and the
  cut-out follows the same rounding. Older files upgrade with
  `"outline_rounding_mm": null`. The inlay quick start rounds its band by
  10 mm.
- **One Inlay cuts both boards; format version 25.** An Inlay no longer
  cuts one side: its `side` is replaced by `male_board`, `{ "width_mm",
  "height_mm", "thickness_mm" }`, and one project cuts the female on its
  stock and the male on the male board, from one set of values, so the
  two can no longer drift apart. Width and height `null` are the stock's;
  the thickness is the male board's own, and until it is set only the
  female is cut (`inlay_male_board_unset`). The male board shares the
  stock's front-left corner and takes the project's origin preset, safe
  heights and safety checks as the stock does; the plug base
  (`inlay_plug_base_thin`) reads its thickness. `check` refuses a male
  board size or thickness not above 0 (`inlay_male_board_size`,
  `inlay_male_board_thickness`) and two Inlays on different male boards
  (`inlay_male_boards_differ`); `inlay_cut_out_needs_male` is gone, the
  female ignoring the cut-out. In a project with an Inlay, `export`
  names every program after its board, `<stem>-female-<k>-T<n>` and
  `<stem>-male-<k>-T<n>`, lists them under a heading for each board with
  each board's own work zero and times, and `--board female|male`
  exports one board alone (re-cutting the male after a fit change);
  `--preview` draws the male board beside the stock. A project with no
  Inlay is named and cut as before. Older files upgrade: a female gets an
  unset male board and exports what it did; a male gets a male board the
  size of its stock and exports the same male programs, byte for byte,
  under the new names, and now also cuts the female on its stock, which
  `check` and `export` print as a note. The inlay quick start makes one
  project, `tests/fixtures/dc.dcv`, in place of `dc-female.dcv` and
  `dc-male.dcv`, and its programs are byte for byte the pair's ([#498]).

### Changed

- **A gear's sizes are set before it is drawn.** The Gear tool's
  Teeth, Pressure angle, Flanks, Whole depth, Root, Root fillet, Crest,
  Crest radius and Bore diameter are in the tool bar as soon as the
  tool is picked, as a polygon's sides are, and are kept for the gears
  that follow and in `gui.toml` (`[drawing]` `gear_*`). The second
  click, or a typed Outside diameter and Enter, draws the finished gear
  in one undo step, previewed with them as the pointer moves; there is
  no longer a separate step of sizes and Done after the diameter. Until
  one is typed, the whole depth, root fillet and crest radius follow the
  module of the gear being drawn, so a new tooth count or diameter
  changes them; emptied, one follows the module again
  ([Drawing shapes](docs/book/src/user-guide/drawing-shapes.md#gears)).
- **A polygon is Inscribed or Circumscribed.** The Polygon's
  **Measure** choice, in the tool bar and in Properties, reads
  **Inscribed** and **Circumscribed** where it read *To the corners* and
  *To the flats*; those words are now each option's tooltip. The tool
  bar's choice is as wide as its labels, so neither is cut. Nothing in
  the project file changes
  ([Drawing shapes](docs/book/src/user-guide/drawing-shapes.md#shapes-that-keep-their-sizes)).
- **Imported curves are arcs.** An oval, an elliptical arc or any other
  curve in an SVG or DXF came in as many short straight lines, while an
  ellipse drawn in DreamCarve is arcs, so the same oval behaved
  differently depending on how it was made. Every curve that is not a
  circle (an SVG `<ellipse>`, an `A` arc, a Bézier; a DXF `ELLIPSE` or
  `SPLINE`, or an arc stretched by an uneven block scale) now comes in as
  arcs that meet smoothly, each within the project's flatten tolerance of
  the curve: a 60 × 30 mm SVG ellipse is 48 arcs instead of 156 lines, a
  40 × 20 mm DXF ellipse 40 instead of 128, an S-curve 48 instead of 144.
  Where the drawing has a corner, such as a cusp or two curves meeting at
  an angle, the corner stays. So an imported oval can be welded and
  filleted like a drawn one, has no stray corners for **Fillet or Chamfer
  Corners…**, is easy to edit in **Edit nodes**, and is cut with arcs
  (G2/G3) that the last pass slows for. Circles are still recognised
  exactly. Projects already saved keep their lines
  ([Importing a drawing](docs/book/src/user-guide/importing.md),
  [Importing DXF](docs/book/src/user-guide/importing-dxf.md)).
- **An ellipse is arcs, so welded ovals can be filleted.** An ellipse
  was a hundred or so short straight segments, so two welded ovals came
  back as 128 of them: every node offered itself to **Fillet or Chamfer
  Corners…** as a corner, and where the ovals cross the sides were
  0.2 mm long, too short for any useful fillet. An ellipse is now pairs
  of arcs that meet smoothly, each within the project's flatten
  tolerance of the true curve (40 for a 40 × 20 ellipse where there were
  100 segments), so a weld keeps arcs, the only corners are where the
  ovals cross, and an ellipse on its own offers none. A fillet or chamfer
  also runs on past where two arcs or lines meet smoothly, to the next
  corner, so the crossing of two 30 × 16 ovals takes a 5 mm fillet or a
  3 mm chamfer. The program cuts an ellipse with arcs (G2/G3) rather
  than fitted segments. An ellipse saved by an earlier version keeps its
  segments until a size is changed, and still counts as its sizes. An
  imported ellipse is still segments
  ([Changing shapes](docs/book/src/user-guide/changing-shapes.md#fillet-and-chamfer-corners)).
- **The tool strip's tools that change what is drawn are grouped.** As
  the drawing tools are, five buttons each do the command of their
  group last used and list the others beside them: Weld, Subtract,
  Intersect (with Keep Tool Shapes under them); Chamfer, Fillet; Array,
  Mirror; Join, Trim, Repair Outline; and Offset. Chamfer, Fillet,
  Mirror and Repair Outline, which were only in menus, are on the strip
  now. A command the selection does not suit is dimmed in its list,
  with a tooltip saying what it needs, as it is in its menu. A click on
  Combine shapes opens its list and combines nothing; Chamfer and
  Fillet are marked by a plain corner, cut off or rounded.
- **Sketch options.** A button at the foot of the tool strip lists the
  options that hold for what is drawn or changed next: Draw as
  Construction and Keep Tool Shapes.
- **Options in menus are boxes, and leave the menu open.** Keep Tool
  Shapes, Construction, the snap kinds and the other on/off rows show
  an empty or ticked box, so they no longer look set in under the row
  above, and ticking one keeps the menu open to set another.
- **Shapes and pictures are selected and moved together.** Pictures were
  selected on their own: Shift-click on a picture dropped the shapes,
  and a box took pictures only where it touched no shape. Now
  Shift-click and Ctrl-click (⌘-click) add a picture to the shapes
  selected, or a shape to the pictures, on the Viewport and in the
  Design step's lists; a box takes the shapes and the unlocked pictures
  it touches together; and Ctrl A (⌘A) selects every visible shape and
  every visible picture that is not locked. A drag, an arrow key, a
  typed X or Y, Delete, Hide, Show and Lock act on all of them as one
  step for Undo, and Centre on Stock, Align and Distribute move each by
  its own box. W and H show the joint box's size but cannot be typed, as
  a picture keeps its proportions, and Rotate and the flips are greyed
  out, as a picture cannot turn.
- **A drag inside a shape that is not selected draws a box.** It moved
  the shape, so a box drawn round the holes inside a board dragged the
  whole board. A shape that is not selected is now dragged by its
  outline; once selected, it drags from anywhere on it.
- **On the Operations step, a shape clicked opens its operation.** The
  editor kept showing the operation that was open, even one that does not
  cut the shape, and a depth typed next went into it. It now shows an
  operation that cuts the shape, or closes when nothing does.
- **Enter in a drawing tool's field goes on to the next field.** It
  took the step at once, so X, Enter placed a point with whatever Y the
  pointer gave. It now goes on to the next field not yet typed in, and
  takes the step from the last.
- **X and Y in Properties are the origin's.** They were the bottom-left
  corner of the box whatever origin dot was chosen. They now say where
  the chosen point is, the centre until another dot is chosen, and a
  typed X or Y places it.
- **A new V-Carve's floor stepover is 10 % when its V-bit has none.**
  It was empty, an error until something was typed, and a guessed 40 %
  leaves ridges almost half as tall as the floor is deep. A V-bit with
  its own stepover is still followed.
- **New from picture adds the picture only.** It also added a V-bit
  named `Set me`, with no feeds, and a Photo V-Carve of it, which had to
  be filled in or deleted; as New from drawing, it now adds no tool and
  no operation. `dreamcarve init` on a picture still writes both.
- **The Coaster example opens finished.** It opened as `init` makes it,
  with six values to fill in; it is now the coaster the quick start
  finishes, as Plaque and Sign are theirs.
- **Weld, Subtract and Intersect keep arcs.** A curved edge of the
  result was a run of short straight segments within the flatten
  tolerance: two welded circles came back as some 150 nodes, which made
  editing the result node by node painful. Where the result follows an
  arc of a shape it was made from, it now has that arc, on the same
  centre and radius, from one crossing or node to the next, so the same
  weld is four nodes and four arcs. Straight edges are as before. Where
  an arc cannot be rebuilt safely, or the first shape is stretched
  unevenly, the segments stay straight as they were. A shape welded
  by an earlier build keeps its straight segments.
- **Folders and groups are one thing, a group.** The Shapes list had
  folders, which filed shapes, and groups, which also selected together
  on the Viewport. There is now only the group: **Arrange ▸ Group**,
  **Group** in a shape's menu and the **New group** button all make
  one, of any number of shapes or none. A group's menu has **Select
  Together**, ticked when it is made; unticked, the group only files
  its shapes. A group goes with its last shape. The project file says
  group too: `groups`, an instance's `group`, and a group's `together`
  for **Select Together**, with ids `g1`, `g2`, …. Format 29 changed in
  place for this, since no release has written it: a project saved by
  an earlier build of this branch no longer opens.
- **A cut as deep as the stock goes through it.** A Profile, a Pocket,
  an Engrave, a Bore or a plain Drill whose **Depth** reaches the stock
  bottom is a through cut, and goes the **Through-cut allowance** below
  it. The allowance was only a limit: a depth equal to the thickness cut
  to the bottom exactly and left a skin, and going through meant typing
  the thickness plus the allowance. A project that does so cuts what it
  cut. What is below the stock is taken with the last pass in it, not a
  pass of its own: 12 mm stock in 4 mm steps, 12.2 mm deep, was passes
  at 8, 4, 0 and −0.2 and is now 8, 4 and −0.2. In the app, a line under
  **Depth** says where a through cut goes. An allowance of 0 still never
  passes the stock bottom, and a cut that stops in the stock is as deep
  as it says.
- **The app calls a field by its label in every message.** Warnings
  named the file's fields (`operations[op1].depth_mm is not set`,
  `raise margin_mm`). Where the app shows a finding, they read *Depth*,
  *Band margin*, *Feed of tool …*. `check` and the copied text keep the
  file's names, for whoever edits the `.dcv`.
- **A path drawn from the end of another carries it on.** Start or end
  a Line, an Arc or a Spline on the end of an open path and the two are
  one shape, which closes when its ends are brought together, so an
  outline can be drawn a piece at a time with nothing to join after.
  The shape keeps the name, the place and the operations of the path
  it was drawn from. One undo step, *Extend* or *Close*. An arc and a
  line across its two ends close too, into a shape of two points, in
  one drawing or two, and by dragging an end onto the other in Edit
  nodes.
- **Horizontal or vertical** is a new kind of snap, on at first: a
  point within 8 px of level with, or upright from, the tool's last
  point is put there, with a guide, and where that line crosses an
  outline the point is on both. A node dragged in Edit nodes is held
  level with the nodes beside it. **Shift** held while shapes are moved
  keeps the move level or upright. In `gui.toml` it is `[snap] axis`.
- **0 for H lays a line level; 0 for W stands it upright.** Properties
  refused a size of 0. For one open path of straight pieces it now puts
  the points on one horizontal or vertical through the origin.
- **Offset is in the tool strip**, beside Trim, as well as **Shape ▸
  Offset…** (Shift+O).
- **Join, Weld, Subtract and Intersect are in the tool strip**, beside
  Trim and Array, each greyed until enough is selected. **The Tab tool
  is in the Shape menu** (and still on T), no longer a button on the
  Viewport.
- **A side handle stretches a shape one way.** A selected shape has a
  handle at the middle of each side as well as at each corner. Dragging
  one moves that side and leaves the opposite side where it is.
- **A tool added from an operation's Tool picker is chosen for it.**
  *Add from library…* in the picker adds the ticked tool and sets it as
  the operation's tool, in one undo step. It was two steps.
- **An operation that cuts nothing says so.** When a tool leaves an
  operation with nothing to cut, its row reads *Cuts nothing* and its
  editor opens with a banner giving the reason. It was a warning among
  the others.
- **A locked picture is not picked on the Viewport.** A click or a
  marquee over a locked picture selects nothing, so drawing over a
  backdrop never grabs it. Its row in the Pictures list still selects
  it, and it still refuses a move.
- **An open construction line raises no `open_profile` warning.** An
  open path that only construction shapes place is not one that was
  meant to be cut.
- **The male Inlay's band edge is cut upright by the end mill.** When a
  male Inlay has a clearing pass whose end mill fits the band's flat floor
  (`margin_mm − plug_depth_mm · tan(α/2)` at least its diameter, and room
  for the V-bit's flank at the plug's foot), that pass clears the floor
  out to the band's outer edge and cuts the edge upright; the V-bit cuts
  only the plug's walls, the narrow places and the floor's corners, and
  no longer a sloped wall round the band's edge. The safety pass holds the
  V-bit's whole cone inside the band up to the stock top. The cut-out
  moves out onto the wider floor and needs only `margin_mm ≥
  plug_depth_mm · tan(α/2) + d`. When the Inlay has clearing passes but none fits,
  `inlay_band_edge_v_wall` warns and names the margin needed. Every
  existing male with a fitting clearing pass exports a different program:
  no release has shipped the Inlay, and a version 22 or 23 file exports
  as the same project written at version 24.
- **A lettered inlay example.** The inlay quick start, "An inlay pair",
  and the Inlay chapter now inlay the monogram "DC" in Droid Serif Bold
  (`tests/fixtures/dc-inlay.svg`, `dc-female.dcv`, `dc-male.dcv`) on a
  110 × 80 × 12 mm board instead of the star, which was symmetric and so
  never showed the male's mirror. The chapter says which way to turn the
  plug over, how to prepare your own design in a drawing program, and
  how long the cut-out end mill's flutes must be.
- **`flatten_tolerance_mm` is at most 0.1 mm.** A coarser tolerance is an
  error, in a file of any version: the safety checks' slack scales with it.
- **The male Inlay carves to every corner of its plug.** The V-bit left
  full-height wood at the tip of a narrow notch in the design (a serif M's
  notch between stem and diagonal, under about 29°) and a sliver at a wide
  one (over 130°), so the plug stood up to its whole height proud of the
  female and would not go in. The male's carve now reaches every corner
  of the plug's outline at the start plane and follows each corner's own
  depth down to the floor. A male with such corners exports a different
  V-bit program, a few seconds longer; V-Carves and female Inlays export
  the same programs as before ([#452]).
- **Every V-Carve reaches every corner.** V-Carves and female Inlays now
  carve every convex corner of their walls crisp, as the male does since
  [#452]: the notch of a raised serif letter, such as the V between a
  raised "v"'s arms, which lost its whole branch of the cut, a wide
  corner over 130° (a 40 mm octagon's were left 0.19 mm short), and
  a narrow corner under about 29°. A carve with such corners exports a
  different, slightly longer program; a round stroke end the old carve
  stopped a few hundredths short of gets one cut into it ([#456]).
- **The V-bit's groove reaches every wall.** A V-Carve's or Inlay's
  groove could stop up to about 0.1 mm short of a wall: its medial lines
  were simplified with a tolerance measured on the lines, not on the cut,
  and the straight cut into a junction, such as where a serif end's
  diagonals meet, could run off the medial line. The tutorial "DC" plug
  stood 0.185 mm proud of its female; it now seats within 0.011 mm. The
  groove now comes within 0.01 mm of every wall, and the programs are
  shorter: the sign's V-bit program has 4141 lines where it had 5630
  ([#457]).
- **The male Inlay's cut-out runs along the band's outer edge.** It ran
  in the middle of the band's flat floor, leaving a wide strip of floor
  outside it. It now runs as far out as the floor reaches, cutting
  nothing the carve left standing: with an end mill's upright edge, its
  cutter runs along that wall, its centre its radius inside the band's
  edge; with a V wall, its cutter runs along the wall's foot, so the
  freed plug still has no knife edge. It is rounded as the band's edge
  is, and needs the same margin as before. The safety pass now also holds
  the cut-out's end mill to that path, worked out again from the
  project. Every male with a cut-out exports a different cut-out program;
  no release has shipped it. The quick start's cut-out runs 6.412 mm out
  from the letters where it ran 4.577 mm, and takes 1 min 19 s where it
  took 1 min 17 s ([#461]).
- **A male Inlay's band is clipped to the stock.** A male whose band ran
  past the stock's edge was refused ("cuts off the stock"), as was every
  male on stock cut to the drawing's size with a wide margin. The band
  only gives the plug room, so it is now clipped to the board: with an
  end mill's upright edge the clearing pass clears to the board's edge,
  its cutting edge on it and never past it, and the board's edge is the
  plug's rim there; a V wall is cut the V-bit's radius inside the board.
  A cut-out stops at the board's edge, as open paths from edge to edge
  whose ends are the end mill's radius inside it, with its tabs on them.
  `inlay_band_clipped` names the edges and the narrowest band left. The
  design's own cut is never clipped: a design too near an edge for the
  V-bit along the plug's foot (its whole radius stays on the board), the
  edge pass or the cut-out is refused, naming the edge, the room needed,
  how far to move the design and the stock that would fit it. The safety
  pass works the clipped band out again from the project and holds every
  run to it, and still refuses any cut whose tool passes the stock's
  edge. A band that stays on the stock exports the same program as
  before ([#495]).
- **Documentation:** the Inlay chapter's new "Choosing a V-bit for an
  inlay" recommends a 60° or 90° bit, which seats within about 0.05 mm,
  and explains why 15° and 30° bits fit less closely: their plugs may
  stand up to about 0.3 mm proud in sharp corners and tight features
  until [#506] is fixed. The inlay quick start points to it ([#507]).
- **Documentation:** the Inlay chapter's narrow-bit note now says how
  far 15° and 30° plugs stand proud after the fixes since: under about
  0.1 and 0.2 mm in millimetre programs, and more at a hairline point in
  an inch program ([#501]).
- **Documentation:** the Inlay chapter's narrow-bit note now says that
  in millimetres the 30° and 15° bits seat within 0.05 mm, except where
  a V-bit floor's ring corners stand up ([#506]).
- **The V-bit floor is as even at its corners as along its rings (#522,
  #527).** Where the V-bit clears a floor in rings, the rings' corners
  and the places the ring tree drops a step as noise left ridges up to
  twice the straight-run ridge (0.292 mm against 0.2 mm round an L's
  reflex corner), and a 15° plug on a glue gap just above the
  straight-run ridge rested 0.16 mm proud on a corner's peak. The V-bit
  now also cuts every piece of the floor more than half a step-over from
  its rings, from inside the nearest lap, so no point of the floor stands
  above the straight-run ridge, `step_over_fraction × F` for a V-bit.
  `check` and the export summary print that one height, and a glue gap of
  the straight-run ridge seats. V-bit programs with a floor grow: the
  sign's V-bit program by 1.8 %, the "DC" inlay's female by 16 % and its
  male by 35 %, with fewer lifts. Arc fitting no longer fits a run on a
  circle under six tolerances in radius, which the safety pass could
  refuse once its centre was rounded to the written places.

### Fixed

- **Properties say what every shape is.** A rectangle, circle, polygon
  or another shape that keeps its sizes was headed with its kind, but a
  line, an arc, a spline, a path, an imported outline and a converted
  shape were not. Now every selected shape's Properties open with what
  it is: *Rectangle*, *Hexagon*, *Text*, *Line*, *Arc*, *Spline* (one
  open path all of lines, arcs or curves, as its tool names it) or
  *Path* (anything else). Several shapes are headed with the kind they
  share, *Rectangles*, or the family, *Polygons* or *Paths*, else
  *Mixed shapes*
  ([Placing shapes](docs/book/src/user-guide/placing-shapes.md)).
- **Line art from Inkscape and Cricut files can be cut.** Their outlines
  often close a few micrometres short of where they began, or double back
  on themselves where a curve's handle overshoots; DreamCarve then said
  *the outline crosses itself* and cut nothing. A drawing imported now is
  closed on its start and has such spikes taken out, neither moving it
  further than the flatten tolerance.
- **Where an outline crosses itself is shown.** The Viewport rings the
  spot in red, and a click on the error in the Warnings drawer selects
  the shape and zooms to it; the message names the fix.
- **Shape ▸ Repair Outline.** It closes and despikes the selected
  shapes' outlines as an import now does, and untangles one that really
  crosses itself into the outlines it encloses: for projects made before
  this release, and drawings that cross themselves on purpose or by
  accident.
- **Fit to shapes fits the pictures too.** It sized the stock round the
  shapes only, so a photo larger than its trace ran off the stock.

- **Fit to shapes moves the pictures too.** It moved the shapes and left
  every picture where it was, so a trace no longer sat on its photo and
  a Photo V-Carve moved against the shapes cut beside it.
- **An operation an error stops is no longer said to cut nothing.** Its
  row and the editor said *This operation cuts nothing with this tool*,
  in amber, over the error that really stopped it.
- **A stroked outline that closes raises no import warning.** A
  drawing's outlines drawn as lines with no fill, as Inkscape draws them,
  were reported as `svg_stroke_only_path`, *an open path no Inlay or
  V-Carve can cut*, though they are imported closed and cut as drawn; a
  hairline outline could also raise `feature_below_size`. Only a stroked
  path left open is reported now, and the coaster of the quick start
  lists no check.
- **A DXF made in inches makes a project in inches.** New from drawing
  and `dreamcarve init` made every DXF a millimetre project, so a
  thickness typed as 0.75 was 0.75 mm. A project now takes the units the
  drawing is in, unless others are chosen.
- **A project is named after its file.** Its name stayed as it was made
  (*untitled*, or the drawing's name), so the programs' headers and the
  setup sheet said `Project: untitled` after the project was saved as
  `millers-sign.dcv`. Saving now names it after the file.
- **Save adds the extension.** A project saved under a name typed
  without `.dcv`, or a setup sheet without `.html`, was written without
  it where the save dialog adds none (Linux; on Windows, a different
  extension typed was kept). The extension is added, and a name so
  completed that names an existing file is refused rather than replaced
  unseen.

- **A ramp fits wherever a ring starts on a round wall.** A round
  pocket could warn `entry_fallback`, *no room for a ramp*, and plunge
  instead, when the tool came to it from above: the room for the ramp
  was looked for on one side of a start point on the wall only. The
  plunge was at the plunge rate, so the cut was safe; it was not what
  was asked for.
- **Deleting every shape no longer goes back to the start screen.**
  The start screen is for a project nothing has been done to. Once
  there is a step to undo or redo the empty stock stays in view, to
  draw on again.
- **A hidden layer is said to be left out.** `svg_hidden_object` told
  of a `display:none` layer that it "is imported and would be cut". It
  never was: nothing of such a layer is in the project. The warning now
  says the layer was left out and to show it in the drawing program if
  it should be cut. Objects hidden another way (`visibility:hidden`,
  zero opacity, neither fill nor stroke) are imported and would be cut;
  they have a warning of their own, in the old words.
- **Shapes that overlap by a hair are read.** Joining filled shapes
  (`image-prep`, and the checks for features too small to carve) could
  fail when two curved outlines overlapped by less than the flattening
  tolerance, a few thousandths of a millimetre. They are joined now.
- **A dogbone beside a very small helix exports.** An Inside or Outside
  Profile with dogbones, a helix a few hundredths of a millimetre across
  (a 1 mm bit at a 0.05 helix diameter) and arc fitting on failed to
  export with `OffMaterial`. The helix sits by the corner the lap starts at, so arc
  fitting wrote its handoff to that corner and the corner's dogbone as one
  arc, and the safety pass's corner-relief rule took straight cuts only.
  The rule now holds an arc point by point to the same material: clear of
  the walls or in a corner's relief zone. The cut is the one that was
  generated before, and no committed program changes.
- **The toolpath preview marks a carve as a carve.** `--preview` and the
  app's Viewport read every toolpath as level passes: a stretch that rose
  above the last descent was a tab mark, and a descent that began at it
  was a start circle. A carve changes depth all along its cut, so a Photo
  V-Carve of 48 grooves drew 453 start circles and 88 tab marks, and a
  V-Carve drew tab marks at its corners (98 on the sign's lettering).
  Tab marks are now drawn only for a cut that leaves tabs, a Profile and
  an Inlay's cut-out. A V-Carve, an Inlay's carve and a Photo V-Carve
  have a start circle where the bit comes down into the work: one at the
  start of each groove of a Photo V-Carve, and the same ones as before
  for a V-Carve and an Inlay. No program changes.
- **A clipped Inlay cut-out places the tabs it was asked for (#710).**
  Where a male's band runs past the board, its cut-out is cut in several
  stretches, from the board's edge to the board's edge, and each stretch
  took the whole tab request: a cut-out asked for four tabs and clipped
  into three stretches was cut with up to twelve. The request is now for
  the cut-out as a whole. The stretches share a count by length, the
  largest remainders rounded up, and tabs at distances count along the
  stretches end to end. A stretch too short for its share still gets
  fewer, with `tabs_cover_most_of_contour`. The cut-out's tabs are now
  placed before it is cut, and the safety pass places the same ones. A
  cut-out the board does not clip is cut as before; no committed program
  changes.
- **A cut written outside every operation is refused.** A post-processor
  definition's header or footer line can hold a `G1`, `G2` or `G3`. Such
  a line belongs to no operation, so the safety pass held it only to the
  material bottom, a running spindle and a feed above zero: it has no
  toolpath to reproduce, no material of its own and no tool to take its
  rates from. A footer of `G1 Z-1 F5000` exported, a plunge into the
  stock at 5000 mm/min. Export now fails for any cut on a line of no
  operation, and names the line. The bundled definitions have no such
  line, so no program changes.
- **The safety pass fails closed when its own lookup misses (#711).**
  Where the pass looked something up in its own data and did not find
  it, 31 of 102 places read the miss as nothing to check, which is a
  pass. None could be reached from a project. Each now refuses: project
  data that does not resolve (a tab request that cannot be placed, a tab
  whose outline is missing, a Profile without a stock top) refuses the
  run it belongs to, and a miss in the pass's own data stops export with
  an error that says the defect is DreamCarve's, not the project's, and
  that no program was written. No committed program changes.
- **A generator stops when it meets a state that should be impossible.**
  Where a toolpath generator's own lookup missed (a pass, a ring or a
  chain its earlier steps should have made), it skipped that pass, or
  carried on from a stand-in point or depth, and said nothing: a program
  could have come out with a pass missing. Every generator, the
  sequencer, tab placing and corner relief now stop instead, with an
  error that names the operation, says the defect is DreamCarve's and
  not the project's, and that no toolpath was produced. No test, sweep
  or committed program meets the error, so no dropped pass was found.
  The offset, boolean and medial-axis code under the generators is not
  done yet.
- **A plug no longer stands proud at a short dead-end channel inside a
  drawn boundary (#713).** The medial axis prunes its short dead ends by
  a length that follows the sampling step, and the step grows with the
  region. In a male's band inside a large drawn boundary, a channel
  between two serif feet, 0.44 mm wide and 0.60 mm long, fell under that
  length: the male cut nothing in the channel's last 0.3 mm and the plug
  stood 0.182 mm proud. The same letters with a `margin_mm` band seated.
  A pruned dead end is now put back when it reaches a wall that nothing
  left of the axis reaches. A V-Carve or Inlay of another design can
  gain a few short cuts into such channels; no committed program
  changes.
- **A smooth tab at the end of an open path is no longer cut away.** A
  smooth tab whose span the end of an open path cuts short kept its
  whole slope, laid inside what was left of the span. A pass was then at
  its own depth at the path's end, within the tool's radius of the tab's
  centre, and cut the tab through: on a 15 mm line cut on its Right with
  a 2.578 mm bit and one smooth tab 1 mm wide at distance 0, the last two
  passes plunged at the tab's centre, about 1 mm below its top. The tab
  now holds its top right to the path's end, as a `rect`
  tab does. The safety pass also holds a plunge off a tab on an open
  path now (an On line Profile's, a clipped Inlay cut-out's stretches,
  and a Left or Right Profile's); it held one on a closed outline only.
  No committed program changes.
- **An Inlay's schema error names its field (#712).** A `.dcv` with a
  wrong or missing value inside an Inlay reported the error at
  `operations[1]` alone. It now names the field and its line,
  `operations[1].step_over_fraction`, as every other kind of operation
  does.
- **A large or hostile DXF cannot stall `init` or write to the
  terminal.** Joining a drawing's lines into shapes, and dropping
  duplicate shapes, compared every piece with every other: about 10¹⁰
  steps for a drawing of 100,000 lines. Both now look pieces up by
  position, give the same shapes in the same order, and work to a
  budget; a drawing past it fails with an error that says to simplify it
  or lower the join tolerance. A layer, block or type name or a handle
  could carry an escape or a line break into shape names, warnings and
  errors that the CLI prints; every control character in DXF text is now
  replaced with U+FFFD, the replacement character, where it is read. A
  read error quotes the first 80 characters of the line, not all of it,
  and the warnings for missing and too deeply nested blocks name the
  first 20 and count the rest.
- **No file is read without a size limit.** A project, drawing, tool
  library or configuration file of any size was read whole into memory.
  One over 256 MiB is now refused, in the CLI and the app, with an error
  that names the file, its size and the limit; a Fusion library given as
  plain JSON is held to the 64 MiB an archive's document already was.
- **`init` and `image-prep` never replace a file.** Both checked that
  their output did not exist and then moved it into place, which
  replaced a file that appeared in between. The output is now put in
  place by a step the file system refuses when anything is there.
- **The safety pass sees a cut cross an arc past a half turn (#686,
  #694).** A wall drawn as an arc of more than 180°, a 270° D-shaped hole
  or island for example, was read as farther from a cut than it is, so S9
  and S17 could pass a Pocket or V-Carve cut that crosses it; the offset
  and boolean library also mis-measured such an arc's overlaps. Every such
  arc is now split exactly at its middle before it is measured, offset or
  intersected, and DXF import stores it as its two halves (one more vertex
  per arc). No committed program changes.
- **Export no longer spends a minute fitting arcs on a long V-bit run
  (#480).** A run whose moves vary from a fraction of a micrometre to
  millimetres tried millions of arc windows. Windows that no circle could
  pass are now skipped before fitting, the same arcs are found, and the
  program is byte for byte the same.
- **No crash on a sliver of a shape (#611, #637).** A contour a few
  micrometres across, or nanometres wide, such as the sliver a stroke
  union can leave, crashed `image-prep` and the V-bit floor inside the
  offset library. Such contours are now handled; programs are unchanged.
- **A V-bit floor cuts the corner cusps a clearing pass leaves (#695).**
  An end mill cannot reach a floor's convex corners, so it leaves a cusp
  at each, and the booleans could join neighbouring cusps by hairline
  strips along the edges into one piece the floor took for noise. The
  V-bit then cut none of them: a regular heptagon with a 3.175 mm end
  mill and a 15° bit kept wood 0.8 mm above its floor at every corner,
  and in a line-art inlay such a cusp held the plug 0.328 mm proud. The
  floor now keeps every part of a piece at least twice the flatten
  tolerance wide. The tutorial programs are unchanged.

- **Pocket and clearing rings no longer grow thousands of vertices
  (#474).** Where a Pocket's or a clearing pass's rings step round
  several islands or inlay plugs that they merge, each step flattened the
  ring's round joins to chords and the next step put a join on every
  chord, so a ring about doubled its points each time. Each ring is now
  simplified within half the flatten tolerance before the next is
  stepped from it, one-sided, so no ring comes nearer a wall or an
  island than before and each sits at most the tolerance inside where it
  was. The "DC" tutorial male exports in 1.1 s, not 3.4 s, and its
  clearing program has 3578 lines, not 8822; a rounded line-art male
  (`blobs`) exports in 0.65 s, not 10.8 s. A pocket whose rings keep
  their arcs is cut exactly as before.
- **DXF import reads carriage-return line endings (#667).** An ASCII DXF
  whose lines end in a lone carriage return (old Mac style; some
  programs still save AutoCAD 2018 files that way) failed `init` with
  "line 1: … is not a group code", since only LF and CR LF ended a
  line. A line now ends at CR LF, LF or a lone CR, mixed within one
  file.
- A V-Carve or Inlay of line art no longer stops at "would cut 0.0000 mm
  past a wall". Where a drawn line ends inside a region, a thin wedge of
  material narrower than the medial axis's sampling step, a straight cut
  between two points of the medial line could cross the wedge's tip at
  the stock top, where the V-bit's cone is a point and the cone test saw
  no overlap; the generator's own check then refused the whole
  toolpath, reading the distance at the move's end, where it is 0. The
  carve now goes round such a tip on the medial line, a cut that would
  still cross it is lifted over, and no corner's cut runs along a wall
  to the next corner. A real violation is still refused, and the message
  now gives the distance where the tip is farthest out, never 0
  ([#463]).
- A male Inlay of several shapes with a large `outline_rounding_mm` and a
  clearing pass no longer fails export with "would cut … mm² outside the
  material". Where the rounding closes the band over wide gaps, the
  clearing pass's rings step round the plugs many times and gather long
  runs of tiny arcs, and the offset library sometimes returned nothing for
  them: a plug the rings must go round vanished from a ring, which would
  have cut into it, or the check's swept area lost its inside and counted
  the plugs as cut. Every offset is now checked against the area it must
  enclose and made again a finer way when it falls short; an offset that
  passes the check is used as before ([#466]).
- A male Inlay of lettering with `outline_rounding_mm` and a clearing pass
  no longer fails export with "would cut … mm² outside the material" when
  one of the pass's rings comes within a few thousandths of a millimetre
  of itself. The offset library grew such a ring without the loop round
  its inside, so the check counted the plugs the ring runs round as cut,
  though the toolpath stayed in the band. A grown offset is now also held
  to the most area it can enclose, and made again a finer way when it
  exceeds it. The fixtures' programs are unchanged ([#490]).
- A male Inlay with arc fitting on no longer fails export with "the
  program does not reproduce operation … move …" where the V-bit goes
  round a ring of the band past a full turn. The arc fitter took the whole
  run as one arc, and an arc's sweep comes from its ends, so the program
  would have cut the last part of the run and skipped the lap before it;
  the safety pass refused it. A fitted run now turns at most once. The
  fixtures' programs are unchanged ([#502]).
- An Inlay whose design has two parts that nearly touch now seats. Where
  two parts came within a few hundredths of a millimetre of each other,
  the V-bit could not carve the gap, or not the narrow wedge either side
  of it: the female left a knife-edge wall standing between the two
  pockets, the male cut no groove between the two parts of its plug, and
  the plug stood up to `depth_mm − glue_gap_mm` proud on the wall (3 mm
  on two squares 0.001 mm apart). Both sides now cut parts closer than
  0.05 mm as one shape, and warn `inlay_parts_merged` with the two
  shapes, the gap and where it is. Only the gap fills, and the safety
  pass merges the design from the project the same way.
  Plain V-Carve and Pocket cut their parts as drawn, and the fixtures'
  programs are unchanged ([#479]).
- A male Inlay without a clearing pass no longer fails export with "an arc
  in place of operation's straight moves that does not follow them". Round
  the band's V wall the arc fitter replaced a few moves a few thousandths
  of a millimetre long with arcs on a circle 0.008 mm in radius, within
  0.002 mm of the moves, and the safety pass's arc check (S12) lost its
  place along them and refused them. The check now places each move on
  the right arc, and still refuses an arc that strays from its moves. The
  fitter and the check also find where an arc bows farthest from a move
  more exactly, so an arc no longer strays a few hundred-thousandths of a
  millimetre past the arc-fit tolerance; a few arcs of other programs
  change where they did ([#453]).
- An Inlay's plug now seats in sharp corners with narrow bits. To keep
  every written move inside the walls, a V-Carve's groove into a corner
  stopped where the bit's tip was half a unit of the program's last place
  from both walls, which is far short of the tip in a corner a few
  degrees wide; the plug kept that wood and stood 0.124 mm proud in a 5°
  notch with the 15° bit. The groove now runs on to a point the program
  writes exactly, as near the corner as one lies, wherever the move from
  there stays inside as written. The 5° notch seats within 0.05 mm with
  every bench bit in millimetres; in a four-place inch program the 15°
  and 30° bits can still stand up to 0.16 and 0.08 mm proud at so sharp
  a corner. A program's corners start nearer their tips, so the sign
  quick start's background now starts at its corner ([#499]).
- An Inlay's female now carves all the way into a corner between 120°
  and 130°. Only a stub of the medial axis into such a corner survived,
  and the corner's tip joined the stub, so the groove stopped 0.025 mm
  in and the plug stood 0.188 mm proud with the 15° bit on line art.
  The branch now runs on to the rest of the axis. The Inlay chapter's
  note on narrow bits says what still keeps them from seating within
  0.05 mm ([#500]).
- Narrow-bit Inlays now seat within 0.05 mm in millimetre programs at
  the tight features that held them up: a line ending inside the design,
  a narrowing curve, two parts nearly touching. A fixed allowance
  sideways becomes 7.6 times that in height under a 15° bit, so the
  generator's small allowances now shrink with the bit, as its wall
  tolerance does: the V-bit floor's outline, the medial axis's reach
  into a corner and the carved edge's allowance. Short stretches between
  fitted points are sampled, the carve's nodes beside drawn arcs are
  measured against the arcs themselves, and an export no longer writes an
  arc only a few units of its last place across. In the stress sweep the
  15° bit's failures in millimetres fell from 16 designs to 2 and the 30°
  bit's from 6 to none; the 2 left are the V-bit floor's ring corners
  ([#522]). Of the repository's programs only a few V-Carve and Inlay
  programs change, by a few lines; a narrow bit's programs grow by up to
  a quarter in lines ([#501], [#506]).

## [0.2.0] - 2026-10-27

Phase 2: every 2.5D operation except V-Carve, from SVG or DXF, for six
controllers.

### Added

- **Pocket operation.** Clears everything inside a closed shape to depth, in
  passes. Shapes inside a pocket are islands and stay standing; a shape inside
  an island is pocketed again. Two clearance strategies, named as VCarve names
  them: `offset` (rings stepping in from the wall) and `raster` (parallel lines
  at an angle you choose, joined in a zigzag). Both end with a wall pass, first,
  last or none. Stepover is a fraction of the tool diameter (`init` and the tool
  library default to 0.4), and `stock_to_leave_mm` leaves material on the walls for a
  finishing pass.
- **Rest machining.** A Pocket can name an earlier Pocket in `rest_of` and then
  clears only what the larger tool could not reach.
- **Drill operation.** Drills at the centre of each circular shape: simple,
  peck with a full retract, peck with chip breaking, and dwell. Shapes that are
  not circles are skipped with a warning. On LinuxCNC and Mach3 you can turn on
  canned cycles (`use_canned_cycles`, off by default) to get `G81` and `G82`
  lines; every other case writes the same holes as plain moves. With a
  clearance height, a Drill of separately drawn circles is written as cycles
  from it, which `G98` returns each hole to ([#305]). One that also has a
  part with several holes, so it crosses at both the clearance height and
  safe Z, is written as one series per part from safe Z, each ended by
  `G80`, with the rise to the clearance height between them ([#314]).
- **Bore operation** ([#387]). Cuts each circle bigger than the end mill
  to the size you drew, as Fusion's "2D Bore": the bit spirals down a helix
  inside the hole, `pitch_mm` a turn (the tool's step-down by default, never
  more), from 1 mm above the stock top to the depth, then cuts one full circle
  there and moves to the centre before it lifts. `direction` is climb or
  conventional, and `stock_to_leave_mm` leaves material on the wall for a second,
  finishing Bore. A hole the bit has no room to spiral in is skipped with
  `bore_no_room` (one the bit's size is a Drill's, and the warning says so),
  and one wider than twice the bit with `bore_leaves_core`, since the helix
  would leave a core that comes loose in a through hole; clear that with a
  Pocket. The helix is written as short `G1` moves and the circle as four
  `G2`/`G3` arcs, which every bundled post-processor writes. The export
  safety pass holds every move of a Bore within the helix radius of its
  hole's centre. Format version 18; an older DreamCarve refuses a version 18
  file.
- **Engrave operation.** Cuts along open and closed lines with the bit centred
  on the line, at a fixed depth, in passes. `alternate_direction` cuts an open
  line back and forth instead of retracting between passes.
- **Several operations per project**, cut in the order they are listed, never
  regrouped by tool. `check` warns `cut_inside_freed_part` when an operation
  cuts inside a part an earlier one has already cut free, and hints
  `tool_change_avoidable` when the same tool is used in two operations that are
  not next to each other.
- **Machining order** (`machining_order`) on Profile, Pocket and Engrave:
  finish each shape before the next (`full_depth_first`, the default), or cut
  each pass across every shape before going deeper (`pass_first`), for vacuum
  tables.
- **Entry** on Profile and Pocket: a straight plunge, a zigzag ramp at an angle
  (default 15°), or a helix. An entry that does not fit falls back (helix to
  ramp, ramp to plunge) with an `entry_fallback` warning. A ramp's or helix's
  descent never goes faster than the plunge rate.
- **Arc lead-in and lead-out** on Profile, with an overcut distance. A lead
  that would cut into the part or another shape is shrunk (`lead_shrunk`) or
  dropped (`lead_dropped`).
- **Corner relief** on Pocket and Profile: dogbone or T-bone notches in the
  inside corners a round bit cannot reach, so square parts fit. The notches
  are cut as part of the wall pass: on every pass, the Pocket's wall ring or
  the Profile's lap goes out to each corner and back as it turns it, with no
  lift, stepping down at the tool's step-down. A Pocket with stock to leave
  still cuts its notches in a separate pass after the pocket ([#373]).
- **On line Profile of open paths.** An open path can now be cut On line, with
  ramps and tabs, as VCarve's Profile "On" does ([#175]). Inside and Outside still
  skip open paths.
- **Left and Right Profile of open paths; project format version 10.** A
  Profile with `side` `"left"` or `"right"` cuts beside an open path, one bit
  radius to its left or right looking from its first vertex to its last, as
  VCarve's Profile "to the Left" and "to the Right" of an open vector do
  ([#207]). The cut ends square at the path's ends, ramps along its own path,
  takes tabs, and has no lead or corner relief. `direction` is the milling
  mode, as on a closed shape: climb keeps the part on the right of travel, so
  Left climb starts beside the first vertex and Right climb beside the last
  ([#287]). A closed shape in such an
  operation is skipped with `side_needs_open_path`, and a cut that would cross
  another of its lines or reach the part side of one stops the export. A
  version 9 file loads unchanged; older DreamCarve versions cannot read
  version 10 files.
- **One program with tool changes, or one per tool.** Set your default once in
  the user config file (`config.toml`, `[export] tool_change_mode`), which
  `init` and `export --post` copy into new projects. Override it per export with
  `--one-program` or `--programs-per-tool` without changing the project. One
  program needs `M6`, which of the six post-processors only grblHAL has.
  `dreamcarve config path` prints where the config file lives.
- **Tool numbers.** A tool can carry a `number`; export writes it as the `T`
  word and in program file names (`plaque-1-T3.nc`). Without one, the tool's
  place in the list is used, as before.
- **Tool library** in your config directory: `dreamcarve tools list`,
  `tools add <project.dcv> <tool>`, `tools export <file>` and
  `tools import <file>`. Import reads DreamCarve JSON and Fusion `.tools` and
  `.json` libraries, following Autodesk's published schema, and reports each
  tool as imported, skipped (with the reason) or already present. Projects keep
  their own copy of each tool, so editing the library never changes a project.
- **Tool vendor and product id; project format version 16, tool library
  version 2.** A tool can carry its `vendor` and `product_id`, which Fusion
  import fills in from the library. Imported tools are named `<vendor>
  <description>` (`IDC Woodcraft 1/4" Downcut`), without repeating a vendor
  the description already starts with, and when two tools would share a name
  the second gets its product id (`… Diamond Engraver (ED-14)`) before
  falling back to ` (2)`. `tools list` shows VENDOR and PRODUCT columns.
  Older projects and libraries open with both unset ([#379]).
- **DXF import.** `dreamcarve init part.dxf` reads LINE, ARC, CIRCLE,
  LWPOLYLINE, POLYLINE (with bulges), SPLINE, ELLIPSE, INSERT and MINSERT,
  ASCII or binary, with older files' code pages. Arcs stay arcs. Units come from
  `$INSUNITS`, or `--units` when the file has none. Layer names become shape
  names, `--layer` imports only the layers you name, and `--join-tolerance`
  joins line ends that meet. Entities DreamCarve does not read (TEXT, MTEXT,
  DIMENSION, HATCH and others) are counted in a `dxf_entities_skipped` warning.
- **Four more post-processors:** LinuxCNC (`.ngc`), Mach3 (`.tap`), UCCNC
  (`.txt`) and generic RS274/NGC (`.nc`). Each line of each definition was
  checked against the controller's documentation, and the definitions' README
  cites the source. Every controller gets the same tool motion; only the dialect
  lines differ.
- **Arc fitting at export.** Runs of short straight moves that lie on a circle
  within `arc_fit_tolerance_mm` (default 0.01 mm) are written as `G2`/`G3`
  arcs, so a curve exports as a few arcs instead of hundreds of lines. Set it to
  `null` to turn fitting off.
- **Placed tabs.** A tab is now part of the project, placed on one outline of
  one shape with its own width, height and shape, and it moves with its shape
  ([#105]). Every enabled Profile that cuts that outline rises over it.
  `dreamcarve tabs place <dcv> <op> --count N` places tabs with the rules of
  the tab setting (none on holes unless `--on-holes`, fewer on a short
  outline), `--at d1,d2,…` puts them at distances along each outline,
  `tabs list` shows every tab and the Profiles that cut round it, and
  `tabs clear` removes them (`tabs clear <dcv> <op>` the tabs one Profile cuts
  round, naming any part a through cut then frees with no tab). A Profile cuts
  round a tab only when its cut goes below the tab's top. `check` warns
  `tab_not_crossed` for a tab no enabled Profile cuts round, and `tab_on_hole`
  for a tab that holds a hole's slug.
- **`tabs place --replace`.** Swaps the tabs an operation cuts round for the
  new ones in one step, printing each tab removed and placed ([#293]). Without
  it `tabs place` still adds, and now notes an outline that already had tabs.
- **Tabs far off their outline; `tab_on_hole` once.** `check` and `export`
  warn `tab_off_outline` for a tab whose point is farther from its outline
  than its width plus the widest bit that cuts round it, and `tabs list`
  shows each tab's distance in a new `OFF_MM` column ([#300]). `tabs place`
  warns `tab_on_hole` once for each tab it puts on a hole. `check` and
  `export` no longer repeat it for tabs placed there for that cut, such as
  those a version 8 file's `on_holes: true` request asks for.
- **Estimated run time.** `export` and `check` print how long each program,
  and all of them together, should take: feed moves at their feed rates
  (arcs by their length), dwells, and rapids at the rate you set in the new
  `[estimate] rapid_mm_min` of `config.toml`, all times `scale_factor`.
  Without a rapid rate the rapids' distance is printed instead of a guessed
  time. Acceleration and the time at pauses and tool changes are left out,
  and the line says so ([#280]). The estimate never changes a program.
- **Clearance, tool-change and park heights; project format version 12.**
  The project's `heights` sets a clearance height above the stock, for moves
  between parts, between operations, at a tool change and at the end (each
  operation's `safe_z_mm` stays the height between passes of one part, like
  Fusion's retract height); a tool-change height in machine coordinates,
  written as `G53 G0 Z…` before every tool-change stop and at the end of
  every program, on grblHAL, GRBL and LinuxCNC; and a park point the
  program ends over, like VCarve's Home position ([#283]). All three are
  `null` on upgrade and from `init`, which exports as before. `export` and
  the program's header say to home the machine when a program lifts with
  `G53`, and what keeps a lift outside the travel from moving: on grblHAL
  and GRBL, Z homing upward or soft limits on (`$20=1`), since where Z homes
  downward the lift would otherwise drive Z down; on LinuxCNC, homing, after
  which its soft limits always apply ([#308]). The definitions gain
  `work_coordinates.machine_command` (`"G53"` on every grblHAL, GRBL and
  LinuxCNC version, `null` on the others), added in place: no program's
  bytes change. LinuxCNC's `G53` was checked against its 2.9 interpreter
  source ([#306]). Mach3, UCCNC and generic still refuse the tool-change
  height: their manuals do not say what `G53` does with a tool length
  offset, and the definitions README gives each reason.
  Older DreamCarve versions cannot read version 12 files.
- **Structured warnings.** Every warning from `check` and `export` has a stable
  code and names the operation and shape, printed as `code: message`. The
  Warnings chapter lists them all.
- **Toolpath preview.** `export --preview part.svg` and `check --preview
  part.svg` draw every operation's toolpath over the stock and the shapes, at
  1:1 in millimetres: cuts in each operation's colour, rapids dashed, a heavy
  mark where the bit rises over a tab, and a circle the size of the bit with a
  tick in the cut direction where each pass starts, so you can see where
  `at_distances` tabs are measured from. `export` writes it with the programs,
  all or none; it is never written over the project, a program, or a file that
  is not an earlier preview ([#281]).
- **Inch input.** Any length or feed in a project or tool library file may be
  written with its unit: `"depth_mm": "0.5 in"`, `"1 1/4 in"`,
  `"feed_mm_min": "60 in/min"`, `"safe_z_mm": "5 mm"`. Inches are converted to
  millimetres when the file is read, rounded to the exact decimal (6 places
  for a length, 3 for a feed, [#380]), so the program is the one the
  millimetre numbers give; a bad unit is an error at its line and column. A
  command that saves the file writes millimetre numbers back ([#282]).
- **Profile last pass stock to leave; project format version 13.** A Profile's
  `last_pass` (`stock_to_leave_mm`, `thickness_mm`, `reverse`) is VCarve's "Last
  Pass Allowance": every pass but the last runs `stock_to_leave_mm` farther from
  the part, and the last pass cuts on the part's path at full depth, so it
  takes an even skin off the whole wall and leaves no step marks
  ([#284]). `thickness_mm` sets how deep that last pass is; `reverse` cuts it
  the other way round. Tabs, leads, ramps, helixes and corner relief work with
  it: the earlier passes rise over a slightly longer stretch round each tab,
  and the notches are cut from the last pass. The stock to leave must be more than
  0 and at most a third of the bit's diameter, on an Inside, Outside, Left
  or Right Profile, and `thickness_mm` at most the step-down. The last pass takes
  off at most the stock to leave (√2 times it in a square corner), except in a
  sharp corner, where it takes the wedge the earlier passes stop short of,
  up to a third of the bit ([#324]): triangles and stars cut inside, V
  notches cut outside and letters such as A, V and W are cut, not refused.
  A drawing the earlier passes cannot follow (a band, neck, slot, notch or
  hole that fits the bit but not the bit plus the stock to leave, a tip whose
  wedge is thicker than that, or a part that close to another) is refused,
  naming the shapes. A one-pass
  cut warns `last_pass_unused`. `last_pass` is `null` in
  `init` and in upgraded projects, which cut exactly as before. Older
  DreamCarve versions cannot read version 13 files. Left and Right
  Profiles take a last pass too ([#311]): the earlier passes run the
  stock to leave farther to the cut side and end on the same lines through the
  path's ends as the last pass, so none cuts past an end and the skin is
  taken off right up to each; `reverse` starts the last pass at the other
  end. The earlier passes must keep the bit's radius plus the stock to leave
  from every other line and the strip it keeps. On an outline or an open
  path, the earlier passes now also rise over the thin edge of a tab where
  the last pass rises onto it, at the far side of its cut.
- **Tabs off corners and the Profile start point; project format version
  14.** A tab request's `avoid_corners` slides each tab that sits where the
  bit's path turns 30° or more within one bit diameter to the nearest place
  off it, at most half way to the next tab and never onto it; one with
  nowhere to go stays and warns `tab_on_corner`, so no tab is lost
  ([#285]). `tabs place --count` does the same unless `--allow-corners`.
  A circle more than about 1.91 bit diameters in radius has no corner, so
  the coaster cuts as before. A Profile's `start` (`"auto"`,
  `"first_vertex"`, or `{ "near": { "x_mm", "y_mm" } }`, VCarve's "Use
  vector start point" and "Start At") starts each closed outline's cut at
  its bit path's point nearest the drawn first vertex or that point: a
  request's tabs count from there, a lead arrives there or is dropped, and
  an entry with no room there falls back instead of moving. `init` writes
  `avoid_corners: true` and `start: "auto"`; upgraded projects get
  `false` and `"auto"`, and cut exactly as before. Older DreamCarve
  versions cannot read version 14 files.
- **Hole tabs that hold their slugs; project format version 15.** Each placed
  tab records in `holds_slug` whether it is meant to hold the slug of the hole
  it is on ([#302]). `tabs place --on-holes`, with `--count` or `--at`, and a
  request with `on_holes` write `true` for the tabs they put on holes, and
  `check` and `export` no longer warn `tab_on_hole` for those, even when they
  sit on the hole's outline or the Profile's bit or side has changed; any
  other tab on a hole still warns on every run. `tabs list` shows the flag in
  a new `HOLDS_SLUG` column. Upgraded projects get `null`, which warns as
  before, and cut exactly as before. The flag changes no cut. Older
  DreamCarve versions cannot read version 15 files.
- **Post-processor end-to-end plan and motion check.** `docs/testing/post-processor-e2e.md`
  says, for LinuxCNC, Mach3, UCCNC and generic, what is checked automatically,
  what cannot be and why, and the manual and air-cut procedures for the rest.
  `tools/rs274-motion` (dev only) runs those programs through LinuxCNC's
  `rs274` interpreter and compares its moves, feeds, dwells, canned cycles and
  `G53` lifts with DreamCarve's own reading, line by line ([#299]).
- **Controller run form.** A GitHub issue form, "Controller run", records one
  manual run of a program on a controller's demo or simulation mode or on a
  real machine: the controller and version, the DreamCarve version, the
  program and project, and the result of each check in the plan's procedure.
  The post-processors chapter lists a controller as not yet checked on a real
  machine until a passed real-machine run is recorded with it ([#330]).
- **Warning for a last pass round a curve drawn as lines.** A Profile's last
  pass slows down round true arcs, but not round a curve flattened to many
  short straight lines: a DXF ellipse or spline, or an SVG curve that is not a
  circle. Where such a curve bends so tightly that the bit's cutting edge
  moves more than 1.5 times the feed (in a 12 × 8 mm ellipse cut Inside with a
  6.35 mm bit, about 1.9 times), the operation warns
  `last_pass_flattened_curve`, naming the shape and where. Feeds and G-code
  are unchanged. Lower the feed, use a smaller stock to leave, or redraw the curve
  with arcs ([#350]).
- **Documentation:** a quick start, "A pocketed plaque from DXF", and chapters
  for Pocket, Drill, Bore, Engrave, machining order, importing DXF, the tool library,
  configuration and warnings. The Profile, post-processor, project file and
  safety chapters cover the new settings.

### Changed

These change what a project from 0.1 exports, or how DreamCarve behaves.

- **`allowance_mm` is `stock_to_leave_mm`; project format version 19.**
  The material a Pocket, a Bore or a Profile's last pass leaves on the wall
  is its stock to leave, as Fusion names it, so it no longer shares a name
  with `through_cut_allowance_mm`, the depth a cut may go below the stock
  ([#394]). A version 18 file loads with each value under the new name, and
  exports the same G-code; saving writes only `stock_to_leave_mm`. The
  validation code `last_pass_allowance` is now `last_pass_stock_to_leave`,
  and messages say "stock to leave" for "allowance".
- **Inch tools import with exact millimetre values.** Fusion import rounds
  every value it converts from inches, lengths to 6 decimal places and feeds
  to 3, so 3/16" is 4.7625 mm and 60 in/min 1524 mm/min instead of
  `4.762499999999999` and `1524.0000000000005`; the computed stepover
  fraction is rounded to 6 places. Values in millimetres are kept as written.
  A library is not rounded when it opens: re-import with `tools import
  --replace` to update tools imported by an earlier build ([#380]).
- **Imported shapes have exact coordinates.** `init` rounds every SVG and
  DXF coordinate to 6 decimal places of a millimetre, so a corner the SVG
  transform left at `10.00000027815501` is `10`. Bulges keep full
  precision: rounding them would move arc centres, and so I and J, by
  micrometres. Closed shapes stay closed, and a vertex that rounds onto its
  neighbour is dropped. A tool-centre coordinate that sat on a rounding
  boundary, such as the coaster's 46.5875 mm offset, may now be written one
  micrometre the other way ([#389]).

- **Shapes in one operation are cut nearest-first.** Shapes that are not nested
  are visited nearest-neighbour, starting from the first shape drawn, instead of
  strictly in drawing order (research decision D5, [#127]). A shape inside a hole
  is still cut before the hole, and ties keep drawing order ([#215]). A
  one-shape operation exports exactly as before.
- **One tab alone no longer warns `tabs_overlap`.** A single tab whose span
  covers its whole tool path warns only `tabs_cover_most_of_contour`; before,
  it warned that tabs overlapped as well ([#105]). The program is the same.
- **`init` writes a 15° ramp entry** for its Profile ([#119]). Projects from 0.1
  keep `entry: "plunge"` when upgraded, so they cut as before.
- **Ramps, helixes and straight plunges start 1 mm above the stock.** The bit
  rapids straight down from safe Z to 1 mm above the stock top (or 1 mm above
  the floor a previous pass cut), then descends at the plunge rate. Before, it
  fed down at the plunge rate all the way from safe Z, which was slow and cut
  air ([#214], [#227]). This also applies to upgraded 0.1 projects.
- **Drill pecks are counted from the retract height**, as a controller's
  `G83`/`G73` counts them. With `retract_mm` above 0, each peck ends that much
  higher and a hole may take one more peck: 12 mm in 4 mm pecks with a 1 mm
  retract is four plunges instead of three. Hole depth is unchanged ([#153]).
- **SVG circles and circular arcs are imported as arcs**, not as many short
  lines: circles, round ellipses, rounded-rectangle corners and circular path
  arcs, under any transform that keeps a circle round ([#70]). Their programs are
  shorter and the toolpath follows the exact circle.
- **Arc fitting is on by default.** `init` writes `arc_fit_tolerance_mm: 0.01`,
  and an upgraded 0.1 project gets the same value, so its programs use `G2`/`G3`
  where curves allow and get much shorter. The tool stays within 0.01 mm of the
  path it cut before. Set `arc_fit_tolerance_mm` to `null` for the 0.1 output.
- **grblHAL and GRBL definitions version 2.** The first header line is now
  `( Project: <name> )` on grblHAL and `; Project: <name>` on GRBL, so a project
  name can never start a controller command such as `( MSG, ...)` ([#171]). `init`
  writes version 2. A version 1 project keeps exporting version 1 bytes until
  you run `export --post <id>`, which upgrades it and says so.
- **grblHAL and GRBL definitions version 3.** The header, and the setup
  written again after every pause and tool change, cancel a canned-cycle
  motion mode (`G80`) and then cutter compensation (`G40`) after `G94`, so a
  mode left by an earlier job or by MDI cannot change the program ([#279]).
  `G49` is not added: both controllers fold an active tool length offset into
  the work zero you set, so cancelling it would move every Z. `export` now
  says so for grblHAL and GRBL programs. `init` writes version 3; a version 1
  or 2 project keeps its bytes until `export --post <id>`.
- **LinuxCNC, Mach3 and UCCNC definitions version 2** leave the tool length
  offset alone: the header no longer has `G49` ([#286]). The work zero you
  set with a tool length offset active includes the offset, so cancelling it
  at program start moved every Z by the offset, possibly deeper than the
  drawing. `init` writes version 2. A version 1 project keeps its bytes
  until `export --post <id>`.
- **Mach3 and UCCNC definitions version 3** cancel axis scaling (`G50`) and
  coordinate rotation (`G69`) in the header and in the setup written again
  after every pause ([#312]). Both controllers keep a `G51` scale and a `G68`
  rotation until something cancels them, and the end of a program does not,
  so a `G51 Z-1` left from MDI would mirror every Z and turn retracts into
  plunges. The safety pass accepts `G50` and `G69` only there, alone on a
  line, and refuses `G51` and `G68` on every definition. `init` writes
  version 3; a version 1 or 2 project keeps its bytes until
  `export --post <id>`.
- **grblHAL definition version 4** cancels axis scaling (`G50`) in the
  header, after `G40`, and in the setup written again after every pause and
  tool change ([#316]). grblHAL keeps a `G51` scale past the end of a
  program too. The safety pass accepts this `G50` under the same rule as
  Mach3's and UCCNC's. grblHAL has no rotation, so there is no `G69`. GRBL
  has no scaling and stays at version 3. `init` writes version 4; a version
  1, 2 or 3 project keeps its bytes until `export --post grblhal`. grblHAL's
  own `G50` leaves a scale whose X factor is 1 (such as `G51 Z-1`) in
  force, so soft-reset after any `G51` and check `$G`.
- **`export` warns grblHAL users about `G51`** ([#320]). Every export with
  a grblHAL definition whose header writes `G50` (version 4 and later)
  prints, once, after the tool length offset note: soft-reset after any
  `G51` and check that `$G` shows `G50`, because grblHAL's `G50` does not
  clear a scale that leaves X at 1. The note is printed only; no program
  changes.
- **On line Profile of an open path starts where VCarve's does:** conventional
  at the first vertex, climb at the last ([#242]). Tabs are still placed from the
  first vertex as drawn.
- **Profiles that would cut away material you keep are refused** with
  `BandNarrowerThanTool` or `PartNarrowerThanTool` instead of cutting:
  - an Inside Profile whose band (between an outline and an island, or between
    two islands) is narrower than the bit ([#192]); in 0.1 the bit gouged the part
    with no warning;
  - an On line Profile of a part whose hole is closer to its outline than the
    bit's diameter, or two holes that close ([#199]);
  - an On line open path that comes closer than the bit to its part's lines
    ([#210]);
  - a line cut On line that comes closer than the bit to itself, such as a
    hairpin or a star with sharp points ([#221]);
  - an On line Profile of a part so narrow that the bit removes all of it
    ([#223]).
- **Project format version 8.** Adds `arc_fit_tolerance_mm`, tool `number`,
  Profile `machining_order`, `entry`, `lead` and `corner_relief`,
  `post_processor.use_canned_cycles`, and the Pocket, Drill and Engrave
  operations. A version 7 file is upgraded in memory with values that keep it
  cutting as before (apart from arc fitting and the faster descent above), and
  is written as version 8 only when DreamCarve saves it (`export --post`).
  Older DreamCarve versions cannot read version 8 files.
- **Tabs per outline; project format version 9.** A Profile's tabs no longer go
  on its holes unless the new `tabs.on_holes` is `true`, so one operation cuts a
  part and its holes, holes first ([#109]). An outline whose tabs would cover
  more than half of its tool path gets the most tabs that cover at most half
  (a part keeps at least one; a hole may get none), and
  `tabs_cover_most_of_contour` says how many are cut; before, the tabs were cut
  as set. A version 8 file is upgraded with `on_holes: true`,
  so its holes keep their tabs.
- **Placed tabs; project format version 11.** Adds the project's `tabs`
  list, empty on upgrade ([#105]). A Profile's `tabs` setting stays as a tab
  request: it is cut exactly as before, and the first `dreamcarve tabs`
  command that saves the project writes it as placed tabs. `init` still
  writes its four tabs as a request. Once placed, two Profiles that cut one
  outline both rise over all its tabs; before, each rose over its own only.
  Placed tabs are never cut down on a short outline: they are cut as placed,
  with a `tabs_cover_most_of_contour` warning. Older DreamCarve versions
  cannot read version 11 files.
- `check` warns `cut_inside_tab_held_part` when an operation cuts deeper than
  half the stock inside a part that an earlier Profile through the stock holds
  only by its tabs, such as a hole cut after its tabbed part ([#269]). A
  lighter cut, such as a shallow engraving, stays quiet. A tabbed part used to count as
  held, so this order gave no warning.
- `export`'s summary states each operation's depth in the project's display
  units, with the post-processor's decimal places for them: `0.5000 in deep`
  in an inch project, `12.000 mm deep` (was `12 mm deep`) in a millimetre one
  ([#282]).
- **Names in comments keep their letters** ([#278]). Accented letters and
  common symbols in project, operation and tool names are spelled in ASCII
  instead of dropped: "Café Ø6 ½" is written `Cafe O6 1/2`, not `Caf 6`.
  A character DreamCarve has no spelling for is still dropped, and the
  characters controllers act on are still removed. This changes comment
  bytes only, on every post-processor and definition version, and only for
  names that hold such characters.
- **`export --post` keeps your settings** ([#277]). Switching post-processor,
  or upgrading to a newer version of your own, used to reset all six
  post-processor settings to the definition's defaults. Now a setting you
  changed, such as a longer `spindle_on_dwell_s`, is kept; one still at the
  old default takes the new one (so `nc` becomes `ngc` on LinuxCNC). A setting
  the new post-processor cannot use (`"m6"` without M6, canned cycles where it
  has none) is reset, and `export` names it, both values and why. Your
  configured `tool_change_mode` applies only to a reset mode. `--reset-settings`
  gives the old behaviour.
- **A Drill skips a circle smaller than its bit** ([#377]). A Drill never moves
  sideways, so such a hole came out the bit's size, larger than drawn, with
  only the warning `drill_tool_wider_than_hole`. It is now left out with
  `drill_hole_too_small`, naming the circle and both sizes, and the
  operation's other holes are still drilled; a circle within the project's
  `flatten_tolerance_mm` of the bit's size still counts as the bit's size. A
  Drill with every target skipped warns `drill_no_holes`. The new Drill field
  `allow_tool_wider_than_hole` (format version 17) drills such holes at the
  bit's size as before. **Behaviour change:** a project saved by an earlier
  build loads with it `false`, so its Drill skips those holes and the program
  changes; set it to `true` to keep them. Its warning now says that a Bore
  cuts a hole bigger than its bit to size ([#387]).
- **The plaque quick start bores its screw holes** ([#387]). Its four 5 mm
  holes were a Drill with the 6.35 mm bit and `allow_tool_wider_than_hole`, so
  they came out 6.35 mm; they are now a Bore with the 3.175 mm bit and come
  out 5 mm, as drawn. The operations run Bore and Engrave with the small bit,
  then the two Pockets and the cut-out with the large one, so there is still
  one bit change and the cut-out is still last. The programs are now
  `plaque-1-T2.nc` and `plaque-2-T1.nc`.

### Fixed

- A Profile's last pass no longer plunges through its stock to leave. It went
  straight down at its own start, where the stock to leave stands uncut to the
  stock top, as far as the earlier passes' floor before its ramp, or to the
  full depth with a plunge entry: up to 12 mm into material on a 12 mm cut in
  4 mm passes. It now goes down where the earlier passes ended, into their
  floor, with the operation's entry (a plunge one step-down deep, a ramp
  along their path inside their slot, a helix in their bore), then steps
  across the stock to leave onto its own path. No plunge goes deeper into uncut
  material than a step-down. A last pass lead-in that starts too far from
  the earlier passes' cut is left off with `lead_dropped` ([#339]).
- A Left or Right Profile with a last pass no longer fails export when its
  open path's end comes back beside its start. The two passes then start
  where they come within their own distance of that end, on two circles round
  it, so the last pass's step across the stock to leave runs a little off the
  normal, and the safety check refused it although it stays between the
  first segment's two passes, in material the operation cuts. The check now
  accepts a step between one segment's two offsets as well; a step past an
  open end or on the kept side still fails ([#358]).
- A Profile's last pass no longer comes down a tab taller than the step-down
  in one move. The earlier passes never cut the stock to leave, so at a rect tab's
  far end it dropped the tab's whole height into it: 6 mm for a 6 mm tab cut
  in 4 mm passes, 10 mm in a 1.44 mm-step cut. It now comes down in stages,
  first to the floor of the earlier pass beside it, then one pass level at a
  time, running a bit radius along its own path between them. A last pass
  that starts low on a smooth tab's slope, where the earlier passes ran
  higher, now runs along its path to where the slope is as high and comes
  back down the slope, instead of dropping straight onto it ([#348]).
- A Profile with tabs no longer cuts away one outline's tab with the cut
  round another. Where two of its shapes are closer than the bit, such as a
  hole round an island with a 3.6 mm band and a 7.27 mm bit, the hole's cut
  ran along the island's edge, rose only over the hole's own tab, and came
  back down inside the island's, so export failed. Each cut now rises over
  every tab its bit reaches, at that tab's height and shape, merged with its
  own tabs. Cuts that reach no other shape's tab are unchanged, and so is
  every committed program ([#362]).
- A Profile's last pass no longer overloads the bit in a small hole cut
  Inside. Its centre runs a much smaller circle than the wall, so at the feed
  its cutting edge moved up to 4.8 times as fast in an 8 mm hole with a
  6.35 mm bit, and took 3.6 to 4.1 times what a straight wall's last pass
  takes in a minute. Its inside arcs now run at the feed times the arc's
  radius over the wall's, rounded down, so the edge moves at the feed and
  the last pass removes at most a straight wall's share. The feed is never
  lowered below what the smallest hole the last pass cuts needs; an inside
  corner tighter than that warns `last_pass_edge_faster` ([#335]).
- The post-processors chapter no longer says that on LinuxCNC a `G53` lift
  outside the soft limits stops the program before the machine moves.
  LinuxCNC refuses the lift when it reads ahead to it, so the job can stop
  part-way, with the bit in the stock. The chapter now says so, and names
  the "Program exceeds machine limits" warning AXIS shows when you press
  Run, which catches it before anything moves ([#336]).
- A Left or Right Profile of an open path whose last (or first) segment is
  too short for the bit on the inside of the turn before it no longer cuts
  past the end. The cut beside the segment before it ran on past the line
  through the end vertex and took a sliver of the part at full depth: about
  0.05 mm² of the strip the path keeps for a 30° V with a 2 mm last segment
  and a 6.35 mm bit. Such a path is now refused, naming the vertex
  (`EndSegmentHasNoRoom`), with a last pass too when only the bit plus the
  stock to leave has no room; the strip a line keeps ends square at its end
  vertices, so a cut that reaches into it past an end is refused; and the
  safety pass's S9 holds every program to that strip ([#342]).
- A Profile whose cut starts under a tab no longer plunges into the tab on
  later passes. The move between passes came down to the previous pass's
  depth at the start, inside the tab, leaving it up to one step-down
  thinner, or more with a last pass. It happened with `start: auto` and a
  plunge entry, and with an explicit start with every entry. Each pass now starts on the tab at its height and gets
  down past the tab's end, and the safety pass's S9 refuses a plunge into a
  tab ([#337]).
- A Profile with a last pass and tabs no longer fails export when a pass
  before the last comes down off a tab in a slot, a hole or near a corner.
  The safety pass's S9 held those passes to the stretch the last pass rises
  over, its width plus the bit's diameter along the path, but they run
  beside the tab and come down where their bit stops touching the tab the
  last pass leaves, which is sooner where another stretch of the cut
  removes the far side of the tab's kerf. On a heightfield those plunges
  cut none of the tab. S9 now refuses such a plunge exactly when its bit
  would cut into that tab, so on a straight wall it also refuses one past
  the stretch that the old rule let through. No committed program changes
  ([#353]).
- An Inside or Outside Profile with a ramp entry and tabs no longer ramps
  into uncut stock on the passes below the tab top. Those passes placed
  their ramp beside the tabs on a line of its own, which no earlier pass
  had cut, so the first of them cut a slot up to a ramp's length (three
  bit diameters) into full-height stock at the cutting feed: 19 mm, about
  11 mm deep, for a 15 mm boss with a lead. Each pass now ramps along the
  line the pass above ramped on, cut short of the tabs, or plunges one step
  down at its start with `entry_fallback`. A last pass after its stock passes, and a pass after one that plunged or went down by helix, plunge
  the same way, and so does a ramp that would go down less than 0.05 mm,
  whose one leg ran the whole line. Four committed programs change by one
  or two lines, each a ramp that left the trench ([#352]).
- An Inside or Outside Profile with a ramp entry no longer runs a later
  pass's ramp past the trench the passes above cut. The first pass starts
  its ramp 1 mm above the stock, so its first legs cut nothing, yet the
  next pass ramped the whole line: on a 1.33° ramp with a 0.415 mm
  step-down it ran 0.69 mm past the end of the first pass's trench, about
  twice the step-down into uncut stock. Each ramp now runs only as far as
  the one above it ran below the stock top, zigzagging within that, and
  the safety pass's S9 counts an earlier cut as trench only where it ran
  below the stock top. Before, S9 counted the whole cut, so the program
  exported with arc fitting off and failed with it on. The same fix lets
  an Inside Profile with a 16.7° ramp, a lead and a last pass export: its
  second pass had ramped 0.41 mm past the trench, 8.05 mm deep into uncut
  stock, and S9 refused it. No committed program changes ([#356],
  [#366]).
- The CLI no longer panics when its output pipe closes, as in
  `dreamcarve check part.dcv | head`; it finishes its work and exits with its
  own status ([#216]).
- A smooth tab's down slope no longer descends faster than the plunge rate
  ([#157]).
- A ramp, helix or smooth tab whose feed is lowered for the plunge rate no
  longer goes down up to 0.3% faster than the plunge rate once its numbers are
  rounded: its feed is rounded down until the move as written is at or under
  the plunge rate. A straight plunge whose rate the written places cannot hold
  is rounded down too ([#325]).
- Open paths now take part in the `toolpaths_overlap` and
  `cut_inside_freed_part` warnings ([#206]).
- An On line ramp whose leg ends a hair past a chord vertex no longer goes
  back to that vertex with a move too short to write. With arc fitting on,
  arc fitting counted that move as a chord the program does not write, and
  export failed S12 ([#321]).
- A fitted arc whose written centre strays from its chords is now written as
  the original lines. To make the rounded ends agree on the radius, export
  moves an arc's `I` and `J` by up to two units in the last place each way,
  0.0072 mm in inch. On a ring whose chords already bowed nearly the whole
  arc-fit tolerance, the arc as written came 0.0126 mm off a chord, past
  the 0.0125 mm S12 allows, and an Offset Pocket round a circular island
  failed export in inch. Export now checks each fitted run as written
  against the moves it replaces, as S12 does, before it keeps it. That
  check also counts the moves as S12 does: a move too short to write
  (0.0002 mm in a T-bone Pocket round a rectangular island) at the start
  or end of a run no longer makes up the three moves an arc must stand
  for. No committed program changes ([#355]).
- A T-bone or dogbone notch that would come nearer another wall than the bit's
  radius is no longer cut. A T-bone in a hole whose part is thinner past the
  hole's wall than the bit's radius cut through the part into the outside,
  and export failed S9. Such a corner is now skipped with
  `relief_corner_too_tight` and keeps the bit's radius ([#322]).
- A debug build no longer panics inside `cavalier_contours` 0.9.0 while it
  offsets a Pocket's swept band. Its offset names the wrong segment for one
  slice end, a few µm off, and its own debug check asserted on it
  (`UpdatedStartNotOnSegment`). The offset it returns was already right and
  release builds were unaffected. That crate is now built without its debug
  assertions in debug builds too, so both give the same results. No
  committed program changes ([#384]).
- A raster Pocket no longer lets float noise choose its cut order. At the
  end of a line it stays down to the nearer of the lines one stepover above
  and below, and it compared their lengths exactly, so a difference of
  7e-15 mm in the plaque's scan lines decided which it took, and with it
  the whole raster after. Lengths within the tie tolerance (0.001 mm) now
  count as equal and the lower index is taken, as other nearest-first
  choices do. No committed program changes ([#392]).

### Safety

New checks in the safety pass, which every exported program must pass before
it is written:

- **S9:** every cut stays in material its own operation removes. A Pocket stays
  inside its region and off its islands; an entry, lead or corner notch never
  enters the part. An Inside or Outside Profile's ramp or helix below the
  stock top runs only on the bit's path round the part or along an earlier
  cut of the operation where that cut ran below the stock top, unless it
  started at or above the stock top ([#352], [#356]).
- **S3, changed:** a Profile's last pass may run a level cut slower than
  the tool's feed, down to the feed times the stock to leave over the stock to leave plus
  the bit's radius, the speed its inside arcs run at in the smallest hole it
  cuts ([#335]).
- **S10:** a ramp or helix never descends faster than the plunge rate.
  Every descending cut is checked from the written numbers, with nothing
  allowed for rounding ([#325]).
- **S11:** a canned-cycle line is expanded into the moves the controller makes,
  and that expansion must match the Drill toolpath move for move. Rapids along
  one vertical line in one direction count as one move there, since cycles
  from the clearance height pass safe Z without stopping ([#305]). A series
  of cycles must end with `G80` before any other motion ([#314]).
- **S12:** a fitted arc replaces only moves it stays within the tolerance of,
  along their whole length, keeps the run's end points, sweeps at most 90°, and
  is dropped for the original lines if the controller would reject it after
  rounding ([#226], [#229], [#233]).
- **S13:** the cut-order rules (containment, the same cuts in every order,
  links at safe Z unless inside cleared material, deterministic order, operation
  order preserved, tabs kept) hold in both machining orders.
- **S14:** a rest Pocket is held to its own region; the earlier Pocket only
  shrinks what it clears.
- **S15:** a drill's rapid between pecks only goes down into depth already
  drilled.
- **S2, changed:** a rapid straight down from safe Z may stop 1 mm above the
  stock top, or 1 mm above the floor its own operation has already cut there,
  before a ramp, helix or plunge ([#214], [#227]).
- **S16:** a program writes `G53` only as `G53 G0 Z<v>` alone on its line, to
  the project's tool-change machine Z (below 0), on a definition that
  documents `G53`, from at or above safe Z, and only right before a
  tool-change stop or the end; work Z is unknown after it, so the next move
  across the work needs a retract first. Every other `G53` is refused
  ([#283]). S2 and S6 accept the rises to the clearance height and the move
  to the park point, which is held to the highest safe Z of the program.
- Profiles that would cut through material you keep are refused (see Changed),
  and S9 holds hand-written programs to the same rules.
- Two enabled tools with the same `number`, or a number of 0, stop export.
- The LinuxCNC and generic programs run through LinuxCNC's own interpreter,
  `rs274` 2.9.10, in CI (`gcode-conformance`), which fails on any error or
  warning it reports ([#173]).

### Removed

- The `dxf` crate dependency. DXF files are read by DreamCarve's own reader,
  which drops 51 crates from the build and also reads binary DXF and entity
  types the crate dropped ([#124]).

## [0.1.0] - 2026-10-20

Phase 1: cut a real part from an SVG with one Profile operation.

### Added

- `dreamcarve init <file.svg>` writes a `.dcv` project with one Profile
  operation; `dreamcarve export` writes G-code; `dreamcarve check` validates a
  project and reports problems without exporting; `dreamcarve posts` lists the
  post-processors.
- Profile operation: inside, outside or on the line, in depth passes, with
  rectangular or smooth holding tabs. Holes inside a shape are cut before the
  shape.
- grblHAL and GRBL post-processors, data-driven and ported from PureCutCNC,
  with spindle spin-up dwell, manual spindle control, and one program per tool
  run by default.
- The `.dcv` project format, versioned with upgrades for older files.
- A safety pass (S1–S8) that every program must pass before it is written:
  never below the material bottom, rapids at safe Z, explicit feeds, spindle and
  setup state, the program reproduces the toolpath, the tool stays on the stock.
  Export refuses a tool without a feed, plunge rate or spindle speed.
- A golden corpus comparing Profile output with PureCutCNC's.
- User guide and the quick start "Your first cut from an SVG". The phase 1 test
  part was cut on a grblHAL machine ([#17]).

[Unreleased]: https://github.com/grayzu/dreamcarve/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/grayzu/dreamcarve/compare/v0.2.0...v0.6.0
[0.2.0]: https://github.com/grayzu/dreamcarve/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/grayzu/dreamcarve/releases/tag/v0.1.0
[#17]: https://github.com/grayzu/dreamcarve/issues/17
[#70]: https://github.com/grayzu/dreamcarve/issues/70
[#105]: https://github.com/grayzu/dreamcarve/issues/105
[#109]: https://github.com/grayzu/dreamcarve/issues/109
[#119]: https://github.com/grayzu/dreamcarve/issues/119
[#124]: https://github.com/grayzu/dreamcarve/issues/124
[#127]: https://github.com/grayzu/dreamcarve/issues/127
[#153]: https://github.com/grayzu/dreamcarve/issues/153
[#157]: https://github.com/grayzu/dreamcarve/issues/157
[#171]: https://github.com/grayzu/dreamcarve/issues/171
[#173]: https://github.com/grayzu/dreamcarve/issues/173
[#175]: https://github.com/grayzu/dreamcarve/issues/175
[#192]: https://github.com/grayzu/dreamcarve/issues/192
[#199]: https://github.com/grayzu/dreamcarve/issues/199
[#206]: https://github.com/grayzu/dreamcarve/issues/206
[#210]: https://github.com/grayzu/dreamcarve/issues/210
[#214]: https://github.com/grayzu/dreamcarve/issues/214
[#215]: https://github.com/grayzu/dreamcarve/issues/215
[#216]: https://github.com/grayzu/dreamcarve/issues/216
[#221]: https://github.com/grayzu/dreamcarve/issues/221
[#223]: https://github.com/grayzu/dreamcarve/issues/223
[#226]: https://github.com/grayzu/dreamcarve/issues/226
[#227]: https://github.com/grayzu/dreamcarve/issues/227
[#229]: https://github.com/grayzu/dreamcarve/issues/229
[#233]: https://github.com/grayzu/dreamcarve/issues/233
[#207]: https://github.com/grayzu/dreamcarve/issues/207
[#242]: https://github.com/grayzu/dreamcarve/issues/242
[#269]: https://github.com/grayzu/dreamcarve/issues/269
[#278]: https://github.com/grayzu/dreamcarve/issues/278
[#277]: https://github.com/grayzu/dreamcarve/issues/277
[#280]: https://github.com/grayzu/dreamcarve/issues/280
[#279]: https://github.com/grayzu/dreamcarve/issues/279
[#283]: https://github.com/grayzu/dreamcarve/issues/283
[#305]: https://github.com/grayzu/dreamcarve/issues/305
[#314]: https://github.com/grayzu/dreamcarve/issues/314
[#286]: https://github.com/grayzu/dreamcarve/issues/286
[#312]: https://github.com/grayzu/dreamcarve/issues/312
[#316]: https://github.com/grayzu/dreamcarve/issues/316
[#320]: https://github.com/grayzu/dreamcarve/issues/320
[#325]: https://github.com/grayzu/dreamcarve/issues/325
[#287]: https://github.com/grayzu/dreamcarve/issues/287
[#281]: https://github.com/grayzu/dreamcarve/issues/281
[#282]: https://github.com/grayzu/dreamcarve/issues/282
[#284]: https://github.com/grayzu/dreamcarve/issues/284
[#285]: https://github.com/grayzu/dreamcarve/issues/285
[#324]: https://github.com/grayzu/dreamcarve/issues/324
[#311]: https://github.com/grayzu/dreamcarve/issues/311
[#337]: https://github.com/grayzu/dreamcarve/issues/337
[#335]: https://github.com/grayzu/dreamcarve/issues/335
[#350]: https://github.com/grayzu/dreamcarve/issues/350
[#339]: https://github.com/grayzu/dreamcarve/issues/339
[#358]: https://github.com/grayzu/dreamcarve/issues/358
[#348]: https://github.com/grayzu/dreamcarve/issues/348
[#293]: https://github.com/grayzu/dreamcarve/issues/293
[#300]: https://github.com/grayzu/dreamcarve/issues/300
[#302]: https://github.com/grayzu/dreamcarve/issues/302
[#306]: https://github.com/grayzu/dreamcarve/issues/306
[#308]: https://github.com/grayzu/dreamcarve/issues/308
[#299]: https://github.com/grayzu/dreamcarve/issues/299
[#321]: https://github.com/grayzu/dreamcarve/issues/321
[#322]: https://github.com/grayzu/dreamcarve/issues/322
[#342]: https://github.com/grayzu/dreamcarve/issues/342
[#330]: https://github.com/grayzu/dreamcarve/issues/330
[#336]: https://github.com/grayzu/dreamcarve/issues/336
[#352]: https://github.com/grayzu/dreamcarve/issues/352
[#353]: https://github.com/grayzu/dreamcarve/issues/353
[#355]: https://github.com/grayzu/dreamcarve/issues/355
[#356]: https://github.com/grayzu/dreamcarve/issues/356
[#362]: https://github.com/grayzu/dreamcarve/issues/362
[#366]: https://github.com/grayzu/dreamcarve/issues/366
[#373]: https://github.com/grayzu/dreamcarve/issues/373
[#379]: https://github.com/grayzu/dreamcarve/issues/379
[#380]: https://github.com/grayzu/dreamcarve/issues/380
[#377]: https://github.com/grayzu/dreamcarve/issues/377
[#384]: https://github.com/grayzu/dreamcarve/issues/384
[#387]: https://github.com/grayzu/dreamcarve/issues/387
[#389]: https://github.com/grayzu/dreamcarve/issues/389
[#392]: https://github.com/grayzu/dreamcarve/issues/392
[#394]: https://github.com/grayzu/dreamcarve/issues/394
[#452]: https://github.com/grayzu/dreamcarve/issues/452
[#453]: https://github.com/grayzu/dreamcarve/issues/453
[#456]: https://github.com/grayzu/dreamcarve/issues/456
[#457]: https://github.com/grayzu/dreamcarve/issues/457
[#461]: https://github.com/grayzu/dreamcarve/issues/461
[#463]: https://github.com/grayzu/dreamcarve/issues/463
[#466]: https://github.com/grayzu/dreamcarve/issues/466
[#479]: https://github.com/grayzu/dreamcarve/issues/479
[#490]: https://github.com/grayzu/dreamcarve/issues/490
[#495]: https://github.com/grayzu/dreamcarve/issues/495
[#498]: https://github.com/grayzu/dreamcarve/issues/498
[#499]: https://github.com/grayzu/dreamcarve/issues/499
[#500]: https://github.com/grayzu/dreamcarve/issues/500
[#501]: https://github.com/grayzu/dreamcarve/issues/501
[#506]: https://github.com/grayzu/dreamcarve/issues/506
[#507]: https://github.com/grayzu/dreamcarve/issues/507
[#522]: https://github.com/grayzu/dreamcarve/issues/522
[#527]: https://github.com/grayzu/dreamcarve/issues/527
[#502]: https://github.com/grayzu/dreamcarve/issues/502
