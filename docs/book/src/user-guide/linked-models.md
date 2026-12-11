# Linked models

A model remembers the file it was read from, its **source**. When you
change the design in your modelling program and export again over the
same file, DreamCarve notices, and an **update** takes the new shape
while keeping everything you did to the model: where it stands, its top,
its turns, its scale and the operations that cut it.

The file is the only link. DreamCarve does not talk to the modelling
program, convert its design files or need it installed, so any program
that writes STL, OBJ or 3MF works. [Design in a 3D
modeller](../quick-start/modeller.md) takes a tray round the trip, with
a recipe for exporting from each of five programs.

## The source

The project records the file's path, relative to the project file when
the file is beside it or in a folder below it, so the folder can be
moved as a whole; otherwise the full path. It also records the file's
length and a hash of its contents, and which body of the file the model
is. Nothing that is cut reads the file: a model is cut from the
project's own copy, whether the file is there or not.

The **Source** rows of a model's Properties show the path and its
state:

| State | Means |
| --- | --- |
| *Up to date* | The file holds what the model was made from |
| *Changed* | The file holds something else. **Update** takes it |
| *Not found* | No file at that path. The model cuts as it is; **Relink…** points it at the file where it is now |
| *Cannot be read: …* | The file is there but is not a model DreamCarve can read, with the reason |
| *Not followed: …* | A path DreamCarve does not open by itself ([below](#what-is-never-followed)) |
| *No file* | The model records none: **Relink…** points it at one |

Under it: **Show in folder** shows the file in the system's file
manager; **Open** opens it in the program the system opens it with,
offered only for a model file DreamCarve has read (an STL, OBJ, 3MF or
picture of heights), never for anything else a project might name;
**Relink…** and **Update from file…** are below; and **Update
automatically** is the switch [below](#updating-automatically).

`dreamcarve model list` shows the same, as `same`, `changed`, `not
found`, `unreadable`, or the reason a path is not followed.

## How a change is noticed

While a project is open, the app looks at each source when the project
opens, when the window gains the focus, and every two seconds while it
has it. It asks only for the file's length and time; a file that looks
different is read once two looks agree, so a file still being written
is not taken half-written. It is read off the window's thread, then
compared by its hash: a file saved again with the same contents is not
a change.

A change is offered in place, at the top of the Design step's panel:
*tray.stl has changed*, with **Update** and **Ignore**, and the model's
row in the Shapes list is marked. Nothing changes until you choose.

![The change line at the top of the Design step's panel, tray.stl has changed, with Update and Ignore, and the tray's row marked](../quick-start/figures/app/tray-01-change-line.png)

- **Update** reads the file and replaces the model in one undo step. The
  line then says what changed (*tray.stl: Z 12.0 → 16.0 mm · outline
  changed*, or *surface changed*), with **Undo**, for eight seconds.
- **Ignore** hides the offer until the file changes again. The model
  stays as it was, and `check`, the Export step and the Warnings drawer
  still warn `model_source_changed`: the program is not made from the
  file.

## What an update keeps

An update replaces the model's geometry and nothing else:

- its place on the stock, its **Top** and its **Turn X** and **Turn Y**;
- its units, Up and Flip over;
- its **scale**: a model you set to half size stays at half the new
  size, and a tray made 4 mm deeper in the modeller is 4 mm deeper on
  the stock, grown down from its top;
- for a heightmap, its width, Depth, Invert, curve and smoothing;
- every operation that cuts it, on either side of a two-sided project,
  which is made again from the new shape;
- in a two-sided project, its [model tabs](two-sided.md#tabs-on-a-model),
  each at the same fraction of the way round the new outline, counted
  from the point nearest where the old outline started, so a part made
  larger keeps its tabs where they were on it. A tab whose place cannot
  be worked out (the new outline is empty or has no length) is left
  where it was, never dropped; `check` reports one that no longer names
  an outline of the model (`model_tab_not_on_model`).

A file that has become something else, a picture where it was a mesh,
or a file that no longer reads, is refused and the model left alone.

## New and gone bodies

In a file of several bodies, each model is matched to its body by its
place in the file.

- **A new body** is offered on the same line, *1 new body*, with **Add**
  and **Dismiss**. Add places it as the file places it, standing as the
  file's other models do. On the command line `model update` reports it,
  and `--add-new` adds it.
- **A body that has gone** is listed, *Body 2 is gone from tray.3mf:
  lid is left as it is*. Its model stays; delete it yourself if you no
  longer want it.

## Contour heightmaps

A [contour heightmap](models.md#contour-heightmaps) is read again from
its SVG. One made of one file a layer is read again by `dreamcarve
model update` from whichever of its files changed, each file keeping
its own fingerprint; the app watches its first file. Its regions are matched to
its rows by key: the colour, group, shape or file that names each.

- **The keys match**, the same keys in the same stacking order: every
  setting stays (Group by, the order, Include, Top, Depth, Invert, Band
  margin, Rest and every custom height), only the shapes are new, and
  the line says how many regions changed, *regions changed: 1 of 6*.
- **A region is new**: it goes where the file puts it in the stack.
  With even spacing the levels are spaced again; with custom heights it
  stands at the height of the region beneath it, and the line names it,
  *added: #ff0000*, so you can set its height.
- **A region is gone**: it is listed, *gone: #8cc0dc*, and a custom
  height it had is named with it, *(its custom height)*: nothing is
  dropped without a word.

**Update automatically** takes an update only when the keys match;
one that adds or loses a region is offered, for you to look at first.

## Updating automatically

Turn on **Update automatically** under a model's Source, and a change
to its file is taken without asking: one undo step, said in the status
bar. It never happens while the Export step is open, so the programs
you are looking at are the ones you export; a change that arrives then
waits, and the step says so, until you leave it. On the command line
`model set <project> <model> --follow on|off` records the switch; the
command line itself never updates by itself.

## A file that moved

**Relink…**, or `dreamcarve model relink <project> <model> <file>`,
points a model at another file: a design that was renamed or moved.
The model is not changed. It still remembers what it was made from, so
if the new file holds something else it is then offered as a change.
`relink <project> <model> --none` forgets the file: the model stays, and
is never reported as changed.

**Update from file…**, or `dreamcarve model update <project> <model>
--from <file>`, updates the model once from a file you choose, leaving
the recorded path as it was. It is for a model whose own path is not
followed.

## What is never followed

A project file can come from anyone: a forum post, a friend, a download.
If DreamCarve opened whatever path a project names, a project could make
it read a file you did not choose, or make your computer sign in to a
server you have never heard of, just by being opened. So a recorded path
is only looked at by itself when it is a plain file on this computer, in
the project's folder or below it, or a full local path. These are never
opened unless you name the file yourself:

- **A network path**, `\\server\share\tray.stl` or `//server/…`. Opening
  one can send your computer's sign-in to that server.
- **A device path**: a Windows name that starts `\\?\` or `\\.\`, such
  as `\\.\COM1`, which can name a port or a pipe rather than a file.
- **A relative path that leaves the project's folder** with `..`.

Such a model shows *Not followed* with the reason, is warned of
(`model_source_not_followed`), is never reported as changed, and is
left alone by `model update`. *Show in folder* and *Open* are off for
it: DreamCarve does not hand the path to the system either. The model
itself cuts as it always did, from the project's copy. To take a change
from such a file, choose it yourself with **Update from file…**, or
**Relink…** to a copy on this computer. A file on a share you have
mounted as a drive is a local path and is followed.

Only an ordinary file is read, never a folder or a device, and never
one over the size a model may be ([Models](models.md#limits)).

## From the command line

| Command | Does |
| --- | --- |
| `dreamcarve model list <project>` | Each model's source and its state |
| `dreamcarve model update <project> [model]` | Takes every changed file, or one model's; prints what changed, or that nothing has |
| `dreamcarve model update <project> --add-new` | Also adds the bodies files have gained |
| `dreamcarve model update <project> <model> --from <file>` | Updates one model from a file you name |
| `dreamcarve model relink <project> <model> <file>` or `--none` | Points a model at another file, or at none |
| `dreamcarve model set <project> <model> --follow on\|off` | The app's *Update automatically* switch |

`check` and `export` warn `model_source_changed` for a file that has
changed and not been taken; they never take it themselves. A script
that turns a re-exported design into programs runs `dreamcarve model
update` and then `dreamcarve export`. The [command
reference](overview.md#dreamcarve-model) has every option.
