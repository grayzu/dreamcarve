# Post-processors

Controllers read slightly different G-code. A **post-processor** is the
definition of one controller's dialect: how comments are written, what goes
at the start and end of a program, and how the spindle and tool changes are
handled. DreamCarve bundles six:

```text
grblhal   grblHAL
grbl      GRBL 1.1
linuxcnc  LinuxCNC
mach3     Mach3
uccnc     UCCNC
generic   Generic RS274/NGC
```

(`dreamcarve posts` prints this list.) Every line each one writes was
checked against that controller's own documentation or source code; see
[Controllers compared](#controllers-compared). The motion is the same on
all six: only the dialect lines differ.

## In the app

In the app the post-processor is the **Post-processor** group of the
**Export** step. It is closed to begin with, and its header says which
controller the project uses and the programs' extension: `grblHAL v4
(latest) · .nc`. Click the header to open it.

A project made in the app starts with grblHAL, as `init` starts one,
until you choose the machine new projects start with
([The machine new projects start with](#the-machine-new-projects-start-with)).

| Row | What it sets | In the project file |
| --- | --- | --- |
| **Controller** | Which of the six bundled post-processors writes the programs. Each is listed with its latest version, `LinuxCNC v2 (latest)` | `id`, `definition_version` |
| **File extension** | The extension of the program files, without the dot | `file_extension` |
| **Spindle control** | **Automatic**: the program starts and stops the spindle. **Manual**: it pauses for you to switch a router on and off ([Manual spindle control](#manual-spindle-control)) | `spindle_control` |
| **Spin-up dwell** | Seconds to wait after the spindle starts, so that it reaches speed before it cuts | `spindle_on_dwell_s` |
| **Decimals, mm** and **Decimals, inch** | Decimal places the program writes | `decimal_places` |
| **Canned drill cycles** | Write Drill operations as the controller's drilling cycles ([Canned cycles](#canned-cycles)) | `use_canned_cycles` |
| **First tool** | How one program for all tools starts with its first bit: **Set it silently (M61)**, or **Stop for it, as for later bits (M6)** ([The first tool](#the-first-tool)). grblHAL only | `first_tool` |
| **Tool numbers** | Which `T` numbers one program for all tools writes: **In cut order** (T1, T2, … as the program uses them) or **As numbered** (each tool's own number) ([Tool numbers](#tool-numbers)). grblHAL only | `tool_numbers` |
| **Highest tool number** | The highest `T` number your controller's tool table holds; empty is no limit ([Tool numbers](#tool-numbers)). grblHAL only | `max_tool_number` |

A setting the chosen controller does not have is not offered. On
grblHAL, **Canned drill cycles** reads *Not offered: grblHAL has no
canned cycles.* **First tool**, **Tool numbers** and **Highest tool
number** are shown only on grblHAL, the one controller that changes tools
within a program.

One setting of the post-processor is not in this group. **Programs**,
further down the Export step, is `tool_change_mode`: **One program per
tool**, or **One program for all tools**, which stops with `M6` at each
tool change
([Projects with more than one tool](#projects-with-more-than-one-tool)).
On every controller but grblHAL, **One program for all tools** is off.

These are settings of the project. They are saved with it, and each
change is one step for Undo.

### Switching controller

Choose another **Controller** and the project switches to its latest
version. Your settings are kept by the rule `export --post` follows
([Switching keeps your settings](#switching-keeps-your-settings)):

- a setting still at the old controller's default takes the new one's
  default;
- a setting you changed is kept;
- unless the new controller cannot use it. Then it is reset, and
  **Controller** is outlined in amber with a warning triangle inside
  it. Rest the pointer on the triangle to read what was reset, in the
  words `export --post` prints.

![The Export step after switching a project set to One program for all tools from grblHAL to LinuxCNC: in the Post-processor group, Controller LinuxCNC v2 (latest) outlined in amber with a warning triangle inside it, the pointer on the triangle and its tooltip reading "warning", then "Reset tool_change_mode "m6" → "separate_programs": post-processor linuxcnc has no M6 tool change.", File extension ngc, Spindle control Automatic, Spin-up dwell 3 s, Decimals 3 and 4, a Canned drill cycles tick box and the button Use for new projects; under the groups, Programs is back at One program per tool](figures/app/post-processor-switched.png)

Here the file extension went from `nc` to LinuxCNC's `ngc`, because `nc`
was grblHAL's default, and **Programs** was reset to **One program per
tool**, because LinuxCNC's definition has no `M6`. **Canned drill cycles** is now a tick
box, since LinuxCNC has them.

The switch is one step for Undo, which puts back the old controller with
every setting it had. The programs are worked out again for the new
controller, and so are the checks: read the Warnings drawer after a
switch, since what was right for one controller can be an error on
another.

A project that uses an older version of its post-processor says so at
**Controller**: the dropdown is outlined in blue with an information
mark inside it, whose tooltip gives the version the project uses and
the latest. Choose the
controller again to move to the latest
([Versions](#versions) says what changed in each).

### The machine new projects start with

Set up one project for your machine (its **Controller**, **Spindle
control**, **Programs** and the rest) and press **Use for new projects**
at the foot of the group. From then on **New**, **New from drawing…** and
**New from picture…** start on that controller, at its latest version,
with those settings, and the button's place says *New projects start
with this controller and these settings.* Press it again on another
project to change what new projects start with.

It matters most for a router you switch on by hand: a new project left
on grblHAL's **Automatic** spindle control has no stop for you to switch
it on. Projects already made keep their own settings, and the examples
open as they were shipped. The choice is kept in `gui.toml`
([Configuration](configuration.md#the-apps-preferences)), not in any
project.

The **Heights** group, under this one, holds the heights the
post-processor writes: the clearance height, the tool-change height,
which is greyed with the reason on a controller without `G53`, and the
park point
([Heights: clearance, tool change and park](#heights-clearance-tool-change-and-park)).

## In the project

The project does not hold the definition itself. Its `post_processor`
block names a bundled definition and holds your settings for it:

```json
"post_processor": {
  "id": "grblhal",
  "definition_version": 4,
  "file_extension": "nc",
  "spindle_control": "automatic",
  "spindle_on_dwell_s": 3.0,
  "tool_change_mode": "separate_programs",
  "decimal_places": {
    "mm": 3,
    "inch": 4
  },
  "use_canned_cycles": false,
  "first_tool": "set_current",
  "tool_numbers": "in_cut_order",
  "max_tool_number": null
}
```

`id` and `definition_version` say which definition, and which version of
it. Every key is required. The other nine are the [settings](#settings)
you may change. The rest of the dialect (comment style, header and footer,
the spindle and tool-change commands) is not in the file, so it cannot be
changed by mistake: each bundled definition was checked against the
controller's own documentation or source code, and a project always uses
it as checked.

### Versions

When a bundled definition has to change in a way that changes the G-code,
DreamCarve adds a new version of it and keeps the old ones unchanged. A
project keeps the version it names, so a DreamCarve upgrade never changes
what an existing project exports. New projects get the latest version.

To move a project to the latest version of its post-processor, run
`export --post` with its own id:

```text
dreamcarve export coaster.dcv --post grblhal
```

It saves the project with the latest version and exports, and says which
version it came from:

```text
Updated coaster.dcv: post-processor grblhal v3 → v4, keeping your settings.
```

Your [settings](#settings) are kept, so an upgrade changes only
`definition_version`. To take every setting from the new version's defaults
instead, add `--reset-settings`
([Switching keeps your settings](#switching-keeps-your-settings)).

| Version | What changed |
| --- | --- |
| grblHAL v2, GRBL v2 | The first line is `( Project: coaster )` (GRBL: `; Project: coaster`) instead of `( coaster )` (`; coaster`). Some controllers act on a comment that starts with a keyword, such as `(MSG, …)` or `(ABORT, …)` on grblHAL, so the project name never starts one. Nothing else in the program changes. |
| grblHAL v3, GRBL v3 | The header has `G80` and then `G40` after `G94`, and so does the setup written again after every pause and tool change. They cancel a drilling cycle and cutter compensation left on by an earlier job or by commands you typed, so neither changes the program's moves. Nothing else in the program changes. See [Modes the header cancels](#modes-the-header-cancels). |
| LinuxCNC v2, Mach3 v2, UCCNC v2 | The header no longer has `G49` (`G90 G17 G40 G80 G94`; Mach3 `G90 G94 G17 G40 G80`). If a tool length offset was active when you set Z zero, version 1's `G49` cancelled it and moved every Z by its length, which could cut deeper than the drawing. Nothing else in the program changes. Upgrade a version 1 project with `export --post <id>`. |
| Mach3 v3, UCCNC v3 | The header has a `G50` line and a `G69` line after the modal line, and so does the setup written again after every pause. `G50` sets every axis scale back to 1 and `G69` cancels a rotation, so a `G51` or `G68` left on by an earlier program or by commands you typed cannot scale, mirror or rotate the job. Nothing else in the program changes, except that Mach3's line numbers after them move on by 20. Upgrade a version 1 or 2 project with `export --post <id>`. See [Controllers compared](#controllers-compared). |
| grblHAL v4 | The header has a `G50` line after `G40`, and so does the setup written again after every pause and tool change. `G50` sets the axis scale back to 1, so a `G51` left on by commands you typed cannot scale or mirror the job. grblHAL has a fault that stops `G50` from clearing a scale that leaves X alone, such as `G51 Z-1`, so still soft-reset after any `G51`. Nothing else in the program changes. Upgrade a version 1, 2 or 3 project with `export --post grblhal`. See [Scaling on grblHAL](#scaling-on-grblhal). |

A file that names a post-processor or a version this DreamCarve does not
have is refused when it is loaded, with the line and column of the value
and the ones that are available.

### Files from before version 7

Older project files held a full copy of the definition. DreamCarve upgrades
such a file when it opens it: your five settings keep their values, and the
copy is replaced by a reference to version 1 of the bundled definition with
the same `id`, but only if the rest of the copy is exactly that definition.

If it is not, because the copy was edited or was made by an older
DreamCarve whose definition has since changed, the file is not loaded.
Using the bundled definition would change the program without telling
you. The message names each field that differs, with both values, and
ends with the block to paste in its place, your settings filled in:

```text
error: cannot load coaster.dcv: migration from version 6 to 7 failed: the post-processor in this file differs from the bundled `grblhal` definition, version 1. […] It differs in:
  post_processor.motion.rapid_command: this file has "G1", grblhal version 1 has "G0"
To use the bundled definition, change "version": 6 to "version": 7 and replace the whole post_processor block with this one, which keeps your settings:
"post_processor": {
  "id": "grblhal",
  …
}
```

Check that the differences are ones you can do without, then make both
changes in the file. A post-processor that was never bundled is refused
the same way, and the message offers the bundled one closest to it.

## Choosing one

- `dreamcarve init part.svg --post grbl` creates a project with GRBL.
  grblHAL is the default.
- `dreamcarve export part.dcv --post grbl` switches an existing project to
  the latest version of GRBL, saves the project with it, and exports. Your
  settings, such as a longer spindle dwell, are kept where GRBL can use
  them ([Switching keeps your settings](#switching-keeps-your-settings)).
  The project is checked against the new post-processor, so the result
  can differ from what `check` reported. For example, a tool with no
  `rpm` passes with manual spindle control but fails after
  `--post grblhal --reset-settings`, which turns automatic spindle control
  back on, so the program sets the speed itself. If export fails, nothing
  is written and the project keeps its old post-processor.

An unknown id is a usage error (exit code 2) that lists the known ones.

### Switching keeps your settings

`export --post` decides each of the nine [settings](#settings) by one rule:

- A setting still at the old post-processor's default takes the new one's
  default. grblHAL's `file_extension` `nc` becomes `ngc` when you switch to
  LinuxCNC.
- A setting you changed is kept: a `spindle_on_dwell_s` of 6, an extension
  of `gcode`, manual spindle control.
- Unless the new post-processor cannot use it. Then it takes the new
  default, and `export` says so, with both values and why. Three settings
  can be reset this way: `tool_change_mode: "m6"` and `first_tool:
  "tool_change"` on a post-processor without `M6` (every one but
  grblHAL), and `use_canned_cycles: true` on one without
  [canned cycles](#canned-cycles) (all but LinuxCNC and Mach3):

```text
Updated coaster.dcv: post-processor grblhal v2 → grbl v2, keeping your settings.
  Reset tool_change_mode "m6" → "separate_programs": post-processor grbl has no M6 tool change.
```

Your [configured](configuration.md) `tool_change_mode` applies only when
the mode is reset; a mode the switch keeps stays as it is.

`--reset-settings` (only with `--post`) takes every setting from the new
post-processor's defaults, with your configured `tool_change_mode` on
top, as `init` writes them:

```text
dreamcarve export coaster.dcv --post grblhal --reset-settings
```

## What a program contains

For the coaster, with grblHAL:

| Part | Lines | Why |
| --- | --- | --- |
| Header | `( Project: coaster )`, `( Generated by DreamCarve on … )`, `G90`, `G17`, `G94`, `G80`, `G40`, `G50`, `G21`, `G54` | Absolute coordinates, XY plane, feed per minute, no drilling cycle, no cutter compensation, no scaling, units, work coordinate system. A controller left in another state is corrected before any move. |
| Operation header | `( Operation 1: Profile )`, `( Tool 1: Set me )` | Comments for you. |
| First move | `G0 Z5.000` | Rise to safe Z, measured from the work zero you set with the bit before starting. |
| Spindle start | `M3 S18000`, `G4 P3.000` | Start the spindle clockwise at the tool's RPM, then wait 3 seconds for it to reach speed. |
| Motion | `G0`, `G1`, `G2`, `G3` | The toolpath. Rapids (`G0`) only at or above safe Z. |
| Footer | `M5`, `M30` | Stop the spindle; end the program. |

The program does not stop for its first bit. Fit it, then set work zero
(X, Y and Z) with it, before you start the program, as with any other CAM
program. `export` names the bit:

```text
Before you start: fit T1 Set me and set work zero with it.
This program does not change the tool length offset (G43.1). If your sender sets one, set it before you set Z zero.
If you used G51 on this controller, soft-reset it and check that $G shows G50 before you start: grblHAL's G50 does not clear a scale that leaves X at 1, such as G51 Z-1.
```

The last line is for grblHAL only; see
[Scaling on grblHAL](#scaling-on-grblhal).

### Modes the header cancels

A controller keeps some modes from one job to the next, or from commands
you type between jobs. The grblHAL and GRBL headers (from version 3)
cancel two that would change what the program does (grblHAL's version 4
also cancels scaling; see [Scaling on grblHAL](#scaling-on-grblhal)):

- **`G80`** cancels a drilling cycle (`G81`, `G83`, …). grblHAL has them,
  and one left on would drill at every point of the program.
- **`G40`** cancels cutter radius compensation, which grblHAL can be built
  with and which would move every cut sideways.

GRBL has neither mode and accepts both codes without doing anything, so
a GRBL program also runs safely on grblHAL. Both come again after every
pause and tool change, and the first move after them writes its `G0` or
`G1`, which both controllers require after `G80`.

**The tool length offset is left alone.** Some senders and grblHAL's own
tool-change modes measure each bit with a tool setter and store the
difference as a tool length offset (`G43.1`). grblHAL and GRBL subtract
that offset when you set Z zero, so it becomes part of your zero. A
program that cancelled it with `G49` would then move every Z by the
offset, down into the stock if it was positive. So grblHAL and GRBL
programs never write `G49`, and `export` prints the note above: if your
sender sets an offset, let it do so before you set Z zero, not after. If
you set Z zero by touching each bit to the stock, as the quick starts do,
there is no offset and nothing to do. LinuxCNC, Mach3 and UCCNC programs
leave the offset alone too, from version 2 of each (see
[Controllers compared](#controllers-compared)).

### Scaling on grblHAL

grblHAL can scale every coordinate with `G51`. `G51 X2` doubles the part
in X, and a negative factor mirrors an axis. The scale stays on until
something cancels it, and the end of a program does not. A `G51 Z-1`
typed in your sender's MDI box would mirror every Z of the next program,
so a retract would become a plunge into the stock. So the grblHAL header
(version 4) writes `G50` after `G40`, and writes it again after every
pause and tool change. `G50` sets the scale back to 1. It does not move
the machine or change any offset. It also cancels a scale you set on
purpose: a DreamCarve program cuts the project at its own size, so change
the size in the project. GRBL has no scaling, so its header has no `G50`.

**`G50` does not clear every scale on grblHAL.** grblHAL has a fault in
its source: `G50` clears a scale only if the X factor was not 1. It
clears `G51 X2` and `G51 X2 Y2 Z2`, but not `G51 Z-1` or `G51 Y-1`, so
those stay on. A soft reset clears every scale. If you or a macro used
`G51`:

1. Soft-reset the controller (Ctrl-X, or your sender's reset button).
2. Send `$G`. The modal list must end with `G50`. If it shows `G51:`
   and axis letters, a scale is still on.

`export` reminds you of this once for every grblHAL export whose header
writes `G50` (version 4 and later), after the tool length offset note.
The reminder is printed, not written into the program, so the program's
bytes are the same.

While a scale is on, grblHAL's status report also has `Sc:` and the
scaled axes. A `G28` or `G30` also clears the scale, but they move the
machine.

## Projects with more than one tool

When the enabled operations use more than one tool, `export` writes one
complete program for each **tool run**: a run of consecutive operations
with the same tool, in operation order. Operations are never regrouped by
tool, because that would change the order of the cuts, for example a through-cut
before the detail work. T1, T2, T1 is three programs.

The programs are named `<stem>-<k>-T<n>.<ext>`: `<k>` is the run's place
(1, 2, …) and `<n>` the tool's number: its `number` in the project file
when set, otherwise its place in the project's tool list (the first tool
is 1; see [Tools](project-file.md#tools)). `<stem>` is the project file's name,
or the name given with `-o`: `-o out/job.nc` writes `out/job-1-T1.nc`,
`out/job-2-T2.nc`, … A project with one tool writes one program, named as
before (`coaster.nc`).

**Programs by board.** A project with an enabled
[Inlay](inlay.md#programs) cuts on two boards, the stock (the female
board) and the Inlay's male board, so its programs are split by board
first, the stock's before the male board's, and each is named after its
board: `<stem>-female-<k>-T<n>.<ext>` and `<stem>-male-<k>-T<n>.<ext>`,
`<k>` counting from 1 on each board. The board stays in the name even
when a board has one program, and even with `"m6"`, which writes one
program per board. `export` lists them under a heading for each board,
and each board's first program says to set work zero again. `--board
female` or `--board male` writes one board's programs only.

<a id="programs-by-side"></a>
**Programs by side.** A project whose stock is cut from two sides
([Two sides](project-file.md#two-sides)) is cut in two setups: the top
side, then the stock turned over and the bottom side. Every top-side
operation is cut before any bottom-side one, whatever their order in
the list. No program holds moves of both sides, even when one tool
cuts both. The programs are named after their side,
`<stem>-top-<k>-T<n>.<ext>` and `<stem>-bottom-<k>-T<n>.<ext>`, `<k>`
counting from 1 on each side, and the side stays in the name when a
side has one program. With an Inlay too they are `-top-female-`,
`-bottom-female-` and `-male-`: a male board is never turned over.

Each program says its side in two comment lines after its header's own:

```gcode
; Side 2 of 2: bottom
; Stock turned over left to right
```

A bottom-side program is written for the stock as it lies once turned
over. Its depths are measured down from the face that is then up, and
its X and Y are the mirror image, about the flip line, of where the
shapes are drawn, measured from the same work zero: the same point of
the table. So X and Y zero are set once, with the first top-side
program, and must not be touched again; with zero at the stock's
centre the flip leaves it where it was, and with zero at a corner the
stock must go back in exactly the same place. Z zero is set again with
the bottom side's first tool. `export` lists the programs in the order
to run them and says where the stock is turned:

```text
Top side, the stock as set up, 100.000 mm × 60.000 mm × 18.000 mm:
  1. plaque-top-1-T1.nc  Before you start: fit T1 1/4 end mill and set work zero (X, Y and Z) with it.
Turn the stock over, left to right, and put it back in the same place. Keep X and Y zero; set Z zero again.
Bottom side, the stock turned over left to right, 100.000 mm × 60.000 mm × 18.000 mm:
  1. plaque-bottom-1-T1.nc  Before you start: fit T1 1/4 end mill and set Z zero with it. Keep X and Y zero.
```

`--side top` or `--side bottom` writes one side's programs only. Both
sides are still generated and checked, so one side is never written
from a project whose other side has an error. A cut direction keeps
its meaning on either side: a climb cut is a climb cut. A raster's
angle is measured from the machine's X on the side it is cut from, so
the same angle lies mirrored in the wood on the other side. An
operation that cuts nothing is left out a side at a time, and a side
on which nothing is cut has no program.

Each program is complete on its own, exactly as a one-tool project exports:
header, rise to safe Z, spindle start (or the pause to switch the router
on), cuts, end. It has no `M6` and no `M61`, passes the safety check on its
own, and `export` prints its extents. If any program fails, no file is
written. `export` lists the programs in the order to run them, with what to
do before each:

```text
Wrote 2 programs; run them in this order:
  1. coaster-1-T1.nc  Before you start: fit T1 Set me and set work zero (X, Y and Z) with it.
  2. coaster-2-T2.nc  Before you start: fit T2 3mm finisher and set Z zero with it. Keep X and Y zero.
```

Then, for each program, its extents and its
[estimated run time](configuration.md#estimated-run-time), and last the
total for all of them:

```text
coaster-2-T2.nc (72 lines):
  Extents (machine coordinates, mm, tool centre): X 8.412..102.418, Y 8.412..101.587, Z -12.000..5.000
    The cutter's edge reaches X 6.824..104.006, Y 6.824..103.175; keep clamps outside that.
  Estimated time: 56 s (cutting 53 s, dwells 3 s); 21 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
Estimated total time: 1 min 43 s (cutting 1 min 37 s, dwells 6 s); 42 mm of rapids not included: set [estimate] rapid_mm_min in config.toml. Excludes acceleration.
```

Each time is rounded to the second on its own, so the programs' times may
add up to a second more or less than the total. The time between programs,
for changing the bit, is not included.

Between programs, fit the next bit and set Z zero with it. A new bit has a
new length, so set Z zero even if it is a bit you zeroed with before. Leave
X and Y zero as they are. Each program starts by rising to safe Z,
measured from the Z zero you just set.

**Why one program per tool.** In one program, the tool change is an `M6`,
and whether `M6` stops the machine depends on your sender, not on the
controller. Several senders by default do not stop there (see
[Senders](#senders) below). gSender, for example, comments the `M6` line
out and keeps streaming, so the program switches the spindle off and on
and cuts the second tool's paths with the first bit still fitted. Separate
programs stop at every bit change with every sender and every controller,
including GRBL.

The choice is a machine setting, `tool_change_mode` in `post_processor`:

| Value | Export of more than one tool |
| --- | --- |
| `"separate_programs"` | One program per tool run. The default, on every controller. |
| `"m6"` | One program that stops with `T<n> M6` at each tool change. grblHAL only; see the next section. On every other post-processor it is an error. |

`--post <id>` resets the settings to the definition's defaults, with your
own default on top (next paragraph). With no config file that is
`"separate_programs"`.

**Your default.** If every project you make should use `"m6"`, set it once
in the [user config file](configuration.md):

```toml
[export]
tool_change_mode = "m6"
```

`init` and `export --post` then write `"m6"` into every new
`post_processor` block. On a post-processor without `M6` (every one but
grblHAL) that cannot apply, and both commands stop with an error naming the config file rather
than write a project that `check` would reject. Nothing else reads the
config: a project exports the same wherever it is opened.

**For one export.** Two `export` flags override the project's mode without
changing the project file:

| Flag | Export of more than one tool |
| --- | --- |
| `--programs-per-tool` | One program per tool run, whatever the project says. |
| `--one-program` | One program with `T<n> M6` tool changes, whatever the project says (one per board with an Inlay). On a post-processor without `M6` (every one but grblHAL) it is an error, and nothing is written. |

They contradict each other, so giving both is a usage error. The flags are
not saved: to change the project, edit `tool_change_mode`.

## One program with M6

On grblHAL you can export a multi-tool project as one program with `M6`
tool changes, if your sender stops there (see [Senders](#senders)). In
the app, set **Programs** on the Export step to **One program for all
tools**. In the project file it is, in `post_processor`:

```json
"tool_change_mode": "m6",
```

GRBL has no `M6`, so `"m6"` with the GRBL definition is an error: `check`
reports it at the field, and export writes nothing. The same holds for
LinuxCNC, Mach3, UCCNC and generic, for the reasons in [Controllers
compared](#controllers-compared).

`export` then writes one program and adds:

```text
This program changes tools with M6, so your sender must stop at M6; see "One program with M6" in the post-processors chapter.
```

Every tool change in the program works the same way, in both spindle
modes:

1. The program rises to safe Z, so the bit is clear of the work, and stops
   the spindle (or, with manual control, pauses for you to switch the
   router off).
2. It stops with `T<n> M6` and the message `Fit T<n> <name>. Set Z zero,
   then resume.` grblHAL waits in its tool-change state, where you can jog.
   Fit the bit, jog it down and set Z zero with it, then resume with cycle
   start. A new bit has a new length, so set Z zero even if it is a bit you
   zeroed with before. Leave X and Y zero as they are. `<n>` is the tool's
   number, chosen as in the file names above. The tool's number and
   name are DreamCarve's; the line replaces the definition's own `M6` line.
   A long tool name is shortened so the message stays within 96
   characters; the instruction is never cut.
3. After you resume, it sets the controller's state again: the header's
   `G90`, `G17`, `G94`, `G80` and `G40`, the units, and the work coordinate system. You may
   have changed any of them while setting Z zero, for example `G91` to jog.
   This happens after every pause and tool change that the program moves
   again after.
4. It rises to safe Z again before the spindle starts, so the height is
   measured from the Z zero you just set. The next move writes its `G0` or
   `G1` and feed again, in case you probed or moved the machine by hand to
   set Z zero.

grblHAL waits at the operation's safe Z, often too low to swap a bit. Jog Z
up first.

### The first tool

grblHAL skips an `M6` for the tool it believes is already in the spindle,
and it remembers that number from the previous job, even across a reset.
If the previous job ended on T2, this job's change to T2 would be skipped,
and the program would cut with the wrong bit and the wrong Z zero. So
before the first tool change, a program that changes tools tells grblHAL
which bit it starts with. **First tool** (`first_tool`) says how:

- **Set it silently (M61)**, `"set_current"`, the default. After the
  setup the program writes `M61 Q<n>`, which sets grblHAL's tool number
  without stopping or moving. Fit the first bit and set work zero before
  you start, as always.
- **Stop for it, as for later bits (M6)**, `"tool_change"`. The program has
  no `M61`. Its first operation starts with the same tool change as every
  later one (steps 1 to 4 above, with nothing to switch off): it rises to
  safe Z (or the clearance height, and the tool-change machine Z when set)
  and stops with `T1 M6 (MSG, Fit T1 <name>. Set Z zero, then resume.)`.
  Fit the first bit and set work zero before you start anyway: grblHAL
  skips this stop when T1 is already its current tool. When it does stop,
  or your sender does, the bit is already in and zeroed, so check it and
  resume. Either way grblHAL's current tool is then T1, and every later
  change stops. It costs at most one stop at the start.

Choose **Stop for it** for gSender, which lists an `M61` line as an
invalid line when *Warn if bad file* is on (see [Senders](#senders)).
Both work on grblHAL itself. A bare `T1` at the start would not do: it only
selects a tool, and grblHAL would still skip a later `T1 M6`. The setting
changes only a program that changes tools: a one-tool program and the
programs of **One program per tool** have neither line.

```text
G0 Z5.000
T1 M6 (MSG, Fit T1 1/4 end mill. Set Z zero, then resume.)
G90
G17
G94
G80
G40
G50
G21
G54
G0 Z5.000
M3 S18000
G4 P3.000
```

### Tool numbers

A program that changes tools writes a `T` word for each tool: `M61 Q<n>`
or the first tool's change, and `T<n> M6` at every later change. grblHAL
built with a tool table refuses a `T` word that is not an entry of its
table, and stops the program there with *error:38 (Tool number greater
than max supported value or undefined tool selected.)*. A table has at
most 32 entries; a grblHAL built without one takes any number. A tool
from your library numbered 55 is then refused at the machine, in the
middle of the job.

**Tool numbers** (`tool_numbers`) says which numbers the program writes:

- **In cut order** (`"in_cut_order"`), what a new project starts with:
  T1 for the tool the program starts with, T2 for the next new one, and so
  on. A tool used again keeps its number. Your controller's tool table
  only needs as many entries as the job has tools. The program still names
  each tool's own number, so you know which bit to fit:

  ```text
  ( Tool 2: 1/4 end mill, numbered 55 )
  T2 M6 (MSG, Fit T2 1/4 end mill, numbered 55. Set Z zero, then resume.)
  ```

  The export summary, the setup sheet and Program Details say the same.
- **As numbered** (`"as_numbered"`): each tool's own `number`, or its
  place in the project's tool list when it has none. For a tool rack, or
  a tool table that holds those numbers. Two tools with one number are an
  error. A project made before this setting existed uses this, so its
  programs do not change.

**Highest tool number** (`max_tool_number`) is the highest `T` number
your controller's table holds. With it set, export stops a program that
needs a higher one and names the tool, instead of the controller refusing
the line: *tool `t3` would be T55 in the program, above
post_processor.max_tool_number 8*. Empty (`null`) is no limit.

Only a program that changes tools writes a `T` word. A one-tool program
and the programs of **One program per tool** name each bit by its own
number (in the file name, `plaque-1-T2.nc`, and in the comments) under
either setting.

**GRBL cannot change tools within a program.** It has no `M6`, and at an
`M0` pause it is in feed hold, where it refuses to jog, so you could not
set Z zero for the new bit. That is why `"m6"` is refused with GRBL; the
default, one program per tool run, works on it.

### grblHAL settings for tool changes

The tool change depends on these controller settings. Check them once
before running a program with `M6`:

- **`$341` (tool change mode) must not be 4 ("Ignore M6").** With 4,
  grblHAL skips the stop and cuts with the old bit and the old Z zero.
  Mode 0 ("Normal", the default) is the one DreamCarve expects: grblHAL
  stops without moving and lets you jog to set Z zero. Modes 1 to 3 also
  stop, but grblHAL then moves the machine itself (Z up, and with 2 and 3 to
  a tool setter at `G59.3`) and requires homing first. Use them only if you
  have set them up on purpose.
- **Your controller's input stream must support tool changes.** `M6` needs
  a driver that can suspend reading the program while it waits. Without
  that, grblHAL stops the program at the `M6` line with `error:20`
  (unsupported command). This happens on the machine, not at export.
- **The tool number.** grblHAL skips `T<n> M6` when `<n>` is already the
  current tool. The `M61` line at the start, or the first tool's own
  `T<n> M6`, prevents that ([The first tool](#the-first-tool)).

### Senders

Most senders read `M6` themselves before the controller sees it, and their
defaults differ. Before you use `"m6"`, set your sender so that it stops at
`M6`:

| Sender | What it does with `M6` by default | For one program with `M6` |
| --- | --- | --- |
| gSender | Ignores it, by default: comments the line out as `(M6)` and keeps streaming, with no pause, so every tool's paths are cut with the first bit. Pause, the re-zero and tool-sensor wizards and Code are opt-in. | Set Tool Changing to Pause, or to one of its wizards. Never Ignore. Set **First tool** to **Stop for it** to avoid its `M61` warning. |
| CNCjs | Replaces `M6` with `(M6)`, but holds the stream with a message. `M6` never reaches the controller. | Any tool-change policy except "send M6" holds. |
| Universal Gcode Sender | Removes `M6`, sends `G0 Z<max Z of the file>` and `M5`, then shows a change-tool dialog. | The default works. |
| ioSender | Passes `M6` to grblHAL, which handles it as `$341` says. | Keep `$341` other than 4 (see above). |
| Candle | Sends `M6` to the controller. Whether the sender also pauses is a setting whose default is unclear. | Enable "Pause sender on M6". |
| OpenBuilds CONTROL | Splits the file at `M6` lines into per-tool sections. | Use its per-tool run menu. |

**gSender warns about the `M61` line when it loads the file.** With *Warn
if bad file* on, it shows *Invalid Lines Detected … Your job may not run
correctly* and lists `M61 Q1`. That is gSender's own check of the file,
not the controller's: its file check knows no `Q` word, so it lists any
line with one. grblHAL accepts the line, and typing `M61 Q1` in gSender's
console answers `ok` (seen on 2026-11-20). Close the warning and run the
program, or set **First tool** to **Stop for it**, whose program has no
`M61`.

**gSender only stops at `M6` when you tell it to.** Its Tool Changing
option is *Ignore* until you change it, and then it neither pauses nor
sends the `M6`: the job runs on with the first bit, through every tool
change. **First tool** does not change that: with *Ignore*, the first
tool's stop is skipped too. Set Tool Changing to *Pause* (gSender holds
the job and shows the line's message), or to a re-zero wizard, the
fixed tool sensor or *Code*. gSender removes comments before it sends a
line, so the `(MSG, …)` reaches you in gSender's own notice, not from
grblHAL. Its *passthrough* switch also sends the `M6` to grblHAL; with
both on, each tool change stops twice.

This behaviour was read from each sender's source code on 2026-10-19, for
interoperability only:

- gSender (`Sienci-Labs/gsender`):
  `src/server/controllers/Grblhal/GrblHalController.js`, "ignore is default
  and comments line out with no other action". Checked again on
  2026-11-29 at commit `e73082af` (lines 639 to 678; the defaults in
  `src/app/src/store/defaultState/index.ts`, lines 77 and 87; the file
  check in `src/app/src/lib/GCodeParser.ts`, lines 32 to 50).
- CNCjs (`cncjs/cncjs`): `src/server/controllers/Grbl/GrblController.js`,
  about lines 301 to 335; the `tool.toolChangePolicy` default is
  `TOOL_CHANGE_POLICY_IGNORE_M6_COMMANDS`.
- Universal Gcode Sender (`winder/Universal-G-Code-Sender`):
  `ugs-core/.../utils/Settings.java` line 85 (`handleToolChanges = true`);
  `services/interceptor/ToolChangeInterceptor.java`.
- ioSender (`terjeio/ioSender`): `CNC Controls/AppConfig.cs` line 245;
  `JobControl.xaml.cs`, about line 665.
- Candle (`Denvi/Candle`): `src/candle/frmmain.cpp`, about line 2546;
  `help/en/settings/index.md` line 33 (the UI and the help disagree on the
  default).
- OpenBuilds CONTROL (`OpenBuilds/OpenBuilds-CONTROL`): `app/js/toolchange.js`.

Senders change; check yours on a test file before you rely on it. With the
default, one program per tool run, none of this matters.

## Heights: clearance, tool change and park

By default a program has one height above the work, each operation's
`safe_z_mm`: it crosses between parts and between operations at it, stops
for a tool change at it, and ends 5 mm or so above the last cut. Three
settings in the project's [`heights`](project-file.md#heights) change that.
Each is `null` (unset) until you set it, and with all three unset the
program is exactly what it was before they existed.

| Setting | What it does | Like |
| --- | --- | --- |
| `clearance_mm` | Above the stock top. Moves between parts, between operations, before a tool change and at the end rise to it. Moves between the passes of one part stay at that operation's `safe_z_mm`. It must be at least every enabled operation's `safe_z_mm`. | VCarve's Clearance gap (Z1); Fusion's clearance height, with `safe_z_mm` as its retract height. |
| `tool_change_machine_z_mm` | A height in machine coordinates. Before every tool-change stop and at the end of every program, the bit lifts to it with `G53 G0 Z…`. grblHAL, GRBL and LinuxCNC only. | Fusion's tool-change retract to the machine's home Z. |
| `park` | `{ "x_mm": …, "y_mm": … }`, in project coordinates (from the stock's front left corner, like the shapes). At the end the bit rises to the clearance height, moves there, then lifts to the machine Z if set. | VCarve's Home position, without its Z. |

```json
"heights": {
  "clearance_mm": 20.0,
  "tool_change_machine_z_mm": -5.0,
  "park": { "x_mm": 0.0, "y_mm": 0.0 }
}
```

With these on grblHAL and one program with `M6`, the tool change of the
plaque reads (its tools numbered [in cut order](#tool-numbers): its 1/4
end mill, numbered 1, is the second it uses):

```text
G0 Z15.000
Z20.000
G53 G0 Z-5.000
M5
( Operation 3: Panel )
( Tool 2: 1/4 end mill, numbered 1 )
T2 M6 (MSG, Fit T2 1/4 end mill, numbered 1. Set Z zero, then resume.)
```

and its end:

```text
Z20.000
X0.000 Y0.000
G53 G0 Z-5.000
M5
M30
```

The move to the park point comes before the machine-coordinate lift, at a
height the safety check can follow. After the lift the program does not
know where the bit is in work coordinates, so after the tool change it
rises to the clearance height, from the new Z zero, before it moves across
the work. With one program per tool run, every program ends with the park
and the lift, so the lift is where you change bits on GRBL too.

**Home the machine first, with soft limits on.** A machine coordinate
means something only on a machine that has been homed since it was
switched on. DreamCarve cannot check that, so when a program has a lift
`export` says:

```text
Before you start: home the machine; this program moves to machine Z -5.000 mm (G53). Z must home upward, or soft limits must be on ($20=1).
```

and the program's header says it too (on GRBL v3, after `;`):

```text
( Lifts to machine Z with G53: home the machine before running. Needs Z to home upward, or soft limits on with $20=1 )
```

Turn soft limits on (`$20=1`): then a machine Z outside the travel stops
the controller with an alarm before it moves, instead of driving the bit
into a limit. A machine that homes Z downward, to the bottom of its travel
(possible on GRBL built with `HOMING_FORCE_SET_ORIGIN`, or grblHAL with
"force set origin"), has no machine Z below 0 inside its travel, so the
setting cannot be used there.

LinuxCNC needs no setting for either. It refuses to run a program until
the machine is homed, unless your configuration sets `[TRAJ]
NO_FORCE_HOMING = 1`; leave it unset. Its note and header say that
instead of `$20=1`:

```text
Before you start: home the machine; this program moves to machine Z -5.000 mm (G53). LinuxCNC applies soft limits only once homed: leave [TRAJ] NO_FORCE_HOMING unset.
( Lifts to machine Z with G53: home the machine before running. Soft limits apply only once homed: leave NO_FORCE_HOMING unset )
```

Once homed, its soft limits (`[AXIS_Z] MIN_LIMIT`, `MAX_LIMIT`) always
apply, and a lift outside them stops the program with "Linear move on
line … would exceed Z's … limit". The program stops before the lift, but
not before the machine moves. LinuxCNC reads the program ahead of the
machine and refuses the lift as soon as it reads ahead to it, so the run
stops wherever the machine has got to by then: possibly part-way through
the job, with the bit in the stock. In LinuxCNC 2.9.4's simulator, a
program whose lift was on line 530 stopped on line 119, mid-cut. That
can happen on any line, even close to the start. This is why the machine
Z must come from the machine itself, as the next paragraphs say.

AXIS, LinuxCNC's usual screen, can catch it before anything moves: when
you press Run, a program that goes outside the soft limits opens a
"Program exceeds machine limits" warning, such as "Program exceeds
machine maximum on axis Z". Choose Cancel and fix the machine Z, not Run
Anyway. AXIS checks against the work offsets it had when it loaded the
file, so if you touched off since, choose Re-Check, which reloads it.

**Choosing the machine Z.** grblHAL and GRBL home Z to the top of its
travel and call that just below machine Z 0: `−pulloff` (`$27`), or 0
without hard limits. So `tool_change_machine_z_mm` must be below 0, which
`check` enforces, and should be at least the pull-off below it: with soft
limits on, a target above the homed position is an alarm. Pick a height
above your clearance height on every job, so the lift only ever goes up:
the program writes it at the clearance height, and a machine Z lower than
that would move the bit down, straight down at the spot it is over.
`check` also refuses a machine Z so close to 0 that the program would
write it as 0 (under 0.0005 mm in a millimetre program, 0.00127 mm in an
inch one).

On LinuxCNC, machine Z after homing is your configuration's `[JOINT_n]
HOME` (usually 0), and the Z travel is its `MIN_LIMIT` to `MAX_LIMIT`.
Stepconf and PnCconf set Z up from −100 to 0 mm (−4 to 0 in) with home
at 0, the top, so the rule is the same as on grblHAL: below 0, and above
your clearance height. Not every configuration puts 0 at the top, so take
the value from the machine itself: home it, jog Z to the height you want,
and read Z with the display in machine coordinates (in AXIS, View >
Show Machine Position). A configuration whose Z travel is all above 0
cannot use the setting, since `check` accepts only values below 0.

With manual spindle control, the program stops for you to switch the
router off right after the lift. You may jog there, so before the tool
change it lifts to the machine Z again.

**Only where `G53` is documented.** The lift is written only for a
post-processor whose definition documents `G53`
(`work_coordinates.machine_command`): grblHAL, GRBL and LinuxCNC, every
version, checked against their source (definitions README,
"Machine-coordinate moves"). On LinuxCNC, which has no `M6` here, every
program of a run per tool ends with the lift, before `M5` and `M2`:

```text
Z20.000
X0.000 Y0.000
G53 G0 Z-5.000
M5
M2
```

On Mach3, UCCNC and generic, `check` and `export` refuse
`tool_change_machine_z_mm` (`machine_z_needs_g53`): their manuals do not
say what `G53` does with a tool length offset (and on UCCNC with `G51`
scaling), and machine Z after homing is a setting with no convention to
check against. Generic is for controllers nobody has checked, so it never
will. The clearance height and the park point work on every
post-processor.

**Canned cycles.** A Drill whose holes are separate parts crosses between
them at the clearance height. With canned cycles on, it rapids over the
first hole at the clearance height before `G98`, so every cycle returns to
the clearance height ([Drill: canned cycles](drill.md#canned-cycles)). A
Drill that crosses between some holes at the clearance height and between
others at safe Z (separate parts and a part with several holes) is written
as one `G98` series per part, each from safe Z and ended by `G80`, with the
rise to the clearance height between them: `G98` returns every hole of a
series to one height.

## grblHAL and GRBL compared

The motion is identical. Only these differ:

| | grblHAL | GRBL 1.1 |
| --- | --- | --- |
| Comments | `( text )` | `; text` |
| Messages | Shows `(MSG, text)` comments to the sender as `[MSG:text]` | Has no messages: comments are removed before the line is run |
| More than one tool | One program per tool run; with `"m6"`, one program with `T<n> M6`, after `M61 Q<n>` at the start, or, with `first_tool: "tool_change"`, a `T<n> M6` for the first tool too | One program per tool run; `"m6"` is an error |

## Controllers compared

Each definition was checked line by line against the controller's own
documentation or source, and where a document says nothing or leaves it
to a setting, DreamCarve takes the safe choice: plain moves rather than a
canned cycle, and no `M6`. The sources, line by line, are in
`crates/dc-project/src/definitions/README.md`.

| | LinuxCNC | Mach3 | UCCNC | Generic |
| --- | --- | --- | --- | --- |
| Checked against | LinuxCNC 2.9 G-code and M-code references, and its source; programs run through LinuxCNC 2.9.10's own interpreter | *Using Mach3Mill* 1.84 and the Mach3 configuration guide | UCCNC user's manual 1.0047 | NIST RS274/NGC version 3 (NISTIR 6556); programs run through LinuxCNC 2.9.10's interpreter |
| Extension | `.ngc` | `.tap` | `.txt` | `.nc` |
| Header | `G90 G17 G40 G80 G94`, `G91.1`, units, `G54` | `%`, then `G90 G94 G17 G40 G80`, `G50`, `G69`, `G91.1`, units, `G54` | `G90 G17 G40 G80 G94`, `G50`, `G69`, `G54`; no units word | `G90`, `G17`, `G94`, units, `G54` |
| Line numbers | No | Every line, `N10` up in tens | No | No |
| Spin-up wait | `G4 P3.000` (seconds) | `G4 P3.000` (seconds) | `G4 P3000` (milliseconds) | `G4 P3` (seconds) |
| Numbers | `10.500` | `10.500` | `10.500` | `10.5` |
| End | `M5`, `M2` | `M5`, `M30` | `M5`, `M30` | `M5`, `M30` |
| Canned cycles | `G81`, `G82` | `G81`, `G82` | None | None |
| More than one tool | One program per tool run; `"m6"` is an error | One program per tool run; `"m6"` is an error | One program per tool run; `"m6"` is an error | One program per tool run; `"m6"` is an error |

`G40` and `G80` cancel cutter compensation and canned cycles, in case an
earlier program left one on. The header does not touch the tool length
offset (no `G43` or `G49`). If one is active when you set Z zero, for
example after a tool-setter routine, the zero includes it, and cancelling
it would move every Z by its length, possibly into the spoilboard. So the
program leaves it as you set it. If your setup applies an offset, set it
before you set Z zero, and do not change it until the program ends. Version
1 of these three post-processors did write `G49`; see
[Versions](#versions).

On Mach3 and UCCNC, `G50` sets every axis's scale factor back to 1 and
`G69` cancels a coordinate rotation. Both controllers keep a scale set
with `G51` (or Mach3's Scale DRO) and a rotation set with `G68` until
something cancels them, and the end of a program does not. A `G51 Z-1`
left from an earlier job would mirror every Z, so a retract would become a
plunge. The program therefore cancels both before it moves, and again
after every pause. This also cancels a scale or rotation you set on
purpose: a DreamCarve program always cuts the project at its own size and
angle, so make a change of size or angle in the project. Version 2 and
earlier of these two post-processors do not cancel them; see
[Versions](#versions). LinuxCNC has no scaling or rotation codes (it
rotates only through the work offset, which is part of the zero you set),
and neither does the generic RS274/NGC post-processor, so neither header
writes them. grblHAL has `G51` scaling and no rotation, so its header
(version 4) writes `G50` and no `G69`; see
[Scaling on grblHAL](#scaling-on-grblhal).

`G91.1` makes arc
centres (`I`, `J`) relative to the arc's start, which is how DreamCarve
writes them. On Mach3 this is a setting you can change, so the header sets
it.

**Why no peck cycles.** A `G83` goes back into the hole to just above the
last depth, and a `G73` lifts a little between pecks. How far is not a
word in the program. LinuxCNC 2.9 fixes it at 0.254 mm, but LinuxCNC 2.10
makes it a setting with a different default. Mach3 and UCCNC make the
`G73` lift a setting, and Mach3's `G83` says only "backed off a bit".
DreamCarve checks the moves a cycle makes before it writes one, so where
the distance is unknown it writes the pecks as plain moves, with the
warning `canned_cycle_expanded`. UCCNC's manual describes its `G81` with
no rapid down to the retract height, unlike the others, so UCCNC gets no
canned cycles at all.

**Why no `M6`.** DreamCarve's one-program tool change stops at `M6` and
asks you to fit the bit and set Z zero. None of these controllers
documents a stop where you can do that:

- **LinuxCNC.** With a manual tool change set up, `M6` shows a dialog that
  waits for Continue, but LinuxCNC handles a new bit's length with a tool
  table and `G43`, which DreamCarve does not write. Without one set up,
  `M6` does not stop at all.
- **Mach3 and UCCNC.** What `M6` does is a setting: ignore it, stop and
  wait for cycle start, or run a macro. With "ignore", the program would
  cut with the old bit.
- **Generic.** A basic controller's `M6` is unknown.

Export each tool run as its own program, the default.

**Before your first cut**, check these on the controller:

- **Mach3.** In Config > Logic, "G04 Dwell param in ms" is unchecked, or
  the 3 s spin-up wait is 3 ms. The IJ mode may be either; the header
  sets it. Run the program in Mach3's simulation first: there is no
  offline Mach3 interpreter to test against.
- **UCCNC.** UCCNC has no `G20`/`G21`: it reads every number in the
  units of its profile. The program has no units word, and `export` warns
  `units_set_by_controller` with the program's units. Use a profile in
  those units. Leave "Measure dwell in seconds instead of msec" unticked,
  or the 3 s wait becomes 3000 s. UCCNC does not show `(MSG, ...)` text at
  a pause; `export` lists every pause and what to do there.
- **LinuxCNC.** If your configuration has a spindle-at-speed signal,
  LinuxCNC waits for it, and the 3 s wait comes on top. Programs end with
  `M2`.
- **Generic.** Check that your controller takes `G94`, `G54` and `G4 P`
  in seconds.

## Units

`display_units` in the project chooses the program's units: `"mm"` writes
`G21` and millimetres, `"inch"` writes `G20` and inches (feeds in inches per
minute). Choose it with `init --units inch`, or change it in the file. The
project's own values stay in millimetres.

UCCNC has no units words. Its programs carry none, and run in the units
of the UCCNC profile, so `export` warns `units_set_by_controller` with the
program's units.

## Settings

The whole `post_processor` block, in the order DreamCarve writes it:

| Field | Meaning |
| --- | --- |
| `id` | Which bundled post-processor: `"grblhal"`, `"grbl"`, `"linuxcnc"`, `"mach3"`, `"uccnc"` or `"generic"`. Change it with `export --post`, which also sets the version and resets the settings. |
| `definition_version` | Which version of it. See [Versions](#versions). |
| `file_extension` | The program's extension, without the dot. 1 to 8 letters or digits, and not `dcv`. Default `nc`; `ngc` on LinuxCNC, `tap` on Mach3, `txt` on UCCNC. |
| `spindle_control` | `"automatic"` (default) or `"manual"`. See below. |
| `spindle_on_dwell_s` | Seconds to wait after the spindle starts. Default 3. Raise it if your spindle or VFD takes longer to reach speed; 0 means no wait. |
| `tool_change_mode` | `"separate_programs"` (default) or `"m6"` (grblHAL only). See [Projects with more than one tool](#projects-with-more-than-one-tool). The [user config file](configuration.md) can change the default new projects get. |
| `decimal_places` | Digits after the point: `mm` at least 2, `inch` at least 3. Default 3 and 4. |
| `use_canned_cycles` | `false` (default) or `true`: whether a Drill operation is written as the controller's drilling cycles (`G81`, `G82`, `G83`, `G73`) where the post-processor has them. See [Canned cycles](#canned-cycles). LinuxCNC and Mach3 have `G81` and `G82`; on grblHAL, GRBL, UCCNC and generic `true` is an error. The holes are drilled the same either way. |
| `first_tool` | `"set_current"` (default) or `"tool_change"` (grblHAL only): how a program that changes tools (`tool_change_mode: "m6"`) starts with its first tool, with `M61 Q<n>` or with a `T<n> M6` stop like every later tool. See [The first tool](#the-first-tool). It changes no other program; on a post-processor without `M6`, `"tool_change"` is an error (`first_tool_needs_m6`). |
| `tool_numbers` | `"in_cut_order"` (default for a new project) or `"as_numbered"` (what an older project upgrades to): the `T` numbers a program that changes tools writes, T1, T2, … in the order it uses them, or each tool's own number. See [Tool numbers](#tool-numbers). It changes no other program. |
| `max_tool_number` | `null` (default, no limit) or a whole number of 1 or more: the highest `T` number your controller's tool table holds. A program that changes tools and would write a higher one fails to export. See [Tool numbers](#tool-numbers). |

Names that DreamCarve puts in comments (the project, tool and operation
names) are reduced to plain ASCII without `( ) ; ! ? ~ { } %`. GRBL and
grblHAL act on `!`, `?` and `~` immediately, even inside a comment, and `)`
would end a comment early. A letter with an accent, and the symbols a
workshop writes, are spelled in ASCII first, so they are not lost: "Café"
is written `Cafe`, "Ø6 mm" `O6 mm`, "½ in" `1/2 in`, "Straße" `Strasse`,
"—" `-` and "°" `deg`. DreamCarve's table covers the Latin letters of
Western, Central and Northern European languages; a character it does not
have, such as one in Chinese or Cyrillic, is left out, so a name of only
such characters is written empty. Only comments change: the motion is the
same. On LinuxCNC, Mach3, UCCNC and generic a name never
starts a comment (`( Project: coaster )`), because LinuxCNC acts on a
comment that starts with a word such as `MSG,` or `LOGOPEN,`.

## Canned cycles

A canned cycle drills a whole hole in one line: `G81` (drill), `G82`
(drill and dwell), `G83` (peck, retracting fully), `G73` (peck, breaking
the chip). DreamCarve writes them only when you ask, with
`"use_canned_cycles": true`, and only where the post-processor's
definition lists them in its `canned_cycles` block.

| Post-processor | Canned cycles |
| --- | --- |
| LinuxCNC, Mach3 | `G81` (simple) and `G82` (simple with a dwell). Peck Drills are plain moves, with `canned_cycle_expanded` ([why](#controllers-compared)). |
| grblHAL, GRBL, UCCNC, generic | None: a Drill is always plain `G0`/`G1` moves, and `true` is an error at `check`. |

What is written, and when DreamCarve writes plain moves instead, is in
[Drill: canned cycles](drill.md#canned-cycles). In short:

- `G98` once, so the bit returns to safe Z after every hole, one cycle
  line per hole with `X Y Z R` and `Q` or `P`, `F` on the first, and `G80`
  at the end. With a clearance height, the cycles start from it, or there
  is one such series per part when the Drill also has parts with several
  holes.
- `export` reads every cycle line back as the moves the controller makes,
  from the controller's documentation, and checks those moves with the
  same safety rules as plain moves, and against the Drill's own moves
  ([Safety](safety.md)). A `G83` re-enters the hole, and a `G73` lifts, by
  a distance each controller fixes itself, not by a word in the program;
  the definition states it (`canned_cycles.reentry_gap_mm`). A definition
  that does not state it never writes `G83` or `G73`.
- If the cycles would not drill exactly what the plain moves drill, the
  whole operation is written as plain moves with the warning
  `canned_cycle_expanded`. A program never mixes the two for one
  operation.

## Manual spindle control

Many hobby machines use a trim router that you switch on and off by hand
rather than a spindle the controller starts. For those, set:

```json
"spindle_control": "manual",
```

in `post_processor`. The program then sends no `M3`, `M5` or `S`
word and no spin-up wait. Instead it pauses before each bit's first cut,
and after its last:

- Before the first cut, it rises to safe Z and pauses to turn the router
  on:

  ```text
  G0 Z5.000
  M0 (MSG, Turn the router ON. Speed 18000 RPM. Resume to start cutting.)
  G90 … G54
  G0 Z5.000
  ```

  (`G90 … G54` stands for the five setup lines.) You may jog or set Z
  zero while it is paused, so the program rises to safe Z again before it
  moves across the work.

  Switch the router on, set its dial to the speed shown, wait until it is
  at speed, then resume with cycle start. Without an `rpm` on the tool
  the message leaves out the speed. With manual control `rpm` is optional;
  the feed and plunge rates are still required.
- After the tool's last cut, it rises to safe Z and pauses:

  ```text
  M0 (MSG, Turn the router OFF.)
  ```

  Switch the router off and resume. After the last tool the program then
  ends. With one program per tool run, the default, every program has its
  own pair of pauses. With `"m6"` (grblHAL only), before a second tool the
  program stops with `T2 M6` and `Fit T2 …`, as with automatic control,
  then rises to safe Z again and pauses with `Turn the router ON. …` for
  the next tool. So the router starts only after the bit has been lifted
  from the Z zero you set.

For the coaster, the program pauses twice: to turn the router on, and to
turn it off. `export` lists each pause with its line number:

```text
Before you start: fit T1 Set me and set work zero with it.
Pauses and tool changes; resume each with cycle start:
  line 11: Turn the router ON. Speed 18000 RPM. Resume to start cutting.
  line 57: Turn the router OFF.
