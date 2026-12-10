# Phase 7: Mesh machining — Functional Spec

**Status:** accepted 2026-11-30 and final with `design.md` on
2026-12-01, written ahead of the phase while phase 6 waits for its tag;
a slice amends it in the commit that changes what it describes. The
maintainer answered the open questions on 2026-11-30: the modeller
integration is the linked file alone, and the rest stand as taken. On
2026-12-01 the design review added to it: a TIFF's 32-bit values (132),
the limit on a mesh's size (128), the warning for a finish past its
rough (148), the Model layer shown in place of the stock (133) and the
wording of acceptance 178. On 2026-12-06, after the maintainer imported
a spoon and saw it with a flat bottom, 133 and 134 were amended: a
model is drawn in 3D as its own mesh, with the stock and not in place
of it (ADR-0003's amendment of that day). Written against `main` at `d59d3e76` (format 32, capability 127, acceptance 158,
S22); if phase 6's last changes move those numbers, this spec is
renumbered when the work begins.
**Design spec:** `design.md`
**Decision record:** ADR-0003 (the 3D view is a heightfield; no CSG),
which this phase re-examines and keeps (open question 1)

## Goal

A hobbyist can carve a 3D shape. They bring a **model** into the
project, a mesh made in a 3D modeller or a grayscale picture whose
brightness is height, place it in the stock, and cut it with two new
operations: **Surface Rough** clears the bulk in level steps and
**Surface Finish** follows the surface with a ball nose. The Simulate
step shows the result and, now that there is a model to compare with,
marks **gouges**: cuts into material that was meant to stay.

DreamCarve still does not model in 3D. Instead a model stays **linked**
to the file it came from. When the user changes the design in their
modeller and saves or exports again, DreamCarve offers the new shape and
keeps the placement, the operations and every setting, so going back and
forth between the modeller and DreamCarve costs one click, not a fresh
import.

