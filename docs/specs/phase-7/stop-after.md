# Phase 7 addendum: Stop after an operation — Functional Spec

**Status:** accepted 2026-12-14: the maintainer approved the design
("I like it, let's proceed"). The sub-decisions in
[Decided here](#decided-here) are this spec's, proposed for review.
**Augments:** `two-sided.md` (the turn, 157, 168, S28),
`both-ways-and-carved-inlay.md` (the glue-up, 211–213, S34),
`twins-and-through.md` (twins, 188–199), phase 2 capability 19 (the
tool-change modes) and the export's written runs (decided 2026-12-06).
Numbering: capabilities 238–243, acceptance tests 264–270, safety rule
S38, slices 67–68.
**Delivered as:** part of `v0.7.1`.

## Where this comes from

The maintainer bores alignment holes first, pins the stock through
them, then cuts the part: a two-sided job with twin Profiles. The Bore
and the Profile use the same tool, so export writes them into one
program. To get the holes as their own program they disable the Bore,
export, swap and export again, which also sets off the alignment-holes
hint (`no_alignment_holes`).

**DreamCarve today.** A program ends at a tool change (one program per
tool, `SeparatePrograms`), at the turn between sides (S28) and at an
Inlay's glue-up (S34); nothing else ends one. The emitter derives each
setup from the entries alone (`dc_gcode::written_by_setup`,
`glued_flags`), drops a tool run that cuts nothing (`written_runs`),
and checks the setup's header lines on the text (`GlueUpHeader`).
Programs are named `<stem>-<k>-T<n>` (`-top-<k>-` two-sided), `<k>`
counted in run order within a setup (`dc_job::names`). Each side's
operations are generated and written in list order
(`dc_job::build_setup`); no option regroups operations: the emitter's
tool runs are consecutive entries (`chunk_by`), *Machining order* acts
within one operation, and a twin is an operation of its own side.

## Capabilities

238. **Stop after.** Any operation may be marked **Stop after**: its
     side's program ends after its last run on the stock, and the
     enabled operations that follow it on that side start a new
     program. The stock stays where it is: work zero and Z zero are
     unchanged, and nothing is turned over. An optional **note** goes
     with the stop ("Pin the stock through the four holes"). There is
     no pause-in-place (`M0`) form. In the file: `stop_after`, absent
     when unset, `{ "note": "…" }` when set, `"note"` left out when
     empty (`"stop_after": {}`). Format 34 is unreleased, so the field
     joins it with no step. A file marked 33 that holds `stop_after` is
     refused by name (the v33 check the other v0.7.1 fields have).

239. **Where programs end.** A stop is one more program boundary, in
     both tool-change modes, and composes with the others:
     - *One program per tool* (`SeparatePrograms`): the side's runs are
       divided at each stop, then into tool runs as today. Two runs of
       one tool either side of a stop are two programs.
     - *One program for all tools* (`M6`): a stop ends the file, as
       the turn and the glue-up do. Tool changes inside each file stay
       `T<n> M6`.
     - *The turn and the glue-up* are boundaries already. A stop on
       the last operation of the top side adds nothing there. A stop on
       the Inlay whose glue-up follows adds no boundary, and its note
       is carried by the first program after the glue-up. Stops on the
       bottom side, or before or after the glue-up, divide those
       setups' programs as above. Stops are counted a side at a time.
     - *Cut order* is unchanged: a stop never moves an operation, and
       nothing moves one across a stop (no regrouping exists, above).
     - *Written runs.* The side's runs are divided at the stops first,
       and a tool run that cuts nothing is dropped within each part,
       so two runs of one tool either side of a stop are never joined.
       A stop on an operation that cuts nothing still ends the program.
       A part in which nothing is cut has no program.
     - A stop applies to the stock only: an Inlay's male board runs
       are a setup of their own and are not divided.

240. **Every program after a stop starts like any program**: it
     retracts to safe Z before it moves, starts the spindle (or pauses
     for the router with manual control) and assumes nothing of where
     the tool was left. Tool numbers are the program's own, as today
     (`tool_numbers` `"in_cut_order"` numbers each program's tools
     from 1). With `M6`, the program after a stop that changes tools
     makes its first tool current as any such program does (`M61 Q<n>`,
     or the first tool change with `first_tool` `"tool_change"`); one
     that does not change tools has neither.

241. **Where the note shows.** The first program after a stop carries
     one header comment, after the side and glue-up lines:
     `( Stopped after o1 Bore: Pin the stock through the four holes )`,
     or `( Stopped after o1 Bore )` with no note, written through the
     emitter's comment sanitizer (printable ASCII without comment
     delimiters or real-time characters, per the post-processor's
     comment prefix and suffix). The export report, *Program Details*
     and the setup sheet print a stop line before that program:
     *Stop after o1 `Bore`: Pin the stock through the four holes.
     Leave the stock where it is.* Its "before you start" step is
     *Keep T1 … fitted and keep work zero (X, Y and Z).* when it starts
     with the tool the program before ended with, and as for any later
     program otherwise (fit it, set Z zero, keep X and Y). File names
     keep the numbering scheme: a stop just adds a program, so
     `t-1-T1.nc` and `t-2-T1.nc`, or `t-top-1-T1.nc` … two-sided; no
     marker is added, and a project without a stop names every program
     as before.

