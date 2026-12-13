# Surface Rough operation

A **Surface Rough** clears the stock above one or more
[models](models.md) in level steps, as a staircase, leaving the model
standing with an even skin for a [Surface Finish](surface-finish.md) to
take off. Each level is cleared as a Pocket clears its floor, with an
end mill (usual) or a ball nose.

A complete Surface Rough, as [Carve a
relief](../quick-start/relief.md) uses it:

```json
{
  "kind": "surface_rough",
  "id": "op1",
  "name": "Rough",
  "enabled": true,
  "targets": [ "i1" ],
  "tool": "t1",
  "step_down_mm": null,
  "step_over_fraction": null,
  "clearance": "offset",
  "direction": "conventional",
  "order": "by_area",
  "leave_radial_mm": 0.3,
  "leave_axial_mm": 0.3,
  "entry": "plunge",
  "boundary": "around_model",
  "safe_z_mm": 15.0
}
```

It has no depth: it cuts down to its models, and never below the
stock's bottom.

## In the app

On the Operations step, **Add ▸ Surface Rough**. It is at the head of
the menu when the project has a model; with none it is listed, off,
with *needs a model* under it. Its targets are the selected models, or
the project's only model when none is selected; with several models
and none selected, Targets reads *No models* until you choose. A shape
is not a target (a boundary
names shapes, [below](#boundary)). The Tool picker lists only end mills
and ball noses, and says so.

![The Surface Rough's editor beside the relief's toolpaths: Targets relief, Tool 1/4 end mill (T1), and the closed groups Depth, Strategy, Boundary To the model's edge, Entry and leads Plunge, Order By area and Heights Safe Z 15 mm](figures/app/surface-rough-editor.png)

## Settings

| Group | Row | Default | Field | Means |
| --- | --- | --- | --- | --- |
| **Setup** | **Targets** | the selected models, or the only one | `targets` | Instances of models, cut as one surface |
| | **Tool** | none chosen | `tool` | An end mill or a ball nose |
| **Depth** | **Step-down** | the tool's | `step_down_mm` | The height of each level |
| | **Leave across** | 0 | `leave_radial_mm` | The skin left on the model's sides for the finish |
| | **Leave down** | 0 | `leave_axial_mm` | The skin left above the model; it raises the floor by as much. Less than the model is tall |
| **Strategy** | **Clearance** | Offset | `clearance` | How each level is cleared: rings stepping in from the edge (`"offset"`), or parallel lines at an angle (`{ "raster": { "angle_deg": 45.0 } }`), as a [Pocket's](pocket.md#how-the-pocket-is-cleared) |
| | **Direction** | Conventional | `direction` | `"conventional"` or `"climb"`: the sense of the rings along the walls. Raster lines are cut back and forth whatever it is, which the panel says under the field |
| | **Stepover** | the tool's | `step_over_fraction` | Between the passes of a level, as a fraction of the bit's diameter; the distance is shown under the field |
| | **Rest of** | None | `rest_of` | An earlier Surface Rough of the same models on the same side whose leftovers this one cuts with a smaller bit ([Rest roughing](#rest-roughing)). Absent from the file when None |
| **Boundary** | **Boundary** | To the model's edge | `boundary` | Where it cuts ([below](#boundary)) |
| | **Past the edge line** | 0 | `past_edge_mm` | In a two-sided project, with *To the model's edge*: how far below the model's edge line the cut goes round the model, to overlap the other side; less than 0 stops short ([Two-sided machining](two-sided.md#past-the-edge-line)). The row is under **Boundary** there, and anywhere else only while it is not 0, so a value that does nothing can be seen and cleared |
| **Entry and leads** | **Entry** | Plunge | `entry` | How each level is reached: plunge, ramp or helix, as a Pocket's |
| **Order** | **Order** | By area | `order` | `"by_area"` takes one hollow down to its bottom before the next, which keeps the moves between cuts short; `"by_level"` cuts one level everywhere before going deeper |
| **Heights** | **Safe Z** | the project's | `safe_z_mm` | Retract height above the stock top |

## Levels and flats

Levels start at the stock top and step down by the step-down to the
model's bottom (its floor, [below](#the-floor-and-a-recess)). At each
level the rough clears everything its cutter can reach without coming
nearer the model than the skin it leaves: nearer than the model's
outline at that level and everything of the model above it. With
several models as targets, every part of a level keeps clear of all of
them, whichever the Order.

A level is also added at every **flat** of the model wide enough for
the bit, so a flat is cut at its own height and not left a step-down
above it: a tray's pocket floor is cut flat at its depth. A flat whose
area is large enough but where the bit fits nowhere, a ledge narrower
than the bit, is warned of (`surface_floor_collapsed`) and left for the
finish.

A [contour heightmap](models.md#contour-heightmaps)'s flats are its
terraces: each height its regions stand at, where the visible parts of
them together have room for the bit. So a rough alone levels at every
terrace, clears each floor flat at its own height and leaves each wall
upright where it is drawn, with inside corners as round as the bit. A
stepped contour heightmap roughed with an end mill and no skin is done;
finish it only for slopes or a rounded look. Its Rest, when it is
cleared to the bottom, is the rough's floor, and the boundary *The
whole stock* clears the rest of the stock to it, to the stock's edges
(the bit's round end leaves the stock's corners).

Between two levels the skin is a step, up to a step-down high where
the surface slopes. That is what a finish is for. A smaller step-down
leaves smaller steps and takes longer.

## Stock to leave

A finish that meets an even skin cuts evenly. When a Surface Finish of
the same model follows a rough that leaves nothing, the rough's editor
offers a skin of a fifth of the finish's ball radius:
*“Surface Finish 1” follows with 3 mm ball nose… Leave 0.3 mm*.
**Leave 0.3 mm** sets Leave across and Leave down to it, as one undo
step.

A rough on its own, for a model of flats and walls such as a tray,
leaves 0: then it is the finished cut, with inside corners as round as
the bit.

## Boundary

Where a surface operation cuts, and how deep outside the models'
outline:

| Boundary | Field | Cuts | Outside the outline |
| --- | --- | --- | --- |
| **To the model's edge** (the default) | `"to_model_edge"` | Over the models' outline and a ring round it one pass wide, wide enough for a finish with a bit no larger than the rough's | No lower than the model's rim |
| **Around the model, down to its base** | `"around_model"` | The same | Down to the floor: the model's bottom |
| **The whole stock** | `"whole_stock"` | To the stock's edges | Down to the floor |
| **Inside shapes** | `{ "shapes": { "within": ["i3"], "keep_out": ["i4"] } }` | Within the closed shapes of **Cut within**, and out of those of **Keep out of** | Down to the floor |

**To the model's edge** shapes the model and leaves its perimeter
alone. Outside the outline the surface continues at the model's
**rim**: each point takes the height the model has, seen from above,
at the nearest point of its outline.

- **Upright sides** (a block, a part cut from a plate): the rim is the
  top, so nothing is cut round the model. A model as thick as its stock
  with upright sides leaves a rough only what is above it inside its
  outline: a hollow, or nothing at all. Where the bit fits in none of
  that, the rough cuts nothing and says so (`surface_no_room`), a
  warning: the finish and the Profile are exported as they are. The
  rough itself is left out of what is written: its bit gets no program
  and no tool change, and the export's summary and *Program Details*
  say so. It also clears nothing, so a Surface Finish after it is told
  that it meets uncut stock, and how deep
  (`surface_finish_outside_rough`).
- **A rounded edge** (a spoon, a dome on a plate): the rim is the
  model's widest line, so the ring round it is cut down to there and
  no lower. The bit still travels outside the outline, because it must
  to reach the edge.
- **Widest at its foot** (a cone, a wall with draft): the rim is the
  bottom, and the ring is cut to the base, as *Around the model, down
  to its base* cuts it.

So no surface operation cuts a part out of its stock with this
boundary, unless the part is widest at a foot that stands on the
stock's bottom. Cut it out with a
[Profile](profile.md) round the model's outline, with
[tabs](tabs.md), after the finish.

**Around the model, down to its base** cuts the same ring down to the
model's bottom. Where the model is as thick as the stock that is
through the stock, all round, with no tabs: use it where the model
stands on stock that stays, a relief on a plate.

An operation that would cut a model free, with either boundary, is
warned of (`surface_frees_model`): the cut round the model reaches the
stock's bottom along its whole outline, and nothing holds it. Raise the
model with **Top** so a skin is left under it, or cut it out with a
Profile and tabs, which a surface operation rides over.

The cutter's edge never passes the stock's edge, whatever the boundary.

*Inside shapes* names closed shapes drawn on the Design step: tick them
in the row's list, or select them on the drawing and take the
selection. An open path is refused (`boundary_shape_open`), and so is a
model. The bit's whole body stays inside **Cut within** and out of
**Keep out of**. Several surface operations on one model, each with its
own shapes and bit, are how a large relief is cut coarsely overall and
finely in its detail.

**With two sides** ([Two-sided machining](two-sided.md)), *To the
model's edge* cuts round the model down to its **edge line**, where
the model is widest, or the middle of the stock on an upright wall
that crosses it, and no lower; the other side cuts up to the same line from below, so
the stock round the model is cut through. **Past the edge line**
(`past_edge_mm`, 0 by default) takes each side that much further, to
overlap, or stops it short of the line when negative. A rough's ring
stops at its last level above the line, up to a step-down short of it;
the finish takes the rest. The other boundaries do on two sides what
they do on one. ([The edge line](two-sided.md#the-edge-line).)

A heightmap continues with every boundary: outside its picture the
surface is flat at the picture's edge height, so the margin round a
picture is cut at the edge's height, and round a heightmap whose edge
is at the stock top it is not cut at all.

## The floor and a recess

A surface operation cuts no lower than its **floor**: its models'
bottom, never below the stock's bottom, raised by Leave down. Where the
models stand in a recess that a Pocket before it cut, the floor is that
Pocket's floor, and the rough rings what of the model stands above it.
So a relief can sit in a recess: Pocket the recess first, then rough
and finish the relief inside it. A finish *To the model's edge* or
*Around the model, down to its base* in a
recess keeps out of the recess's walls ([Surface
Finish](surface-finish.md#boundary)).

A model that reaches below the stock is cut only to the stock's bottom
(`surface_below_stock`). A floor at or above the model's top leaves
nothing to cut (`surface_no_depth`).

## Kept material

Everything outside the boundary is left standing. Inside it, a
surface operation keeps:

- **shapes named in Keep out of**, at the stock top, with vertical
  sides: the bit's whole body stays out, not only its tip;
- **other models** it does not name, by their outline;
- **a Profile's tabs** round its models: over a tab it stays above the
  tab's top, so a cut-out's tabs are not cut away by the rough first.

This is outlines and heights, worked out again by the safety pass
before every export (S25, [Safety](safety.md) rule 17).

## Rest roughing

A big bit roughs fast but cannot enter an inlet narrower than itself,
or the corner its round leaves. A second Surface Rough with a smaller
bit over the whole model cuts those too, but it clears everything
again, level by level, and takes many times longer. A **rest rough**
cuts only what the rough before it could not reach.

<!-- TODO(v0.7.1 pictures): a layered map after the 1/4 in rough, the
inlets it left marked, and after the 1/8 in rest rough. -->

**How much it left.** Under **Rest of**, the panel of every Surface
Rough says how much its bit could not reach, seen from above: *Left
unreached: 750 mm² in 309 places*, or *Nothing left unreached*. A
rough that cuts nothing at all says *This rough cuts nothing*; under
*To the model's edge* it adds that **Around the model** cuts round and
between the models, which a mesh of separate blocks needs to cut the
slots between them. A rest rough's line says what is still left after
it. The line is worked out
while the panel is open, and can take a few seconds on a large map
([how it is measured](../reference/limits.md#rest-roughing-what-a-rough-left)).

**Making one.** Right-click a Surface Rough in the list and choose
**Add rest rough**. The list that opens says what the rough left, then
names the smaller end mills and ball noses of the project and of your
tool library, largest first, each with the share of that its rest rough
would reach: *1/8 end mill: 58 % of what is left*. Choose the bit with
the share you need; one marked *(library)* is added to the project with
the rest rough. The project's other end mills and ball noses follow.
In a rest rough's panel, the **Tool** list shows the same shares. The
rest rough goes straight after the rough, named after it with "rest",
with every setting copied, *Rest of* set to the rough and *Order* set
to *By area*. Undo removes it in one step. **Rest of**, in the Strategy
group, names the rough it rests on: *None*, or any enabled Surface Rough
before it on the same side; choose *None* to make it a plain rough
again, or set it on any Surface Rough by hand. In a project file it is
`rest_of`, the rough's id, left out when it is not set ([Project
file](project-file.md)).

**What it cuts.** At each level of the earlier rough it works out what
that rough's bit, with its *Leave across*, could reach, and cuts what is
left, with its own bit, inside its own area at that level. Between two
of the earlier rough's levels it adds levels of its own step-down, so
each inlet is cut from the top of its material down. It does not take
off the skin the earlier rough left on walls it reached (that is the
finish's), and the stair over a flat too small for the earlier bit is
the finish's too.

**Time.** On a traced map about 300 × 200 mm with eight terraces, a
1/4 in rough took 47 minutes by the estimate; its 1/8 in rest rough
took 6 minutes more, where a full Surface Rough with the 1/8 in bit
would take almost 6 hours. A rest rough does not reach where its own
bit does not fit: what a Surface Finish with the same bit leaves, it
leaves too, and only a smaller bit, a rest of the rest, reaches it. On
that map a 1/16 in rest of the 1/8 in rest took 6 minutes more and
left less than half the material a 1/8 in Waterline finish had left.

**Order and moves.** *By area* cuts one inlet at a time, all of its
levels top down, then goes to the nearest next inlet. *By level* cuts
every inlet at a level before going down. Between inlets the bit goes
to safe Z and moves there. An inlet's first level is entered from safe
Z with the *Entry* setting; each later level of it is plunged one step
at the plunge rate from the level above, inside what that level cut.

**Run the rough first.** A rest rough relies on the rough before it for
how much it cuts, never for where it moves: every move below the stock
top is a feed inside its own areas, so run alone on uncut stock it
would still cut nothing of the model, but its bit would be overloaded.
Each program that holds it, the export's notes, the setup sheet and
*Program Details* say so: ``o2 `Rough rest` assumes o1 `Rough` was cut
first``. The safety pass checks every move of it ([Safety rules](../reference/safety-rules.md), rule 26).

**Slots.** Where an inlet is barely wider than the bit, the bit cuts
with its whole width: take such a rest rough gently, with a lighter
step-down or feed.

**Chains.** A rest rough may rest on a rest rough: a 1/4 in rough, a
1/8 in rest of it, then a 1/16 in rest of that. Each cuts only what
none before it in the chain reached.

**After it.** A Surface Finish's *After roughing* passes ([Surface
Finish](surface-finish.md)) clean the walls and floors the rest rough
opened, as they clean the rough's. With two sides, a rest rough's twin
rests on its rough's twin; copy the rough to the other side first.

Its problems: *Rest of* that is not an earlier enabled Surface Rough of
the same models on the same side is an error
(`surface_rest_of_invalid`); a bit no smaller than the earlier rough's
reaches nothing left (`rest_of_clears_nothing`, a warning; it cuts
nothing).

## What it will not do

- **Cut under an overhang.** It cuts from above. What is under an
  overhang stays, as a wall down to the floor ([Models](models.md#what-a-model-cannot-be)).
- **Hold the part.** It has no tabs of its own. A cut-out after it, a
  Profile round the model with tabs, holds the part, and the rough keeps
  those tabs. With two sides, a model's own tabs hold it, and every
  surface operation of both sides leaves them standing ([Tabs on a
  model](two-sided.md#tabs-on-a-model)).
- **Cut the underside.** It cuts what is seen from the face that is up.
  To cut a model's underside, put a Surface Rough on the bottom side of
  a two-sided project ([Two-sided machining](two-sided.md)).
- **Finish.** It leaves steps. A Surface Finish follows the surface.

## Problems

Warnings, which do not stop export, are listed in
[Warnings](warnings.md#surface-operations): the model's skin has holes
(`surface_open_mesh`), it was sampled more coarsely than the bit asks
(`surface_sampling_reduced`), a flat too small for the bit, nothing to
cut, the model below the stock. Errors stop it: no model named, a
target that is not a model, an open boundary shape, more left than the
model is tall, a tool that is not an end mill or a ball nose, a level
too detailed to cut, or more than 10,000 levels. Each says what to do.

How finely the model is sampled is not a setting: it is fine enough
for the bit, and coarser with a warning when a large or detailed model
would need more than four million samples.