PureCutCNC is the reference for mesh import, the two operations, the
cleanup pass and the material kept around a model
(`src/engine/importedMesh.ts`, `src/import/stl.ts`, `obj.ts`,
`src/engine/toolpaths/roughSurface.ts`, `finishSurface*.ts`,
`finishSurfaceCleanup.ts`, `retainedMaterial.ts`). Designed here, with
no PureCutCNC reference to port: heightmap models, 3MF (its reader is
ported from SolidCraft's, as the design spec says), linked models,
Surface Finish with a tapered ball nose, and the gouge check.
Vocabulary follows `CONTEXT.md`.

## Users and scenarios

- **Sam** downloads a free relief of a leaf as an STL. *Add model* on
  the Design step shows it turning in a sheet, 3.2 × 2.4 × 0.4 with no
  units; Sam chooses inches, and it lands on the stock. Sam sinks its
  top to the stock top, adds a Surface Rough with a 1/4 in end mill and
  a Surface Finish with a 1/8 in ball nose, watches it play on Simulate,
  sees *No gouges*, and exports.
- **Alex** has a lake's depth chart as a grayscale PNG, darker where the
  water is deeper. *Add model* takes the picture: Alex sets it 200 mm
  wide, white at the stock top and black 12 mm down, and the lake bed
  appears in the Simulate step before any operation exists. No 3D
  program was opened.
- **Jo** designs a catch-all tray in SolidCraft and exports a 3MF beside
  the project. After a test cut the dish is too shallow. Jo deepens it
  in SolidCraft and exports over the same file. DreamCarve, still open,
  shows *tray.3mf has changed · Update*. One click: the tray is 4 mm
  deeper, the two operations are recalculated, the placement has not
  moved. Jo simulates and exports.
- **Sam, later,** keeps a script: `dreamcarve model update leaf.dcv`
  then `dreamcarve export`, so a re-exported STL becomes new programs
  without the window.

## Capabilities

Numbering continues from phase 6's capability 127 and acceptance test
158. "The user can" means in the app; every capability that changes the
project is also a command of the CLI unless it says otherwise, and each
change is one undo step.

### Models

128. **Adding a mesh.** **Add model** on the Design step, **File ▸ Add
     Model to Project…**, a dropped file, and `dreamcarve model add`
     read:

     | Format | What is read |
     | --- | --- |
     | STL | Binary and ASCII. Triangles only; the file has no units |
     | OBJ | Vertices and faces; faces of more than three corners are split into triangles. Names, groups, materials, normals and textures are ignored. No units |
     | 3MF | The core specification's meshes, its build items with their placements, and its unit. Materials, colours, textures and the extensions (slices, beam lattices, production) are ignored, with a note saying which were present. A file that *requires* an extension DreamCarve does not read is refused, naming the extension, its namespace and the prefix the file uses, as the 3MF specification says (3.4; decided 2026-12-02); the core is the one namespace read |

     A sheet shows the model in 3D before anything changes, turned by
     a drag, with its size, its triangle count and how many separate
     bodies it holds.
     Its choices are in 129. The model is placed at the stock's
     bottom-left corner with its top at the stock top (131), selected.
     A file that cannot be read is refused whole, with the line and
     the reason where the format has lines, and so is a mesh of more
     than two million triangles, with advice to reduce it in the
     modeller. **New from model…** on the
     start screen starts a project and sizes the stock round the model
     as *New from drawing…* does, and takes the thickness from the
     model's height.

129. **Units and which way is up.** The sheet asks two things. *Units*:
     taken from a 3MF; for an STL or OBJ the user must choose
     millimetres, centimetres, metres, inches or feet (a dropdown,
     nothing chosen at first), outlined in red until they do, as a DXF
     without units is (DreamCarve does not guess a size). The mesh's
     numbers are multiplied by exactly 1, 10, 1000, 25.4 or 304.8
     (decided 2026-12-06: a mesh modelled in metres read as millimetres
     is a thousandth its size). The sheet's facts line gives the size
     the chosen unit comes to, in the project's units, and says so when
     it is under 1 mm or over 3 m on its longest side: a hint that the
     unit is wrong, not a refusal (3 m is longer than a full sheet of
     plywood and half of the 6 m a project holds; the 10 m first chosen
     could never show, a model that long being refused). `--units mm|cm|m|inch|ft` on `init`,
     `model add` and `model set`; a project made by `init` from a mesh
     in inches or feet is shown in inches, the rest in millimetres. *Up*: which
     of the file's axes points out of the stock: Z (the default), Y or
     X, with a flip. The preview follows both. A DreamCarve model is
     Y-up in plan and Z-up in height like everything else (ADR-0001);
     the importer is the only place a file's axes are turned.

130. **Several bodies.** A file with several separate bodies, or a 3MF
     with several build items, imports as a group named after the file
     with one model a body, each placed as the file places it. A file
     with more than 64 bodies imports as one model and says so.

131. **Placing a model.** A model is positioned by an instance like any
     shape: it moves, rotates in plan, mirrors, copies, arrays, locks
     and hides with the tools phase 5 gave shapes, and linked copies
     share one definition. Its Properties add:

     - **Size**: X, Y and Z, locked together by default so the model
       scales as a whole. Unlocking lets Z be set alone, which is how a
       relief is made shallower to fit the stock.
     - **Top**: how far the model's highest point is below the stock
       top (0 by default). **Bottom** reads back the depth of its
       lowest point.
     - **Turn**: rotation about X and about Y in degrees, with ±90°
       buttons and *Reset*, for a model that came in lying on the wrong
       face. Turning belongs to the definition, so linked copies turn
       together.

     A model that rises above the stock top or reaches below the stock
     bottom is allowed and warned about: the part above is air, and no
     operation cuts below the bottom (S23).

132. **Adding a heightmap.** *Add model* also takes a grayscale picture:
     PNG, JPEG or TIFF, 8 or 16 bits, and a TIFF of 32-bit
     floating-point values, which is how elevation and depth data is
     usually published. A PNG or a JPEG **dropped** on the window is
     still a picture, as before, since most are backdrops and
     photographs; its sheet's *Add as a model instead…* reads it as
     heights. A dropped TIFF is a model. The heightmap's sheet asks for:

     - **Width** (and height, locked to the picture's proportions
       unless unlocked);
     - **White at** and **Black at**: the depth below the stock top of
       the brightest and the darkest pixel. Either may be the deeper,
       so a depth chart (dark is deep) and a terrain tile (light is
       high) both import as they are. **Invert** swaps the two;
       *amended 2026-12-09 (the maintainer's decision): **Top** (0, the
       stock top, by default), **Depth** (above 0, required) and
       **Invert** (white is the low end) replace White at and Black at,
       in the sheet, Properties and the command line;*
     - **Curve**: linear, or a gamma, for charts drawn to look even
       rather than to measure;
     - **Smoothing**: a radius in pixels, 0 to 50, 0 by default, for
       noisy scans.

     Every one of them stays editable in the model's Properties, and
     the result follows. A colour picture is read by its brightness,
     with a warning; transparency is ignored. A picture of more than 8192 pixels a side is
     refused, as a bitmap is. A 32-bit TIFF's lowest
     value is black and its highest white, and the sheet shows the two
     (*values −14.2 to 0.0*) so the depths can be set to match the
     data; places the file marks as holding no data are taken as the
     lowest value, with a note saying how many. Heights between pixels
     are blended, so a coarse picture carves as slopes, not as steps.
     The heightmap's outline is its rectangle, and outside it the
     surface **continues flat at the picture's edge height**: each point
     takes the height of the nearest point of the rectangle's border,
     a corner's pixel beyond a corner (decided 2026-12-02). So a surface
     operation round the model finishes the margin round the picture
     at the edge's height and does not cut it down to the model's
     bottom, and the simulation keeps the margin as model where a
     finish of it reaches, except where another operation (a cut-out,
     a Pocket) asks it lower on purpose.
     A mesh's outline is where its material ends. A heightmap is a
     model in every other way: 131 places it (Turn excepted) and the
     same operations cut it.

133. **Seeing a model.** On the 2D Viewport a mesh is drawn as its view
     from above, shaded and tinted by height, and a heightmap as its
     picture, each under its instance's placement, with the model's
     **outline** (its silhouette from above) as the line that is
     picked, snapped to and measured. On the Simulate step a model is
     shown in 3D as soon as it is in the project, before any operation
     exists: Display ▸ Layers gains **Model**, which draws the model in
     a pale colour with the cut stock, so the user can see what they
     are about to carve and compare it with what the cut leaves.
     While no operation is enabled the model is what the step shows,
     whether or not the layer is on.

     *Amended 2026-12-06.* **In 3D a model is drawn as it is**: its own
     triangles, underside and overhangs with them, in the model sheet's
     preview and on the Simulate step. (It was drawn from its heights
     seen from above, so a spoon had a flat bottom.) A heightmap is the
     solid under its surface. The Model layer draws the models *with*
     the stock, in one picture: the stock at 100 % Stock opacity (117a)
     hides what it covers of a model, and a model shows where the cut
     has reached it or gone below it; below 100 % the stock is a veil
     and the model is seen inside what is left. The stock's tints (120,
     152), the tool and the read-out stay the stock's. While no
     operation is enabled the models stand in the stock's outline, the
     uncut block not being drawn. A view that shows a model can be
     turned to look at it from under the bed, as far as straight below
     (111 had no drag go under the bed, and that still holds for a view
     of the stock alone); the sheet's preview of a mesh turns the same
     way. The 2D Viewport's picture of a model is unchanged.

134. **What a model can and cannot be.** (*Amended 2026-12-06:* this
     is about what is cut. What is drawn is the model as it is, 133.)
     A model has no undercuts as
     far as cutting goes: each operation works from the model's height
     seen from above, and what lies under an overhang is left as a
     vertical wall. The sheet says so when the model has overhangs
     (*Parts of this model are hidden from above and will be cut as
     walls*). A mesh with holes in its skin imports, with a warning
     that the operations will treat it conservatively. The 2.5D
     operations may name a model's outline as they name a shape: a
     Profile outside it cuts the carved part free, with tabs.

135. **In the project file.** The project embeds each model: a mesh as
     its triangles, a heightmap as its picture with its parameters. A
     project opens and cuts on a computer that has never seen the
     source file. The format becomes 33; a format 32 project opens
     unchanged, and a project with no model saves with an empty list of
     models and nothing else new.

