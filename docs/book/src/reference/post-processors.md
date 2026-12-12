# Controllers and post-processors

The settings of each controller's post-processor, how the controllers
differ, and what a program holds. Choosing your controller, and running
a job with more than one bit, are in
[Post-processors](../user-guide/post-processors.md).

<!-- Copied from user-guide/post-processors.md in the book's restructure;
that page keeps its own copy until it is rewritten. Change both. -->

## Settings

The whole `post_processor` block, in the order DreamCarve writes it:

| Field | Meaning |
| --- | --- |
| `id` | Which bundled post-processor: `"grblhal"`, `"grbl"`, `"linuxcnc"`, `"mach3"`, `"uccnc"` or `"generic"`. Change it with `export --post`, which also sets the version and resets the settings. |
| `definition_version` | Which version of it. See [Versions](../user-guide/post-processors.md#versions). |
| `file_extension` | The program's extension, without the dot. 1 to 8 letters or digits, and not `dcv`. Default `nc`; `ngc` on LinuxCNC, `tap` on Mach3, `txt` on UCCNC. |
| `spindle_control` | `"automatic"` (default) or `"manual"`. See below. |
| `spindle_on_dwell_s` | Seconds to wait after the spindle starts. Default 3. Raise it if your spindle or VFD takes longer to reach speed; 0 means no wait. |
| `tool_change_mode` | `"separate_programs"` (default) or `"m6"` (grblHAL only). See [Projects with more than one tool](../user-guide/post-processors.md#projects-with-more-than-one-tool). The [user config file](../user-guide/configuration.md) can change the default new projects get. |
| `decimal_places` | Digits after the point: `mm` at least 2, `inch` at least 3. Default 3 and 4. |
| `use_canned_cycles` | `false` (default) or `true`: whether a Drill operation is written as the controller's drilling cycles (`G81`, `G82`, `G83`, `G73`) where the post-processor has them. See [Canned cycles](../user-guide/post-processors.md#canned-cycles). LinuxCNC and Mach3 have `G81` and `G82`; on grblHAL, GRBL, UCCNC and generic `true` is an error. The holes are drilled the same either way. |
| `first_tool` | `"set_current"` (default) or `"tool_change"` (grblHAL only): how a program that changes tools (`tool_change_mode: "m6"`) starts with its first tool, with `M61 Q<n>` or with a `T<n> M6` stop like every later tool. See [The first tool](../user-guide/post-processors.md#the-first-tool). It changes no other program; on a post-processor without `M6`, `"tool_change"` is an error (`first_tool_needs_m6`). |
| `tool_numbers` | `"in_cut_order"` (default for a new project) or `"as_numbered"` (what an older project upgrades to): the `T` numbers a program that changes tools writes, T1, T2, … in the order it uses them, or each tool's own number. See [Tool numbers](../user-guide/post-processors.md#tool-numbers). It changes no other program. |
| `max_tool_number` | `null` (default, no limit) or a whole number of 1 or more: the highest `T` number your controller's tool table holds. A program that changes tools and would write a higher one fails to export. See [Tool numbers](../user-guide/post-processors.md#tool-numbers). |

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
example after a tool-setter routine, the zero includes it, and canceling
it would move every Z by its length, possibly into the spoilboard. So the
program leaves it as you set it. If your setup applies an offset, set it
before you set Z zero, and do not change it until the program ends. Version
1 of these three post-processors did write `G49`; see
[Versions](../user-guide/post-processors.md#versions).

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
[Versions](../user-guide/post-processors.md#versions). LinuxCNC has no scaling or rotation codes (it
rotates only through the work offset, which is part of the zero you set),
and neither does the generic RS274/NGC post-processor, so neither header
writes them. grblHAL has `G51` scaling and no rotation, so its header
(version 4) writes `G50` and no `G69`; see
[Scaling on grblHAL](../user-guide/post-processors.md#scaling-on-grblhal).

`G91.1` makes arc
centers (`I`, `J`) relative to the arc's start, which is how DreamCarve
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

## grblHAL and GRBL compared

The motion is identical. Only these differ:

| | grblHAL | GRBL 1.1 |
| --- | --- | --- |
| Comments | `( text )` | `; text` |
| Messages | Shows `(MSG, text)` comments to the sender as `[MSG:text]` | Has no messages: comments are removed before the line is run |
| More than one tool | One program per tool run; with `"m6"`, one program with `T<n> M6`, after `M61 Q<n>` at the start, or, with `first_tool: "tool_change"`, a `T<n> M6` for the first tool too | One program per tool run; `"m6"` is an error |

## Units

`display_units` in the project chooses the program's units: `"mm"` writes
`G21` and millimeters, `"inch"` writes `G20` and inches (feeds in inches per
minute). Choose it with `init --units inch`, or change it in the file. The
project's own values stay in millimeters.

UCCNC has no units words. Its programs carry none, and run in the units
of the UCCNC profile, so `export` warns `units_set_by_controller` with the
program's units.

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
[Scaling on grblHAL](../user-guide/post-processors.md#scaling-on-grblhal).

### Modes the header cancels

A controller keeps some modes from one job to the next, or from commands
you type between jobs. The grblHAL and GRBL headers (from version 3)
cancel two that would change what the program does (grblHAL's version 4
also cancels scaling; see [Scaling on grblHAL](../user-guide/post-processors.md#scaling-on-grblhal)):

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
program that canceled it with `G49` would then move every Z by the
offset, down into the stock if it was positive. So grblHAL and GRBL
programs never write `G49`, and `export` prints the note above: if your
sender sets an offset, let it do so before you set Z zero, not after. If
you set Z zero by touching each bit to the stock, as the quick starts do,
there is no offset and nothing to do. LinuxCNC, Mach3 and UCCNC programs
leave the offset alone too, from version 2 of each (see
[Controllers compared](../user-guide/post-processors.md#controllers-compared)).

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

## Heights: clearance, tool change and park

By default a program has one height above the work, each operation's
`safe_z_mm`: it crosses between parts and between operations at it, stops
for a tool change at it, and ends 5 mm or so above the last cut. Three
settings in the project's [`heights`](../user-guide/project-file.md#heights) change that.
Each is `null` (unset) until you set it, and with all three unset the
program is exactly what it was before they existed.

| Setting | What it does |
| --- | --- |
| `clearance_mm` | Above the stock top. Moves between parts, between operations, before a tool change and at the end rise to it. Moves between the passes of one part stay at that operation's `safe_z_mm`. It must be at least every enabled operation's `safe_z_mm`. |
| `tool_change_machine_z_mm` | A height in machine coordinates. Before every tool-change stop and at the end of every program, the bit lifts to it with `G53 G0 Z…`. grblHAL, GRBL and LinuxCNC only. |
| `park` | `{ "x_mm": …, "y_mm": … }`, in project coordinates (from the stock's front left corner, like the shapes). At the end the bit rises to the clearance height, moves there, then lifts to the machine Z if set. |

```json
"heights": {
  "clearance_mm": 20.0,
  "tool_change_machine_z_mm": -5.0,
  "park": { "x_mm": 0.0, "y_mm": 0.0 }
}
```

With these on grblHAL and one program with `M6`, the tool change of the
plaque reads (its tools numbered [in cut order](../user-guide/post-processors.md#tool-numbers): its 1/4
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
write it as 0 (under 0.0005 mm in a millimeter program, 0.00127 mm in an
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
the clearance height ([Drill: canned cycles](../user-guide/drill.md#canned-cycles)). A
Drill that crosses between some holes at the clearance height and between
others at safe Z (separate parts and a part with several holes) is written
as one `G98` series per part, each from safe Z and ended by `G80`, with the
rise to the clearance height between them: `G98` returns every hole of a
series to one height.

## Canned cycles

A canned cycle drills a whole hole in one line: `G81` (drill), `G82`
(drill and dwell), `G83` (peck, retracting fully), `G73` (peck, breaking
the chip). DreamCarve writes them only when you ask, with
`"use_canned_cycles": true`, and only where the post-processor's
definition lists them in its `canned_cycles` block.

| Post-processor | Canned cycles |
| --- | --- |
| LinuxCNC, Mach3 | `G81` (simple) and `G82` (simple with a dwell). Peck Drills are plain moves, with `canned_cycle_expanded` ([why](../user-guide/post-processors.md#controllers-compared)). |
| grblHAL, GRBL, UCCNC, generic | None: a Drill is always plain `G0`/`G1` moves, and `true` is an error at `check`. |

What is written, and when DreamCarve writes plain moves instead, is in
[Drill: canned cycles](../user-guide/drill.md#canned-cycles). In short:

- `G98` once, so the bit returns to safe Z after every hole, one cycle
  line per hole with `X Y Z R` and `Q` or `P`, `F` on the first, and `G80`
  at the end. With a clearance height, the cycles start from it, or there
  is one such series per part when the Drill also has parts with several
  holes.
- `export` reads every cycle line back as the moves the controller makes,
  from the controller's documentation, and checks those moves with the
  same safety rules as plain moves, and against the Drill's own moves
  ([Safety](../user-guide/safety.md)). A `G83` re-enters the hole, and a `G73` lifts, by
  a distance each controller fixes itself, not by a word in the program;
  the definition states it (`canned_cycles.reentry_gap_mm`). A definition
  that does not state it never writes `G83` or `G73`.
- If the cycles would not drill exactly what the plain moves drill, the
  whole operation is written as plain moves with the warning
  `canned_cycle_expanded`. A program never mixes the two for one
  operation.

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
it. Every key is required. The other nine are the [settings](../user-guide/post-processors.md#settings)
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

Your [settings](../user-guide/post-processors.md#settings) are kept, so an upgrade changes only
`definition_version`. To take every setting from the new version's defaults
instead, add `--reset-settings`
([Switching keeps your settings](../user-guide/post-processors.md#switching-keeps-your-settings)).

| Version | What changed |
| --- | --- |
| grblHAL v2, GRBL v2 | The first line is `( Project: coaster )` (GRBL: `; Project: coaster`) instead of `( coaster )` (`; coaster`). Some controllers act on a comment that starts with a keyword, such as `(MSG, …)` or `(ABORT, …)` on grblHAL, so the project name never starts one. Nothing else in the program changes. |
| grblHAL v3, GRBL v3 | The header has `G80` and then `G40` after `G94`, and so does the setup written again after every pause and tool change. They cancel a drilling cycle and cutter compensation left on by an earlier job or by commands you typed, so neither changes the program's moves. Nothing else in the program changes. See [Modes the header cancels](../user-guide/post-processors.md#modes-the-header-cancels). |
| LinuxCNC v2, Mach3 v2, UCCNC v2 | The header no longer has `G49` (`G90 G17 G40 G80 G94`; Mach3 `G90 G94 G17 G40 G80`). If a tool length offset was active when you set Z zero, version 1's `G49` canceled it and moved every Z by its length, which could cut deeper than the drawing. Nothing else in the program changes. Upgrade a version 1 project with `export --post <id>`. |
| Mach3 v3, UCCNC v3 | The header has a `G50` line and a `G69` line after the modal line, and so does the setup written again after every pause. `G50` sets every axis scale back to 1 and `G69` cancels a rotation, so a `G51` or `G68` left on by an earlier program or by commands you typed cannot scale, mirror or rotate the job. Nothing else in the program changes, except that Mach3's line numbers after them move on by 20. Upgrade a version 1 or 2 project with `export --post <id>`. See [Controllers compared](../user-guide/post-processors.md#controllers-compared). |
| grblHAL v4 | The header has a `G50` line after `G40`, and so does the setup written again after every pause and tool change. `G50` sets the axis scale back to 1, so a `G51` left on by commands you typed cannot scale or mirror the job. grblHAL has a fault that stops `G50` from clearing a scale that leaves X alone, such as `G51 Z-1`, so still soft-reset after any `G51`. Nothing else in the program changes. Upgrade a version 1, 2 or 3 project with `export --post grblhal`. See [Scaling on grblHAL](../user-guide/post-processors.md#scaling-on-grblhal). |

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

## Not yet checked on a real machine

The bundled definitions were checked against each controller's source or
documentation, not yet on a running machine. For LinuxCNC, Mach3, UCCNC
and generic, see the checks under [Controllers
compared](../user-guide/post-processors.md#controllers-compared). On GRBL and grblHAL, before your first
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
