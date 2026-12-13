# Safety rules

Every program DreamCarve writes is read back and checked against these
rules before it is saved. A program that breaks one is not written:
there are no safety warnings, only errors. Why the check exists, and
what it cannot see, is in [The safety checks](../concepts/safety-checks.md);
what to check yourself is in [Safety](../user-guide/safety.md#before-every-cut).

The rules have one public number each, used across the book. The
internal labels older pages and the project's specifications use are
mapped to them in [Old labels](#old-labels).

## Rules for every program

After writing a program, `export` reads the text back the way the
controller will, and checks it. If any check fails, the export fails
and nothing is written.

Each program is checked against the board it cuts. Every program is cut
on the project's stock except an [Inlay](../user-guide/inlay.md)'s male's, which are
cut on the Inlay's [male board](operations/inlay.md#the-male-board). A male board's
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
   ([Cutting through](operations/profile.md#cutting-through)).
   So is a stock without `thickness_mm` or an operation without
   `depth_mm`: DreamCarve has no defaults for them.
2. **Rapids only at safe Z.** Every rapid (`G0`) move is at or above safe Z.
   The first move of the program is a rapid straight up to safe Z. There
   are two exceptions, both straight down and only into air. Above a ramp
   or helix [entry](operations/pocket.md#entry), and above every straight plunge (a
   `plunge` entry, an [Engrave](../user-guide/engrave.md) pass, a corner-relief notch,
   the start of a [V-Carve](../user-guide/v-carve.md) line, whatever its start depth),
   a rapid straight down from safe Z stops 1 mm above the stock top, or
   1 mm above the floor the same operation has already cut at that point;
   the ramp, helix or plunge at the plunge rate starts there, not at safe
   Z. The check refuses a rapid that stops lower, or over a floor only
   another operation cut. With a [clearance height](../user-guide/post-processors.md#heights-clearance-tool-change-and-park)
   set, moves between parts and between operations rise to it, which is
   higher still: the check holds each operation's first move across the
   work, every move across outside the operations (such as the move to
   the park point) and every stop to it. Without one, moves after the last
   operation are held to the highest safe Z of the program. Inside a [Drill](../user-guide/drill.md), a rapid straight
   down may stop at the retract height above the stock, or inside the
   part of the hole already drilled, and never in uncut material.
3. **No invented feeds.** Every cutting move carries a feed rate you set on
   the tool: the plunge rate for straight-down moves and tab steps, the feed
   rate for everything else. The one value in between is a move that goes
   down while it moves sideways, a ramp or helix [entry](operations/pocket.md#entry)
   or a smooth [tab](../user-guide/tabs.md)'s ramp down: its feed rate is lowered just
   enough that it goes down no faster than the plunge rate (rule 11). A
   Profile's [last pass](operations/profile.md#last-pass) runs its inside arcs slower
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
   [manual spindle control](../user-guide/post-processors.md#manual-spindle-control), the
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
   ([Senders](../user-guide/post-processors.md#senders)). GRBL cannot stop for a tool
   change where you can jog, so DreamCarve refuses `M6` with GRBL.
7. **The controller is in a known state.** The program sets units, the
   work coordinate system and absolute coordinates (`G90`) before it moves,
   and again after every pause and tool change, where you may have changed
   them.
8. **No mirroring, and nothing else.** The program's coordinates are the
   project's, moved to your work zero. Nothing is flipped: a male
   [Inlay](operations/inlay.md#the-mirror-and-which-way-to-flip-the-plug) cuts its
   design mirrored, and says so, but that mirror is in its toolpath,
   which the program then writes as it is. Read back, each
   operation's moves are its toolpath, move for move: every straight move
   ends where the toolpath's does, every arc turns the same way about the
   same center, and there are no moves in between except a rapid split
   into its up-or-down and sideways parts, an arc written as short
   straight moves along it, and a lift to safe Z, or to the clearance
   height, before or after the operation. An arc written in place of a run of straight moves
   ([Arc fitting](../user-guide/project-file.md#arc-fitting)) is accepted only if it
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
   again. A [Photo V-Carve](../user-guide/photo-v-carve.md)'s grooves are widened by
   the width the V-bit cuts at the stock top, `(stock top − Z) ×
   tan(α / 2)` either side, at most its radius, rather than by the whole
   radius: a groove at the picture's edge runs half its width past the
   picture, and this rule keeps that on the stock. A [tapered ball
   nose](../user-guide/tapered-ball-nose.md)'s radius here is the widest it cuts: the
   lower of its width at the top of its flutes and its cutting diameter.

10. **Canned cycles mean what the plain moves mean.** When a Drill is
    written as [canned cycles](operations/drill.md#canned-cycles) (`G81`, `G82`,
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

    - a [Pocket](../user-guide/pocket.md): the whole width of the bit stays inside the
      pocket's outline and outside its islands, `stock_to_leave_mm` away from
      both, arcs counted all the way round. Entry ramps and helixes count
      too. A rest machining Pocket is held to its own outline the same
      way.
    - a [Drill](../user-guide/drill.md): the bit stays inside one of the circles it
      drills. A [countersink](../user-guide/drill.md#countersink), whose bit is wider
      than its holes by design, is held by rule 15 instead.
    - a [Bore](../user-guide/bore.md): the center of the bit stays within the helix
      radius of one of its circles' centers, the circle's radius less the
      bit's and the stock to leave, on the helix, the circle at the bottom and
      the move to the center, so the hole is never cut wider than drawn.
    - an [Engrave](../user-guide/engrave.md): the center of the bit stays on the line.
    - a [Profile](../user-guide/profile.md): the whole width of the bit stays in the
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
      [Bands narrower than the bit](operations/profile.md#bands-narrower-than-the-bit)). Laps, tab rises,
      entry ramps and helixes, lead arcs and corner relief notches all
      count, so a ramp or lead arc that swings into a part, its own or a
      neighbor's, stops the export. A lap that runs along one outline at
      the bit's radius passes even where another, separate shape is
      closer than the bit is wide: that gouge is the `toolpaths_overlap`
      warning. It never passes closer than the radius to another line of
      its own shape, such as an island in a band narrower than the bit;
      DreamCarve refuses that cut before export (see
      [Bands narrower than the bit](operations/profile.md#bands-narrower-than-the-bit)).
      A Profile also leaves its [tabs](../user-guide/tabs.md) standing: a straight plunge
      on the bit's path, below a tab's top, within the stretch a pass rises
      over for that tab (its width plus the bit's diameter, along the path;
      under a smooth tab's slope, below the slope), stops the export. With
      a [last pass](operations/profile.md#last-pass), the passes before it run beside
      the tab, not over it: there a plunge below the tab's top stops the
      export when the bit would cut into the tab the last pass leaves
      standing, wherever along the path that is. The tabs are the
      project's placed tabs and those a tab request places.
      An Inside or Outside Profile cuts only a trench, so below the stock
      top a ramp leg or helix move must run where the operation already
      cut: on the bit's path round the part (widened by a
      [last pass](operations/profile.md#last-pass)'s stock to leave), or along an earlier
      cut where that cut ran below the stock top. A ramp that leaves them,
      into stock that stands full height,
      stops the export. A ramp or helix that starts at or above the stock
      top clears its own way, and so passes.
    - a [V-Carve](../user-guide/v-carve.md): the V-bit's cone, or a tapered ball
      nose's profile, by rule 14. A clearing
      pass is held as a Pocket of the carve's floor: the whole width of its
      end mill stays inside the carved shapes inset by `F × tan(α / 2)`
      (the floor, for flat depth `F` and bit angle `α`; for a tapered
      ball nose, its half-width at `F`), and never below
      the flat depth. A later, smaller pass may run through what an
      earlier one cleared. Each pass is checked only with its own end
      mill, in its own run.
    - an [Inlay](../user-guide/inlay.md): the bit's cone or profile, by rule 14, against its
      board's own material: the design on the female, the surround on the
      male. The surround's outer edge is worked out again from the
      project, not read from the program: with a drawn
      [`boundary`](../user-guide/inlay.md#the-boundary), from the boundary instances as
      they are now, so a program exported before a boundary shape was moved
      fails rule 14 and rule 12 and has to be exported again. A clearing pass is held as a V-Carve's is, as a Pocket of the
      board's floor. A male's [cut-out](operations/inlay.md#cutting-the-plug-free) is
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
    - a [Photo V-Carve](../user-guide/photo-v-carve.md): its grooves, by rule 16, in its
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
    cone, not just its tip, so for a [V-Carve](../user-guide/v-carve.md) or an
    [Inlay](../user-guide/inlay.md) the check holds the cone. It works out from the project, never from the toolpath: the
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
      ([Inlay: the band's outer edge](operations/inlay.md#the-bands-outer-edge)),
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
      the carve does not own, and is refused. DreamCarve's own programs,
      which re-enter a floor with a short descent, pass it;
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

    A [tapered ball nose](../user-guide/tapered-ball-nose.md) is held the same way,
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

    A [Photo V-Carve](../user-guide/photo-v-carve.md) is held by this rule's shank
    check: its flank, engaged from the start plane when an earlier
    Pocket or V-Carve floor at that depth holds the whole picture and from
    the stock top otherwise, never reaches past the cone. Its picture's
    edge is not a wall, so its grooves are held to the picture by rule 16
    instead, and the cone may reach past the edge, which rule 9 keeps on
    the stock.
15. **A countersink goes exactly as deep as its mouth needs.** A
    [countersink](../user-guide/drill.md#countersink)'s depth is never set, only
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
    are fed.** A [Photo V-Carve](../user-guide/photo-v-carve.md)'s limits are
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
      ([Models](../user-guide/models.md#heightmaps)). A model that reaches below the stock is cut to the stock's bottom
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

## Rules for 3D work, glue-ups and two sides

Rules 1, 11 and 17 hold a Surface Rough and a Surface Finish: never
below the stock bottom or the floor, never in the model, never in kept
material, and every descent fed as a plunge. A model's tabs are kept
material: no written move of any surface operation, on either side,
goes into one. The rules below add what 3D work, an inlay glued into a
carved surface, and a two-sided job need.

18. **A carve on a surface stays in its design.** A V-Carve on the
    model's surface, and the female of an Inlay on it, are held to the
    carved surface, made again from the project: no part of the bit
    goes below the carved surface outside the design by more than
    0.01 mm, nor below the floor inside it
    ([V-Carve](operations/v-carve.md#on-the-models-surface),
    [Inlay](operations/inlay.md#an-inlay-in-a-carved-surface)).
19. **After a glue-up, the plug is solid.** The glue-up is a stop
    between the stock's programs. Every program after it is checked as
    if the plug fills its footprint to the stock top: a rapid that
    would pass through the plug below the stock top is refused,
    whatever was cut there before
    ([Inlay: the glue-up](operations/inlay.md#the-glue-up)).
20. **An update is never silent in a program.** A program is always
    made from the model the project holds. If the model's file has
    changed and you have not taken the change, `check`, `export`, the
    Export step and the Warnings drawer say so
    (`model_source_changed`); with *Update automatically* on, a change
    is never taken while the Export step is open.
21. **A program belongs to one side.** No program holds moves of both
    sides of a two-sided project. Each says its side, and for the
    bottom side how the stock is turned, in two comment lines after its
    header, and the check reads those lines back from every written
    file.
22. **The bottom side is the mirror, exactly.** One function turns the
    project over, and the programs, the preview, the simulation and the
    check all use it. A hole drilled from both sides meets itself.
    Every rule above holds on each side, measured from the face that is
    up: a bottom-side program never goes below the bed the stock then
    lies on, by more than an operation's through-cut allowance.
23. **The part stays held.** Worked out from the project before
    anything is written: a model that both sides cut round, with no tab
    and no skin, stops the export for both sides; so does a part of
    drawn shapes that both sides cut round (`shape_loose`). The part
    must be held after every operation, not only at the end
    ([What holds the part](../user-guide/two-sided.md#what-holds-the-part)).
24. **A twin is two operations.** Twins share settings, never
    toolpaths or programs: each is generated, checked and written as an
    operation of its own side, and twins whose settings differ in the
    file stop the export (`twin_differs`).
25. **A depth from the stock is worked out in one place.** Through,
    Leave and To the middle are worked out from the stock's thickness by
    one function that the toolpaths, the preview, the simulation, the
    checks and the export all use. Through goes to the thickness plus
    the through-cut allowance and never further, so it meets rule 1
    exactly. A plain depth past the stock is an error at its field
    (`depth_past_stock`), never turned into Through without your click.
26. **A rest rough moves only where it cuts.** A rest rough relies on
    the rough before it for how much it cuts, never for where it moves.
    Its areas at each height are worked out again from the project, and
    every move of it is checked against them, rapids too: below the
    stock top every move is a feed inside those areas, it rises to safe
    Z between inlets, and a later level of an inlet is entered from the
    level above, inside what it cut. Each of its programs names the
    rough to run first in its header
    ([Surface Rough: Rest roughing](../user-guide/surface-rough.md#rest-roughing)).

27. **A program never runs on across a stop.** No program holds moves
    of an operation marked [Stop after](operations/index.md#stop-after)
    and of an operation after it. The first program after a stop names
    the stop in a comment line of its header, once, and the check reads
    that line back from the written file.
28. **No cut goes into a tab.** Every cutting move of every operation
    in a program, not only a Profile's plunges (rule 12), must keep the
    bit out of each [tab](../user-guide/tabs.md) of its side, below the
    tab's top. The tab is worked out from the project, not from the
    toolpath: the stock the Profiles that cross it leave standing by
    their own rule, the tab's width plus the bit's diameter along each
    one's path (a smooth tab's slope too), from that Profile's floor up
    to the tab's top. On a two-sided project a drawn shape's tab is
    held from each side as that side sees it. A model's tab holds every
    cut but a surface operation's (a surface operation is held to it by
    rule 17): its bar, as wide as the tab, from the model outward across
    the cut round it (where the bit of an operation of either side that
    names the model can reach), up to the tab's top as the side sees
    it. A move may reach into the bar by twice rule 12's allowance, no
    more. The bit counts as a cylinder of its full width from its tip
    up, and each move is read at least every 0.05 mm. A move may reach
    into a tab by a tenth of the crossing bit's radius and rule 12's
    allowance, no more. A move into a tab stops the export with an
    error that names the line, the operation and the tab, for example
    ``emitted line 57 takes operation `op2`'s tool into tab `tab3` at
    1.0000 mm above stock bottom; the tab stands to 3.0000 mm and holds
    the part; nothing is exported``. A Pocket or a neighbor's Profile
    that would clear across a tab is refused the same way: only the
    Profiles that cut the tab's outline rise over it
    ([Which cuts rise over a tab](operations/tabs.md#which-cuts-rise-over-a-tab)).
    No cut but a surface operation's rises over a model's tab, a
    Profile round the model's outline included: one that would cut it
    is refused naming the model, for example ``emitted line 57 takes
    operation `o6`'s tool into tab `tab1` of the model of instance `i1`
    at 14.0000 mm above stock bottom; the tab stands to 16.0000 mm and
    holds the model, and only a surface operation leaves a model's tab:
    keep this cut above the tab's top, cut round the model with surface
    operations, or move the tab; nothing is exported``.

## Old labels

Earlier pages of this book, the project's specifications and its code
use internal labels (S1, S19…) for these rules. They map to the public
numbers so:

| Old label | Rule |
| --- | --- |
| S1, S15 | 1 |
| S2 | 2 |
| S3 | 3 |
| S4 | 4 |
| S5 | 7 |
| S6, S12 | 8 |
| S7 | 9 |
| S11 | 10 |
| S10, S26 | 11 |
| S9, S14 | 12 |
| S16 | 13 |
| S17 | 14 |
| S18 | 15 |
| S19 | 16 |
| S23, S24, S25 | 17 |
| S35 | 18 |
| S34 | 19 |
| S27 | 20 |
| S28 | 21 |
| S30 | 22 |
| S29, S36 | 23 |
| S33 | 24 |
| S32 | 25 |
| S37 | 26 |
| S38 | 27 |
| S39 | 28 |

Rules 5 and 6 have no old label in the book. S22 (the simulation only
reads the programs) is not a check on a program: see
[Simulation](../user-guide/simulation.md).