### Linked models

136. **A model remembers its file.** Each model records where it came
     from: the file's path (relative to the project when the file is
     beside or below it), and a fingerprint of its contents. Properties
     show it under **Source**, with **Show in folder**, **Open** (in
     whatever program the system opens that file with; offered only for
     a model file DreamCarve has read, since a project can record any
     name and the system runs a file that is a program) and
     **Relink…**.
     A source that is missing is not a problem; it is shown as *not
     found* and everything else works from the embedded copy. A source
     recorded relative to the project must stay inside the project's
     folder.

137. **Noticing a change.** While a project is open, and whenever it is
     opened or the window regains focus, DreamCarve compares each
     source with its fingerprint. When one differs, the Design step,
     the model's row and its Properties say *tray.3mf has changed* with
     **Update** and **Ignore**. Nothing is replaced until the user says
     so. A file that is half-written is not offered until it reads
     whole. `dreamcarve check` reports a changed source as a warning,
     so a scripted export does not quietly cut last week's model.
     A project file can come from anyone, so a source on a network
     path or a device path is never followed automatically: it is shown
     as *not followed*, and is read only when the user names the file
     (*Relink…*, *Update from file…*, `model update --from`), and
     validation warns of it (`model_source_not_followed`).

138. **Updating.** *Update* reads the file again and replaces the
     model's geometry in one undo step. Everything the user did in
     DreamCarve stays: the placement in plan, Top, Turn, the choice of
     units and Up, linked copies, and every operation that names the
     model, with its tool and settings. The model keeps its scale, so a
     tray made 4 mm deeper in the modeller is 4 mm deeper here; what
     changed is said in a line (*Z 12.0 → 16.0 mm · outline changed*).
     Toolpaths recalculate as after any edit. A heightmap updates the
     same way and keeps its width, depths, curve and smoothing. In a
     file of several bodies each body is matched to its model by its
     place among a 3MF's build items, or by its order in an STL or OBJ; a body that is new is
     offered as a new model and one that has gone is listed, its model
     left alone until the user removes it. `dreamcarve model update`
     does the same without the window.

139. **Following a file.** A model's **Update automatically** switch,
     off at first, applies 138 without asking each time the source
     changes while the project is open. The update is still an undo
     step and is announced in the status bar. It never happens during
     an export, and the Export step loses its mark as after any
     change, so a program on disk is never mistaken for the new model's.
     In the window "during an export" is while the Export step is open
     (and while an operation's targets are being edited): the step says
     the file has changed, exports the project's model, and the file is
     taken when the step is left.

140. **Handed over by a modeller: not in this phase** (maintainer
     decision 2026-11-30). A modeller's *send to* command targeting the
     running app is left out with every other integration that needs
     more than a file. The number is kept so the ones after it stand.

141. **Checked modellers.** The round trip of 136–139 depends on
     nothing but files, so it works with any program that writes STL,
     OBJ or 3MF. The phase checks it, and documents it, with these free
     ones: SolidCraft (3MF), FreeCAD (3MF, STL), Blender (STL, OBJ),
     OpenSCAD (3MF, STL) and Fusion for personal use (STL, 3MF where
     offered). SolidCraft is the one the quick start uses. None of
     them is a dependency, and none needs to be installed for
     DreamCarve to run.

142. **A modeller's own design file: not in this phase** (maintainer
     decision 2026-11-30). Adding a SolidCraft design or a STEP file by
     running the modeller's command-line tool would make DreamCarve
     depend on an outside program. Export a 3MF and link that.

### Surface operations

143. **Surface Rough.** An operation on one or more models that clears
     the stock above them in level steps, leaving the model standing
     with a skin for the finish. Its settings:

     | Setting | Default | Meaning |
     | --- | --- | --- |
     | Tool | none chosen | An end mill is usual; a ball nose is accepted |
     | Stepdown | the tool's | The height of each level |
     | Stepover | the tool's | Between passes in a level |
     | Clearance strategy | Offset | Offset or Raster (with its angle), as a Pocket's |
     | Direction | Conventional | Or Climb |
     | Order | By area | Or by level: finish one hollow before moving on, or one level everywhere |
     | Stock to leave | 0 across, 0 down | The skin left for Surface Finish; the operation suggests the finish tool's radius ÷ 5 when both are 0 and says so |
     | Entry | Plunge | Ramp and helix, as a Pocket's |
     | Boundary | To the model's edge | 145 |

     Levels run from the stock top to the model's bottom (the stock
     over a model whose top is lower is cleared too), and a level is added at every flat of the
     model wide enough for the tool, so a flat is cut at its own
     height. Material under an overhang is not cut.

144. **Surface Finish.** An operation on one or more models, cut as one
     surface, that follows the model with the tool's own shape so the
     cutter touches the surface and never enters it. Its settings:

     | Setting | Default | Meaning |
     | --- | --- | --- |
     | Tool | none chosen | Ball nose, tapered ball nose, end mill or V-bit; each is cut with its true shape |
     | Strategy | Parallel | **Parallel**: straight passes at an angle, rising and falling over the surface. **Waterline**: level rings round the model, best on steep sides. **Constant scallop**: passes spaced so the ridges between them are the same height on slopes as on flats |
     | Scallop height | empty: the Stepover spaces the passes | Ball-ended tools: the height of the ridge left between passes. Setting it sets the spacing |
     | Stepover | the tool's | The spacing, where Scallop height does not set it |
     | Stepdown | the tool's | Waterline: the height between rings. While a ball nose's scallop height sets it, the field shows that step-down and is not typed in |
     | Angle | 0° | Parallel: the direction of the passes |
     | Direction | Conventional | Or Climb; Parallel also offers both ways, which halves the travel |
     | Stock to leave | 0 | For a second, finer finish |
     | Slope from / to | blank | Cut only where the surface is this steep, 0° flat to 90° vertical: a Waterline for the steep parts and a Parallel for the rest |
     | Boundary | To the model's edge | 145 |
     | After roughing | off | 146: walls (end mill, ball nose) and floors (end mill) of the rough's terraces, before the passes |

     Waterline adds rings on flats and at the model's top, and adds
     rings between levels where the surface is shallow (*Adaptive*, on
     by default). Finish rides over a Profile's tabs it crosses.