242. **Problems.** Errors: a note longer than 64 characters, or one
     that holds a line break (`stop_note_invalid`). Hints (they change
     nothing in the programs): a stop on a disabled operation is
     ignored (`stop_after_disabled`); a stop with no enabled operation
     after it on its side ends no program (`stop_after_last`). The
     operation-order hint `tool_change_avoidable` compares tool runs
     within the stretch between two stops only, so it never suggests
     moving an operation across a stop.

243. **The window, the simulation and the command line.**
     - The operation's panel has a **Stop after** check box at its end,
       and the note field under it only when it is ticked. Each edit is
       one undo step.
     - The Operations list shows a divider under the operation, *Stop*
       and the note, as it shows the glue-up.
     - Simulate pauses once at each stop on its way past, as at the
       turn and the glue-up, and shows the stop line.
     - Twins: Stop after is each twin's own setting.
     - CLI: `export` writes every program; `--side` and `--glue-up`
       filter as before. No `--until-stop` or `--part`: every program
       is its own file already. `check` reports the codes of 242.
     - An enabled hole operation followed by a stop still counts for
       the alignment-holes hint: the hint reads the operations, not
       the programs.

## Safety

- **S38 A program never runs on across a stop.** No program holds
  moves of an operation marked Stop after and of any later operation;
  the first program after a stop names it in its header, once. The
  emitter divides the runs from the entries alone, and the safety pass
  refuses a program whose spans run on past a stop (`StopRunsOn`) or
  whose header does not name its stop once (`StopHeader`). Checked on
  every written file. Public rule 27.

S1–S37 hold unchanged for each program: a stop only decides where one
file ends and the next begins. The never-loose checks (S29, S36), tabs
and twins read the project, never the programs.

## Acceptance tests

Fixtures are generated: 120 × 80 × 12 mm stock, four 8 mm corner
circles bored with a 6.35 mm end mill, a closed 60 × 40 mm rectangle
profiled outside with the same tool; one-sided (Through, shape tabs) and
two-sided (twin Profiles *To the middle* with shape tabs), on the six
bundled post-processors (generic, GRBL, grblHAL, LinuxCNC, Mach3,
UCCNC), in both tool-change modes where the definition has the mode
(one program with `M6` needs a definition with `M6`).

264. **The stop divides** (238, 239). With Stop after on the Bore: the
     first program holds the Bore alone, no move of the Profile; the
     second starts with a retract to safe Z and a spindle start (or the
     router pause) and holds the stop line. No program holds moves of
     both (S38).
265. **Nothing else changes** (239, 241). The programs before the stop
     are byte-identical to exporting the project with every operation
     after the stop disabled; the program after it is byte-identical to
     exporting it with every operation up to the stop disabled, but for
     its stop line. Tool changes in `M6` mode stay inside the files.
     Feed length and feed time of the programs add up to the no-stop
     export's; every operation is in exactly one program. Every
     committed `.dcv`, program and golden is byte-identical.
266. **Two tools and stops** (239, 240). Bore with T2 and stop, then a
     Pocket with T1 and the Profile with T2: `SeparatePrograms` writes
     three programs, `M6` two, the second changing tools inside it.
267. **The edge cases** (239, 242). A stop on the last operation writes
     the no-stop programs and hints `stop_after_last`; on a disabled
     one, the same with `stop_after_disabled`. A stop on an operation
     that cuts nothing still ends the program. A note of 65 characters
     is an error. With the turn (two-sided) and with a glue-up, each
     stop adds exactly one program boundary where it is.
268. **S38 refuses** (sabotage). One program emitted from entries
     across a stop (`dc_gcode::emit` of the Bore and the Profile) is
     refused with `StopRunsOn`; a program after a stop whose header
     line is removed fails `StopHeader`.
269. **Simulate** (243). The plan holds the stop after the Bore's last
     run; playing stops there once.
270. **The file** (238). A format 34 file with `stop_after` round-trips;
     a version 33 file that holds it is refused; every format 33
     fixture loads unchanged. One undo step per edit in the window.

## Slices

| # | Slice (test first) | Needs |
| --- | --- | --- |
| 67 | `stop_after` (format 34, v33 check, twins' own key), validation (242), the emitter's division in both modes, the header line, S38 and its sabotage, names, the report, the setup sheet, the estimates, the plan's stops, CLI; 264–268, 270 (file) | — |
| 68 | The window: the check box and note, the Operations list divider, *Program Details*, Simulate's pause; the book; 269, 270 (undo) | 67 |

## Documentation

The guide's operations and exporting pages gain a short *Stop after*
section; the reference: operation settings (the common settings),
the project file (`stop_after`), the command line (no new flag),
messages (the three codes) and the safety rules (rule 27).

## Decided here

| # | Question | Proposed |
| --- | --- | --- |
| 1 | Stop on a side's last operation | Allowed, ends nothing, hint `stop_after_last`: a reorder can make it meaningful again, so refusing would only get in the way |
| 2 | Stop on a disabled operation | Ignored with hint `stop_after_disabled`; nothing of a disabled operation is written |
| 3 | Several stops | Any number; each adds a boundary |
| 4 | File key | `stop_after: { note }`: the note means nothing without the stop, and one key keeps them together; absent when unset, so every file without one is unchanged |
| 5 | Note | At most 64 characters, one line; empty allowed; sanitized as every name is in a comment |
| 6 | File names | The existing numbers, no marker: names stay stable and the header says why |
| 7 | Twins | Each twin's own setting (`OWN_KEYS`) |
| 8 | Copies | *Add rest rough* and a pasted or duplicated operation do not carry the stop; it stays with the original |
| 9 | CLI | No new flag |
| 10 | Safety | S38 (public rule 27), modeled on S28 and S34 |