```

### What the controller does with the pause

From the GRBL and grblHAL source code:

- **The pause is reliable on both.** `M0` waits until every earlier move has
  finished, then holds. The machine resumes only on cycle start (`~`, or
  your sender's Resume or Start button). While it holds, neither
  controller lets you jog, which is why a tool change is an `M6`, not an
  `M0`.
- **The message is not.** GRBL does not support messages: it removes
  comments before running a line, so it never shows the text. grblHAL sends
  a `(MSG, text)` comment to the sender as `[MSG:text]`.
- Whether your sender shows that message is not yet checked on real
  senders. Do not rely on it. Use the pause list `export` prints, or read
  the line your sender stopped on.

The router is switched by hand, so DreamCarve cannot check that it is
running. Never resume a "Turn the router ON" pause until it is running at
speed.

## Not yet checked on a real machine

The bundled definitions were checked against each controller's source or
documentation, not yet on a running machine. For LinuxCNC, Mach3, UCCNC
and generic, see the checks under [Controllers
compared](#controllers-compared). On GRBL and grblHAL, before your first
cut, check on your controller:

- Laser mode is off (`$32=0`). Laser mode is for lasers and changes how the
  controller treats spindle commands.
- The maximum spindle speed (`$30`) is at or above the RPM you set, or the
  spindle runs slower than asked.
- The spin-up wait is long enough for your spindle.
- Your sender shows comments and pauses the way you expect.

The sources are listed in the repository, in
`crates/dc-project/src/definitions/README.md`.

Before your first real cut on any controller, do an air cut. Set work Z
zero well above the stock, more than your deepest cut, then run the
program at reduced feed override with a hand on feed hold. Check that
the rapids, plunges and arcs follow the preview. Then cut foam or scrap.
The full procedure for each controller is in the repository, in
`docs/testing/post-processor-e2e.md`.