145. **Where a surface operation cuts.** By default, over the model's
     outline and a margin round it wide enough for the tool to finish
     the sides: a Surface Finish reaches its tool's diameter past the
     outline, and a Surface Rough clears a ring one pass wide round it,
     wide enough for a finish with a tool no larger than its own. Where
     the model stands in a recess a Pocket cut, the margin stops at the
     recess's walls: the stock beside it is kept (147). **Boundary** says
     where, and how deep outside the outline (decided 2026-12-06):

     | Boundary | Where | Outside the model's outline |
     | --- | --- | --- |
     | **To the model's edge** (the default) | The outline and the margin for the tool | No lower than the model's **rim**: each point takes the height the model has, seen from above, at the nearest point of its outline. Nothing is cut round upright sides; a rounded edge is cut round down to its widest line. A Profile cuts the part out |
     | **Around the model, down to its base** | The same | Down to the floor (147): the model's bottom, which is through the stock when the model is as thick as it |
     | **The whole stock** | To the stock's edges | Down to the floor |
     | **Inside shapes** | Within closed shapes from the Design step, and out of others | Down to the floor |

     *To the model's edge* cuts nothing through: a surface operation
     shapes the model and leaves the perimeter to a Profile, with tabs.
     The cutter still passes outside the outline, as it must to finish a
     rounded edge, but never below the rim there. (A model widest at
     its very bottom has its rim there, and is cut round to its base as
     before.) A heightmap continues at its edge with every boundary
     (132). Several surface operations on
     one model, each with its own shapes, tool and strategy, are how a
     large relief is finished coarsely overall and finely on its
     detail.

146. **Surface Cleanup.** An option of Surface Finish's settings group
     *After roughing* (off by default): one pass along the walls and
     over the floors of the terraces Surface Rough left at their final
     level, before the surface is followed. It is for models that are
     mostly flats and walls. PureCutCNC has it as a third operation;
     here it is a switch (open question 6). An end mill cleans walls and
     floors, a ball nose walls only, and the option is not offered for
     a V-bit or a tapered ball nose. Walls of a recess or of a
     boundary shape are not cleaned.

147. **Material kept around a model.** A surface operation leaves
     standing everything outside its boundary (145), and inside it
     cuts no lower than its **floor**: the model's bottom, raised to
     the floor of any Pocket whose region contains the model, so a
     relief can sit in a recess a Pocket cut first; and outside a
     heightmap's rectangle no lower than the heightmap's edge, which
     continues there (132); and with the boundary *To the model's edge*
     no lower outside a mesh's outline than its rim (145), which the
     simulation keeps where a finish reaches unless another operation,
     the Profile that cuts the part out, asks lower. Shapes named to
     keep out of stay at the stock top with vertical sides, and the
     cutter's whole body stays out of them, not only its tip. Another
     model that the operation does not name is kept out of by its
     outline. This needs no solid modelling: it is outlines and
     heights, as in PureCutCNC (open question 1).

