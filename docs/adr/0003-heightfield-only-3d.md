---
status: accepted
date: 2026-10-14
amended: 2026-12-06
---

# The 3D view is a heightfield simulation; there is no CSG model preview

PureCutCNC has two 3D systems: a CSG model of the intended part (Manifold
booleans) and a heightfield material-removal simulation. DreamCarve builds
only the heightfield. The simulated result of the generated toolpaths is the
3D view.

For 2.5D work the simulation shows what the cutter will actually leave,
including scallops and unreachable corners, which is what a hobbyist needs to
check before cutting. One system is cheaper to build and test than two, and
the Rust CSG ecosystem at decision time was either archived, very young, or a
C++ build dependency. The cost is that the 3D view is empty until toolpaths
exist, and that a heightfield cannot represent undercuts, which 3-axis 2.5D
work never produces.

## Consequences

- Phase 7 (mesh machining) must re-examine this decision: retained-material
  math around an imported model may need true solid booleans. If so, add a
  CSG crate then and amend this ADR rather than working around it.
- Simulation resolution is a user-visible setting with a memory budget, since
  fine V-carve detail on a large sheet needs a dense grid.

## Amendment, 2026-12-02: phase 7 re-examined it and kept it

Phase 7 (mesh machining) looked at whether material kept around an
imported model needs true solid booleans, as the consequence above asked.
It does not.

- **Kept material is outlines and heights.** A surface operation keeps
  everything outside its boundary, the closed shapes it keeps out of (at
  the stock top, with vertical sides), the models it does not name (by
  their outline), the walls of a Pocket's recess and a Profile's tabs.
  Each is a 2D region with a height, checked against the cutter's shape
  by distance. PureCutCNC computes it the same way, from outlines in
  height bands; its solid-modelling library is used only for a model's
  silhouette, its model preview and mesh export, none of which DreamCarve
  needs as solids. A model's outline here comes from the mesh or the
  height grid, and a Surface Rough's levels from slicing the mesh.
- **No CSG crate was added.** The phase built its slicing, outlines,
  height grids and the gouge check in `dc-geometry` and `dc-cam`, and the
  safety pass checks the written program against the same outlines and
  heights.
- **SolidCore** (`tangency-labs/solidcore`, Apache-2.0), named in
  `docs/plan.md` as one to look at, was surveyed on 2026-12-01 and is not
  a dependency. It is a B-rep and NURBS kernel: it has no STL, OBJ or 3MF
  reader, no mesh slicing, no outline of a mesh, no height grid and no
  CAM, and its README calls its API experimental. It remains a candidate
  for reading STEP after 1.0.

So the decision stands: the 3D view is the heightfield simulation, and a
model is what can be seen from above (an overhang is cut as a wall). With
a model in the project the Simulate step can show the model itself
(Layers ▸ Model) and compare the cut stock with it (gouges, uncut
material), still as heights. A later phase that needs undercuts, a fourth
axis or STEP solids amends this ADR again.

## Amendment, 2026-12-06: a model is drawn as its own mesh

The amendment above had the Simulate step and the model sheet draw a
model as "what can be seen from above": its heights, through the stock's
renderer. The maintainer imported a salad spoon with a rounded underside
and saw a spoon with a flat bottom: *even if it cannot be cut in one
pass, the model should be accurate.* It should, and it now is.

- **A model is drawn as its own triangles**, underside and overhangs
  with them, wherever a model is shown in 3D: the model sheet's preview
  and the Simulate step's Model layer (and the step itself while no
  operation is enabled). A heightmap has no triangles of its own; it is
  drawn as the solid under its surface, flat underneath, which is what
  a heightmap is.
- **The stock remains a heightfield.** The decision of 2026-10-14
  stands for the cut result: the simulated stock is one height a cell,
  and it is drawn as before. The Model layer adds the models to that
  picture in the same pass and against the same depth buffer; Stock
  opacity says how much of them the stock hides.
- **This needs no CSG.** Showing an imported mesh is drawing triangles
  the project already stores (`dc_project::Model`); nothing is united,
  subtracted or intersected. The model and the stock are two things
  drawn in one picture and told apart by depth, pixel by pixel. No
  crate was added.
- **What it does not do.** It does not show undercuts in the *cut*
  result: the stock under an overhang is still a wall down to the
  stock below, because that is what three axes from above leave, and
  the heightfield says so truthfully. It does not change what is cut
  or checked: the operations, the kept surface (`Design::kept`), the
  gouge and uncut-material checks and the safety pass still read a
  model as its height seen from above, and no program changes. It does
  not make a solid of what is left (stock minus model); two-sided
  machining, which is being specified separately, will have to say how
  a flipped stock is simulated and may amend this ADR again.
- **The view may look from under the bed** while it shows a model,
  which it never could: a model's underside is there to be looked at.
  A view of the stock alone still stops level with the bed.
