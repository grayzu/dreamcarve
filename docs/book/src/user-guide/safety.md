# Safety

A G-code program drives a real machine with a sharp bit turning at high
speed. DreamCarve checks every program it writes, but it only knows what the
project file tells it. It cannot see your machine, your stock, or your
clamps. This chapter says what it checks, what it cannot, and what to check
yourself before every cut.

## What DreamCarve checks

After writing a program, `export` reads the text back the way the controller
will, and checks it. If any check fails, the export fails and nothing is
written. There are no safety warnings, only errors.

Each program is checked against the board it cuts. Every program is cut
on the project's stock except an [Inlay](inlay.md)'s male's, which are
cut on the Inlay's [male board](../reference/operations/inlay.md#the-male-board). A male board's
programs are checked with the male board in the stock's place, so where
a rule below says "the stock" it means the male board for them: rule 1
holds them to the male board's bottom (the cut-out's own
`through_cut_allowance_mm` below it), rule 9 to the male board's width
and height, rule 14 counts the V-bit's flank from the male board's top,
and rule 12 holds the cut-out to the band's floor ring worked out on the
male board, its tabs counted from the male board's bottom. Safe Z, the
clearance height and work zero are the male board's too. One program
never cuts on both boards.

1. **Never below the stock bottom.** No move goes lower than the stock
   bottom, minus the operation's `through_cut_allowance_mm` (0 unless you
   set it). A depth deeper than that is refused before any toolpath is made.
   A cut as deep as the stock is thick goes exactly that far below it
   ([Cutting through](../reference/operations/profile.md#cutting-through)).
   So is a stock without `thickness_mm` or an operation without
   `depth_mm`: DreamCarve has no defaults for them.
2. **Rapids only at safe Z.** Every rapid (`G0`) move is at or above safe Z.
   The first move of the program is a rapid straight up to safe Z. There
   are two exceptions, both straight down and only into air. Above a ramp
   or helix [entry](../reference/operations/pocket.md#entry), and above every straight plunge (a
   `plunge` entry, an [Engrave](engrave.md) pass, a corner-relief notch,
   the start of a [V-Carve](v-carve.md) line, whatever its start depth),
   a rapid straight down from safe Z stops 1 mm above the stock top, or
   1 mm above the floor the same operation has already cut at that point;
   the ramp, helix or plunge at the plunge rate starts there, not at safe
   Z. The check refuses a rapid that stops lower, or over a floor only
   another operation cut. With a [clearance height](post-processors.md#heights-clearance-tool-change-and-park)
   set, moves between parts and between operations rise to it, which is
   higher still: the check holds each operation's first move across the
   work, every move across outside the operations (such as the move to
   the park point) and every stop to it. Without one, moves after the last
   operation are held to the highest safe Z of the program. Inside a [Drill](drill.md), a rapid straight
   down may stop at the retract height above the stock, or inside the
   part of the hole already drilled, and never in uncut material.
3. **No invented feeds.** Every cutting move carries a feed rate you set on
   the tool: the plunge rate for straight-down moves and tab steps, the feed
   rate for everything else. The one value in between is a move that goes
   down while it moves sideways, a ramp or helix [entry](../reference/operations/pocket.md#entry)
   or a smooth [tab](tabs.md)'s ramp down: its feed rate is lowered just
   enough that it goes down no faster than the plunge rate (rule 11). A
   Profile's [last pass](../reference/operations/profile.md#last-pass) runs its inside arcs slower
   than the feed rate, so that its cutting edge moves at the feed rate; the
   check lets a level move of such a Profile go as slow as the feed rate
   times the stock to leave over the stock to leave plus the bit's radius, and no
   slower. A
   feed rate that would go down faster once rounded to the decimal places
   written is rounded down instead: a plunge rate the written places cannot
   hold, such as 1000 mm/min in inches (`F39.3700`, not `F39.3701`), is
   written one unit in the last place lower. A
   tool without a feed rate or
   plunge rate stops the export, and so does one without a spindle speed unless the
   router is switched by hand. DreamCarve has no defaults for these.
4. **The spindle runs before it cuts.** With automatic spindle control, the
   spindle starts at the tool's RPM and the program waits for it to reach
   speed before the first cut, and stops it at the end. With
   [manual spindle control](post-processors.md#manual-spindle-control), the
   program pauses at safe Z before each tool's first cut for you to turn
   the router on, and pauses again for you to turn it off after the tool's
   last cut.
5. **Stops happen at safe Z, and the program lifts again after them.**
   The program does not stop for its first bit: you fit it and set work
   zero with it before you start. Every later stop, a pause (`M0`) or a
   tool change (`M6`, only in one program with `M6`), comes with the bit
   at safe Z. You may
   jog and set Z zero at any stop, so after it the program rises to safe Z
   again before the spindle starts, before the next stop, and before any
   move across the work, and writes its next motion and feed words in
   full. The safety check treats Z as unknown after every stop, so a
   program that moves sideways before it lifts is refused.
6. **One bit per program, unless you choose otherwise.** A project with
   more than one bit exports, by default, one program per tool run, and
   no program changes the bit. Whether an `M6` tool change stops the
   machine depends on your sender, and several do not stop by default, so
   a program with `M6` could cut the next bit's paths with the old bit
   still fitted. Each program passes every check here on its own, and if
   any fails, none is written. A project with an Inlay is split by
   board first: the stock's programs, then the male board's, so even
   with `M6` each board has a program of its own. One program with `M6` is a setting you
   choose, on grblHAL only, after setting your sender to stop at `M6`
   ([Senders](post-processors.md#senders)). GRBL cannot stop for a tool
   change where you can jog, so DreamCarve refuses `M6` with GRBL.
7. **The controller is in a known state.** The program sets units, the
   work coordinate system and absolute coordinates (`G90`) before it moves,
   and again after every pause and tool change, where you may have changed
   them.
8. **No mirroring, and nothing else.** The program's coordinates are the
   project's, moved to your work zero. Nothing is flipped: a male
   [Inlay](../reference/operations/inlay.md#the-mirror-and-which-way-to-flip-the-plug) cuts its
   design mirrored, and says so, but that mirror is in its toolpath,
   which the program then writes as it is. Read back, each
   operation's moves are its toolpath, move for move: every straight move
   ends where the toolpath's does, every arc turns the same way about the
   same center, and there are no moves in between except a rapid split
   into its up-or-down and sideways parts, an arc written as short
   straight moves along it, and a lift to safe Z, or to the clearance
   height, before or after the operation. An arc written in place of a run of straight moves
   ([Arc fitting](project-file.md#arc-fitting)) is accepted only if it
   starts and ends on the toolpath's corners, every corner between lies
   on it within `arc_fit_tolerance_mm`, it stays that close to every
   straight move it replaces along the move's whole length (so the four
   corners of a square, which lie on one circle, never become a circle),
   it sweeps at most 90°, and it turns the way the corners do.
9. **The cut stays on the stock.** Every cutting move, widened by the
   bit's radius, stays inside the stock's `width_mm` by `height_mm`
   rectangle; arcs count all the way round, not just at their ends. A shape
   moved or scaled off the stock stops the export with an error that names
   the operation and how far past which edge the bit goes, for example
   ``operation `op1` cuts off the stock: 71.350 mm past the +X (right)
   edge``. A cut that runs exactly along an edge is allowed. Toolpath
   generation checks this first, and the read-back program is checked
   again. A [Photo V-Carve](photo-v-carve.md)'s grooves are widened by
   the width the V-bit cuts at the stock top, `(stock top − Z) ×
   tan(α / 2)` either side, at most its radius, rather than by the whole
   radius: a groove at the picture's edge runs half its width past the
   picture, and this rule keeps that on the stock. A [tapered ball
   nose](tapered-ball-nose.md)'s radius here is the widest it cuts: the
   lower of its width at the top of its flutes and its cutting diameter.

10. **Canned cycles mean what the plain moves mean.** When a Drill is
    written as [canned cycles](../reference/operations/drill.md#canned-cycles) (`G81`, `G82`,
    `G83`, `G73`), each cycle line is read back as the moves the
    controller makes for it, and rules 1, 2, 8 and 9 are checked on those
    moves: they must be the Drill's own moves, hole for hole, depth for
    depth. A cycle the check cannot read back exactly, such as one with a
    word missing, is refused, and so is any other move before the `G80`
    that ends the cycles.
11. **Nothing goes down faster than the plunge rate.** For every cutting
    move that goes down, the check works out its slope from the numbers
    written in the program, and its speed straight down: the feed rate
    times the sine of the slope. That must not be faster than the tool's
    plunge rate. This holds for a ramp, a helix, a smooth tab's ramp down,
    and a straight plunge, whose speed straight down is its feed rate.
    Nothing is allowed for rounding: DreamCarve rounds such a move's feed
    rate down, by as many units in the last decimal place as its rounded
    coordinates need, so the move as written goes down no faster than the
    plunge rate. A move that goes down too fast stops the export with an
    error that names the line and the operation, for example ``emitted
    line 42 of operation `op2` descends faster than its tool's plunge
    rate``.
12. **Each operation cuts only its own material.** The check works out
    what each operation may cut from the project's shapes, not from the
    toolpath, and holds every cutting move to it:

    - a [Pocket](pocket.md): the whole width of the bit stays inside the
      pocket's outline and outside its islands, `stock_to_leave_mm` away from
      both, arcs counted all the way round. Entry ramps and helixes count
      too. A rest machining Pocket is held to its own outline the same
      way.
    - a [Drill](drill.md): the bit stays inside one of the circles it
      drills. A [countersink](drill.md#countersink), whose bit is wider
      than its holes by design, is held by rule 15 instead.
    - a [Bore](bore.md): the center of the bit stays within the helix
      radius of one of its circles' centers, the circle's radius less the
      bit's and the stock to leave, on the helix, the circle at the bottom and
      the move to the center, so the hole is never cut wider than drawn.
    - an [Engrave](engrave.md): the center of the bit stays on the line.
    - a [Profile](profile.md): the whole width of the bit stays in the
      waste. Cut **outside**, that means outside every part, and cut
      **inside**, inside the hole and off any island left in it. Cut **on
      line**, the center of the bit stays on the line, at least a bit's
      width from the part's other lines, so a cut that would cut through
      a ring narrower than the bit stops the export. On an open path in a
      part, the bit's center stays on the path and a bit's width from the
      part's lines and its other open paths, except near a point where the
      two meet. A cut also keeps a bit's width from the stretches of its
      own line farther along it, so a cut along a U, a tight spiral or a
      narrow neck stops the export, and so does any cut round a part
      narrower than the bit everywhere, which the cut would remove whole,
      as DreamCarve's own check (see
      [Bands narrower than the bit](../reference/operations/profile.md#bands-narrower-than-the-bit)). Laps, tab rises,
      entry ramps and helixes, lead arcs and corner relief notches all
      count, so a ramp or lead arc that swings into a part, its own or a
      neighbor's, stops the export. A lap that runs along one outline at
      the bit's radius passes even where another, separate shape is
      closer than the bit is wide: that gouge is the `toolpaths_overlap`
      warning. It never passes closer than the radius to another line of
      its own shape, such as an island in a band narrower than the bit;
      DreamCarve refuses that cut before export (see
      [Bands narrower than the bit](../reference/operations/profile.md#bands-narrower-than-the-bit)).
      A Profile also leaves its [tabs](tabs.md) standing: a straight plunge
      on the bit's path, below a tab's top, within the stretch a pass rises
      over for that tab (its width plus the bit's diameter, along the path;
      under a smooth tab's slope, below the slope), stops the export. With
      a [last pass](../reference/operations/profile.md#last-pass), the passes before it run beside
      the tab, not over it: there a plunge below the tab's top stops the
      export when the bit would cut into the tab the last pass leaves
      standing, wherever along the path that is. The tabs are the
      project's placed tabs and those a tab request places.
      An Inside or Outside Profile cuts only a trench, so below the stock
      top a ramp leg or helix move must run where the operation already
      cut: on the bit's path round the part (widened by a
      [last pass](../reference/operations/profile.md#last-pass)'s stock to leave), or along an earlier
      cut where that cut ran below the stock top. A ramp that leaves them,
      into stock that stands full height,
      stops the export. A ramp or helix that starts at or above the stock
      top clears its own way, and so passes.
    - a [V-Carve](v-carve.md): the V-bit's cone, or a tapered ball
      nose's profile, by rule 14. A clearing
      pass is held as a Pocket of the carve's floor: the whole width of its
      end mill stays inside the carved shapes inset by `F × tan(α / 2)`
      (the floor, for flat depth `F` and bit angle `α`; for a tapered
      ball nose, its half-width at `F`), and never below
      the flat depth. A later, smaller pass may run through what an
      earlier one cleared. Each pass is checked only with its own end
      mill, in its own run.
    - an [Inlay](inlay.md): the bit's cone or profile, by rule 14, against its
      board's own material: the design on the female, the surround on the
      male. The surround's outer edge is worked out again from the
      project, not read from the program: with a drawn
      [`boundary`](inlay.md#the-boundary), from the boundary instances as
      they are now, so a program exported before a boundary shape was moved
      fails rule 14 and rule 12 and has to be exported again. A clearing pass is held as a V-Carve's is, as a Pocket of the
      board's floor. A male's [cut-out](../reference/operations/inlay.md#cutting-the-plug-free) is
      held to the band's flat floor ring round the mirrored design (the
      surround's floor, out to the band's edge when a clearing pass cuts
      it, less the floors of the design's holes): the whole
      width of its end mill stays inside the ring at every depth, since
      the carve has cleared the ring to the top and below the floor it
      cuts the male board's base, which rule 1 bounds with the cut-out's own
      `through_cut_allowance_mm`. Its end mill's center is also held to
      the cut-out's path, worked out again from the project: the band's
      edge inset by the end mill's radius, or by the V wall's foot plus
      the radius. Its tabs are held as a Profile's: no plunge below a
      tab's top on the tab.
    - a [Photo V-Carve](photo-v-carve.md): its grooves, by rule 16, in its
      picture's footprint.

    A move may miss by as much as the program may already differ from the
    toolpath: one unit in the last decimal place written, plus
    `flatten_tolerance_mm`, plus `arc_fit_tolerance_mm` when arc fitting
    is on. A cut outside stops the export with an error that names the
    line and the operation, for example ``emitted line 57 takes operation
    `op2`'s tool outside the material it may cut``.

13. **Machine coordinates only for the tool-change lift.** A program
    writes `G53` only as `G53 G0 Z<v>`, alone on its line, where `<v>` is
    the project's `tool_change_machine_z_mm` (below 0), on a
    post-processor that documents `G53` (grblHAL, GRBL, LinuxCNC), and only right
    before a tool-change stop or the end of the program, from at or above
    safe Z, at the spot the bit is already over, or again right after a
    stop that followed a lift (the router-off pause, then the tool change)
    with nothing moved between. Any other `G53` is refused. After the lift the check treats Z as unknown, as after a
    stop (rule 5), so a move across the work needs a lift to safe Z in
    work coordinates first; a program that moves before the stop or the
    end it lifted for is refused.
14. **A V-bit cuts only its own material.** A V-bit cuts with its whole
    cone, not just its tip, so for a [V-Carve](v-carve.md) or an
    [Inlay](inlay.md) the check holds the cone. It works out from the project, never from the toolpath: the
    carved shapes (the targets, nested as for a Pocket); the **start
    plane**, `start_depth_mm` below the stock top; the flat depth below
    it; the bit's angle `α` and its **cone height**, `diameter / (2 ×
    tan(α / 2))`; and where the bit's flank is engaged from, which is the
    stock top unless an enabled Pocket, or the flat floor of an enabled
    V-Carve, earlier in the list, at the start depth, contains the
    targets. An Inlay is held the same way, with each board's carved
    shapes, start plane and flat depth, and its flank always engaged from
    that board's top:

    - the **female**: the design (its targets, nested as for a Pocket),
      a start plane at the stock top, and a flat depth of `depth_mm`;
    - the **male**: the **surround**, worked out again from the project
      with the geometry library alone, never from the generator: the
      targets mirrored about the middle of their bounding box, offset
      outward by `margin_mm` and rounded by `outline_rounding_mm` (or
      the edge pass's radius), and clipped to the male board where it
      runs past it, less the mirrored design. Its start plane
      is `depth_mm − glue_gap_mm` below the male board's top and its flat depth
      `plug_depth_mm` below that. The plug's wood above the start plane
      is never cleared, so the shank check counts the flank from the
      male board's top: `depth_mm − glue_gap_mm + plug_depth_mm` must fit the
      cone. When a clearing pass cuts the band's outer edge upright
      ([Inlay: the band's outer edge](../reference/operations/inlay.md#the-bands-outer-edge)),
      the board beyond that edge stands to the male board's top, so the
      cone is also held inside the band right up to that top: no part of
      it may cross the edge below the top.

    Then every cutting move of the V-bit:

    - **keeps its tip in the shapes:** the move's ends and middle are
      inside a carved shape, and it crosses no outline;
    - **cuts nothing above the start plane but a straight descent.** A
      move straight down that ends at or above the start plane runs
      through air, or through the pocket a Pocket cleared over the carve,
      to where a cut begins, so only the rule above holds it. Any other
      move that goes down is held, as a cut, at its lowest point: a
      cone at one point contains every cone above it, so that point is
      all it cuts. Any other cut above the start plane would cut material
      the carve does not own, and is refused. This is stricter than the
      phase 3 spec, which exempted a descent from the check altogether;
      DreamCarve's own programs, which re-enter a floor with a short
      descent, pass it;
    - **stays at or above the flat depth**;
    - **keeps the shank out:** the depth from where the flank is engaged
      to the tip is at most the cone height. A start depth that no Pocket
      or V-Carve floor of the project clears counts in full;
    - **keeps the cone off every wall:** at every point of the move, the
      tip is at least `(start plane − Z) × tan(α / 2)` from every outline
      of the carved shapes, the cone's radius where it meets the start
      plane. Touching a wall is allowed. This is worked out exactly, not
      by sampling: arcs as arcs, and for a move that goes down while it
      moves, the closest point found in closed form, so half a
      millimeter of wall between two samples cannot be missed.

    A [tapered ball nose](tapered-ball-nose.md) is held the same way,
    with its own shape in place of the cone: at every point of a move the
    tip is at least `w(start plane − Z)` from every outline, where `w(h)`
    is the bit's half-width `h` above its tip (the ball, then the taper,
    then the cutting diameter), and the shank rule holds the flank to the
    bit's **cutting height**, the lower of its flutes and the height
    where its taper reaches its cutting diameter, in place of the cone
    height. This too is exact, with no sampling: a descent in the ball,
    whose width grows fastest near the tip, cannot slip a wall between
    two samples. An Inlay cut with one is held to its design rounded for
    the bit, worked out again from the project as the generator rounds
    it, and the male's open band edge is held on the bit's profile at the
    male board's top. Its shank error reads as a V-bit's, "… past its …
    mm cone …", the number being the cutting height; the generator
    refuses such a carve first, with `v_bit_cone_exceeded` naming the
    flutes or the cutting diameter.

    The slack is as for rule 12: one unit in the last decimal place, plus
    `flatten_tolerance_mm`, plus `arc_fit_tolerance_mm` when arc fitting
    is on (the toolpath is made against curves flattened to straight
    lines). A cut that fails stops the export with an error that names
    the line, the operation, how far past it goes and the worst point, in
    project coordinates (Y up, Z from the stock bottom): ``emitted line
    … takes operation `op3`'s V-bit … mm past the material it may cut,
    at X … Y … Z … (project space)``, or, for the shank, ``emitted line …
    engages operation `op2`'s V-bit … mm deep, past its 3.175 mm cone, so
    its shank would cut``. DreamCarve's own carves never fail it; a
    failure is a bug to report.
    DreamCarve also checks each carve's toolpath the same way before it
    writes a program.

    A [Photo V-Carve](photo-v-carve.md) is held by this rule's shank
    check: its flank, engaged from the start plane when an earlier
    Pocket or V-Carve floor at that depth holds the whole picture and from
    the stock top otherwise, never reaches past the cone. Its picture's
    edge is not a wall, so its grooves are held to the picture by rule 16
    instead, and the cone may reach past the edge, which rule 9 keeps on
    the stock.
15. **A countersink goes exactly as deep as its mouth needs.** A
    [countersink](drill.md#countersink)'s depth is never set, only
    derived, so the check derives it again from the project, never from
    the toolpath: the holes (the circles among the Drill's targets, less
    any at least as wide as the mouth), the start plane `start_depth_mm`
    below the stock top, the bottom `diameter_mm / (2 × tan(α / 2))`
    below the start plane, the retract height (`retract_mm` above the
    stock top, at most safe Z), and the bit's cone height. Then, for every
    line of the countersink:

    - **no canned cycle:** no `G73`, `G81`, `G82` or `G83`, and no line
      a controller would run as a cycle. A countersink is always plain
      moves; a `G81` to the right depth makes the same motion, but is
      still refused;
    - **rapids stay up:** every rapid ends at or above the retract height;
      the only rapid that starts below it is the lift straight up from
      the bottom of a hole;
    - **every cut is one plunge:** a straight `G1` (never an arc) that
      starts and ends at the center of one of the holes, starts no higher
      than the retract height, and ends exactly at the bottom;
    - **the shank stays out:** the depth from where the bit's flank meets
      wood to the tip is at most the cone height. That is from the start
      plane only when it is the stock top, or an enabled Pocket or
      V-Carve floor earlier in the list is at that depth over every hole;
      otherwise it is from the stock top, even with
      `start_plane_cleared_externally`, which the check cannot see. A
      failure is the rule 14 shank error, ``emitted line … engages
      operation `op5`'s V-bit … mm deep, past its 3.175 mm cone, so its
      shank would cut``.

    Dwells (`G4`) and lines with no motion pass. The slack is rounding
    only: one unit in the last decimal place written, in X, Y and Z; a
    plunge is never flattened or arc-fitted, so no tolerance is added.
    Any other failure stops the export with ``emitted line … breaks
    operation `op5`'s countersink: every cut must be a straight plunge at
    a hole's center, from no higher than the retract plane to Z …,
    written as plain moves, and every rapid must stay at or above the
    retract plane; this line ends at Z … (project space)``. The first Z
    is the bottom the check derived and the second where the line ends,
    both in project coordinates (Z from the stock bottom): when they
    differ, the plunge stops at the wrong depth; when they agree, the
    line is at the right depth but off the hole's center, slanted, an arc
    or a cycle, or it is a rapid below the retract height. DreamCarve's
    own countersinks never fail it; a failure is a bug to report.
16. **A photo's grooves stay in its picture, and the moves between them
    are fed.** A [Photo V-Carve](photo-v-carve.md)'s limits are
    worked out again from the project, never from the toolpath: the
    picture's footprint, the start plane `start_depth_mm` below the stock
    top, `max_depth_mm` below that, and the **link height**, the height
    the bit crosses between grooves at: `stepover_retract_mm` above the
    start plane, or, when no Pocket or V-Carve floor of the project clears
    the start plane at its depth (one you vouch for with
    `start_plane_cleared_externally`, or a floor at another depth), no
    lower than 1 mm above the stock top, so that it never crosses through
    wood the project cannot see. Then every line of the operation:

    - **a groove stays in the picture:** a `G1` that ends at or below the
      start plane is a cut; its end is inside the footprint and between
      the start plane and `max_depth_mm` below it, and its flank is
      engaged no deeper than the cone (rule 14);
    - **a move between grooves is fed at the link height:** a `G1` that
      moves across above the start plane starts and ends at the link
      height, over the picture. A rapid that moves across below safe Z is
      refused, and so is a move that dives across from above the start
      plane into a groove;
    - **no arcs:** a groove is straight moves, and the emitter never
      fits arcs to one.

    A rise or a descent straight up or down above the start plane runs
    through air and passes. A start plane that nothing clears and you do
    not vouch for fails every cut. The slack is one unit in the last
    decimal place written. A failure stops the export with ``emitted line
    … takes operation `op1`'s V-bit to (…, …) mm, outside its picture or
    deeper than its max_depth_mm; …`` or ``emitted line … moves operation
    `op1`'s V-bit between two grooves as a rapid or away from its link
    height; …``. DreamCarve's own Photo V-Carves never fail it; a failure
    is a bug to report.
17. **A surface operation stays above its floor, out of its model and
    out of what it must keep.** A Surface Rough's and a
    Surface Finish's limits are worked out again from the project, never
    from the toolpath: the model as it stands on the stock, the
    operation's floor, where its boundary lets the bit go, and what it
    must leave standing. Then every cutting line of the operation:

    - **never below the floor:** the bit's tip is at or above the stock's
      bottom and the operation's floor: the model's own bottom, or the
      floor of the Pocket the model stands in, or a tab's top over a tab;
      beside a heightmap, the height its picture continues at
      ([Models](models.md#heightmaps)). A model that reaches below the stock is cut to the stock's bottom
      and no lower;
    - **never in the model:** for a finish, the tip is at or above the
      lowest the bit's own shape (ball, flat, V or tapered ball) may be
      over the model there, with the operation's stock to leave. It is
      read at both ends of every line and every 0.03 mm between, on the
      same fine sampling of the model the toolpath was made on. For a
      rough, the whole line lies in the area its level may clear, the
      bit's radius and the stock to leave from the model at that height
      and from everything of the model above it;
    - **never in kept material:** the bit's center is inside the
      operation's boundary, and its whole body is out of every shape the
      operation keeps out of, every model it does not name, and the
      walls of the Pocket its model stands in;
    - **no fitted arcs:** arcs are never fitted to a surface operation's
      lines, whatever `arc_fit_tolerance_mm` says. A finish is straight
      lines only; a rough's rounded corners are written as the arcs they
      are and held like any line.

    The slack is what rounding to the program's decimal places takes:
    half a unit in the last place in height (0.0005 mm in millimeters,
    0.0001 in ÷ 2 in inches), and as much on X and Y. A rough's lines
    are held in plan as a Pocket's are (rule 12), without the arc-fit
    tolerance. A post-processor that writes inches to three decimal
    places cannot hold a finish to the 0.01 mm this rule allows, and its
    export is refused. A failure stops the export with ``emitted line …
    takes operation `op2`'s tool to Z … below the operation's floor``,
    ``… takes operation `op3`'s cutter into the model …`` or ``… into
    material it must keep …``, each with the point in the project's
    coordinates. DreamCarve's own surface operations never fail it; a
    failure is a bug to report.

It also checks that:

- every line is plain ASCII and short enough for the controller's buffer,
  with no character the controller would act on as a command;
- every arc is one the controller will accept once its numbers are rounded
  (an arc that would not be is written as short straight moves, with a
  warning).

Rules 18 to 25, for carving on a surface, glue-ups and two sides, are
in [Safety rules](../reference/safety-rules.md#rules-for-3d-work-glue-ups-and-two-sides),
which lists every rule by its number.

## 3D work

A Surface Rough and a Surface Finish carve a model's whole top, and the
programs are long. What the checks above promise for them, in short:

- **Never below the stock bottom or the floor** (rules 1 and 17). A model that reaches below the stock is cut only to the stock's
  bottom, with a warning; in a recess, no lower than the Pocket's floor;
  over a tab, no lower than the tab's top; beside a heightmap, no lower
  than its edge's height.
- **The bit stays out of the model** (rule 17). Every line of a
  finish is read again against the model with the bit's own shape,
  every 0.03 mm, and a rough's lines against the area each level may
  clear. The only slack is the rounding of the program's last decimal
  place.
- **Kept material is kept** (rule 17): shapes named to keep out
  of, other models, a recess's walls, everything outside the boundary.
- **Descents are fed as plunges** (rule 11). A move that follows
  the surface down is slowed so the bit never goes down faster than the
  plunge rate.
- **A rest rough moves only where it cuts** (rule 26). A rest rough
  relies on the rough before it for how much it cuts, never for where
  it moves: below the stock top every move is a feed inside its own
  areas, it rises to safe Z between inlets, and a later level of an
  inlet is entered from the level above, inside what it cut. The
  safety pass checks every move of it, rapids too, against the areas it
  cuts at each height, worked out again from the project. Run the rough
  it names first: each of its programs says so in its header, and the
  export, the setup sheet and *Program Details* say so too. Run alone
  on uncut stock it still cuts nothing of the model, but its bit takes
  the whole depth of stock at once.
- **An update is never silent in a program** (rule 20). A program is always
  made from the model the project holds. If the model's file has changed
  and you have not taken it, `check`, `export`, the Export step and the
  Warnings drawer say so (`model_source_changed`); with *Update
  automatically* on, a change is never taken while the Export step is
  open.

A failed check stops the export and writes nothing, with the line, the
operation and the point (*emitted line … takes operation `op3`'s cutter
into the model …*). DreamCarve's own surface operations are not expected
to fail it: a failure is a bug, and worth reporting with the project
file.

What the checks cannot do for 3D work:

- **Long programs run unattended.** A finish can run for an hour or
  more. Stay within reach of the emergency stop, at least for the first
  minutes of each program, and check the estimate before you start.
- **Holding a part whose whole top is cut.** Clamps on the top are in
  the way of a finish that covers it. Hold the board by its waste,
  outside the extents `export` prints, or by screws through the waste or
  double-sided tape under it; and keep a cut-out's tabs.
- **A bit's cutting length limits depth.** A program can ask for a cut
  deeper than the bit's flutes reach; the shank then rubs, or the
  collet meets the wood. DreamCarve warns only for a tapered ball nose,
  the one bit that records its flute length (`surface_beyond_flute`).
  Check every bit's reach against the deepest cut `export` prints.
- **A model is only as good as its file.** A model at the wrong scale
  or upside down is cut faithfully. Check its size in Properties or
  `model list` before you cut.

A clean simulation (*No gouges.*) and a passed safety pass mean the
program does what the project says. They are not a substitute for the
steps under [Before every cut](#before-every-cut): an air cut, clamps
outside the extents, and staying at the machine.

## Depths from the stock

A depth of **Through**, **Leave** or **To the middle**
([Operations in the app](operations.md#depth-a-number-through-leave-or-to-the-middle))
is worked out from the thickness you set, by one function that the
toolpaths, the preview, the simulation, the checks and the export all
use (rule 25). Through goes to the thickness plus the through-cut
allowance and never further, so it meets the depth limit exactly. So
**measure the stock**: a thickness set too large leaves a skin, and one
set too small cuts into the spoilboard by the difference, never past
the allowance on top of what you typed. A plain depth past the stock
is an error at its field (`depth_past_stock`), never turned into
Through without your click.

## Turning the stock over

A project cut from [two sides](two-sided.md) has the top side's
programs and the bottom side's. What DreamCarve checks for them:

- **Every rule above holds on each side**, measured from the face that
  is up: a bottom-side program never goes below the bed the stock then
  lies on (by more than an operation's through-cut allowance), and its
  cutter stays out of the model as the model lies turned over.
- **A program belongs to one side** (rule 21). No program holds moves of
  both sides; each says its side, and for the bottom side how the stock
  is turned, in two comment lines after its header. The safety pass
  reads those lines back from every written file.
- **The bottom side is the mirror, exactly** (rule 22). One function turns
  the project over, and the programs, the preview, the simulation and
  the safety pass all use it. A hole drilled from both sides meets
  itself.
- **Model tabs stand.** No written move of any surface operation, on
  either side, goes into a model's tab (rule 17); and no move of any
  other operation, a Profile round the model included, goes into one
  below its top (rule 28): only the surface operations leave a model's
  tabs.
- **The part stays held** (rule 23), worked out from the project before
  anything is written: a model that both sides cut round, with no tab
  and no skin, stops the export for both sides
  ([What holds the part](two-sided.md#what-holds-the-part)). So does a
  part of drawn shapes that both sides cut round (`shape_loose`, rule 23).
- **A twin is two operations** (rule 24). Twins share settings, never
  toolpaths or programs: each is generated, checked and written as an
  operation of its own side, and twins whose settings differ in the
  file stop the export (`twin_differs`).

What it does not check, so you must:

- **That the stock went back where it was.** DreamCarve cannot measure
  it. Hold the stock with dowels or screws through the [alignment
  holes](two-sided.md#alignment-holes), or against a fence on two
  sides; never change X or Y zero between the sides; set Z zero again
  on the face that is up, with the bottom side's first bit.
- **That it was turned the right way.** Left to right is end over end
  about the line that runs front to back; front to back is about the
  line that runs left to right. Turned the other way, every bottom-side
  move is in the wrong place.
- **Finish each side before you turn.** Rough and finish the top side,
  then turn. After the bottom side's rough the part is held only by its
  tabs.
- **A cut-out as large as the board.** A part of drawn shapes is
  checked as a model is (rule 23), but one whose cut reaches the stock's
  edge has no uncut border round it: it is held by what holds the
  board, and the check does not ask of it. Make sure your clamps or
  screws hold it once the second side is cut.
- **Whether a tab is strong enough.** A tab counts when it leaves 0.2 mm
  of stock over 2 mm of outline; whether it holds against your bit in
  your wood is yours to judge.
- **Cut the tabs with the machine stopped**, with a hand saw or a
  flush-cut saw. Nothing DreamCarve writes cuts them.

## What DreamCarve cannot check

- **Clamps and fixtures.** DreamCarve has no idea where they are. The bit
  will cut through anything in its path, at any height below safe Z.
  `export` and `check` print where the bit goes (see "Before every cut"),
  but keeping clamps out of that area is up to you.
- **The stock.** It trusts the size and thickness in the project. It has no
  default thickness: `init` leaves `thickness_mm` and the operation's
  `depth_mm` unset, and export refuses until you enter them, but it cannot
  tell whether what you entered is right. With the default
  `origin.z: "stock_top"`, if your stock is thinner than `thickness_mm`,
  the cut goes deeper into the spoilboard than you planned. If it is
  thicker, the part is not cut free.
  With `origin.z: "stock_bottom"`, a `thickness_mm` entered too thin is
  worse: safe Z is `thickness_mm` plus `safe_z_mm` above the spoilboard,
  not above the real stock top. If the stock is thicker than that, every
  rapid at safe Z drives the bit sideways through the stock; if it is
  thicker by less, the bit clears the stock by less than `safe_z_mm`.
- **Work zero.** It trusts that you set X, Y and Z zero where `origin` says.
  A Z zero set at the spoilboard instead of the stock top puts every pass
  12 mm deeper than intended.
- **The tool.** It trusts that the bit in the spindle is the one in the
  project, with that diameter, and that you set Z zero with that bit.
  For a V-bit it also trusts the angle, and models the bit as a sharp
  point: a real tip has a small flat, so a carve comes out a little
  wider than drawn. A V-bit's tip is easy to touch
  off too low; set Z zero with it gently.
- **Material another program cleared.** With
  `start_plane_cleared_externally`, a V-Carve or a countersink trusts
  that something else cleared its start plane. It counts the bit's flank
  from the stock top, so the shank stays out either way, but it cannot
  see that pocket.
- **The male board.** An [Inlay](inlay.md)'s male programs are checked
  against the male board in the project, as the stock's are against the
  stock: DreamCarve trusts `male_board`'s size and thickness as it trusts
  the stock's. Measure the male board and set
  `male_board.thickness_mm` to it; set work zero on the male board with
  its first program, where the origin preset says. The female and the
  male come from one operation, so they always share the drawing, the
  four values and the bit; a project from before format 25 that cut one
  side may now cut both (see [Inlay: projects from before format
  25](../reference/operations/inlay.md#projects-from-before-format-25)).
- **Ridges on a V-Carve floor.** A V-Carve's flat floor counts as cleared
  for a carve or countersink started on it, and is treated as flat. Where
  the V-bit alone cut it, it has ridges `step_over_fraction` times the
  flat depth high, and up to twice that at its rings' corners (`check`
  prints both), which the next cut's flank meets above its start
  plane ([Drill: countersink](../reference/operations/drill.md#start-depth)).
- **Whether the feeds suit the job.** It uses your values exactly. It cannot
  tell whether they suit your machine, bit, and material.
- **Safe Z height.** It keeps rapids at safe Z, but cannot tell whether safe
  Z clears your clamps.
- **Machine limits.** It does not know your machine's travel. Use homing and
  soft limits on the controller.
- **Homing, with a tool-change machine Z.** A `G53` lift goes to a machine
  position, which is right only if the machine was homed since it was
  switched on. `export` reminds you, but cannot tell. Nor can it tell
  whether the machine Z you chose is above the clearance height on your
  machine, so that the lift only goes up. The 6000 mm limit on project coordinates
  only catches typing mistakes; it is not your machine's size.
- **The router, in manual mode.** It cannot tell whether you switched it on.
- **Pause messages.** Your sender may not show why the program paused. Use
  the pause list `export` prints.
- **Your sender, with one program with `M6`.** Whether the program stops at
  a tool change depends on your sender's setting, which DreamCarve cannot
  read ([Senders](post-processors.md#senders)). Nor can it tell that you
  run separate programs in the order listed, with the right bit in each.

## Before every cut

1. **Read the export output.** Check the operations, their depths, the
   extents, and the list of pauses. The extents line gives the range of
   every axis in machine coordinates, the numbers your controller shows
   once work zero is set: `X min..max, Y min..max` for the center of the
   bit and `Z min..max`, where Z min is the deepest cut and Z max is safe Z.
   The line after it widens X and Y by the bit's radius (the largest bit's,
   if there are several): that is where the bit's edge reaches.
2. **Check the stock.** Measure its thickness and compare it with
   `thickness_mm`. Make sure the stock covers the area from work zero to
   `width_mm` by `height_mm`. For an Inlay's male programs, check the
   male board the same way against `male_board`.
3. **Check the clamps.** Keep them outside the area the bit's edge
   reaches, from the printed extents, with room to spare for the collet
   nut. Rapids cross that area at safe Z (Z max), so anything left inside
   it must be well below safe Z.
4. **Use a spoilboard** under any cut that goes through.
5. **Check the bit.** It matches `diameter_mm`, and it is tight in the
   collet.
6. **Fit the first bit, then set work zero** with it where `origin` says,
   and check it by jogging there. `export` names the first bit
   ("Before you start: fit T1 ..."). With more than one bit, run the
   programs in the order `export` lists them. Before each later one, fit
   the bit it names and set Z zero with it; keep X and Y zero. An
   Inlay's male board is a setup of its own: its first program says to
   set work zero (X, Y and Z) again, on the male board. In a two-sided
   project, turn the stock over where `export` says, put it back in the
   same place, keep X and Y zero and set Z zero again
   ([Turning the stock over](#turning-the-stock-over)).
7. **Do an air cut.** Set Z zero well above the stock: more than the cut
   depth plus a margin, for example 20 mm for a 12 mm cut. Run the whole
   program and watch where the bit goes. Then set Z zero back on the stock.
8. **Stay at the machine** with the emergency stop or feed hold in reach.
   Wear eye and hearing protection, and keep dust extraction running.

The project has cut the test parts on real machines: the coaster in the
[first quick start](../quick-start/first-cut.md), the plaque in the
[second](../quick-start/plaque.md), and the sign in the
[third](../quick-start/sign.md), so far without its countersinks. Your
machine, bits and stock are not the project's: treat every program as
untested until its air cut, and watch that closely.