148. **Warnings of the surface operations.** Each is a line in the
     Warnings drawer and in `check`, on the operation it concerns.
     Errors, which stop export: no model named, or a target that is not
     a model; a boundary shape that is not closed; a boundary that
     leaves nowhere to cut; a tool without feed,
     plunge rate or spindle speed (as ever); a scallop height that is
     zero or not smaller than the ball's radius; a slope range that is
     not within 0–90° or is upside down, or that picks out more
     separate patches of the surface than can be cut, with what to do;
     a stock to leave taller than
     the model; a cleanup after roughing whose tool cannot cut it (the
     walls take an end mill or a ball nose, the floors an end mill); a constant scallop spacing finer than the surface can
     be sampled; a mesh too detailed to cut at some level, with what to
     do; a finish whose passes are too close for the area it cuts, or
     whose tool is too large for how finely it is sampled, with what to
     do. Warnings, which do not: the model has holes in its skin and
     was treated conservatively; the model's surface was sampled more
     coarsely than the tool asks for, with both figures; no surface
     falls in the slope range; a flat of the model too small for the
     tool was left; a Waterline's added rings were spaced wider, or
     stopped early, to stay within their limit; the operation's floor leaves nothing to
     cut; the model reaches below the stock bottom and is cut only to
     the bottom (S23); part of the model is deeper than the tool's
     cutting length reaches, for a tool that records one; a scallop
     height that does not set the spacing, because the tool has no ball
     or the ridge would be above a tapered ball nose's, with the
     spacing used; a Surface
     Finish reaches past what the Surface Roughs before it clear, or
     has none before it, so it would meet uncut stock, with how deep
     its tool goes there
     (what a Pocket before it cleared, down to that Pocket's floor,
     counts as cleared: a finish in a recess wide enough for its
     cutter is not warned of; a rough clears only what it cuts, so a
     rough whose tool fits at none of its levels at or above the
     finish's floor clears nothing, decided 2026-12-06); a Surface
     Rough whose tool fits at no
     level, which then cuts nothing (`surface_no_room`; an error until
     2026-12-06, when the maintainer's flat part as thick as its stock
     had its whole export stopped by a rough with nothing to cut: it
     is a warning, as a Pocket with no room is); a surface operation
     whose cut round a model reaches the stock's bottom along the
     model's whole outline, so that nothing holds it
     (`surface_frees_model`, decided 2026-12-06: worked out from the
     surface, the floor and the rim round the outline, not from a
     simulation; a tab of a Profile round the model, a skin of 0.2 mm
     or more under the cut, or stock kept beside it, holds it).

149. **How fine the surface is sampled.** The user does not set it: an
     operation samples the model finely enough for its tool and
     spacing, and when a large or detailed model would need more
     samples than the limit it samples more coarsely and warns (148),
     and does not refuse. A 4000 × 4000 pixel heightmap over 300 mm
     cuts.

150. **Time and order.** Surface operations appear in the Operations
     list, the machining order, the time estimate, the Export step's
     *Program Details* and `export` as every operation does, and export
     to all six post-processors. A long finish is a long program: the
     estimate is shown before export, and arcs are not fitted to
     surface passes. A tool run in which nothing is cut (a
     Surface Rough whose tool fits at no level, as any operation with
     no cutting move, with no operation of the same tool beside it
     that cuts) is left out of what is written (decided 2026-12-06):
     no program of its own, and no tool change in one program for all
     tools, on every post-processor; the export's summary and
     *Program Details* say so in a line (``o2 `Rough` cuts nothing and
     is left out``), its own warning stays, and the estimates and the
     simulation are of the runs that are written (S22). An operation
     that cuts nothing beside one of its own tool that cuts costs no
     stop, and is written as before: its comment and no move. When no
     enabled operation cuts anything there is no program, and export
     stops with an error.

### Checking against the model

151. **The model is the design surface.** For the Simulate step's
     checks, a Surface Finish asks for the model's surface inside its
     boundary, raised by its stock to leave; a Surface Rough asks for
     nothing, since it leaves a skin on purpose. So **Uncut material**
     (120) now shows where a finish did not reach: the foot of a steep
     wall a ball could not enter, a groove narrower than the tool.

152. **Gouges.** Result ▸ **Gouges** highlights, in the error colour,
     every place where the finished stock is lower than the model's
     surface by more than the **threshold** (0.1 mm unless changed;
     0.02 to 2 mm), and lists the places by the operation that cut
     them, with their number, area and greatest depth (*Pocket ·
     2 places · 14 mm² · up to 0.8 mm*). A click frames them. It is on
     whenever the project has a model that is not hidden, with no
     switch; a threshold typed outside its range is refused in the
     field. While Layers ▸ Model draws the models (133, as amended
     2026-12-06) the highlight stays on the stock, and where the stock
     is cut below a model the model stands through it, over the
     highlight; the list and the count stay. Beside a
     steep wall the model's height is taken as the lowest within one
     cell, so a wall that is true to within a cell (112) is not called
     a gouge, and nor is the cell along a model's own edge. Only
     material a model defines is checked: within a visible model's
     outline, and the kept-out shapes of 147. What it finds: a 2.5D
     operation that crosses a model, a later operation cutting what a
     finish left. (A Surface Rough is not among them, whatever it
     leaves: each of its levels is cleared outside the model's own
     section at that level, so its steps touch a slope and never enter
     it. Slice 19 measured it on the wedge: nothing, at any threshold.)
     Like uncut material it is the Simulate step's own list and
     the `simulate` report's, not a warning and not a gate on export
     (S22 stands); unlike it, a job with gouges shows *2 gouges* in the
     step's summary line where it cannot be missed (open question 5).

### The rest of the app

153. **`dreamcarve model`.** `model add <project> <file>` with the
     options of 128–132, `model list` (each model's name, kind, size,
     source and whether the source has changed), `model set` for the
     properties of 131 and 132, `model update [name]` (138) and `model
     relink`. `init` on a model file starts a project as *New from
     model…* does. `simulate` gains `--gouge-over <mm>` and reports
     gouges, or *No gouges*, for a project with a model that is not
     hidden; a project with none is reported as it was. `--out` is
     unchanged.

154. **Everything else follows.** Models take part in undo and redo,
     selection, the shapes list, groups, hide and lock, units and both
     themes. A model cannot be node-edited, joined, offset or used in a
     boolean; those commands are disabled on it with the reason. The
     start screen gains an example with a model, and every string is
     keyed.

## Out of scope

- Modelling in 3D, sculpting, or editing a mesh in any way but size,
  placement and turn. That is the modeller's job, and the point of
  136–139 and 141.
- Any integration with a modeller beyond the linked file: a *send to*
  hand-over to the running app, converting a modeller's design file by
  running its command-line tool, a live connection to a running
  SolidCraft (open question 2). Each would add an
  outside dependency; the linked file needs none.
- Reading any modeller's native file (`.sc`, Fusion's, FreeCAD's,
  Blender's).
- A STEP reader inside DreamCarve: post-1.0, as `docs/plan.md` says.
- Colour, texture and material from a 3MF or OBJ; a picture's colour.
- Undercuts, a second side, flipping the stock, rotary work.
- Rest machining for surface operations (a second finish that cuts
  only what a larger tool left); pencil and spiral strategies.
- Tabs made by Surface Rough. Hold the part with a Profile's tabs
  round the model's outline.
- Trochoidal roughing, which waits for phase 8 with the rest of the
  trochoidal work.
- Making a model inside DreamCarve from shapes (dishes, domes, swept
  mouldings), and exporting a model or the simulated stock as a mesh.
- Turning a Photo V-Carve's bitmap into a heightmap or the reverse:
  add the picture as a model.
- Any change to the 2.5D operations' toolpaths or G-code.

## Acceptance tests

Numbered from 159, each traceable to a capability. A **named mesh** is
one the test builds itself (a cube, a cone, a hemisphere, a wedge, a
stepped mesa, a mushroom with an overhanging cap), so heights have
exact answers.

159. **STL, both kinds** (128). A binary and an ASCII STL of the same
     cube import with the same bounds and triangle count; a truncated
     file is refused and the project is unchanged.
160. **OBJ** (128). Quads and five-cornered faces are split; `v/vt/vn`
     corners, negative indices and continued lines are read; a face
     naming a missing vertex is skipped with a note; a bad vertex
     refuses the file.
161. **3MF** (128, 130). A file in inches with two build items, one
     rotated, imports as two models at the file's placements, 25.4
     times the numbers; a file that declares an extension DreamCarve
     ignores and does not require it imports with the note naming it; a
     file that requires one is refused, naming it; a file that is not a
     3MF package is refused.
162. **Units and up** (129). An STL cannot be added until units are
     chosen. A 10 × 20 × 30 block imported with Up as Z, Y and X, each
     with and without the flip, has the bounds each should, and a
     marked corner is where a right-handed turn puts it (no mirror
     image).
163. **Bodies** (130). One, two and three separate cubes in a file make
     one, two and three models; two cubes sharing an edge are one; 65
     bodies import as one model with the message.
164. **Placement** (131). Size with the lock on scales all three; with
     it off, Z alone. Top 2 mm puts the highest point 2 mm under the
     stock top. Turning 90° about X four times returns every vertex to
     within 0.001 mm. A mirrored instance cuts the mirror image, not a
     model turned inside out. Linked copies share a turn.
165. **Heightmap heights** (132). On a 2 × 2 picture: white and black
     land at their depths; Invert swaps them; black above white works;
     the height at a half-pixel is the blend of its neighbours; gamma 2
     puts mid-grey where the curve says; a 16-bit picture keeps its
     65,536 levels; width alone keeps the proportions; smoothing
     changes the heights and not the stored picture.
166. **Heightmap pictures** (132). PNG, JPEG and TIFF of the same
     gradient give the same heights within the JPEG's own error; a
     colour picture imports by brightness with the warning. A 32-bit
     TIFF of values from −14.2 to 0 puts −14.2 at Black at and 0 at
     White at, reports the two values, and reads its no-data cells as
     the lowest with the note; a TIFF whose values are all one number
     is refused.
167. **Outline and views** (133, 134). The outline of a cone is its
     base circle within the tolerance and of a heightmap its rectangle;
     a mushroom (an overhang) is flagged, and its outline is the cap's.
168. **Format 33** (135). A project with a mesh and a heightmap saves
     and opens with every vertex, pixel and parameter equal; a format
     32 project opens and saves as format 33 with an empty list of
     models and no other new field;
     with the source files deleted the project still exports the same
     programs.
169. **Source and change** (136, 137). After import the source is
     recorded relative to the project; rewriting the file with the same
     bytes offers nothing; rewriting it with a changed mesh offers
     Update; a half-written file offers nothing until complete; a
     deleted source shows *not found* and nothing else changes; `check`
     warns of the changed source.
170. **Update keeps the work** (138). A model placed, turned, scaled
     and named by a rough and a finish is updated from a taller mesh:
     its placement, turn, scale and both operations' settings are
     equal before and after, its height follows the file, the toolpaths
     are those of a fresh project built with the new mesh, and one undo
     restores the old model and its toolpaths. `model update` gives the
     same project file.
171. **Update with several bodies** (138). A 3MF whose second build
     item changed updates the second model only; an added one is offered
     as a new model; a removed one is listed and its model stays.
172. **Following** (139). With *Update automatically* on, a changed
     source is applied as one undo step and announced; a change that
     arrives during an export is applied after it, and the Export
     step's mark is cleared.
173. Withdrawn with 140.
174. **Checked modellers** (141). For each program 141 names a
     file it exported, kept in the repository with its version noted,
     imports with the size its design gives, and a second export of the
     changed design updates the model.
175. Withdrawn with 142.
176. **Rough levels** (143, S24). On the stepped mesa: every level is a
     stepdown apart, a level lies on each step's top, no cutting point
     is inside the model grown by the stock to leave; on the mushroom,
     nothing is cut under its cap. Offset and Raster, both directions
     and both orders, clear the same material.
177. **Rough parity** (143). For each PureCutCNC rough fixture
     (`3d-imported-block-test3`, `model-in-pocket`) the toolpath
     matches the golden within the fixture's tolerance after mapping Y.
178. **Parallel finish on exact shapes** (144, S24). With a ball nose,
     an end mill, a V-bit and a tapered ball nose on the hemisphere,
     the wedge and the cone, no point of the cutter's shape is below
     the surface by more than 0.01 mm anywhere along any move, and on
     every pass the cutter comes within the sampling bound the design
     spec states of touching it (0.10 mm along the surface's normal,
     and straight up where the surface climbs at 45° or less).
179. **Scallop height** (144). On a flat, a 6 mm ball at 0.05 mm
     scallop is spaced `2·√(2·r·h − h²)`; the simulated ridges are that
     high within a cell's error; zero and a height of the radius or
     more are the error of 148.
180. **Waterline** (144). On the cone every ring is a circle at its
     level's radius plus the tool's contact offset; flats and the top
     get their rings; Adaptive adds rings on the shallow dome's crown
     so no two are farther apart across the surface than the stepover
     asks. Every cutter, a tapered ball nose among them, cuts a ring a
     level on a steep side (the boss, the cone, the dome), the rings a
     step-down apart; no ring falls more than the cutter's radius below
     its level.
181. **Constant scallop** (144). On the wedge and the hemisphere the
     simulated ridge height is the same within 20 % on the steep and
     the shallow parts, where Parallel's differs by more than twice.
182. **Slope range** (144). On the hemisphere, 0–45° and 45–90° cut
     complementary parts, with no gap and no overlap on any pass, that
     meet along the 45° circle of the tool's path within a cell and a
     half of the grid the slope is measured on (0.3 mm for a 3.175 mm
     ball); an empty range warns; an upside-down one is the error.
183. **Finish parity** (144). For each PureCutCNC finish fixture
     (`3d-imported-block-test3`, `issue-401-cone-finish`) the toolpath
     matches the golden within the fixture's tolerance.
184. **Boundary** (145). *To the model's edge* and *Around the model,
     down to its base*: a finish's cutter reaches
     its diameter past the outline and no farther, and a rough's centre
     runs one ring out, its radius and its stock to leave from the
     outline. *To the model's edge*: round a block with upright sides
     no rough, finish or cleanup has a cutting point below the block's
     top outside its outline; round a ball they have none below its
     equator, and come down to it; a model standing on the stock's
     bottom is not cut free, and the simulated stock outside its
     outline is nowhere below its rim; a program lowered below the rim
     there is refused by the safety pass; a heightmap is cut the same
     with either. *The whole stock* reaches the
     stock's edges; a shape to cut within and one to keep out of bound
     every cutting point, by the cutter's radius.
185. **Cleanup** (146). After a rough on the mesa, the option cuts each
     terrace's wall and floor once at its final level and nowhere else.
186. **Kept material** (147, S25). With a model in a Pocket's recess no
     surface move goes below the Pocket's floor; with a kept-out shape
     beside a slope, no point of the cutter's body, flutes or taper, is
     inside the shape's column on any move, for every strategy and tool
     shape; a neighbouring model is kept out of.
187. **Warnings** (148). Each error and warning of 148 is raised by the
     smallest project that should raise it and by no fixture that
     should not.
188. **Sampling** (149). A 4000 × 4000 heightmap over 300 mm generates
     with the coarser-sampling warning naming both cell sizes, inside
     the time budget the design spec sets; a small model is sampled as
     finely as its tool asks.
189. **A heightmap cuts as a mesh does** (132, 144). A wedge as a mesh
     and the same wedge as a 16-bit gradient give finish toolpaths
     within 0.01 mm of each other, and a step of the fine cells,
     wherever the cutter is wholly over the picture; beside it the picture's surface continues at its edge
     (132) and its passes ride that edge.
190. **Programs** (150, S23–S26). The relief and the lake bed, and the
     relief again raised to stand above the stock and sunk to reach
     below it, export to all six post-processors; every program passes the safety pass;
     each matches its committed program byte for byte on the three
     platforms.
191. **The model as design surface** (151). After a finish with a 6 mm
     ball on a model with a 2 mm groove, Uncut material reports the
     groove and nothing on the open surface; after a rough alone it
     reports nothing.
192. **Gouges** (152). A finish on the hemisphere reports none at
     Standard quality. A Pocket drawn across the model reports its
     region, by that Pocket's name, with its depth. A rough with no
     stock to leave on the wedge reports nothing at any threshold: its
     steps touch the ramp and do not enter it. A Pocket across the
     wedge is reported where it passes the threshold, over less of the
     ramp as the threshold rises, and not at a threshold above its
     depth. A vertical wall one cell out of place reports nothing.
193. **`dreamcarve model`** (153). Each subcommand's result equals the
     app's for the same change; `model list` marks a changed source;
     `simulate --gouge-over` changes the report and not the picture.
194. **The window** (128–139, 141, 143–152, 154). Through the accessibility tree: the
     model sheet's units gate; Properties' Size, Top, Turn and Source;
     the change line with Update and Ignore; the two operations'
     settings showing and hiding by strategy; the Model layer and the
     Gouges list on Simulate; node editing, Join, Offset and the
     booleans disabled on a model with the reason; an undo after adding
     a model removing it; the start screen's example with a model
     opening and simulating. Pictures of every state are in
     `docs/specs/phase-7/review/`.

## Safety requirements

S1–S22 apply to the new operations unchanged: in particular no feed,
plunge rate or spindle speed is invented, and rapids stay at safe Z.
New in this phase:

- **S23 A surface operation never cuts below the stock bottom or its
  floor.** Every cutting point of a Surface Rough or Surface Finish is
  at or above the stock bottom and at or above the operation's floor
  (147), whatever the model's position. A model that reaches lower is
  cut to the limit and warned about. Checked on the emitted program
  (acceptance 186, 190), with the relief placed above, inside and
  through the stock.
- **S24 The cutter stays out of the model.** For every cutting move of
  a surface operation, no point of the tool's shape (ball, cone, flat,
  flank) is below the model's surface, grown by the stock to leave, by
  more than 0.01 mm. Checked by sweeping the true cutter shape along
  the emitted moves against the exact named meshes (176, 178), for all
  four tool shapes.
