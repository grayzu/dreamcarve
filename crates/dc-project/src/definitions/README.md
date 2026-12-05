# Bundled post-processor definitions

Every file here is adapted from PureCutCNC
(<https://github.com/PureCutCNC/purecutcnc>), Copyright 2026 Franja (Frank)
Povazanj, licensed under the Apache License, Version 2.0. See the repository
`NOTICE`.

Upstream paths, at commit `2ebab10e5e17c48281ff96805d5e936af135cb58`:

- `src/engine/gcode/definitions/grblhal.json` → `grblhal/v1.json`
- `src/engine/gcode/definitions/grbl.json` → `grbl/v1.json`
- `src/engine/gcode/definitions/linuxcnc.json` → `linuxcnc/v1.json`
- `src/engine/gcode/definitions/mach3.json` → `mach3/v1.json`
- `src/engine/gcode/definitions/uccnc.json` → `uccnc/v1.json`
- `src/engine/gcode/definitions/generic.json` → `generic/v1.json`

`grblhal/v2.json` and `grbl/v2.json` are version 1 of each with one line
changed; see "Comments on grblHAL and GRBL" below (#171).
`grblhal/v3.json` and `grbl/v3.json` are version 2 of each with two header
lines added; see "Header modal state" below (#279).
`linuxcnc/v2.json`, `mach3/v2.json` and `uccnc/v2.json` are version 1 of
each without `G49` in the header; see "Tool length offset at touch-off"
below (#286).
`mach3/v3.json` and `uccnc/v3.json` are version 2 of each with two header
lines added, `G50` and `G69`; see "Scaling and rotation" below (#312).
`grblhal/v4.json` is version 3 with one header line added, `G50`; see
"Scaling on grblHAL" below (#316).

grblHAL and GRBL are checked under "Verification" below. LinuxCNC, Mach3,
UCCNC and generic (slice 17, #164) each have a section of their own, with
a table that cites a source for every line of the file. The test
`post::every_definition_line_is_cited_in_readme` checks that each line is
in its table.

## Versions

Each definition is a directory of versions, `<id>/v<n>.json`, compiled into
the binary. A project names one by `id` and `definition_version` and holds
only its own settings (ADR-0004, #106), so a released version is never
edited or removed: a project that names it must export the same bytes after
any upgrade.

- A change that changes emitted bytes is a new file, `<id>/v<n+1>.json`,
  added to `SOURCES` in `post_processor.rs`. New projects (`init`) and
  `export --post <id>` use the latest version; a project moves to it only
  when the user runs `export --post <id>`.
- Every file is pinned by hash in
  `post_processor::tests::released_definition_versions_are_unchanged`, so an
  edit in place fails CI. Pin a new version when it is added.
- The one edit made in place is a schema-wide field: every field of a
  definition is required, so when `PostProcessor` gains one, every released
  version gets it with the value that reproduces what it did before, and
  is re-pinned in the same change. Emitted bytes must not change, which
  `resolve_matches_old_embedded_definition` and the golden corpus check.
  #117 added `feed_speed.spindle_on_dwell.units` (`"seconds"` on both),
  `canned_cycles.reentry_gap_mm` (`null`; both have `canned_cycles: null`
  anyway) and the `default_settings.use_canned_cycles` setting (`false`)
  this way, and #283 `work_coordinates.machine_command` (`"G53"` on
  grblHAL and GRBL, `null` on the others; see "Machine-coordinate moves").
  Format 32 added three settings this way: `default_settings.first_tool`
  (`"set_current"` on every version, which writes the `M61` every
  version wrote before; see "The first tool of one program with `M6`"
  below), `default_settings.tool_numbers` and
  `default_settings.max_tool_number` (see "Tool numbers" below). A
  default setting is what a *new* project starts with; a saved project
  holds its own value of every setting, so these defaults change no
  saved project's bytes. `tool_numbers` defaults to `"in_cut_order"`, a
  different output from before for a new project with numbered tools,
  while the format 32 migration gives every older project
  `"as_numbered"`, its old output; `max_tool_number` defaults to `null`,
  no limit. The goldens and corpus are unchanged.
- #306 set LinuxCNC's `machine_command` to `"G53"` in place on both
  versions, re-pinned, once its documents and source were checked. That
  is allowed for the same reason: the field writes nothing unless a
  project sets `heights.tool_change_machine_z_mm`, which both versions
  refused before (`machine_z_needs_g53`), so no program either version
  could export changes. `emit::machine_command_writes_nothing_without_the_height`
  checks it on every version, and the goldens and corpus are unchanged.
- The checks in `dc-gcode`'s `post` tests (the controller facts below) run
  over every version of every definition.

A file is a `dc_project::PostProcessor` without the nine fields a
project holds (`file_extension`, `feed_speed.spindle_control`,
`feed_speed.spindle_on_dwell.duration_s`, `tool_change.mode`,
`number_format.decimal_places`, `use_canned_cycles`,
`tool_change.first_tool`, `tool_change.tool_numbers`,
`tool_change.max_tool_number`), plus a `default_settings` object with
those nine, under the names a project uses (`file_extension`,
`spindle_control`, `spindle_on_dwell_s`, `tool_change_mode`,
`decimal_places`, `use_canned_cycles`, `first_tool`, `tool_numbers`,
`max_tool_number`). A new project
starts from them. The test `bundled_definitions_validate` checks that every
file parses and has its id.

Version 1 of both is the definition a project embedded up to `.dcv` version
6, with the settings moved out and nothing else changed:
`post_processor::tests::resolve_matches_old_embedded_definition` compares
each, resolved with its default settings, with the old file, kept in
`tests/fixtures/post/`.

## Modifications

These files were modified from the upstream copies (Apache-2.0 §4(b)):

- Keys are converted from camelCase to snake_case (`fileExtension` →
  `file_extension`, `spindleOnCW` → `spindle_on_cw`), because `.dcv` keys
  are snake_case (`docs/rust-guidelines.md`, "Serialization").
- `"vendor": null` is added, since every field is required and `Option`
  fields are written as `null`.
- The header line `Generated by PureCutCNC on {date}` reads
  `Generated by DreamCarve on {date}`.
- The fields a project sets are moved into `default_settings` (#106; see
  "Versions" above).
- Version 2 of grblHAL and GRBL opens with `( Project: {programName} )`
  and `; Project: {programName}` (#171; "Comments on grblHAL and GRBL").
- Version 3 of grblHAL and GRBL adds `G80` and `G40` to the header (#279;
  "Header modal state").
- Version 2 of LinuxCNC, Mach3 and UCCNC has no `G49` in its header
  (#286; "Tool length offset at touch-off").
- Version 3 of Mach3 and UCCNC adds `G50` and `G69` to the header (#312;
  "Scaling and rotation").
- Version 4 of grblHAL adds `G50` to the header (#316; "Scaling on
  grblHAL").
- The safety and correctness changes listed under "Verification" below,
  and, for the four later files, under "Changed from PureCutCNC" in each
  one's section.

Values are otherwise unchanged. `{placeholder}` tokens such as
`{programName}` and `{date}` are template tokens filled at export, not keys,
so they keep their upstream spelling.

## Verification

Checked on 2026-10-15 against each controller's own source and wiki
(`AGENTS.md`, "Reference implementation"), then against the phase 1 safety
rules S1–S6. The `post::tests` in `dc-gcode` lock each finding in.

These rows name the files as they were before #106 (`grblhal.json`,
`grbl.json`); the same values are in version 1 of each. A setting a row
names (the dwell, the tool-change mode, spindle control) is now that
definition's default in `default_settings`.

| Change | Both / file | Why |
| --- | --- | --- |
| `work_coordinates.select_command` `null` → `"G54"` | `grbl.json` | S5. GRBL supports G54–G59; a program that never selects a WCS runs in whatever one the controller was left in. |
| `G94` added to the header | both | Units-per-minute feed. Both controllers support G93 inverse time, which changes what `F` means if left active by an aborted program. |
| Footer `[]` → `["M5"]` | `grbl.json` | S4 says the footer stops the spindle. M30 also does, but S4 is checked on the text. |
| Footer `G0 G53 Z0` removed | `grblhal.json` | With soft limits on, machine Z0 is outside the envelope (max is −pull-off) and raises an alarm; unhomed, machine Z0 is wherever Z was at power-on. The program already ends at safe Z. |
| Tool change `M6 ( Tool change: {toolName} )` → `T{toolNumber} M6`, `pause_after_change` → `false` | `grblhal.json` | #57, checked 2026-10-18 (see "Tool changes" below). `M6` without a T word changes to the pending tool, normally the current one, so it is skipped (`gcode.c` 2543-2544, 2619-2621). A second stop after `M6` would make the user press cycle start twice. The line marks the definition as able to change tools; `emit` writes its own `T<n> M6 (MSG, ...)` in its place. (#43 had made it an `M0` pause, in which the user cannot jog.) |
| Tool change pauses once, `pause_after_change` → `false` | `grbl.json` | The command list already has M0, so `true` made the operator press cycle start twice. GRBL does not support M6. Since #57 the list is never written: with no `M6` line, `emit` refuses a program with a second tool. |
| `{operationDescription}` lines removed | both | `emit` does not fill that placeholder, so it would reach the machine as literal text. |
| Em-dashes in `description` → `-` | both | Bytes above 0x7F are real-time commands on both controllers (0x94 is a feed override). |
| `feed_speed.spindle_on_dwell` added: `G4 P{seconds}`, `duration_s` 3.0 | both | Neither controller waits for the spindle to reach speed after M3 (grblHAL `$394` defaults to 0). `G4 P` is seconds on both: `mc_dwell(float seconds)` in `grbl/motion_control.c` and grblHAL `motion_control.c`. DreamCarve field, not in PureCutCNC's schema (#28). |
| `tool_change.mode` added: `"separate_programs"` | both | #95. A project with more than one tool exports one program per tool run, because whether an `M6` stops the machine depends on the sender, and several senders' defaults do not stop (post-processors chapter, "Senders"). `"m6"` writes one program with `M6` and is valid only on a definition whose tool change has `M6`, so not on GRBL. DreamCarve field, not in PureCutCNC's schema. |
| `feed_speed.spindle_control` added: `"automatic"` | both | The bundled definitions switch the spindle with `M3`/`M5`. `"manual"` is for a router switched by hand; see "Manual spindle control" below. DreamCarve field, not in PureCutCNC's schema (#34). |

Rules for the emitter that come from the same check (enforced in `emit`, not
here): text substituted into comments (`{programName}`, `{toolName}`,
`{operationName}`) is reduced to printable ASCII without `( ) ; ! ? ~`,
since both controllers act on `!`, `~`, `?` and bytes above 0x7F even inside
comments, and `)` ends a comment early. Since #278 a non-ASCII character is
first transliterated by DreamCarve's own table (`dc-gcode/src/ascii.rs`:
Latin-1 Supplement, Latin Extended-A, the General Punctuation dashes, quotes
and dots, and `™`; "Café" → `Cafe`, "½" → `1/2`, "—" → `-`), and only a
character with no entry is dropped; no entry produces `( ) ; ! ? ~ { } %`,
which a test checks over every code point. This is an emitter rule, so it
applies to every definition version without a new one: it changes comment
bytes only, for names that hold such characters. On grblHAL, `!`, `?` and `~` inside a
comment act only while `legacy_rt_commands` (`$39`) is on, which is the
default (`DEFAULT_LEGACY_RTCOMMANDS On` in `config.h`; checked in
`protocol.c`), so they are still removed. Never emit M4 (needs a direction pin
or laser capability) or M7 (optional on both). Numbers never use exponent
notation. Arc IJ offsets are taken from the rounded start point emitted.

## Tool changes

There is no stop for the first tool. The user fits it and sets work zero
with it before starting the program, and `export` says so (#57). With
the project's `tool_change_mode` `"separate_programs"`, the default, a project with more
than one tool is one program per tool run (`emit_programs`, #95), and no
program changes tools. With `"m6"`, one program changes tools; that needs
a definition whose `tool_change.commands` has an `M6` line, which
validation checks, and otherwise `emit` fails with
`ExportError::ToolChangeNotSupported`, naming the tools. For a later tool
the program retracts to safe Z, stops the
spindle, and writes `T{n} M6 (MSG, Fit T{n} {name}. Set Z zero, then
resume.)` in place of the definition's `M6` line. Lines that only pause
(`M0`, `M1`) and `pause_after_change` are left out: one stop per change. A
new bit has a new length, so Z zero is set with it (#43). After the change
the program writes the setup again (the header's lines that only set modal
state, plus `G90`, units and work coordinates if the header leaves them
out, #55), writes its next motion and feed words in full, and retracts to
safe Z, measured from the new zero, before the spindle starts or the
router-on pause. A program that changes tools starts with `M61 Q<n>` for
its first tool, or, with the project's `first_tool` `"tool_change"`, with
the same tool change for it (see "The first tool of one program with
`M6`" below). The safety pass accepts `M6` only from a definition with an
`M6` line and mode `"m6"`, and `M61` only then and with `first_tool`
`"set_current"`, and checks `M6` as it checks `M0`: at a
known Z at or above safe Z, Z unknown after it, setup required after it.

Checked on 2026-10-18 against `grblHAL/core` at commit
`4ec1ae44b857a70d2f9298344feac4b43ed0eb6b` (master that day):

- **Modes.** `$341` is the tool change mode: `Normal, Manual touch off,
  Manual touch off @ G59.3, Automatic touch off @ G59.3, Ignore M6`, 0 to 4
  (`settings.c` 2482). The help text for 0: "Normal: allows jogging for
  manual touch off. Set new position manually." (`settings.c` 2681).
- **`$341` must not be 4.** With no tool changer and mode 4, `M6` is
  dropped without a word (`gcode.c` 1845): no stop, so the program cuts
  with the old bit and the old Z zero. The post-processors chapter states
  this as a prerequisite; DreamCarve cannot read the setting at export.
- **Mode 0 stops without moving.** `tc_init` installs no tool-change
  handler for mode 0 or 4 (`tool_change.c` 563-566), so `M6` takes the
  manual branch: it syncs the planner, reports the line's `(MSG, ...)`
  (`gcode.c` 4229-4236), sets `EXEC_TOOL_CHANGE` and waits in
  `STATE_TOOL_CHANGE` (`gcode.c` 4262-4266). Jogging is allowed in that
  state (`system.c` 241), and cycle start resumes.
- **Modes 1 to 3 move the machine** (Z up; 2 and 3 also to a `G59.3` tool
  setter) and need homing first: Z for mode 1, X, Y and Z for 2 and 3
  (`tool_change.c` 459-462). They work, for users who set them up.
- **`M6` needs a stream that can be suspended.** Without
  `hal.stream.suspend_read` grblHAL rejects `M6` with
  `Status_GcodeUnsupportedCommand` (`error:20`, `gcode.c` 1846-1850). That
  failure is on the machine, not at export; the chapter documents it.
- **`M6` for the current tool is skipped** (`gcode.c` 2619-2621, "Tool
  already in spindle, ignore"), and the current tool survives a soft reset
  (`gcode.c` 794) and, with `tool_persistent`, a power cycle (`gcode.c`
  770-780). So the first tool has no `M6`, and a program that changes
  tools first sets the current tool with `M61 Q<n>` (`gcode.c` 1887-1889,
  2519). `M61` sets it at once, with no stop and no motion, when `<n>`
  differs from the pending tool (`gcode.c` 4155-4170), which after a reset
  is the current one (`gcode.c` 794). Without it, a later `T<n> M6` whose
  `<n>` was the last tool of the previous job would be skipped, and the
  program would cut with the wrong bit and Z zero.
- **The message goes on the `M6` line.** A comment-only line's message is
  reported when the line is parsed (`gcode.c` 1343-1346), which may be
  before the machine gets there. The message of the `M6` line is reported
  after the planner has synced (`gcode.c` 4229-4236).
- **GRBL 1.1 has no `M6`**: `grbl/gcode.c` lists it under unsupported, and
  the M-word `default` case fails with `STATUS_GCODE_UNSUPPORTED_COMMAND`.
  Its `M0` is a feed hold, in which `$J` jogging is refused
  (`grbl/system.c`: only in IDLE or JOG). So GRBL cannot stop for a new bit
  where the user can set Z zero, and `"m6"` is refused on it; one program
  per tool run works.

### The first tool of one program with `M6`

The project setting `first_tool` (format 32, after the maintainer's
testing with gSender, 2026-11-29) says how a program that changes tools
makes the first tool grblHAL's current tool, which it must be before the
first later `M6` (above: grblHAL skips an `M6` for the current tool, and
the current tool survives from the previous job):

- `"set_current"`, the default on every version: `M61 Q<n>` after the
  setup. No stop and no motion. Every program before format 32 was
  written this way, and still is.
- `"tool_change"`: no `M61`. The first operation starts with the tool
  change every later tool gets, from the same code: a retract to safe Z
  (the clearance height when set; Z is unknown at the start), the lift to
  `heights.tool_change_machine_z_mm` when set, `T<n> M6 (MSG, Fit T<n>
  <name>. Set Z zero, then resume.)`, the setup again, a retract from the
  new zero, then the spindle start or the router-on pause. The safety pass
  checks it as every `M6`, and refuses an `M61` in such a program.

A bare `T<n>` at the start would not do: it only selects the tool. It
sets `gc_state.tool_pending` (`gcode.c` 2149-2151, 4240-4242), and becomes
the current tool at once only when `$341` is 4 ("Ignore M6") or the
stream cannot be suspended (`gcode.c` 4249-4253), so a later `T<n> M6`
whose `<n>` was the previous job's last tool would still be skipped.

`"tool_change"` is valid only on a definition whose tool change has an
`M6` line (`first_tool_needs_m6`, an error, as `"m6"` there is), and a
switch to one without it resets it to `"set_current"` and says so. It has
no effect on a program with one tool, or on any program of
`"separate_programs"`, which change no tool. Today only grblHAL has an
`M6` line, so only grblHAL offers it; a later definition with one (an
opt-in Mach3 `M6`, say) offers it with no other change, and its
`default_settings.first_tool` would be `"tool_change"` if its controller
has no `M61`.

Checked on 2026-11-29 against `grblHAL/core` at commit
`904ba997521ffa1e22e535295b2d7a3542d846d0` (master that day; the line
numbers above, from 2026-10-18, are of `4ec1ae44`):

- **Current tool other than `<n>`, `$341` 0: it stops.** `M6` is accepted
  only when `$341` is not 4 and the stream can suspend reading
  (`gcode.c` 1908-1919). Mode 0 installs no tool-change handler
  (`tool_change.c` 562-564), so the manual branch sets
  `EXEC_TOOL_CHANGE`, "Set up program pause for manual tool change"
  (`gcode.c` 4318, 4342-4346).
- **Current tool `<n>`: it is skipped.** "Tool already in spindle,
  ignore." (`gcode.c` 2697-2699; again at execution, `gcode.c` 4318).
- **After either, the current tool is `<n>`.** On cycle start after the
  stop, `gc_tool_changed()` calls `tool_set` with the pending tool
  (`protocol.c` 1042-1045, `state_machine.c` 468-478, `gcode.c`
  1014-1025, 955-963); when skipped it already was. So every later `M6`
  stops, as with `M61`, at the cost of at most one stop at the start, which
  the user resumes from (the bit is already fitted and zeroed).
- **`M61 Q<n>`** sets the current tool at once (`gcode.c` 1953-1956,
  2576-2586, 4249-4269), and the current tool survives a soft reset
  (`gcode.c` 789-798; `gcode.h` 733-738) and, with `$485` "Keep tool
  number over reboot" (off by default, `config.h` 1505-1510), a power
  cycle (`gcode.c` 774-784).

#### gSender

Read on 2026-11-29 from `Sienci-Labs/gsender` at commit
`e73082afb83ee2377ed2077537c45fec33efaba0` (`master` that day), for
interoperability only:

- **Its default ignores `M6`.** The tool-change option is one of
  `Ignore`, `Pause`, `Standard Re-zero`, `Flexible Re-zero`,
  `Fixed Tool Sensor` and `Code` (`src/app/src/workspace/definitions.ts`
  62-68), with a separate `passthrough` switch; the defaults are
  `toolChangeOption: 'Ignore'` and `passthrough: false`
  (`src/app/src/store/defaultState/index.ts` 77, 87). While streaming a
  job, a line whose words include `M6` pauses gSender's sender only when
  the option is not `Ignore` ("ignore is default and comments line out
  with no other action", `src/server/controllers/Grblhal/GrblHalController.js`
  639-642), and unless `passthrough` is on the `M6` is commented out as
  `(M6)` before sending (same file, 671-678). With the default, then, no
  `M6` stops: not the first tool's, not a later one's. The program cuts
  every tool's paths with the bit fitted at the start. One program with
  `M6` needs Tool Changing set to `Pause`, a re-zero wizard, the fixed
  sensor or `Code`; with `passthrough` on as well, grblHAL also stops, so
  each change stops twice. A source comment there says a tool change at
  the very start of a file is ignored, but no code does so (only an `M0`
  in the first ten lines is let through, 573); the first tool's `T<n> M6`
  stops like any other.
- **It strips every comment before sending** (same file, 523-539), so the
  `(MSG, ...)` never reaches grblHAL; gSender shows the comment text in
  its own tool-change notice instead.
- **The `M61` line.** Nothing in gSender's sender or feeder treats `M61`
  as anything but a line to send: its `M6` checks match the word `M6`
  exactly (same file, 446, 611) and its rewrites end in `(?!\d)` (458,
  677). What flags the line is the visualizer's file check: `Q` is not in
  `ALLOWED_WORD_LETTERS` (`src/app/src/lib/GCodeParser.ts` 32-50; a letter
  outside it marks the line invalid, 201-203), so `M61 Q1` is listed as an
  invalid line (`src/app/src/lib/GCodeVirtualizer.ts` 1263-1266) and, with
  "Warn if bad file" on, gSender shows *Invalid Lines Detected … Your job
  may not run correctly* (`src/app/src/features/Visualizer/Visualizer.jsx`
  1125-1160; the setting is `widgets.visualizer.showWarning`, off in the
  defaults at `src/app/src/store/defaultState/index.ts` 439). The source
  shows no refusal to send `M61`; the maintainer's report that gSender
  does not support it is, as far as the source goes, this warning, and
  gSender's visualizer not tracking a tool number set by `M61`. `T1 M6
  (MSG, ...)` raises no warning there (`T` is allowed, comments are
  skipped), which is why `"tool_change"` suits gSender.

### Tool numbers

The maintainer's test with gSender 1.6.5 on grblHAL (2026-11-29) stopped
at the last tool change, `T55`, with `error:38 (Tool number greater than
max supported value or undefined tool selected.)`: the project's tool
carried number 55 from the tool library. Checked against `grblHAL/core`
at commit `904ba997521ffa1e22e535295b2d7a3542d846d0`:

- **The check.** A `T` word is refused unless it is an entry of the tool
  table when the controller has one, and otherwise unless it is at most
  `MAX_TOOL_NUMBER`:
  `if(grbl.tool_table.n_tools ? (grbl.tool_table.get_tool((tool_id_t)gc_block.values.t)->data == NULL) : (gc_block.values.t > MAX_TOOL_NUMBER))`
  `RETURN(Status_GcodeIllegalToolTableEntry);` (`gcode.c` 2429-2430).
  `M61`'s `Q` is checked the same way (`gcode.c` 2582-2583).
- **The error.** `Status_GcodeIllegalToolTableEntry = 38` (`errors.h`
  71), "Tool number greater than max supported value or undefined tool
  selected." (`errors.c` 68).
- **The limits.** `MAX_TOOL_NUMBER` is 2147483647 (`config.h` 216). The
  built-in tool table has `N_TOOLS` entries, set when the firmware is
  built: 0 by default (`config.h` 550-556), at most 32 (`config.h`
  2470-2476). With a table, `settings_get_tool_data` gives an entry only
  for a number up to `N_TOOLS` (`settings.c` 2918-2925; installed as
  `grbl.tool_table.get_tool` with `n_tools = N_TOOLS`, `settings.c`
  3753-3755). A plugin may install a table of its own the same way. So a
  grblHAL built without a table takes any `T` word, and one with an
  8-entry table refuses `T9` and above, `T55` among them; DreamCarve
  cannot read which at export.

The project setting `tool_numbers` (format 32) says which `T` number a
program that changes tools writes for each tool
(`dc_project::program_tool_numbers`):

- `"in_cut_order"`, a new project's default on every definition: `T1`,
  `T2`, … in the order the program first cuts with each tool, so the
  table needs only as many entries as the program has tools. No two tools
  of a program share a number. Where the written number is not the
  tool's own set `number`, the program's `( Tool 1: <name>, numbered 55 )`
  comment, the tool change's message (`Fit T2 1/4 end mill, numbered 55.
  Set Z zero, then resume.`, the name shortened so the message fits), the
  export summary, the setup sheet and the app's Program Details name the
  own number too, in plain words, since it goes inside a comment.
- `"as_numbered"`: each tool's own number, its `number` when set,
  otherwise its place in the tool list, as every program before format
  32. The format 32 migration gives every older project this value, so
  its programs are byte-identical. Two tools with one number stay an
  error (`duplicate_tool_number`).

One mapping serves the whole program: its `M61 Q<n>` or first tool
change, every later `T<n> M6`, the comments and the messages. A program
with one tool, and every program of one program per tool run, writes no
`T` word, so it names its tool by the tool's own number under either
value: its file name `-T<n>`, its comment and its summary are as before.
The grblHAL current-tool rule above is untouched: the first tool is
always set (`M61`) or changed to (`T<n> M6`) explicitly, under the number
the rest of the program uses.

`max_tool_number` (format 32, `null` by default) is the highest `T`
number the controller's table holds. With it set, export fails when a
program that changes tools would write a higher one (`ExportError::
ToolNumberAboveMax`, naming the tool, the number and the limit), and
validation reports a used tool whose own number is higher when each
tool's own number is written in one program with `M6`
(`tool_number_above_max`). A limit of 0 is out of range.

The tool-change height is the project's `heights.tool_change_machine_z_mm`
(#283; see "Machine-coordinate moves" below). Unset, as in every project
before format version 12, grblHAL waits in mode 0 at the clearance height,
or the operation's safe Z, and the user jogs up to swap the bit. Set, the
program rises to the clearance height in work coordinates, then writes
`G53 G0 Z<v>` before the `M5` and the `T<n> M6` (or, with manual spindle
control, before the router-off pause), and again before the footer.

## Machine-coordinate moves (`work_coordinates.machine_command`)

`work_coordinates.machine_command` is the non-modal command for one move
in machine coordinates, `G53`, or `null` (#283). It is a schema-wide field,
added in place to every released version and re-pinned ("Versions" above):
nothing writes it unless a project sets `heights.tool_change_machine_z_mm`,
so no version's bytes changed. #306 set it on LinuxCNC the same way. A definition with `null` refuses that height
(validation's `machine_z_needs_g53`, and `emit`); the safety pass refuses
every `G53` except S16's lift, and refuses that too unless the definition
documents `G53` and the project sets the height.

Checked on 2026-10-21 against `grblHAL/core` at commit
`4ec1ae44b857a70d2f9298344feac4b43ed0eb6b` (the commit "Tool changes"
cites) and `gnea/grbl` at commit `bfb67f0c7963fe3ce4aaf8a97f9009ea5a8db36e`
(master that day, GRBL 1.1h), and for LinuxCNC, Mach3, UCCNC and generic
on 2026-10-21 (#306) against `LinuxCNC/linuxcnc` at
`a33293f46575c809e082e0806e79ab996f982513` (branch `2.9`, the commit
"Tool length offset at touch-off" cites) with the LinuxCNC 2.9 documents,
and the Mach3, UCCNC and NIST documents of the slice 17 sections below
([G], [MILL], [UM] and [NIST] are their references):

| Definition | `machine_command` | Source |
| --- | --- | --- |
| `grblhal/v1.json` | `G53` | grblHAL `gcode.c` 1543-1545: `G53` is a non-modal command of modal group 0. 3317-3325: it needs `G0` or `G1` in force (`Status_GcodeG53InvalidMotionMode`) and fails with cutter compensation on. 3254-3277: its axis words are machine positions, with no work, `G92` or tool length offset added (`gc_get_block_offset` is skipped). 2831: in `G20` the axis words are inches, converted to mm. |
| `grblhal/v2.json` | `G53` | As `grblhal/v1.json`. |
| `grblhal/v3.json` | `G53` | As `grblhal/v1.json`. Its header's `G40` also keeps cutter compensation off, which `G53` needs. |
| `grblhal/v4.json` | `G53` | As `grblhal/v3.json`. Its header's `G50` changes no offset and moves nothing ("Scaling on grblHAL"). |
| `grbl/v1.json` | `G53` | GRBL `grbl/gcode.c` 154-156: `G53` is a non-modal command of modal group 0. 635-640: it needs `G0` or `G1` in force (`STATUS_GCODE_G53_INVALID_MOTION_MODE`). 592-597: its axis words get no work, `G92` or tool length offset. 474-478: in `G20` the axis words are inches, converted to mm. |
| `grbl/v2.json` | `G53` | As `grbl/v1.json`. |
| `grbl/v3.json` | `G53` | As `grbl/v1.json`. |
| `linuxcnc/v1.json` | `G53` | #306. LinuxCNC `src/emc/rs274ngc/` at `a33293f`: `interp_array.cc` 109: `G53` is in modal group 0, non-modal ([G] `#gcode:g53`: "G53 is not modal and must be programmed on each line"). `interp_check.cc` 103-108: it needs `G0` or `G1` (`NCE_MUST_USE_G0_OR_G1_WITH_G53`) and absolute distance mode. `interp_convert.cc` 4855-4857: it fails with cutter compensation on. `interp_find.cc` 170-200: the end Z is the Z word less the G5x origin, the `G92`/`G52` axis offset and the tool length offset, which `get_abs_position` (`interp_convert.cc` 2441-2447) adds back, so the machine Z reached is the Z word with no offset applied. `interp_convert.cc` 2749-2830: `G20`/`G21` convert every offset to the program's units, so in `G20` the Z word is inches. |
| `linuxcnc/v2.json` | `G53` | As `linuxcnc/v1.json`. Version 2 differs only in the header's `G49`, which does not touch `G53`. |
| `mach3/v1.json`, `mach3/v2.json`, `mach3/v3.json` | `null` | #306, refused. [MILL] 10.7.17 (p. 10-23) states the form and that `G53` is non-modal, but not which offsets it ignores, and 7.2.1 (p. 7-3) with 10.1.4 (p. 10-4) suggests the tool length offset applies. Machine Z after homing and soft limits are settings. See "Mach3, UCCNC and generic" below. |
| `uccnc/v1.json`, `uccnc/v2.json`, `uccnc/v3.json` | `null` | #306, refused. [UM] 4.1.1 (p. 58-59) states the form and that `G53` is non-modal, but not what it does with the tool offset or `G51` scaling. The coordinate written at homing is a setting. See "Mach3, UCCNC and generic" below. |
| `generic/v1.json` | `null` | #306, refused. [NIST] 3.5.12 defines `G53`, but an unknown controller's machine Z, homing and offsets cannot be checked. See "Mach3, UCCNC and generic" below. |

Where machine Z is. grblHAL and GRBL home Z to the top of its travel, at a
negative machine position, when Z homes upward (the default):

- grblHAL `machine_limits.c` 116-140 (`limits_set_work_envelope`): the
  homed envelope of an axis is `[max_travel + pulloff, −pulloff]`, with
  `pulloff` the homing pull-off when hard limits are on and 0 otherwise,
  and `max_travel` stored negative. Only `homing.flags.force_set_origin`
  with a downward-homing axis makes it positive.
- GRBL `grbl/limits.c` 382: an axis that homes upward is set to
  `−homing_pulloff` (0 with `HOMING_FORCE_SET_ORIGIN`), and
  `grbl/system.c` 348: soft limits accept `[max_travel, 0]`.

The exception, on both. GRBL built with `HOMING_FORCE_SET_ORIGIN` and Z
homing downward (its bit set in `$23`, `homing_dir_mask`) sets the homed
position to 0 and accepts `[0, −max_travel]`, a positive range
(`grbl/system.c` 340-344); grblHAL does the same with
`homing.flags.force_set_origin` and a downward-homing axis
(`machine_limits.c` 129-131). There Z 0 is the bottom of the travel, and
every negative machine Z is below it. Validation still requires a
negative value, so on such a machine no lift DreamCarve accepts is inside
the travel: it fails safe only with soft limits on, when the controller
refuses the target with an alarm before it moves: every line move, `G53`
included, goes through `limits_soft_check` (GRBL `motion_control.c`
34-38 and `limits.c` 411-430; grblHAL `motion_control.c` 96-99). With soft limits off it
would drive Z down toward the bottom switch, so the post-processors
chapter asks for soft limits on whenever a machine Z is set, and a
machine that homes Z downward cannot use the setting.

LinuxCNC (#306). Machine Z after homing is the configuration's `[JOINT_n]
HOME`, "The position that the joint will go to upon completion of the
homing sequence" (default 0), and the travel is `[AXIS_Z] MIN_LIMIT` to
`MAX_LIMIT` (INI configuration document,
<https://linuxcnc.org/docs/stable/html/config/ini-config.html>, sections
`[AXIS_<letter>]` and `[JOINT_<num>]`). Neither has a fixed sign, so the
check is of what LinuxCNC does with a value outside the travel, and of
where its own configuration tools put Z:

- **The configuration tools put Z 0 at the top.** Stepconf's defaults are
  Z travel −100 to 0 mm, or −4 to 0 in (`src/emc/usr_intf/stepconf/stepconf.py`
  474-476, 486-488), with home position 0 (388); pncconf's are the same
  (`src/emc/usr_intf/pncconf/data.py` 653, 753-754, 774-775). There every
  machine Z inside the travel is below 0, as on grblHAL and GRBL.
- **Not every configuration does.** The bundled simulator
  (`configs/sim/axis/axis_mm.ini` 152-156, 198-210) has Z travel −50.8 to
  101.6 mm with home 0, so its machine Z 0 is not the top, and a negative
  machine Z is a position inside the travel, possibly low. The chapter
  says to read the value off the machine's own Z in machine coordinates.
- **A program does not run on a machine that is not homed**, unless the
  configuration sets `[TRAJ] NO_FORCE_HOMING = 1`: `no_force_homing`
  defaults to 0 (`src/emc/task/emctaskmain.cc` 121), and running a
  program then fails with "Can't run a program when not homed"
  (2302-2303). The INI document: "The default behavior is for LinuxCNC
  to force the user to home the machine before any MDI command or a
  program is run."
- **Once homed, the soft limits always apply**, with no setting to turn
  them off ("The axis must be homed before MIN_LIMIT is in force", INI
  document), and a line move whose end is outside them is refused before
  it is queued: `EMCMOT_SET_LINE` (`src/emc/motion/command.c` 1011-1025)
  calls `inRange`, which reports "%s move on line %d would exceed %c's %s
  limit" (191-226), then aborts the trajectory and sets the motion
  error. A `G53 G0` is such a move.

So on LinuxCNC a machine Z outside the travel stops the program before
the lift, on every configuration that forces homing, the default. A
configuration whose Z travel is all at or above 0 cannot use the
setting, since validation refuses every value inside it: that fails safe.
Validation and S16 keep the rule of grblHAL and GRBL, below 0 as written,
with no rule of their own for LinuxCNC.

Before the lift is not before the machine moves (#336). Task interprets
the program ahead of motion: `readahead_reading` reads on while its queue
holds at most `[TASK] INTERP_MAX_LEN` commands (`src/emc/task/emctaskmain.cc`
499-504; default 1000, `src/emc/nml_intf/emcglb.c` 35 and `emccfg.h` 37),
and motion checks a line against the limits when task sends it, not when
the machine reaches it. So the run stops wherever motion has got to when
task reaches the lift. `tools/linuxcnc-sim` (#328) saw this on LinuxCNC
2.9.4: a lift on line 530, with Z travel ending at machine −20 mm, was
refused while motion was on line 119, mid-cut. The chapter says so, and
names the check AXIS makes before a run: `task_run` calls `run_warn`
(`src/emc/usr_intf/axis/scripts/axis.py` 2350-2356, 1875-1893), which
compares the preview's extents with the soft limits and offers Re-Check
(reload the file), Run Anyway or Cancel under "Program exceeds machine
limits". The extents are in machine coordinates: the preview adds the
`G92` and G5x offsets back to each point (`lib/python/rs274/interpret.py`
28-48), and the tool length offset (`src/emc/rs274ngc/gcodemodule.cc`
876-900, the third and fourth lists, which `glcanon.py` 220 names
`*_extents_notool`), so a `G53 G0 Z-5` counts as machine Z −5, with the
offsets the preview had when it loaded the file.

The modal state at a LinuxCNC lift. The header sets `G90`, `G40` and
`G80`, and every pause sets them again (#55), so none of `G53`'s errors
applies: not incremental (`interp_check.cc` 105-108), not with cutter
compensation (`interp_convert.cc` 4855-4857), and the lift's own `G0`
is the motion `G53` needs (`interp_check.cc` 104-105), after the `G80`
that ends a series of canned cycles. `G20` and `G21` both work (the
table above). LinuxCNC's definition has no `M6` ("LinuxCNC" below), so
`"m6"` is refused there and the lift is written only before the footer
`M5`, `M2`, or, with manual spindle control, before the router-off
`M0`, which only pauses ([M] `#mcode:m0-m1`).

So `tool_change_machine_z_mm` must be below 0 as the program writes it:
validation refuses 0 or more, and a value that rounds to 0 in the
program's decimal places (`machine_z_not_below_home`), and the
post-processors chapter says to stay at least the pull-off below 0.
Machine coordinates mean nothing on a machine that is not homed, which
DreamCarve cannot check, so `export` says to home it whenever a program
has a lift, and the program says so in a header comment in the
definition's comment syntax, `( Lifts to machine Z with G53: home the
machine before running. Needs Z to home upward, or soft limits on with
$20=1 )` on grblHAL and GRBL (`;` on GRBL v3). Both name soft limits
(#308), since a user who never reads the post-processors chapter would
not otherwise learn that on a machine that homes Z downward the lift is
safe only with them on. DreamCarve cannot read the homing direction or
`$20`, so this is a note, not a refusal. The comment holds no `( ) ;`,
and its `$` is not a command: both controllers read `$` as a system
command only as the first character of a line (GRBL `grbl/protocol.c`
96, grblHAL `protocol.c` 249), and the line starts with the comment.

`$20` is GRBL's. On LinuxCNC the soft limits need no setting but homing
(see the LinuxCNC list above: "The axis must be homed before MIN_LIMIT is
in force", and a program runs unhomed only with `[TRAJ] NO_FORCE_HOMING`),
so the comment is `( Lifts to machine Z with G53: home the machine before
running. Soft limits apply only once homed: leave NO_FORCE_HOMING unset )`
and the export note ends `LinuxCNC applies soft limits only once homed:
leave [TRAJ] NO_FORCE_HOMING unset.` The comment's text starts with
`Lifts`, none of the words LinuxCNC acts on in a comment (`MSG,`,
`DEBUG,`, `PRINT,`, `PROBEOPEN` and the other probe and `LOG` words;
[O] `#gcode:comments`).

What DreamCarve writes, the safety pass's S16: `G53 G0 Z<v>`, alone on its
line, in the program's units, after a retract in work coordinates to at
least safe Z and at the XY where the bit already is; only before a
tool-change stop or before the footer. With manual spindle control the
router-off pause follows the lift, and the user may jog there, so the
program lifts again right before `T<n> M6`: S16 accepts a lift right
after a stop that followed a lift, with nothing moved between, once the
units are set again. After it work Z is unknown, so the
next move in XY needs a retract in work coordinates first, as after a
pause (S4). Any XY move (the park point) comes before the lift, at a work
Z the safety pass checks, never after it. The footer stays without `G53`
(see "Verification": `G0 G53 Z0` was removed from grblHAL's footer, since
machine Z 0 is past the limit with soft limits on).

### Mach3, UCCNC and generic: refused (#306)

`G53` is enabled only where its documents prove all four points: it is
non-modal and moves in machine coordinates with `G0`, ignoring the work,
`G92` and tool length offsets (or naming the ones that apply); which
machine Z values are valid after homing; that it is allowed in the
program's modal state at that point; and how it meets the tool change.
These three do not, so their `machine_command` stays `null`, and
`check` and `export` refuse `tool_change_machine_z_mm` there
(`machine_z_needs_g53`).

- **Mach3** ([MILL], *Using Mach3Mill* 1.84, cited under "Mach3" below).
  10.7.17 "Move in Absolute Coordinates - G53" (p. 10-23, 10-24) gives
  `G0 G53 Z~`, "G53 is not modal", and the errors without `G0`/`G1` and
  with cutter compensation; 10.4.3 (p. 10-9) and figure 10.3 put it in
  group 0. But:
  - Nothing says which offsets a `G53` move ignores. It moves "to a
    point expressed in absolute coordinates", and the manual's absolute
    coordinates are those "of the controlled point" (7.2.1, p. 7-3),
    which "can be moved out along the spindle axis by specifying some
    positive amount for the tool length offset" (10.1.4, p. 10-4). So a
    `G53 Z` may place the bit's tip, with the offset, not the spindle:
    with the Tool Offset On/Off toggle on (7.3.1, p. 7-5), the spindle
    would stop the offset higher than the value, past the top of the
    travel if the offset is larger than the gap, or lower with a negative
    offset (10.7.14, p. 10-23, provides `G44` for negative table entries).
    A forum report, not evidence, describes a `G53 Z` going higher with an
    offset set (<https://www.machsupport.com/forum/index.php/topic,23124.10.html>).
  - Machine Z after homing is a setting. 7.2.2 (p. 7-4): machine zero is
    set to given values, "frequently 0.0", and "The Z home switch is
    generally set at the highest Z position"; with Auto Zero the DRO is set
    to the Home Off. value instead (5.6.1.2, p. 5-18).
  - Soft limits apply "only when switched on using the Software Limits
    toggle button" (5.6.1.3, p. 5-19), and nothing in the manual stops a
    program on a machine that was not referenced.
  - 10.1.10 (p. 10-6) warns to "check very carefully the system's
    response to changing units while tool and fixture offsets are
    loaded", and 10.7.10 (p. 10-20) keeps `G28`'s home "in unspecified
    length units", so the inch lift is not proven either.

  The Mach3 wiki returned HTTP 500 again on 2026-10-21.
- **UCCNC** ([UM], manual 1.0047, cited under "UCCNC" below). 4.1.1 "Move
  in Machine Coordinates : G53" (p. 58-59) gives `G1 G53 X… Y… Z…` "(or
  use G0 instead of G1)", "G53 is not modal", and the error without
  `G0`/`G1`; the modal group table (p. 50) puts it in group 0. But:
  - Nothing says what a `G53` move does with the tool offset. 3.10
    "Offsets" (p. 42-43) has "the Current coordinates which is the Machine
    coordinates substracted with the Work offsets" and a separate "Tool
    offset", and "Clearing the tool offset adds the tool offset to the
    Current coordinates".
  - Nor with scaling: `G51` scales "All motion commands including linear
    and circular motion commands", and "In case of negative scale factors
    the axis gets mirrored" (p. 58), while `G68` rotation says it rotates
    "all of the motion commands ..., except the movements in the absolute
    coordinate system (G53)" (p. 59). A `G51 Z` left set would scale, or
    flip, the lift.
  - Machine Z after homing is a setting: "Write offset on Homing ...
    sets the coordinate to write to the axis position DRO when a homing
    action is executed", and the homing direction is the "Direction
    positive" checkbox (3.1, p. 17). There is no convention to check a
    value against.
  - Soft limits are optional ("Enable softlimits", 3.6, p. 35), and
    when on the axis stops when "the softlimits coordinate is reached"
    (p. 40), rather than the move being refused before it starts.
- **Generic** ([NIST] 3.5.12 defines `G53`; 3.2.2 the absolute
  coordinate system). The definition is for controllers that are not
  listed, so there is no controller whose homing, machine Z or offsets
  could be checked. It stays `null` for good.

## Manual spindle control

With the project's `spindle_control: "manual"` the program sends no `M3`, `M5`
or `S` word. After any tool change (see "Tool changes" above) it
pauses with
`M0 (MSG, Turn the router ON. Speed {rpm} RPM. Resume to start cutting.)`
before each tool's first cut, and retracts to safe Z and pauses with
`M0 (MSG, Turn the router OFF.)` before a tool change and at the end. With `"m6"`, a later
tool has two stops before it cuts, `M6` and the router-on pause, with a
retract between them: the router
starts only after the bit has been lifted from the Z zero the user set.
Checked on
2026-10-16 against each controller's source:

- **The pause is reliable on both.** `M0` syncs the planner
  (`protocol_buffer_synchronize`), then enters feed hold, and resumes only on
  cycle start (`~` or the sender's Resume button). GRBL `grbl/gcode.c`,
  "[21. Program flow]" (`EXEC_FEED_HOLD`); grblHAL `gcode.c`, the same
  section (`ProgramFlow_Paused`). So the pause is always `M0`, never the
  definition's `pause_command`: `M1` is an optional stop the controller may
  skip.
- **The message is not.** GRBL has no message support: its `gcode.c` says
  "[1. Comments ]: MSG's NOT SUPPORTED. Comment handling performed by
  protocol.", and the comment is stripped before parsing. The user sees the
  text only if the sender shows the line it paused on. grblHAL turns a
  `(MSG, text)` comment into a `[MSG:text]` report to the sender
  (`gcode.c`, `gc_output_message`), unless the driver disables message
  handling. So the message is written as a `( )` comment in both dialects,
  even where the definition's comments are `;`: grblHAL reports it, and GRBL
  ignores it harmlessly.
- How each sender (gSender, UGS, CNCjs, ioSender) shows an `M0` pause and
  its message is not verified; #17 checks it on a real machine. Because the
  message may not be shown, `Program::pauses` lists every pause with its line
  and message for the CLI to print.

Sources:

- GRBL v1.1: `gnea/grbl` `README.md`, `grbl/gcode.c`, `grbl/serial.c`,
  `grbl/protocol.c`, `grbl/config.h`, `grbl/system.c`; wiki pages "Grbl
  v1.1 Commands", "Grbl v1.1 Interface", "Grbl v1.1 Configuration".
- grblHAL: `grblHAL/core` `gcode.c`, `grbl.h`, `config.h`, `protocol.c`,
  `machine_limits.c`, `tool_change.c`, `settings.c`, `system.c`; wiki pages
  "Manual, semi-automatic and automatic tool change", "Manual tool change
  protocol", "Changes from grbl 1.1".

Still needs a check on a real machine: the sender's handling of comments,
`$32` laser mode off, `$30` at or above the requested RPM, and spindle
spin-up time: the bundled 3 s dwell may be too short for a large spindle or
VFD ramp; raise `spindle_on_dwell_s` in the project if so.

## Comments on grblHAL and GRBL (`grblhal/v2.json`, `grbl/v2.json`)

Version 1 opens the program with `( {programName} )` (grblHAL) and
`; {programName}` (GRBL), so the project name, which is user text, is the
first thing in a comment. Version 2 is version 1 with that one line
changed to `( Project: {programName} )` and `; Project: {programName}`,
as on the slice 17 definitions (see the rules below). It is a new version,
not an edit, because it changes emitted bytes ("Versions" above). A
project that names version 1 keeps it until the user runs
`export --post <id>`.

Checked on 2026-10-21 against `grblHAL/core` at commit
`4ec1ae44b857a70d2f9298344feac4b43ed0eb6b` (master that day) and
`gnea/grbl` at `bfb67f0c7963fe3ce4aaf8a97f9009ea5a8db36e` (master, v1.1h):

- **grblHAL acts on four comment keywords.** `gc_normalize_block`
  (`gcode.c` 1098-1175) passes the text of each `( )` comment to
  `grbl.on_process_gcode_comment` (1141), then checks it for `MSG,`
  (1146, reported to the sender), then passes it to
  `grbl.on_gcode_comment` (1160). With expressions enabled
  (`NGC_EXPRESSIONS_ENABLE`), the first hook is `ngc_process_comment`
  (`grbllib.c` 281), which acts on `DEBUG,` and `PRINT,` (`ngc_expr.c`
  1087, 1093), and `ngc_flowctrl_init` (`gcode.c` 851) installs a second
  hook that on `ABORT,` reports the text as an error and returns
  `Status_UserException`, which stops the program (`ngc_flowctrl.c`
  356-366, 379-380). A plugin may hook either function as well.
- **Each check is a case-insensitive prefix match on the comment's text,
  with no whitespace skipped** (`strncasecmp(comment, ...)`). The line
  reader strips only leading whitespace and control characters
  (`protocol.c` 292-293), so the space after `(` reaches the checks. So
  grblHAL's own checks do not match a version 1 header, `( MSG, x )`,
  whose text starts with a space; a plugin that trims the text might.
  Version 2 does not rely on that space: its comment text starts with
  `Project:`, which is none of the keywords, whatever the name.
- **A `;` comment is never interpreted by grblHAL.** A line whose first
  character is `;` is dropped before any comment is looked at (`gcode.c`
  1106-1109), and a later `;` ends the line (1120-1124). So
  `; Project: {programName}` does nothing on grblHAL, which runs GRBL
  programs too.
- **GRBL 1.1 interprets no comment.** Its line reader throws away every
  character inside `( )` and after `;` (`grbl/protocol.c` 113-133), and
  `grbl/gcode.c` says "MSG's NOT SUPPORTED". The GRBL change keeps the two
  dialects alike and the rule checked by one test.
- `:` is not a real-time command on either controller, so the new text
  adds nothing the emitter has to filter.

`post::user_text_never_starts_a_comment` checks the latest version of
every definition; `post::grbl_v2_project_comment_opens_with_fixed_text`
checks that version 2 differs from version 1 only in that line.

## Header modal state (`grblhal/v3.json`, `grbl/v3.json`)

Versions 1 and 2 set `G90`, `G17`, `G94`, the units and the work
coordinates, and cancel no other mode (#73). A canned-cycle motion mode or
cutter compensation left by MDI, or by a program stopped without
`M2`/`M30`, would survive into the job. Version 3 is version 2 with two
header lines added after `G94`: `G80`, then `G40` (#279). It is a new
version, not an edit, because it changes emitted bytes ("Versions"
above); a project that names version 1 or 2 keeps it until the user runs
`export --post <id>`.

Checked on 2026-10-21 against `grblHAL/core` at commit
`4ec1ae44b857a70d2f9298344feac4b43ed0eb6b` and `gnea/grbl` at
`bfb67f0c7963fe3ce4aaf8a97f9009ea5a8db36e` (v1.1h), the commits cited
above. Line numbers are at those commits; `gcode.c` is the file unless
another is named.

| Code | grblHAL | GRBL | Decision |
| --- | --- | --- | --- |
| `G80` | 1592-1597: sets motion mode `None` (80) and clears `canned_cycle_active`. Canned cycles `G73`, `G81`-`G86`, `G89` exist (1613-1620), so a cycle mode can be left by MDI or by a program stopped without `M2`/`M30`; program end sets motion `G1` and clears it (5031-5033). Its only error is an axis word on a line in `G80` mode (3335-3340, "Axis word are programmed while G80 is active"); the header line has none, and the next motion line carries `G0` or `G1`. | 169-171 with `gcode.h` 77 (`MOTION_MODE_NONE 80`): sets motion mode none. GRBL has no canned cycles ("Not supported: Canned cycles", 1137-1139; "group 1 = {G81 - G89}", 1150), so it cancels nothing; its only error is the same axis-word rule (646-649). | Added on both. Harmless on both, useful on grblHAL, and a GRBL program also runs on grblHAL. |
| `G40` | 1662-1668: always accepted ("When cutter comp is not supported G40 still is since it often appear in g-code program headers to setup defaults"). With `CUTTER_COMP_ENABLE` (default `Off`, `config.h` 226-227) it turns compensation off; "A standalone G40 is modal-only" (2853), and in a block while a canned cycle is active it fails with `Status_CutterCompConflict` (2855-2861), so it is written after `G80`, on a line of its own. Program end also turns compensation off (5040-5043). | 203-208 ("Only here to support G40 commands that often appear in g-code program headers to setup defaults") and 483-486 ("Grbl supports G40 only for the purpose to not error when G40 is sent with a g-code program header"): accepted, does nothing. | Added on both, after `G80`. |
| `G49` (cancels `G43.1`) | 1670-1677 and 969-971: sets the tool length offset to 0. The offset survives program end (groups 8 and others "do not reset", 5023-5026) and a soft reset (`gc_init` keeps it, 789-793), and the tool-change modes that touch off set one (`tool_change.c` 81, 345-346). But `G10 L20`, which sets work zero and which senders' "zero Z" sends, subtracts the active offset: "WCS = MPos - G92 - TLO - WPos" (3095-3098). | 209-222 and 984-993: sets the offset to 0. It survives program end (1092-1095) but not a reset (`gc_init` clears all state, 42-44). `G10 L20` and `G92` subtract it (550-553, 568-571). | **Not added on either.** If an offset was active when the user set Z zero, it is part of that zero, and `G49` would move every Z by it, down when it was positive. The program leaves it alone, and `export` prints for every grblHAL and GRBL program: "This program does not change the tool length offset (G43.1). If your sender sets one, set it before you set Z zero." |
| `G43`, `G43.2` | 1678-1681: need a tool table (`grbl.tool_table.n_tools`; `N_TOOLS` defaults to 0, `config.h` 548). | 218-220: only `G43.1`; any other `G43.x` is unsupported. | Not added. DreamCarve writes no tool table ("No `G43 H`" below). |

The emitter already writes a header line that only sets modal state again
after every stop that the program moves after (#55), in header order, so
`G80` and `G40` come back after an `M6` and after a manual-spindle `M0`
(`emit::setup_after_stop_repeats_g80_g40`). After a stop it writes the next
motion word in full, so the first move after each `G80` carries `G0` or
`G1` (`emit::first_motion_after_g80_has_motion_word`). The safety pass
already accepts `G40` and `G80` in any program (#154).

`post::grbl_v3_header_cancels_modes` checks that version 3 is version 2
with `G80`, `G40` after `G94`; `post::no_header_cancels_tool_length_offset`
checks that no version of either has `G49` or `G43`.

## Rules for the slice 17 definitions

LinuxCNC, Mach3, UCCNC and generic were checked on 2026-10-20 and
2026-10-21, line by line, against each controller's own documentation or
source (`AGENTS.md`, "Reference implementation"), then against the safety
rules. PureCutCNC's file was the starting point, not the evidence. Where a
document is silent or ambiguous, the definition takes the conservative
setting: plain moves rather than a canned cycle, and no `M6`.

Choices that apply to all four:

- **No `M6`, so `"m6"` mode is refused.** DreamCarve's `"m6"` program
  stops at `T<n> M6` and asks the user to fit the bit and set Z zero
  (#43, #57). No new controller documents a stop where the user can do
  that: see each section. Each tool run is a program of its own instead
  (`"separate_programs"`, #95). Each definition's tool change is `M5`,
  `M0`. It is never written: `emit` refuses a second tool in one program
  on a definition without `M6`.
- **No `G43 H`, and since version 2 no `G49`.** A tool length offset needs
  a tool table DreamCarve does not write. The user sets Z zero with each
  bit, as on grblHAL. Version 1 of each header cancelled any offset with
  `G49`; version 2 leaves the offset alone, because the zero the user set
  includes it (see "Tool length offset at touch-off", and for grblHAL and
  GRBL "Header modal state").
- **User text never opens a comment.** LinuxCNC acts on a comment that
  starts with a keyword: `(MSG,`, `(DEBUG,`, `(PRINT,`, `(LOG,`,
  `(LOGOPEN,file)`, which truncates the file, and `(PROBEOPEN file)`
  (LinuxCNC G-code overview, sections "Messages", "Probe Logging",
  "Logging", "Debug Messages", "Print Messages",
  <https://linuxcnc.org/docs/stable/html/gcode/overview.html#gcode:messages>).
  A project named `LOGOPEN,x` would otherwise write `( LOGOPEN,x )`. So
  the first header comment is `( Project: {programName} )`, not
  `( {programName} )`. `post::user_text_never_starts_a_comment` checks it
  on the latest version of every definition. grblHAL and GRBL got the same
  header in version 2 (#171; see "Comments on grblHAL and GRBL").
- **`(MSG, ...)` pauses.** DreamCarve's manual-spindle pauses are
  `M0 (MSG, ...)`. LinuxCNC and Mach3 show the message. UCCNC documents no
  `MSG`; RS274/NGC says messages "should be displayed" (3.3.4). Where the
  message is not shown, `export` still lists every pause.
- **Header modal codes.** `G40` and `G80` (and, in version 1, `G49`)
  only cancel modes DreamCarve never sets. `G91.1` selects incremental arc centres, which is
  how DreamCarve writes `I` and `J`. The safety pass accepts all four in
  any program, and `G90.1` in none (#154). Since version 3, Mach3 and
  UCCNC also cancel scaling (`G50`) and rotation (`G69`); the safety pass
  accepts those two only from a definition whose header has them (see
  "Scaling and rotation"). Each line of the header is
  written again after every pause, with the units and WCS lines (#55).

## Tool length offset at touch-off (version 2 of LinuxCNC, Mach3, UCCNC)

The #73 review found that on grblHAL and GRBL the work zero a user sets
with `G10 L20` includes the active tool length offset, so `G49` at program
start would move every Z by it. Those headers never had `G49`. The
question for LinuxCNC, Mach3 and UCCNC, whose version 1 headers have it
(#286): if the user sets Z zero while an offset is active, does `G49`
move Z relative to that zero? Each was checked on 2026-10-21. The rule
was conservative: unless the documentation shows `G49` is harmless there,
it is removed.

- **LinuxCNC: it moves Z.** The documentation does not say. The G-code
  reference, `#gcode:g10-l20`, says only that `G10 L20` sets the offset
  "to a calculated value that makes the current coordinates become the
  given value". `#gcode:g49` says only that `G49` "cancels tool length
  compensation". The tool compensation page,
  <https://linuxcnc.org/docs/stable/html/gcode/tool-compensation.html>,
  "Touch Off", is silent on an offset already in effect. The interpreter
  source on branch `2.9`, at `a33293f46575c809e082e0806e79ab996f982513`,
  settles it:
  - `interp_convert.cc` L2447 gives the machine position as
    `current_z + axis_offset_z + origin_offset_z + tool_offset.tran.z`.
  - `G10 L20` (L4263, L4325) takes `cz` from `find_current_in_system`
    (`interp_find.cc` L467-510), which starts from `current_z`, the
    position with the tool offset already taken out. It does not use
    `find_current_in_system_without_tlo`, which `G10 L10`/`L11` use
    (L4030). So the new G5x Z is machine Z − offset − G92 − the given
    value.
  - AXIS's Touch Off sends exactly that `G10 L20`
    (`src/emc/usr_intf/axis/scripts/axis.py` L2790).
  - `G49` sets the offset to 0 and adds the old one to `current_z`
    (`interp_convert.cc` L5793).

  From then on, every programmed Z is reached with the tip one offset
  lower than the zero the user touched off, when the offset is positive.
  `M2` does not reset `G43`/`G49` ([M] `#mcode:m2-m30` lists what it
  resets), so an offset applied by a tool-setter routine or MDI is still
  active when the program starts.
- **Mach3: it moves Z, and the manual does not say otherwise.**
  *Using Mach3Mill* 1.84 (above, [MILL]):
  - 10.1.4 "Controlled Point" (p. 10-4): the point is moved "out along
    the spindle axis by specifying some positive amount for the tool
    length offset".
  - 7.2.1 (p. 7-3): "The work offset values are always added [to] the
    numbers in the axis DROs (i.e. the current coordinates of the
    controlled point) to give the absolute machine coordinates". Zeroing
    an axis DRO updates the work offset "so the controlled point is
    referred to by the value now in the axis DRO" (p. 7-4).
  - 6.2.11.1 (p. 6-10): Set Z "will set up the Z value of the current
    work offset so that the tool is at the given height".
  - 7.3.1 (p. 7-5): with a tool's offset switched on, "the Z axis DRO
    will read 0.0", and the offsets are switched on and off "in the part
    program (T word, M6, G43 and G49)".
  - 10.1.11 (p. 10-6): the current position numbers are adjusted, with
    no motion, when the "Tool length offset is changed".

  So a zero set with the Tool Offset On/Off toggle on includes the
  offset, and `G49` moves the controlled point back by it. 6.6.2 still
  advises a program to include `G49`, and 10.7.14 says only "To use no
  tool length offset, program G49". Neither says it is safe after such
  a zero.
- **UCCNC: the manual does not establish it is harmless.** [UM] (below):
  - 3.10 "Offsets" (p. 42-43): the "Tool offset ... is the tool length
    compensation", and "Clearing the tool offset adds the tool offset to
    the Current coordinates", so the current coordinates include it.
  - 3.11.1 (p. 43): "The tool offset can be cleared programming G49".
  - 4.1.1 "Tool Length Offsets : G43, G44 and G49" (p. 57-58): "To
    cancel the tool length offset compensation, program G49."
  - 4.3.4 and 4.3.5 (p. 72): the axis zero buttons and the offsets.

  The manual does not say whether zeroing an axis with a tool offset in
  force takes the offset into account. If it does, as the current
  coordinates do, `G49` moves Z by the offset.

So version 2 of each is version 1 with `G49` removed from the header
line, and nothing else changed (`post::linuxcnc_v2_header_has_no_g49`,
`mach3_v2_…`, `uccnc_v2_…`). No line of any definition sets an offset
(`post::no_definition_has_g43`), and version 2 has no `G44` or `G49`
either. So the offset in force when the user set Z zero, if any, stays
in force for the whole program, and the zero means what it meant at
touch-off. `G40` and `G80` stay: they cancel modes DreamCarve never uses,
and neither affects where Z is. A project that names version 1 keeps it,
byte for byte, until `export --post <id>`
(`cli::linuxcnc_v1_project_still_exports_byte_identically`).

## Scaling and rotation (version 3 of Mach3 and UCCNC)

Mach3 and UCCNC scale (`G51`) and rotate (`G68`) every coordinate a
program writes, and keep both until they are cancelled. A `G51 Z-1` left
by MDI or by an earlier program mirrors every Z, so a retract becomes a
plunge; `G51 X2` doubles the part. The safety pass reads the program as
written, so it cannot see either. Versions 1 and 2 cancel neither (#312).
Version 3 of each is version 2 with two header lines added right after the
modal line: `G50`, then `G69`. It is a new version, not an edit, because
it changes emitted bytes ("Versions" above); a project that names version
1 or 2 keeps it until the user runs `export --post <id>`. Checked on
2026-10-21:

| Code | Mach3, [MILL] | UCCNC, [UM] | Decision |
| --- | --- | --- | --- |
| `G51` | 10.7.15 (p. 10-23): "To define a scale factor which will be applied to an X, Y, Z, A, B, C, I & J word before it is used program G51 X~ Y~ Z~ A~ B~ C~". 10.1.3 "Scaling input": "mirror images to be created - by use of negative scale factors"; 6.2.2.4: "If a scale factor (other than 1.0) is set then it is applied to coordinates when they appear in G-code ... Negative values mirror the coordinates about the relevant axis." The Scale DRO shows and sets it. | 4.1.1 (p. 58): "In case of negative scale factors the axis gets mirrored", and "All motion commands including linear and circular motion commands are scaled with the defined scale factor". | Never written, and refused by the safety pass on every definition. |
| `G50` | 10.7.15 (p. 10-23): "To reset the scale factors of all axes to 1.0 program G50"; figure 10.4, "Reset all scale factors to 1.0". It takes no words. 10.1.3: "The offsets stored in tool and fixture tables are not scaled before use", so it changes no offset. | 4.1.1 (p. 58): "To reset the scale factor to value 1 on all XYZABC axes program G50. The command has no parameters." Modal group 16, `G50`/`G51` (table, p. 50). | **Added** on both, on a line of its own. |
| `G68` | 10.7.20 (p. 10-24): "Program G68 A~ B~ I~ R~ to rotate the program coordinate system", about a centre in the current coordinate system "including all work and tool offsets"; with `I` the angle adds to the rotation already set. | 4.1.1 (p. 59): "When the rotation is enabled all of the motion commands are rotated, except the movements in the absolute coordinate system (G53)." | Never written, refused everywhere. |
| `G69` | 10.7.20 (p. 10-24): "Program G69 to cancel rotation." No words; figure 10.4, "Rotate program coordinate system". | 4.1.1 (p. 60): "To reset the rotation of the coordinate system program G69. The command has no parameters." Modal group 17, `G68`/`G69` (table, p. 50). Its errors (p. 59) are for `G18`/`G19` while rotation is on, and threading; the header's plane is `G17`. | **Added** on both, after `G50`. |
| End of program | 10.8.1 (p. 10-33) lists what `M2`/`M30` may reset, depending on Config > Logic: offsets, plane, distance mode, feed mode, overrides, cutter compensation, spindle, motion mode, coolant. Neither scaling nor rotation is on the list. | 4.1.2 (p. 65): `M30` stops and rewinds and names no reset. 3.6 (p. 35): "Reset on file load G68 and G51: If these checkboxes are checked cancels the G68 coordinate system rotation and resets the G51 scale factors to 1 prior to loading a new g-code files." A box the profile may leave unticked, and it acts on file load, not on a mode set by MDI after it. | The program cancels both itself. |

Neither code moves the machine: each sets a mode back to the identity and
takes no axis words. Mach3's modal group table (10.6, figure 10.3) lists
neither, so each is on a line of its own rather than on the modal line.
After them the program's first motion line, as after any header, carries
absolute coordinates (`G90`), so where the current point was under the old
scale or rotation does not matter. They do cancel a scale or rotation the
user set on purpose, as `G80` and `G40` cancel modes on grblHAL: a
DreamCarve program is cut at the size and angle of the project, and the
post-processors chapter says so.

The emitter writes the header's lines that only set modal state again after
every stop that the program moves after (#55), so `G50` and `G69` come back
after each manual-spindle `M0` (`emit::setup_after_stop_repeats_g50_g69`).
The safety pass accepts `G50` and `G69` only from a definition whose header
writes them, and `G51` and `G68` from none (`safety::g50_g69_accepted`):
LinuxCNC and RS274/NGC lack them (below), and a code the safety pass has
not checked against a definition's controller is refused. Even there it
accepts each only as `emit` writes it: alone on its line (a line number
aside), and only in the header or in the setup after a stop, before the
next move or spindle start. With a value word (`G50 X0`) it would be a
different command on some dialects, which a check that read it as a
cancel would let through, so the export fails with
`ExportError::MisplacedSetupWord` (`safety::g50_g69_only_where_emit_writes_them`).

Not added elsewhere:

- **LinuxCNC** has no scaling or rotation codes. In the interpreter on
  branch `2.9`, at `a33293f46575c809e082e0806e79ab996f982513` (the commit
  "Tool length offset at touch-off" cites), `interp_array.cc` L108 and
  L117 give `_gees[500]`, `[510]`, `[680]` and `[690]` as `-1`, and
  `read_g` in `interp_read.cc` L597-598 fails such a code with
  `NCE_UNKNOWN_G_CODE_USED`. The G-code reference ([G]) has no `G50`,
  `G51`, `G68` or `G69` either. So `G50` or `G69` would stop a LinuxCNC
  program; they are not written. (A configuration may `REMAP` a G-code,
  `interp_read.cc` L587-593, but that is the user's own code.) LinuxCNC rotates XY only
  through the work offset (`G10 L2 R`, [G] `#gcode:g10-l2`), which is part
  of the zero the user set, as the tool length offset is.
- **Generic RS274/NGC**: [NIST] table 4 (modal groups) and table 5 (G
  codes) have none of the four, and "Any input not explicitly allowed is
  illegal" (3.3). A controller that follows the report rejects them.
- **GRBL 1.1** has none of the four: `grbl/gcode.c`, at the commit
  "Header modal state" cites, has no case for them, and the G-word
  `default` case (233) fails them with `STATUS_GCODE_UNSUPPORTED_COMMAND`.
- **grblHAL has `G50` and `G51`, and no `G68` or `G69`.** At the commit
  "Header modal state" cites, `gcode.c` 1766-1770 reads both into modal
  group 11, Mach3 style by default (`MACH3_SCALING 1`, 50-51; the scaling
  itself 2740-2800, applied to axis words 2802-2816). Program end does not
  reset it (5021-5053 list what it resets); a soft reset (`gc_init`, 822)
  and `G28`/`G30` (4644) do. So grblHAL has the same hazard. It was out of
  this change, which is Mach3 and UCCNC (#312); version 4 of grblHAL
  writes `G50` (#316, "Scaling on grblHAL" below). `G68` is not a grblHAL
  code (the G-word `default`, 1781).

`post::mach3_v3_header_cancels_scaling_and_rotation` and
`post::uccnc_v3_header_cancels_scaling_and_rotation` check that version 3
is version 2 with `G50`, `G69` after the modal line;
`post::scaling_and_rotation_words_only_where_supported` checks that no
other version has any of the four, but for grblHAL version 4's `G50`. A
project that names version 2 exports its old bytes
(`cli::mach3_v2_project_still_exports_byte_identically`,
`cli::uccnc_v2_project_still_exports_byte_identically`).

## Scaling on grblHAL (`grblhal/v4.json`)

grblHAL scales (`G51`) every axis word a program writes and keeps the
scale until it is cancelled. Program end does not cancel it. A `G51 Z-1`
typed in a sender's MDI box mirrors every Z of the next program, so a
retract becomes a plunge. `G51 X2` doubles the part. Versions 1 to 3
cancel nothing (#316). Version 4 is version 3 with one header line added
right after `G40`: `G50`. It is a new version, not an edit, because it
changes emitted bytes ("Versions" above). A project that names version 1,
2 or 3 keeps it until the user runs `export --post grblhal`.

Checked on 2026-10-21 against `grblHAL/core` at commit
`4ec1ae44b857a70d2f9298344feac4b43ed0eb6b`, the commit "Tool changes"
cites, which was still master that day. Line numbers are at that commit,
and `gcode.c` is the file unless another is named. This is a reading of
the source. No machine was run.

| Question | grblHAL source | Decision |
| --- | --- | --- |
| Is `G50` there? | 1766-1770: `case 50: case 51:` sets `axis_command = AxisCommand_Scaling`, sets modal group 11 and sets `scaling_active = int_value == 51`. Neither the case nor the scaling step (2739-2800) is behind a build option: the `#if` blocks before the case close by 1751, and the next opens at 1772. `MACH3_SCALING` (50-51, default 1) only picks how `G51` reads its words (2749-2797). `G50` takes the same path either way: `set_scaling(&gc_block.modal, 1.0f)` (2798-2799). | Every build has it, so no opt-in version is needed. GRBL 1.1 lacks it (`grbl/gcode.c` 233, "Scaling and rotation"), so `grbl` stays at version 3. |
| What does it change? | `set_scaling` (220-239) sets every axis factor to 1, the Mach3 origin to 0 (228-230) and `scaling_active` to false (233). It touches no work offset, `G92` offset or tool length offset. | Harmless. |
| Does it move? | It takes the block's axis-command slot, so the line is no motion. A move runs only when `axis_command == AxisCommand_MotionMode` (4695). | Moves nothing. |
| Does it take words? | It uses none. An axis word on its line fails in `G80` mode with `Status_GcodeAxisWordsExist` (3335-3340), and in any other mode is dropped, because an axis command is set (3983-3984). Any other value word fails with `Status_GcodeUnusedWords` (3986-3987). | Written alone on its line. The safety pass refuses it with any other word (#312's rule). |
| Modal group, sharing a line | Group 11 (`gcode.h` 791, "[G50,G51] Scaling"). Only one per group per line (1789-1790), so it could sit on a line with `G90` or `G21`. But it sets `axis_command` without checking it (1767), while `G10`, `G28`, `G30`, `G92`, `G0`-`G3`, `G33`, `G38`, the canned cycles and `G43.1` refuse one already set (1536-1538, 1559-1616, 1682-1684). `G1 X5 G50` would drop the move, and `G50 G1 X5` would fail. | On a line of its own, not on a modal line. |
| When does it fail? | With `CUTTER_COMP_ENABLE` (default `Off`, `config.h` 226-227) and compensation on, with `Status_CutterCompConflict` (2742-2745). | After `G40`, which turns compensation off ("Header modal state"). |
| What resets a scale? | Program end does not: `M2`/`M30` reset motion, plane, distance, feed mode, cutter compensation, WCS, coolant, spindle and overrides (5021-5053). A soft reset does (`gc_init`, 822), and so do `G28`/`G30` (4644). | The program cancels it itself. |
| Rotation | No `G68`/`G69`: the G-word switch has no case for them, and its `default` (1781) fails them with `Status_GcodeUnsupportedCommand`. | Not written. |

**`G50` does not cancel every scale.** `set_scaling` assigns `changed`
on each pass of its loop rather than OR-ing it (226). The loop counts
down to the X axis, so the result says only whether X's factor changed.
`G50` passes that result on as `scale_changed` (2799), and the parser
copies the cleared factors into the machine's state only when
`scale_changed` is set (4475-4482). So `G50` cancels a scale that
includes X (`G51 X2`, `G51 X2 Y2 Z2`, `G51 X-1 Z-1`). It does nothing to
one that leaves X at 1, such as `G51 Z-1` or `G51 Y-1`. grblHAL reports
the scale state: `$G` ends with `G50`, or `G51:` and the scaled axes
(`report.c` 816-821), and the real-time report has `|Sc:` and the
scaled axes (`report.c` 1565-1568). A soft reset clears every factor,
because `gc_init` calls `set_scaling` on the machine's state directly
(822). So the post-processors chapter tells the user to soft-reset after
any `G51` in MDI, and to check `$G`. `export` says so too, once per
export, for a grblHAL definition whose header writes `G50` (#320;
`dc_gcode::scaling_note`, `post::scaling_note_only_for_grblhal_with_g50`,
`cli::export_grblhal_v4_prints_scaling_note`,
`cli::export_without_g50_prints_no_scaling_note`). The note is printed,
not written, so no program changes. Once a grblHAL commit with the loop
fixed is checked, the note can name the first version that has the fix.

Version 4 still writes `G50`. It clears every scale that touches X. It
can do no harm: with no scale active it changes nothing, and it moves
nothing. It also clears the rest once grblHAL fixes the loop. The
alternatives were worse. `G51 X-1` before `G50` would force the copy,
but it writes a scale. On a build with `MACH3_SCALING` 0, `G51 X-1`
reads as a centre with no factor and fails (2767-2768). And if anything
stopped between the two lines, X would be left mirrored. `G28` and `G30`
also reset the scale, but they move the machine.

The emitter writes the header's lines that only set modal state again
after every stop that the program moves after (#55). So `G50` comes back
after an `M6` and after a manual-spindle `M0`, after `G40` as in the
header (`emit::setup_after_stop_repeats_g50_g69`). The safety pass accepts
`G50` from a definition whose header writes it, here version 4. It
accepts it only alone on its line, and only in the header or the setup
after a stop (#312). It refuses `G69` on every grblHAL version, and `G51`
on every definition (`safety::g50_g69_accepted`,
`safety::grblhal_v4_g50_only_where_emit_writes_it`).

`post::grblhal_v4_header_cancels_scaling` checks that version 4 is
version 3 with `G50` after `G40`.
`post::scaling_and_rotation_words_only_where_supported` checks that no
other grblHAL or GRBL version has `G50`. A project that names version 3
exports its old bytes (`cli::grblhal_v3_project_still_exports_byte_identically`,
`tests/expected/coaster-grblhal-v3.nc`), and `export --post grblhal`
adds only the `G50` line (`cli::grblhal_v3_project_upgrades_to_v4`).

## LinuxCNC (`linuxcnc/v1.json`, `linuxcnc/v2.json`)

Version 2 is version 1 without `G49` (see "Tool length offset at
touch-off"). Checked against the LinuxCNC 2.9.10 documentation (the "stable" pages,
updated 2026-10-17) and the source on branch `2.9`, with `master` at
`3a1c48a1eeb8cbeaf47b00c6e2dd815cff81b1f6` (2.10.0~pre2) where it differs.

- [G] G-code reference, <https://linuxcnc.org/docs/stable/html/gcode/g-code.html>
- [M] M-code reference, <https://linuxcnc.org/docs/stable/html/gcode/m-code.html>
- [O] G-code overview, <https://linuxcnc.org/docs/stable/html/gcode/overview.html>
- [TC] `hal_manualtoolchange(1)`, <https://linuxcnc.org/docs/stable/html/man/man1/hal_manualtoolchange.1.html>
- [SRC] `src/emc/rs274ngc/` in <https://github.com/LinuxCNC/linuxcnc>

| Line | Source | Why |
| --- | --- | --- |
| `( Project: {programName} )`, `( Generated by DreamCarve on {date} )` | [O] `#gcode:comments`: "Comments can be embedded in a line using parentheses ()" | One comment per line; LinuxCNC interprets only the last comment of a line. User text never comes first (see the rules above). |
| `G90 G17 G40 G49 G80 G94` (v1) | [G] `#gcode:g90-g91`, `#gcode:g17-g19.1`, `#gcode:g40` ("It is OK to turn compensation off when it is already off"), `#gcode:g49` ("cancels tool length compensation"), `#gcode:g80`, `#gcode:g93-g94-g95`; [O] `#gcode:best-practices`, whose mill preamble is `G17 G20 G40 G49 G54 G80 G90 G94` | Absolute distance, XY plane, no cutter compensation, no tool length offset, no canned-cycle motion, feed per minute. A previous program or MDI may leave any of them set. `G40`'s errors (an arc as the next move) apply when compensation was on; DreamCarve's next move is a `G0`. |
| `G90 G17 G40 G80 G94` (v2) | As v1, without `#gcode:g49` | The best-practices preamble assumes a program that applies its own offset with `G43` after `M6`. DreamCarve writes none, so `G49` would cancel the offset the user's Z zero includes (#286, "Tool length offset at touch-off"). |
| `G91.1` | [G] `#gcode:g90.1-g91.1`: "G91.1 Returns I, J & K to their default behavior"; [G] "Center Format Arcs": "Incremental Arc Distance Mode is default"; [SRC] 2.9 `rs274ngc_pre.cc` L1171 | DreamCarve writes `I`, `J` from the arc's start. `G90.1` is modal and not reset by `M2` ([M] `#mcode:m2-m30` lists what is), so a previous program could leave it on. |
| `{unitsCommand}`: `G21`, `G20` | [G] `#gcode:g20-g21`: "a good idea to include units in the preamble" | Millimetre or inch program. |
| `{wcsCommand}`: `G54` | [G] `#gcode:g54-g59.3`: "G54 - select coordinate system 1" | S5. |
| `work_coordinates.machine_command`: `G53` | [G] `#gcode:g53`; [SRC] `interp_find.cc`, `interp_check.cc` (see "Machine-coordinate moves") | Written only as the tool-change lift, `G53 G0 Z<v>`, when the project sets `heights.tool_change_machine_z_mm` (#306). |
| `( Operation {operationIndex}: {operationName} )`, `( Tool {toolNumber}: {toolName} )` | [O] `#gcode:comments` | Comments for the user; the name is not first in the comment. `{toolNumber}` is the tool's `number` when set, otherwise its place in the project's tool list, as on every definition (#120). |
| `G0`, `G1`, `G2`, `G3` | [G] `#gcode:g0`, `#gcode:g1`, `#gcode:g2-g3` | Arcs in centre format; the radius check, "(.05 inch/.5 mm) OR ((.0005 inch/.005mm) AND .1% of radius)", is GRBL's, which the emitter already meets. |
| `M3`, `S` | [M] `#mcode:m3-m4-m5`: "start the selected spindle clockwise at the S speed" | Spindle on (S4). Never `M4`. |
| `G4 P{seconds}`, `"units": "seconds"` | [G] `#gcode:g4`: "P - seconds to dwell (floating point)" | Spin-up wait, 3 s by default. LinuxCNC waits for the spindle only where the configuration drives `spindle.N.at-speed`: "Motion will pause until this pin is TRUE ... before the first feed move after each spindle start or speed change" (`motion(9)`, <https://linuxcnc.org/docs/stable/html/man/man9/motion.9.html>). Most hobby configurations do not. |
| `M5` (footer, tool change) | [M] `#mcode:m3-m4-m5` | S4: the footer stops the spindle; `M2` does too, but S4 is checked on the text. |
| `M0` (tool change, never written) | [M] `#mcode:m0-m1`: "pause a running program temporarily" | See the rules above. |
| `M2` | [M] `#mcode:m2-m30`: "M2 - end the program"; both reset G54, G17, G90, G94, G40, M5, G1, M9 | Ends the program. `M30` would also "exchange pallet shuttles". Acceptance 36. |
| `G81`, `G82`, `G80`, `G98` (canned cycles) | [G] `#gcode:g81`, `#gcode:g82` ("Dwell for the P number of seconds"), `#gcode:g80`, `#gcode:g98-g99`, `#gcode:preliminary-motion` | The motion `dc_gcode::canned` models: rapid to R, feed to Z, dwell, rapid to the initial Z (or R if higher). `P` is in seconds, as for `G4`. Written only with `use_canned_cycles`. The initial Z, from a clearance height too: see "Canned cycles from the clearance height" and "A series per part" below. |
| `G83`, `G73`: `null`; `reentry_gap_mm`: `null` | [G] `#gcode:g83` ("Rapid move back down to the current hole bottom, less .010 of an inch or 0.254 mm"), `#gcode:g73` ("Rapid up .010 of an inch or 0.254 mm"); [SRC] 2.9 `interp_internal.hh` L54-55 (`G83_RAPID_DELTA 0.010`, inches) and `interp_cycles.cc` L157-159, L221-223; master `interp_cycles.cc` L157, L218 and `rs274ngc_pre.cc` L851-855, L946-948 | In 2.9 both cycles back off 0.254 mm. In master (2.10) the distance is `[RS274NGC] G83_PECK_CLEARANCE` and `G73_PECK_CLEARANCE`, default 1 mm (0.050 in), in machine units, or a `D` word, and the master docs still say 0.010 in. The program cannot know which, so peck Drills are written as plain moves (design spec, "Chip-break re-entry"). |
| File extension `ngc` | [O] "Logging": LinuxCNC's own examples are `.ngc` (`nc_files/examples/smartprobe.ngc`); "File Requirements" asks only for a plain text file | PureCutCNC's choice and LinuxCNC's convention. |
| Coolant `M8`, `M7`, `M9` | [M] `#mcode:m7-m8-m9` | Unused (never emitted); kept from PureCutCNC. |

Not used, and why:

- **`%`.** [O] "File Requirements": a percent line "is optional if the
  file has an M2 or M30 in it", and "an error will be signaled if a file
  has a percent line at the beginning but not at the end". The program ends
  with `M2`.
- **`M6`.** With `hal_manualtoolchange`, `M6` stops the spindle and "the
  dialog will stay active until the 'continue' button is pressed" ([TC]).
  Nothing documents jogging or touching off while it waits, and LinuxCNC's
  answer to a new bit's length is `G43` with a tool table ([M]
  `#mcode:m6`: "The tool length offset is not changed by M6, use G43 after
  the M6"). Without a tool changer component, the stepper configuration's
  HAL loops `iocontrol.0.tool-change` back to `tool-changed`
  (<https://linuxcnc.org/docs/stable/html/config/stepper.html#_standard_pinout_hal>),
  so `M6` returns at once and the program would cut with the old bit. And
  `T<n>` must be in the tool table. So no `M6`; one program per tool run.
- **`G50`, `G69`.** LinuxCNC has no scaling or rotation codes, and
  rs274ngc fails them as unknown ([SRC] 2.9 `interp_array.cc` L108, L117;
  `interp_read.cc` L597-598; see "Scaling and rotation").

### Changed from PureCutCNC

| Upstream (`linuxcnc.json`) | Here | Source |
| --- | --- | --- |
| `( {programName} )` | `( Project: {programName} )` | Active comments, [O] (rules above). |
| `( Description: {operationDescription} )` | removed | `emit` does not fill it (as for grblHAL). |
| — | `G91.1` added to the header | [G] `#gcode:g90.1-g91.1`. |
| `footer: []` | `["M5"]` | S4. |
| tool change `M5`, `M6 T{toolNumber}`, `G43 H{toolNumber}` | `M5`, `M0` (never written) | No `M6` (above); no `G43` (design spec). |
| `peckDrillCommand` `G83`, `chipBreakDrillCommand` `G73` | `null`, `reentry_gap_mm` `null` | [SRC]: the distance differs between 2.9 and 2.10. |
| no dwell | `G4 P{seconds}`, seconds | [G] `#gcode:g4`. |
| `description` em-dash | `-` | Plain ASCII in every bundled file. |

### Canned cycles from the clearance height (#305)

With a clearance height, a Drill whose holes are separate parts crosses
between them at it. The cycles are then written from it: the rapid over
the first hole is at the clearance height, `G98` follows, and every hole
returns to the clearance height. That relies on three things, each
checked on 2026-10-21 against LinuxCNC branch `2.9`
(`src/emc/rs274ngc/`) and [G], and against [MILL]:

| Behaviour | LinuxCNC | Mach3 |
| --- | --- | --- |
| `G98` returns to the Z before the first cycle of the series, or to `R` if that is higher. | [G] `#gcode:g98-g99`: "retract to the position that axis was in just before this series of one or more contiguous canned cycles was started", and "The initial (G98) plane is reset any time cycle motion mode is abandoned, whether explicitly (G80) or implicitly (any motion code that is not a cycle)". [SRC] `interp_cycles.cc` 926-931: the first cycle stores the current Z as `cycle_il` and later ones reuse it; 969-976: below `R` it first rapids up to `R`, and `clear_cc` is `R` under `G99`, else that Z; 1091: the cycle ends there. `interp_convert.cc` 3818-3819: any motion that is not a cycle clears `cycle_il_flag`; `interp_internal.hh` 837-838: `G80` is not a cycle. | [MILL] 10.7.24 (10-26): "either to the original Z position (if that is above the R position and the retract mode is G98), or otherwise to the R position"; 10.7.29: "the position that axis was in just before the canned cycle started (unless that position is lower than the position indicated by the R word ...)". Whether "started" means the line or the series, the height is the same in a `G98` series: each line starts where the one before returned. |
| Between holes, the move over the next hole is a rapid at the current Z, then a rapid down to `R`. | [G] `#gcode:preliminary-motion`: "A rapid move parallel to the XY-plane to the given XY-position. The Z-axis make a rapid move to the R position, if it is not already at the R position." [SRC] `interp_internal.hh` 978-987 (`CYCLE_MACRO`): on the first repeat above `R`, a traverse at the current Z then to `R`; otherwise a traverse at `clear_cc`, then to `R`. | [MILL] 10.7.24.1, the same two moves; 10.7.24.2 example 1: from (1, 2, 3) a traverse to (4, 5, 3), then to (4, 5, 2.8). |
| The return after the hole is one rapid. | [SRC] `interp_cycles.cc` 55-66 (`convert_cycle_g81`: feed to the bottom, traverse to `clear_z`); [G] `#gcode:g81`: "The Z-axis does a rapid move to clear Z". | [MILL] 10.7.24.2: "Retract the Z-axis at traverse rate to clear Z". |

So the controller goes straight from the clearance height to `R` and
straight from the bottom back up, where the plain moves stop at safe Z.
The motion is the same; the safety pass (S11, S6) takes rapids along one
vertical line in one direction as one, only in a Drill written as cycles.
A Drill that crosses between some holes at the clearance height and
between others at safe Z (holes of one part) cannot be one `G98` series;
it is written as one series per part (next section).

### A series per part (#314)

A Drill with separate parts and a part of several holes (a compound SVG
path, a DXF block of circles) crosses between parts at the clearance
height and between the holes of one part at safe Z. It is written as one
`G98` series per run of holes linked at safe Z: a rapid over the run's
first hole at safe Z (`G0 Z<safe>` after the crossing), `G98`, the cycle
lines, `G80`; then `G0 Z<clearance>`, the crossing at the clearance
height, and the next series. Each series returns its holes to safe Z,
and its motion is the plain program's, move for move. It relies on these,
checked on 2026-10-21 against LinuxCNC branch `2.9` at
`a33293f46575c809e082e0806e79ab996f982513` (`src/emc/rs274ngc/`) and
[G], and against [MILL]:

| Behaviour | LinuxCNC | Mach3 |
| --- | --- | --- |
| After `G80` the next cycle starts a new series, whose initial level is the Z the tool is at. | [G] `#gcode:g98-g99`: "The initial (G98) plane is reset any time cycle motion mode is abandoned, whether explicitly (G80) or implicitly (any motion code that is not a cycle)". [SRC] `interp_convert.cc` 3818-3819, in `convert_motion`, which also runs `G80` (3834-3838): a motion that is not a cycle (`interp_internal.hh` 837-838) clears `cycle_il_flag`; `interp_cycles.cc` 926-931: the next cycle then stores the current Z as `cycle_il`. The `G0` lines between the series reset it too. | [MILL] 10.7.29: "the position that axis was in just before the canned cycle started". The manual does not say when that position is taken again (10.7.23 says only that `G80` ensures "no axis motion will occur"). DreamCarve does not rely on it: each series is preceded by `G0 Z<safe>` over its first hole, and every hole of it returns to safe Z, so every line of every series starts at safe Z. Read as the line, as the series, or as the first series of the Drill, the level is safe Z. |
| A new series needs its words again. | [SRC] `interp_cycles.cc` 729-734: without `R`, a cycle that is not the current motion mode is an error (after `G80` it is not); 920-923: so is one without `Z`; 724: the feed must not be 0 (`F` is modal, and is written again anyway). [G] `#gcode:canned-cycle-errors`: "the Z number is missing and the same canned cycle was not already active". | [MILL] 10.7.24: "we will call a number "sticky" if, when the same cycle is used on several lines of code in a row, the number must be used the first time ... The R number is always sticky"; "it is an error if the Z number is missing and the same canned cycle was not already active". |
| `G0` after `G80` is a plain rapid; `G80` leaves no motion mode. | [G] `#gcode:g80`: "the programmer must turn motion back on with G0 ... or any other motion mode G word". | [MILL] 10.7.23: "It is an error if: Axis words are programmed when G80 is active". |

So every series writes every word again: the cycle code, `X Y Z R`, `Q`
or `P`, and `F` on its first line, after `G98`. The rise after `G80` is
`G0 Z<clearance>`, with its `G0`.

`G99` is not used. It returns each hole to `R` ([G] `#gcode:g98-g99`;
[MILL] 10.7.29, option 1), which is the retract plane, below safe Z
unless `retract_mm` reaches it; the toolpath crosses between the holes
of a part at safe Z, and S2 refuses a crossing below it. Where `R` is safe
Z, `G98` from safe Z returns there too, so `G99` would add nothing.

LinuxCNC also ends a series at any other motion word, without `G80`
([G] `#gcode:g80`, `interp_convert.cc` 3818-3819). Mach3Mill does not say
whether that resets the `G98` level, so the safety pass refuses any
motion, or a `G53` lift, while a cycle is the motion mode
(`parse::a_series_of_cycles_ends_with_g80`): every series must end with
`G80`, which DreamCarve always writes.

Not checked on a real LinuxCNC: whether a configuration with a
spindle-at-speed signal (`spindle.0.at-speed`) makes the 3 s dwell
unnecessary, and whether 3 s is enough without one.

Run through LinuxCNC's standalone interpreter, `rs274` from
`linuxcnc-uspace` 2.9.10 (LinuxCNC's official apt repository), by the
`gcode-conformance` CI job (#173, `tools/gcode-conformance`, ported from
PureCutCNC's `scripts/gcode-conformance/`): the golden coaster, the
canned-cycle coaster `cli::canned_cycles_linuxcnc_opt_in` pins
(`G98`, `G81`, `G80`), and the quick-start plaque, with no error or
warning. The job also checks that `rs274` rejects `G90.1` followed by an
arc with incremental centres, the program a header without `G91.1` could
run. `rs274 -g` checks arc radii more loosely than GRBL (PureCutCNC
measured 0.028 mm), so the emitter's own check stays the stricter one.

## Mach3 (`mach3/v1.json`, `mach3/v2.json`, `mach3/v3.json`)

Version 2 is version 1 without `G49` (see "Tool length offset at
touch-off"). Version 3 is version 2 with `G50` and `G69` (see "Scaling
and rotation"). Checked against ArtSoft's manuals on machsupport.com:

- [MILL] *Using Mach3Mill*, Rev 1.84-A2,
  <https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_1.84.pdf>.
  Chapter 10, "Mach 2 G- and M-code language reference", follows NIST's
  RS274/NGC report.
- [CFG] *Mach3 Software Installation and Configuration*, version 3,
  <https://www.machsupport.com/wp-content/uploads/2013/02/Mach3Mill_Install_Config.pdf>,
  5.6.6 "General Configuration".

The Mach3 wiki (<https://www.machsupport.com/Mach3Wiki/>) returned HTTP 500
and was not read.

| Line | Source | Why |
| --- | --- | --- |
| `%` | [MILL] 10.5.5 "Comments and Messages": "A line that starts with the percent character, %, is treated as a comment and not interpreted in any way." | Acceptance 36. Harmless; `emit` writes it without a line number, which would stop it starting the line. |
| `( Project: {programName} )`, `( Generated by DreamCarve on {date} )` | [MILL] 10.5.5: "A left parenthesis always starts a comment"; 10.5.6: "If more than one comment appears on a line, only the last one will be used" | One comment per line. |
| `G90 G94 G17 G40 G49 G80` | [MILL] 10.7.25 (G90), 10.7.28 (G94: "units per minute mode"), 10.7.8 (G17), 10.7.13 (G40: "It is OK to turn compensation off when it is already off"), 10.7.14 (G49: "To use no tool length offset, program G49"), 10.7.23 (G80: "Program G80 to ensure no axis motion will occur"); 6.6.2: a program "should therefore include G17/G18/G19, G20/G21, G40, G49, G61/G62, G90/G91, G93/G94" | Mach3 keeps modal state between programs. Version 1. |
| `G90 G94 G17 G40 G80` (v2) | As v1, without 10.7.14 | 7.2.1, 7.3.1 and 10.1.11: a Z zero set with the tool offset on includes it, and `G49` moves Z by it (#286, "Tool length offset at touch-off"). |
| `G50` (v3) | [MILL] 10.7.15 (p. 10-23): "To reset the scale factors of all axes to 1.0 program G50" | A `G51` scale left set applies to every coordinate, and negative factors mirror (6.2.2.4, 10.1.3); `M30` does not reset it (10.8.1). #312, "Scaling and rotation". |
| `G69` (v3) | [MILL] 10.7.20 (p. 10-24): "Program G69 to cancel rotation." | A `G68` rotation left set rotates every XY coordinate; `M30` does not reset it (10.8.1). #312. |
| `G91.1` | [MILL] 10.7.26 "Set IJ Mode - G90.1 and G91.1": "To go into incremental IJ mode, program G91.1 ... Incorrect settings of this mode will generally result in large incorrectly oriented arcs"; 10.7.3.2 and [CFG] 5.6.6.2: the IJ mode is a startup setting | The manuals' screenshots show the setting at incremental, but a profile can be set to absolute, and [CFG] calls it "the most frequent cause of questions from users when trying to cut circles". |
| `{unitsCommand}`: `G21`, `G20` | [MILL] 10.7.9 | Millimetre or inch program. |
| `{wcsCommand}`: `G54` | [MILL] 10.7.18 | S5. |
| `( Operation {operationIndex}: {operationName} )`, `( Tool {toolNumber}: {toolName} )` | [MILL] 10.5.5 | Comments for the user. |
| line numbers, `N10` step 10 | [MILL] 10.5.1 "Line Number": "between 0 and 99999 written with no more than five digits ... Line numbers may be repeated or used out of order" | Acceptance 36. After `N99999` `emit` starts again from `N10`. |
| `G0`, `G1`, `G2`, `G3` | [MILL] 10.7.1, 10.7.2, 10.7.3 | |
| `M3`, `S` | [MILL] 10.8.2: "start the spindle turning clockwise at the currently programmed speed" | S4. |
| `G4 P{seconds}`, `"units": "seconds"` | [MILL] 10.7.4 "Dwell - G4": "the period of time in seconds or milliseconds specified by the P number. The time unit to be used is set up on the Config>Logic dialog. For example, with units set to Seconds, G4 P0.5 will dwell for half a second."; [CFG] 5.6.6.4: "G04 Dwell param in Milliseconds, if checked ... If the control is unchecked, the dwell value will be treated as seconds" | The design spec expected milliseconds. The manuals state no default; both show the box unchecked (seconds) in their screenshots ([MILL] figure 5.22, [CFG] figure 5-27), and `G82`'s `P` is "the P number of seconds" (10.7.24.3), which DreamCarve writes in the same unit. So seconds, and the chapter tells the user to leave "G04 Dwell param in ms" unchecked. |
| `M5` (footer, tool change) | [MILL] 10.8.2: "To stop the spindle from turning, program M5" | S4. `M30` resets the spindle only "depending on the options chosen on the Configure>Logic dialog" (10.8.1). |
| `M0` (tool change, never written) | [MILL] 10.8.1: "To stop a running program temporarily (regardless of the setting of the optional stop switch), program M0." | PureCutCNC's pause was `M1`, which stops "only if the optional stop switch is on". DreamCarve's own pauses are always `M0`. |
| `M30` | [MILL] 10.8.1: "M30 'rewinds' the G-code file" | Ends the program. |
| `G81`, `G82`, `G80`, `G98` (canned cycles) | [MILL] 10.7.24.1 "Preliminary and In-Between Motion", 10.7.24.2 "G81 Cycle", 10.7.24.3 "G82 Cycle" ("Dwell for the P number of seconds"), 10.7.29 (G98, G99), 10.7.23 (G80) | The same motion as RS274/NGC, which `dc_gcode::canned` models. From a clearance height, and a series per part: see "Canned cycles from the clearance height" and "A series per part" under LinuxCNC. |
| `G83`, `G73`: `null`; `reentry_gap_mm`: `null` | [MILL] 10.7.24.4 (G83: "Rapid back down to the current hole bottom, backed off a bit"), 10.7.22 (G73: "Rapid back out by the distance defined in the G73 Pullback DRO on the Settings screen") | "A bit" is not a number, and the `G73` lift is a user setting. Peck Drills are plain moves. |
| File extension `tap` | [MILL] 8.2.4: "It is conventional to save the generated G-code file with a .TAP extension but this is not required" | The extension Mach3 users and other CAM programs use. |
| Coolant `M8`, `M7`, `M9` | [MILL] 10.8.4 | Unused. |

Not used, and why:

- **`O0001`.** Acceptance 36 and PureCutCNC open with `O0001
  ({programName})`. Mach3 reads an `O` word as a subroutine label ([MILL]
  10.5.2: "Nothing else except a comment should appear on the same line
  after a subroutine label"; 10.8.7: "The O line may not have a line
  number (N word) on it"). The manual does not say what an `O` line at the
  start of the main program does. It is left out.
- **`M6`.** [MILL] 10.8.3: "Provided tool change requests are not to be
  ignored (as defined in Configure>Logic), Mach3 will call a macro M6Start
  ... It will then wait for Cycle Start". [CFG] 5.6.6.1 offers "Ignore Tool
  Change", "Stop Spindle, Wait for Cycle Start" and "Auto Tool Changer";
  the two manuals' screenshots show different defaults, and with "Ignore"
  `M6` does nothing, so the program would cut with the old bit. Whether the
  user can jog at the wait is not documented (6.2.7.2 allows jogging in a
  feed hold). So no `M6`.
- **`;` comments.** Not in either manual (10.5.5 documents `( )` and
  `//`). DreamCarve writes `( )` only.

### Changed from PureCutCNC

| Upstream (`mach3.json`) | Here | Source |
| --- | --- | --- |
| `O0001 ({programName})` | `( Project: {programName} )`; no `O` word | [MILL] 10.5.2, 10.8.7 (above). |
| `N10 %` (upstream numbers every line, `%` too) | `%` unnumbered | [MILL] 10.5.5. |
| — | `( Generated by DreamCarve on {date} )`, `G91.1` | [MILL] 10.7.26. |
| — | `G50`, `G69` (v3) | [MILL] 10.7.15, 10.7.20 (#312). |
| `( Description: {operationDescription} )` | removed | Not filled by `emit`. |
| `footer: []` | `["M5"]` | [MILL] 10.8.1, S4. |
| tool change `M5`, `M6 T{toolNumber}`, `G43 H{toolNumber}`, `pauseCommand` `M1` | `M5`, `M0` (never written), `pause_command` `M0` | [MILL] 10.8.1, 10.8.3. |
| `G83`, `G73` | `null` | [MILL] 10.7.22, 10.7.24.4. |
| no dwell | `G4 P{seconds}`, seconds | [MILL] 10.7.4, [CFG] 5.6.6.4. |

Mach3 has no offline interpreter to test against (PureCutCNC's
`scripts/gcode-conformance/README.md`: "closed-source, Windows-only").
Before the first cut, check in Config > Logic that "G04 Dwell param in
ms" is unchecked and the IJ mode is incremental, and run the program in
the simulator.

## UCCNC (`uccnc/v1.json`, `uccnc/v2.json`, `uccnc/v3.json`)

Version 2 is version 1 without `G49` (see "Tool length offset at
touch-off"). Version 3 is version 2 with `G50` and `G69` (see "Scaling
and rotation"). Checked against [UM] *UCCNC software installation and user's guide*,
manual version 1.0047, software 1.2113, CNC Drive,
<https://cncdrive.com/UCCNC/UCCNC_usersmanual.pdf> (87 pages; page numbers
are the manual's `n/87`). The current software is 1.2115
(<https://cncdrive.com/UCCNC.html>). Where the manual is silent, CNC Drive's
forum (<https://forum.cncdrive.com/>) was searched; its pages returned HTTP
403, so those answers are from search summaries only and are marked.

| Line | Source | Why |
| --- | --- | --- |
| `( Project: {programName} )`, `( Generated by DreamCarve on {date} )` | [UM] 4.2 "Parametric programming", p. 68: "in the RS274NGC programming the round brackets '(' and ')' are used to defined comments" | `;` is not a comment on UCCNC: it separates function arguments (p. 70). |
| `G90 G17 G40 G49 G80 G94` | [UM] 4.1.1, modal group table, p. 50 (G90/G91, G17, G40/G41/G42, G43/G44/G49, G93/G94, G80 in group 1); entries p. 52-63 | Every word is in UCCNC's list of supported codes. Version 1. |
| `G90 G17 G40 G80 G94` (v2) | As v1, without G49 (p. 57-58) | 3.10, p. 42-43: the current coordinates include the tool offset, and the manual does not say a Z zero leaves it out, so `G49` may move Z by it (#286, "Tool length offset at touch-off"). |
| `G50` (v3) | [UM] 4.1.1, p. 58: "To reset the scale factor to value 1 on all XYZABC axes program G50. The command has no parameters."; modal group 16 (p. 50) | A `G51` scale left set scales "All motion commands", and a negative factor mirrors the axis (p. 58). 3.6, p. 35: "Reset on file load G68 and G51" is a checkbox, so a profile may keep both. #312, "Scaling and rotation". |
| `G69` (v3) | [UM] 4.1.1, p. 60: "To reset the rotation of the coordinate system program G69. The command has no parameters."; modal group 17 (p. 50) | A `G68` rotation rotates "all of the motion commands" except `G53` (p. 59). #312. |
| `{wcsCommand}`: `G54` | [UM] 4.1.1, "Coordinate System (Group 12)", p. 50, p. 59 | S5. |
| `( Operation {operationIndex}: {operationName} )`, `( Tool {toolNumber}: {toolName} )` | [UM] 4.2, p. 68 | |
| `G0`, `G1`, `G2`, `G3` | [UM] 4.1.1, p. 50-51 | Arcs "in the center format ... I and J specifies the center of the arc". The manual does not say the centre is relative to the start. It says UCCNC follows "the industry standard RS274 format" (4.1, p. 49), where "I and J are the offsets from the current location" (NIST IR 6556, 3.5.3.2). CNC Drive staff on the forum: UCCNC always uses incremental IJ and does not support `G90.1`/`G91.1` (search summary only). So arcs are written, without `G91.1`. |
| `M3`, `S` | [UM] 4.1.2, p. 64-65: "start the spindle rotation in the clockwise direction" | S4. UCCNC also has an "M3 delay after on" setting in milliseconds (3.2 "Spindle setup", p. 23), which waits as well. |
| `G4 P{seconds}`, `"units": "milliseconds"` | [UM] 4.1.1 "Dwell : G4", p. 51: "This will keep the axes unmoving for the period of time in milliseconds. specified by the P number."; 3.6 "General setup", p. 37: "Measure dwell in seconds instead of msec: By default the time for dwell is measured in milliseconds." | The 3 s spin-up is `G4 P3000`. The design spec expected seconds. If the user ticks "Measure dwell in seconds", the wait becomes 3000 s: safe but long, and the chapter says to leave it unticked. |
| `M5` (footer, tool change) | [UM] 4.1.2, p. 64: "Program M5 to stop the spindle rotation." | S4. |
| `M0` (tool change, never written) | [UM] 4.1.2, p. 64: "Program M0, M1 or M60 to stop the g-code program execution. The code execution can be continued with a new cycle start operation." | `M1` stops too on UCCNC. |
| `M30` | [UM] 4.1.2, p. 65: "To stop the program and rewind the code to the first line, program M30." | |
| `units`: `null`, `null` (no `G20`, `G21`) | [UM] 4.1.1: the modal group table (p. 50) and the code list have no `G20`/`G21` (the list goes from G19 to G28); lengths are in the profile's "Units" (3.1 "Axis setup", p. 18, "Steps per Units"); 3.6 "Unknown g-codes", p. 35: "Ignore", "Warning", "Don't run". CNC Drive forum: G20/G21 are not implemented (search summary only). | A `G21` would be an unknown code: skipped, asked about each run, or refusing the program, depending on the setting. So the program has no units word. `export` warns `units_set_by_controller`, naming the program's units, and the safety pass reads the program in them. The user must run it with a profile in those units. |
| `canned_cycles`: `null` | [UM] 4.1.1, p. 60-61: G81 "moves the tool to the XY coordinates with a single rapid movement where it starts moving down to the programmed Z coordinate along the Z-axis with the set feedrate"; G73 backs off "the distance set on the General configuration screen's G73 back off label value"; G83 states no re-entry distance | `G81`'s text has no rapid to the R plane, so its motion is not RS274/NGC's that `dc_gcode::canned` models; the peck cycles depend on a setting or are not stated. Drills are plain moves. |
| File extension `txt` | [UM] 4.3.1, p. 70: files are loaded with "a standard open-file dialog"; no extension is named | PureCutCNC's choice; any extension loads. |
| Coolant `M8`, `M7`, `M9` | [UM] 3.2 "Spindle setup", p. 24 ("Flood/Mist relay outputs") | Unused. |

Not used, and why:

- **Line numbers, `%`, `O0001`.** Acceptance 36 and PureCutCNC number
  every line and open with `%`, `O0001`. The manual documents none of
  them; `O` is a subroutine label (4.1.3 "Subroutines: O", p. 68: "The
  subroutines are labeled with the 'O' prefix. Usually the subroutines are
  placed at the end of the program, after the M30"). They do nothing for
  the machine, so they are left out.
- **`M6`.** [UM] 3.6, p. 36-37, "On tool change code (M6) do the
  following": "Ignore tool change code(M6) ... The M6 codes are simply
  skipped", "Stop spindle and wait for cycle start", or "Run the tool
  change macro(m6)". The default and whether the user can jog at the wait
  are not stated. So no `M6`.

### Changed from PureCutCNC

| Upstream (`uccnc.json`) | Here | Source |
| --- | --- | --- |
| `%`, `O0001 ({programName})`, `lineNumbers: true` | `( Project: {programName} )`, no line numbers | [UM] 4.1.3; not documented (above). |
| `G90 G94 G17 G40 G49 G80` | `G90 G17 G40 G49 G80 G94` | The same words, in the order of the LinuxCNC header. |
| — | `G50`, `G69` (v3) | [UM] 4.1.1, p. 58, p. 60 (#312). |
| `{unitsCommand}`, `G21`/`G20` | none | [UM] 4.1.1. |
| `( Description: {operationDescription} )` | removed | Not filled by `emit`. |
| `footer: []` | `["M5"]` | S4. |
| tool change `M5`, `M6 T{toolNumber}`, `G43 H{toolNumber}`, `pauseCommand` `M1` | `M5`, `M0` (never written) | [UM] 3.6, 4.1.2. |
| canned cycles `G81`, `G82`, `G83`, `G73` | `null` | [UM] 4.1.1, p. 60-61. |
| no dwell | `G4 P{seconds}`, milliseconds | [UM] 4.1.1, 3.6. |
| `description` em-dash | `-` | Plain ASCII. |

Before the first cut, check: the profile's units match the program's
(the `units_set_by_controller` warning names them), "Measure dwell in
seconds instead of msec" is unticked, and "Unknown g-codes" is set to
"Warning" or "Don't run", so anything unexpected stops the program.

## Generic RS274/NGC (`generic/v1.json`)

For controllers that follow RS274/NGC and are not listed. Checked against
[NIST] Kramer, Proctor, Messina, *The NIST RS274NGC Interpreter - Version
3*, NISTIR 6556, 2000,
<https://nvlpubs.nist.gov/nistpubs/Legacy/IR/nistir6556.pdf>. Section
numbers are the report's.

| Line | Source | Why |
| --- | --- | --- |
| `( Project: {programName} )`, `( Generated by DreamCarve on {date} )` | [NIST] 3.3.4: "Printable characters and white space inside parentheses is a comment"; 3.3.5: "If more than one comment appears on a line, only the last one will be used" | `;` is not a comment in RS274/NGC: its grammar (appendix E) has only `( )`, and "Any input not explicitly allowed is illegal" (3.3). |
| `G90`, `G17`, `G94` | [NIST] 3.5.17 (G90), 3.5.6 (G17), 3.5.19 (G94 units per minute; G93 inverse time) | As the grblHAL header. |
| `{unitsCommand}`: `G21`, `G20` | [NIST] 3.5.7: "It is usually a good idea to program either G20 or G21 near the beginning of a program before any motion occurs" | |
| `{wcsCommand}`: `G54` | [NIST] 3.5.13 | S5. |
| `( Operation {operationIndex}: {operationName} )`, `( Tool {toolNumber}: {toolName} )` | [NIST] 3.3.4 | |
| `G0`, `G1`, `G2`, `G3` | [NIST] 3.5.2, 3.5.3: "I and J are the offsets from the current location (in the X and Y directions, respectively) of the center of the circle" (3.5.3.2) | Incremental centres are the only form; there is no `G91.1`. |
| `M3`, `S` | [NIST] 3.6.2: "start the spindle turning clockwise at the currently programmed speed" | S4. |
| `G4 P{seconds}`, `"units": "seconds"` | [NIST] 3.5.4: "the period of time in seconds specified by the P number" | |
| `M5` (footer, tool change) | [NIST] 3.6.2 | S4. |
| `M0` (tool change, never written) | [NIST] 3.6.1: "To stop a running program temporarily (regardless of the setting of the optional stop switch), program M0." | |
| `M30` | [NIST] 3.6.1: "To exchange pallet shuttles and then end a program, program M30." Both `M2` and `M30` reset the modes and stop the spindle. | PureCutCNC's choice, and what most controllers expect. |
| `trailing_zeros: false` | [NIST] 3.3.2.1: "initial (before the decimal point and the first non-zero digit) and trailing (after the decimal point and the last non-zero digit) zeros are allowed but not required" | Acceptance 36: `10.5`, `10`, not `10.500`. |
| `canned_cycles`: `null` | [NIST] 3.5.16; `G73` is not in RS274/NGC (table 4, motion group 1), and `G83` re-enters "backed off a bit" (3.5.16.4) with no number | A basic controller may not have them. Drills are plain moves. |
| File extension `nc` | none | The usual extension for G-code. |

Not used: `%` (optional with `M30`, [NIST] 3.1), line numbers (optional,
3.3.1), `M6` ([NIST] 3.6.3: "The tool change may include axis motion
while it is in progress", and a basic controller's behaviour is unknown),
`G40`/`G49`/`G80` in the header (RS274/NGC has them, 3.5.10, 3.5.11,
3.5.15, but the design spec keeps generic to the words every basic
controller has, as PureCutCNC did), coolant (upstream has none), and
`G50`/`G69`: RS274/NGC has no scaling or rotation codes (tables 4 and 5;
see "Scaling and rotation").

The golden coaster and the quick-start plaque on this definition also run
through LinuxCNC's `rs274` in CI (`gcode-conformance`, see "LinuxCNC"),
with no error or warning. LinuxCNC is one RS274/NGC interpreter, not the
standard, so this shows the program parses as RS274/NGC there, not on
every controller that claims it.

### Changed from PureCutCNC

| Upstream (`generic.json`) | Here | Source |
| --- | --- | --- |
| `( {programName} )` | `( Project: {programName} )` | Rules above. |
| header without `G94` | `G94` added | [NIST] 3.5.19; as on every bundled definition (G93 changes what `F` means). |
| `( Description: {operationDescription} )` | removed | Not filled by `emit`. |
| `footer: []` | `["M5"]` | S4. |
| tool change `M5`, `M0 ( Tool change: {toolName} )`, `pauseAfterChange` `true` | `M5`, `M0` (never written), `false` | No `M6`, so never written; one stop per change. |
| no dwell | `G4 P{seconds}`, seconds | [NIST] 3.5.4. |