- **S25 Kept material is kept.** No cutting move puts any part of the
  cutter's body inside a kept-out shape, a neighbouring model's
  outline or the stock outside the operation's boundary, beyond the
  tool's own radius at the boundary's edge (184, 186).
- **S26 Descents are fed as plunges.** A surface pass can go steeply
  down. Any cutting move whose descent is steeper than the tool can
  take at its cutting feed is slowed so its downward speed never
  exceeds the tool's plunge rate, and a link between passes that stays
  down never crosses uncut stock higher than the pass it left (open
  question 7). Checked on the emitted feeds of every fixture.
- **S27 An update is never silent in a program.** A program is always
  generated from the model the project holds at that moment; a changed
  source that has not been applied is a warning in `check` and on the
  Export step, and applying one clears the Export step's mark (169,
  172).

The Safety chapter gains a section on 3D work: a surface program is
long and mostly unattended, so the first-cut precautions matter more;
holding a part whose whole top is being cut; and that the cutting
length of the tool, not only its diameter, limits how deep a relief can
be.

## Test part

Two parts, both cut on a grblHAL machine by the maintainer. Sizes are
the fixtures'; a tester may scale them to their own stock.

**Relief.** A free, permissively licensed relief STL (chosen in the
design spec, its licence recorded beside it), scaled to about
150 × 100 mm and 10 mm of relief, in a soft hardwood or MDF. Surface
Rough with a 1/4 in end mill; Surface Finish, Parallel, with a 1/8 in
ball nose at 0.05 mm scallop height; a Profile round the outline with
tabs. Success: the relief's highest and lowest points are within
0.3 mm of the model's; no ridge can be felt across the passes; the
simulation showed no gouge and the part has none.

**Lake bed.** A 200 × 150 mm relief from a public-domain bathymetry
picture, white at the stock top and black 12 mm down, in a soft wood.
Rough with an end mill, finish with a ball nose. Success: the deepest
point measures within 0.3 mm of the Black at depth.

**Round trip** (bench, no cut): the tray of the scenarios, drawn in
SolidCraft, exported, placed, changed in SolidCraft and updated twice,
timing the change from save to new toolpaths.

| Part | Date | Outcome | Deviation |
| --- | --- | --- | --- |
| Relief | | | |
| Lake bed | | | |
| Round trip | | | |

## Documentation deliverables

- Quick starts: **Carve a relief** (the STL to a cut part) and **Carve
  a lake from a picture** (the heightmap); **Design in a 3D modeller**
  (the tray: SolidCraft to DreamCarve and back, with the update).
- User guide, new chapters: **Models** (adding, units and up, placing,
  heightmaps, what a model cannot be), **Linked models** (source,
  update, following, a recipe for each checked modeller),
  **Surface Rough**, **Surface Finish** (the three strategies with a
  picture of each, scallop height, slope range, cleanup, choosing
  tools).
- User guide, updated: Importing, Operations, Simulation (the Model
  layer, gouges, uncut material against a model), Warnings, Safety
  (S23–S27 and the 3D section), The project file (format 33),
  Keyboard, Overview and the README.
- `CONTEXT.md`: **Model** and **Heightmap** revised; new **Outline**
  (of a model), **Source**, **Linked Model**, **Update**, **Surface
  Rough**, **Surface Finish**, **Scallop Height**, **Boundary**,
  **Floor**, **Kept Material**, **Gouge**; **Design Surface** and
  **Uncut Material** gain the model.
- Contributing: Crate map, Porting from PureCutCNC (what of its surface
  code is ported, what is left out and why), licensing notes for 3MF.
- `docs/plan.md`: phase 7's entry gains 3MF and linked models.

## Exit criteria

- [ ] Acceptance tests 159–194 (173 and 175 are withdrawn) green on
      Windows, macOS and Linux.
- [ ] Parity with PureCutCNC's surface fixtures (177, 183) and its
      ported unit tests.
- [ ] S23–S26 each have a test on emitted programs for all six
      post-processors; S27 has its tests on `check` and the Export
      step.
- [ ] Both test parts cut and the table filled; the round trip timed.
- [ ] The three quick starts and the four chapters written, with
      screenshots from the build.
- [ ] ADR-0003 amended with this phase's finding; `CONTEXT.md` updated;
      `NOTICE` updated for any new dependency.
- [ ] The maintainer's review of the working build.
- [ ] `v0.7.0-alpha.1` for testers when the maintainer says; `v0.7.0`
      after their sign-off.

## Sub-phases

Delivered in this order, each ending with the gate green. The design
spec has the slices.

| | Sub-phase | Capabilities |
| --- | --- | --- |
| 7.1 | **Models**: STL, OBJ, 3MF and heightmap import, placement, the 2D and 3D views, format 33, `dreamcarve model add`, `list` and `set` | 128–135, 153 (in part), 154 |
| 7.2 | **First surface cut**: Surface Rough, Surface Finish with Parallel, boundary, floor, the safety rules, export | 143, 144 (Parallel), 145, 147–150 |
| 7.3 | **Linked models**: source, change, update, following, the checked modellers, `model update` and `relink` | 136–139, 141, 153 (in part) |
| 7.4 | **The other strategies**: Waterline, Constant scallop, slope range, cleanup, the tapered ball nose's scallop rule | 144, 146 |
| 7.5 | **Checking against the model**: the model as design surface, gouges, `simulate --gouge-over` | 151, 152, 153 (in part) |
| 7.6 | **Release**: the test parts, the book, the review pictures, the exit audit | exit |

7.2 ends with something that can be cut: the lake bed needs nothing
after it. 7.3 comes before the remaining strategies on purpose: it is
what the maintainer asked this phase to add, it has no reference to
port, and it is best reshaped while it is small.

## Open questions

The maintainer answered these on 2026-11-30: 2, 3 and 4 as the table
says, and the rest as taken.

| # | Question | Decided |
| --- | --- | --- |
| 1 | ADR-0003: does kept material around a model need solid booleans? | **No.** PureCutCNC computes it from outlines in height bands and cutter-shape distance checks; its solid-modelling library is used only for the silhouette, its model preview and mesh export. DreamCarve needs none of those three as solids. Amend the ADR to record that phase 7 looked and kept the decision. SolidCore stays a candidate for a STEP reader after 1.0. |
| 2 | Which modeller integration, and how deep? Four were looked at: (a) a linked file with update, (b) hand-over from the modeller to the running app, (c) design files converted by the modeller's own command-line tool, (d) a live connection to a running SolidCraft over its local control channel. | **Settled 2026-11-30: (a) only**, so the phase is not slowed by outside dependencies. (a) works with every modeller and is what the others would fall back on; they can follow in a later phase. |
| 3 | Is 142 (design files through SolidCraft's command-line tool) in this phase? | **Settled 2026-11-30: no**, with question 2. STEP stays after 1.0. |
| 4 | Should DreamCarve ask the SolidCraft project to list it as a *Send to* target? | **Settled 2026-11-30: not needed**, with question 2. |
| 5 | Is a gouge a warning, or does it mark the Simulate step? | Neither: it is in the step's summary line and Result list, and in `simulate`'s report, as uncut material is (phase 6, question 3). It depends on the cell size and is found only when the simulation is built. Default threshold 0.1 mm. |
| 6 | Surface Cleanup: a third operation, as PureCutCNC has it, or an option of Surface Finish? | An option. `CONTEXT.md` and the roadmap name two surface operations, and a cleanup has nothing to cut without a rough before it. A third operation is the fallback if the settings do not fit one panel. |
| 7 | S26: slow steep descents to the plunge rate? This is DreamCarve's own rule and makes feeds differ from PureCutCNC's on such moves. | Yes, with parity compared on geometry and on the feeds of moves that are not steep descents. The design spec first records what PureCutCNC emits. |
| 8 | Size: PureCutCNC stretches a model between a top and a bottom Z, which distorts it by accident. | Uniform size with a lock, and Z alone when unlocked (131). |
| 9 | Surface Finish with a tapered ball nose has no PureCutCNC reference (it has no such tool). | In, from 7.2 for Parallel and 7.4 for the other strategies: phase 3 already defines the tool's shape, the simulation cuts with it, and it is the usual tool for fine relief. Tested on the exact shapes (178), with no golden. |
| 10 | 3MF: write a small reader, or take a crate? | A small reader of our own, ported from SolidCraft's and checked against the specification (design question 12); the format is a published, royalty-free standard (ISO/IEC 25422), and the Rust crates found are all young. |
| 11 | Roughing strategies: PureCutCNC also offers a seeded offset and trochoidal. | Offset and Raster, the two a Pocket has. Trochoidal waits for phase 8. |
| 12 | Should *Update automatically* (139) exist at all? | Yes, off by default; S27 holds either way. |
| 13 | Does a model above the stock top, or below the bottom, stop export? | No: warnings, with S23 holding the cut to the stock. |
