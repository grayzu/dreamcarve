// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The crate's error type. Every safety violation found in an emitted
//! program is an [`ExportError`], never a warning
//! (`docs/specs/phase-1/design.md`, "Emission", step 7).

use dc_cam::FeedField;
use dc_project::{Face, InstanceId, OperationId, PostProcessorError, SideError, TabId, ToolId};

/// Why G-code could not be exported. When `emit` returns one of these, no
/// program is produced.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The project's post-processor names no bundled definition version.
    /// Loading a project already refuses that, so only a project built in
    /// code gets here.
    #[error(transparent)]
    PostProcessor(#[from] PostProcessorError),
    /// There is nothing to export: no operation is enabled.
    #[error("no enabled operation to export")]
    NoEnabledOperations,
    /// There is nothing to export: operations are enabled, and none of
    /// them cuts anything, so no program would hold a cut.
    #[error(
        "no enabled operation cuts anything, so there is no program to write; each one's warning says why it cuts nothing"
    )]
    NothingCut,
    /// A run is tagged for the male board (#498) but its operation is no
    /// Inlay, or an Inlay whose male board has no thickness, so there is no
    /// board to hold it to.
    #[error(
        "operation `{op}` has a run on the male board, but it is not an Inlay with a measured male board"
    )]
    NotOnMaleBoard {
        /// The operation.
        op: OperationId,
    },
    /// One program would hold moves of both sides (S28): the stock is
    /// turned over between them, so each side is cut by programs of its
    /// own.
    #[error(
        "operation `{other}` is cut from the other side than operation `{first}`, the program's first; a program is of one side, and the stock is turned over between them"
    )]
    MixedSides {
        /// The program's first operation.
        first: OperationId,
        /// The first operation of the other side.
        other: OperationId,
    },
    /// A written program of a stock cut from two sides does not say
    /// which side it is, says it twice, or says the other side or the
    /// other way of turning the stock over (S28). `expected` is the side
    /// it was written for; `None` when it was written for no side.
    #[error(
        "{}",
        match .expected {
            Some(face) => format!(
                "the program's header does not name the {} side and how the stock lies for it, once each and nothing else; nothing is exported",
                face.as_str()
            ),
            None => "the program is for a stock cut from two sides and was written for neither; nothing is exported".to_owned(),
        }
    )]
    SideHeader {
        /// The side the program was written for.
        expected: Option<Face>,
    },
    /// The project has no view from the side a run is cut from (S30):
    /// it has one side, or its stock cannot be turned over.
    #[error("a run is cut from the {} side, but {reason}; nothing is exported", .face.as_str())]
    SideView {
        /// The side asked for.
        face: Face,
        /// Why there is no view of it.
        reason: SideError,
    },
    /// A run of a two-sided project is not of the operation as its
    /// side's view has it ([`dc_project::Project::on_side`]): the
    /// operation is not on that side, or was taken from the project as
    /// drawn and not from the view, so its toolpath is not known to be
    /// made in that side's frame (S28, S30).
    #[error(
        "operation `{op}` was not given as the {} side's view of the project has it, so its run is not known to be cut from that side; nothing is exported",
        .face.as_str()
    )]
    NotOnSide {
        /// The operation.
        op: OperationId,
        /// The side the run says it is cut from.
        face: Face,
    },
    /// A Photo V-Carve's run on the bottom side: a picture has no
    /// mirrored form (`photo_on_bottom_side`).
    #[error(
        "operation `{op}` is a Photo V-Carve on the bottom side, which is not cut: a picture has no mirrored form; nothing is exported"
    )]
    PhotoOnBottom {
        /// The operation.
        op: OperationId,
    },
    /// A model that operations of both sides of a two-sided project cut
    /// round would be joined to the standing stock by nothing once
    /// operation `op` is cut: no tab and no skin (S29,
    /// [`dc_cam::surface::holding`]). The emitter asks the project
    /// itself, whatever its caller checked, and writes no program of
    /// either side.
    #[error(
        "operation `{op}` would leave the model of instance `{instance}` loose, joined to the stock by nothing once it is cut: add tabs round it, or leave a skin; nothing is exported"
    )]
    PartLoose {
        /// The operation after which nothing holds the model.
        op: OperationId,
        /// The model's instance.
        instance: InstanceId,
    },
    /// A part of drawn shapes that operations of both sides of a
    /// two-sided project cut round would be joined to the standing stock
    /// by nothing once operation `op` is cut (twins-and-through S36,
    /// [`dc_cam::surface::holding`]). The emitter asks the project
    /// itself, whatever its caller checked, and writes no program of
    /// either side.
    #[error(
        "operation `{op}` would leave the shape of instance `{instance}` loose, joined to the stock by nothing once it is cut: add tabs to it, which both sides leave, or leave a skin; nothing is exported"
    )]
    ShapeLoose {
        /// The operation after which nothing holds the part.
        op: OperationId,
        /// The shape's instance.
        instance: InstanceId,
    },
    /// Whether the parts of a two-sided project stay held cannot be
    /// worked out, because an operation that cuts round a model cannot
    /// be read (S29): a part not known to be held is not cut.
    #[error(
        "whether each part stays held once both sides are cut cannot be worked out: {reason}; nothing is exported"
    )]
    HoldUnknown {
        /// What could not be read, as `dc-cam` says it.
        reason: String,
    },
    /// Two Inlays' male runs are on different male boards (#498): every
    /// male program of a project is cut on the one male board.
    #[error(
        "operation `{op}` cuts its male on a male board other than operation `{first}`'s; give every Inlay the same male_board"
    )]
    MaleBoardsDiffer {
        /// The later Inlay.
        op: OperationId,
        /// The first Inlay of the male board's runs.
        first: OperationId,
    },
    /// The male board of an Inlay on the model's surface cannot be made
    /// to check its programs against: its plug's face, area or board
    /// (carved-inlay addendum, capability 209), as generation would
    /// refuse it.
    #[error("operation `{op}`'s male on the model's surface cannot be checked: {reason}")]
    MaleFace {
        /// The Inlay.
        op: OperationId,
        /// Why, in generation's words.
        reason: String,
    },
    /// The stock after the glue-up of an Inlay on the model's surface
    /// cannot be made to check its programs against (S34): the plug's
    /// footprint or the flush-up's project, as generation would refuse
    /// it.
    #[error("operation `{op}`'s glue-up cannot be checked: {reason}")]
    GlueUpFootprint {
        /// The Inlay.
        op: OperationId,
        /// Why, in generation's words.
        reason: String,
    },
    /// S34: one program would hold moves from both sides of a glue-up;
    /// the stock's programs before it and after it are setups of their
    /// own.
    #[error(
        "operation `{op}` is cut on the other side of the glue-up from the program's first run; the programs before and after a glue-up are separate"
    )]
    GlueUpMixed {
        /// The first operation on the other side of the glue-up.
        op: OperationId,
    },
    /// S34: a flush-up run is cut before its glue-up, where the plug it
    /// flushes is not yet in the stock, or with no glue-up at all.
    #[error(
        "operation `{op}`'s flush-up is not after its glue-up; it is cut only once the plug is glued in"
    )]
    FlushUpBeforeGlueUp {
        /// The Inlay.
        op: OperationId,
    },
    /// S34: a program after a glue-up does not name it in its header,
    /// once, or a program before one does.
    #[error(
        "{}",
        if *.glued {
            "the program is cut after the glue-up and its header does not say so, once; nothing is exported"
        } else {
            "the program's header names a glue-up it is not cut after; nothing is exported"
        }
    )]
    GlueUpHeader {
        /// Whether the program is cut after the glue-up.
        glued: bool,
    },
    /// S38: one program would hold moves of an operation marked Stop
    /// after and of an operation after it; the program ends at the stop.
    #[error(
        "operation `{next}` is in the same program as `{op}`, which is marked Stop after; the program ends after it; nothing is exported"
    )]
    StopRunsOn {
        /// The operation marked Stop after.
        op: OperationId,
        /// The first operation after it in the program.
        next: OperationId,
    },
    /// S38: the first program after a stop does not name the stop in its
    /// header, once, or a program names a stop it does not follow.
    #[error(
        "the program's header does not name the stop after `{op}` once, as the first program after it must; nothing is exported"
    )]
    StopHeader {
        /// The operation the stop is after.
        op: OperationId,
    },
    /// S34: after a glue-up, a rapid passes over the plug's footprint
    /// below the stock top (and its entry clearance), where the plug
    /// stands solid to the top whatever was cut before.
    #[error(
        "emitted line {line} is a rapid at {z_mm:.4} mm above stock bottom over the glued-in plug, which stands solid to the stock top ({top_mm:.4} mm); nothing is exported"
    )]
    RapidIntoPlug {
        /// 1-based line number in the program.
        line: usize,
        /// The rapid's lowest height above stock bottom, mm.
        z_mm: f64,
        /// The stock top, mm above stock bottom.
        top_mm: f64,
    },
    /// S39: a cutting move takes its tool into a tab, below the tab's top,
    /// into the stock the Profiles that cross the tab leave standing there
    /// (`docs/specs/phase-7/twins-and-through.md`, capability 276).
    #[error(
        "emitted line {line} takes operation `{op}`'s tool into tab `{tab}` at {z_mm:.4} mm above stock bottom; the tab stands to {top_mm:.4} mm and holds the part; nothing is exported"
    )]
    CutIntoTab {
        /// 1-based line number in the program.
        line: usize,
        /// The operation whose move it is.
        op: OperationId,
        /// The tab it cuts into.
        tab: TabId,
        /// The tool's tip there, mm above stock bottom.
        z_mm: f64,
        /// The tab's top, mm above stock bottom.
        top_mm: f64,
    },
    /// S39: a cutting move of an operation that is not a surface
    /// operation takes its tool into a model's tab, below its top, across
    /// the cut round the model (`docs/specs/phase-7/twins-and-through.md`,
    /// capability 280). Only the surface operations leave a model's tab;
    /// a Profile round the model does not rise over it.
    #[error(
        "emitted line {line} takes operation `{op}`'s tool into tab `{tab}` of the model of instance `{instance}` at {z_mm:.4} mm above stock bottom; the tab stands to {top_mm:.4} mm and holds the model, and only a surface operation leaves a model's tab: keep this cut above the tab's top, cut round the model with surface operations, or move the tab; nothing is exported"
    )]
    CutIntoModelTab {
        /// 1-based line number in the program.
        line: usize,
        /// The operation whose move it is.
        op: OperationId,
        /// The tab it cuts into.
        tab: TabId,
        /// The model's instance the tab stands on.
        instance: InstanceId,
        /// The tool's tip there, mm above stock bottom.
        z_mm: f64,
        /// The tab's top, mm above stock bottom.
        top_mm: f64,
    },
    /// One program would cut on two boards (#498): the stock and an
    /// Inlay's male board are two setups, each with its own programs.
    #[error(
        "operation `{op}` has a run on another board than the program's first; each board is cut by programs of its own"
    )]
    BoardsMixed {
        /// The first operation on the other board.
        op: OperationId,
    },
    /// An operation's tool is not in the project's tool list.
    #[error("operation `{op}` uses tool `{tool}`, which is not in the project")]
    UnknownTool {
        /// The operation.
        op: OperationId,
        /// The missing tool id.
        tool: ToolId,
    },
    /// Two tools of one program resolve to the same `T` number: a set
    /// `number`, or the 1-based place in the tool list of a tool with none
    /// (#120). The program would fit the wrong bit. Validation refuses
    /// such a project first.
    #[error(
        "tools `{other}` and `{tool}` would both be T{number} in the program; give one of them another number"
    )]
    DuplicateToolNumber {
        /// The later tool.
        tool: ToolId,
        /// The earlier tool with that number.
        other: ToolId,
        /// The number both resolve to.
        number: u32,
    },
    /// A program that changes tools would write tool `tool` as `T<number>`,
    /// above the post-processor's `max_tool_number`: a controller whose
    /// tool table has `max` entries refuses the line at the machine
    /// (grblHAL `error:38`). Validation refuses an own number above it
    /// first.
    #[error(
        "tool `{tool}` would be T{number} in the program, above post_processor.max_tool_number {max}; your controller's tool table has no T{number}. Give the tool a number up to {max}, or set tool_numbers to \"in_cut_order\""
    )]
    ToolNumberAboveMax {
        /// The tool.
        tool: ToolId,
        /// The number it would be written with.
        number: u32,
        /// The limit.
        max: u32,
    },
    /// A tool's `number` is 0: `T0` is no tool. Validation refuses it
    /// first.
    #[error("tool `{tool}` has number 0; a tool number is 1 or more")]
    ToolNumberZero {
        /// The tool.
        tool: ToolId,
    },
    /// A tool lacks a feed or plunge rate: unset, or not a positive number.
    /// Rates are never invented.
    #[error("tool `{tool}` has no usable {field}")]
    MissingFeed {
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique (#71).
        tool_id: ToolId,
        /// Which rate is missing.
        field: FeedField,
    },
    /// The stock thickness is unset, so neither safe Z nor, with Z zero at
    /// the stock top, the work origin is known. It is never defaulted
    /// (#64).
    #[error("the stock has no thickness_mm; export fails until it is set")]
    MissingThickness,
    /// A tool lacks a spindle speed, or it is 0. Speeds are never invented.
    #[error("tool `{tool}` has no spindle speed (rpm)")]
    MissingRpm {
        /// The tool's name.
        tool: String,
        /// The tool's id: names need not be unique (#71).
        tool_id: ToolId,
    },
    /// One program was asked for operations that use more than one tool,
    /// but the post-processor's tool-change mode is not `"m6"`, or its tool
    /// change has no `M6`, so the program cannot stop for the user to change
    /// the bit (#57, #95). GRBL 1.1 has no `M6`, and its `M0` pause is a
    /// feed hold, in which it refuses to jog. `emit_programs` writes one
    /// program per tool run instead.
    #[error(
        "post-processor `{post}` does not change tools within one program (that needs tool_change.mode \"m6\" and an M6 command), but the enabled operations use {}; export one program per tool run instead",
        .tools.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ")
    )]
    ToolChangeNotSupported {
        /// The post-processor's id.
        post: String,
        /// The tools' names, in the order the program would use them.
        tools: Vec<String>,
    },
    /// One program with tool changes was asked for (`export --one-program`,
    /// `ProgramSplit::OneProgram`), but the post-processor's tool change has
    /// no `M6` line, so no program of its own can stop for the user to
    /// change the bit (#57). GRBL 1.1 has no `M6`. Checked before anything
    /// is emitted, whatever the operations' tools.
    #[error(
        "post-processor `{post}` has no M6 tool change, so it cannot write one program with tool changes; export one program per tool run instead"
    )]
    OneProgramNeedsM6 {
        /// The post-processor's id.
        post: String,
    },
    /// The post-processor lacks a command the safety rules need (S5): the
    /// units command for the output units, or the work-coordinate select.
    #[error("post-processor `{post}` has no `{field}`, which every program must start with")]
    MissingCommand {
        /// The post-processor's id.
        post: String,
        /// The missing field, as it is spelled in the definition.
        field: &'static str,
    },
    /// The post-processor's axis mapping is not usable: two project axes
    /// share a machine axis, or project Z does not drive machine Z.
    #[error(
        "post-processor `{post}` maps axes {x}, {y}, {z}; each project axis needs its own machine axis, and Z must stay +Z"
    )]
    InvalidAxisMapping {
        /// The post-processor's id.
        post: String,
        /// Machine axis for project X, as written in the definition.
        x: String,
        /// Machine axis for project Y.
        y: String,
        /// Machine axis for project Z.
        z: String,
    },
    /// The spindle dwell is negative or not a number.
    #[error("post-processor `{post}` has spindle dwell {duration_s} s; it must be 0 or more")]
    InvalidDwell {
        /// The post-processor's id.
        post: String,
        /// The dwell, seconds.
        duration_s: f64,
    },
    /// The post-processor writes too few decimal places for the output
    /// units, so rounding could hide a real error from the safety pass.
    #[error(
        "post-processor `{post}` writes {places} decimal places in {units}; at least {min} are needed"
    )]
    TooFewDecimalPlaces {
        /// The post-processor's id.
        post: String,
        /// `mm` or `inch`.
        units: &'static str,
        /// Decimal places the definition asks for.
        places: u8,
        /// The minimum DreamCarve accepts.
        min: u8,
    },
    /// A value to be written is not a finite number.
    #[error("cannot write {value} as a G-code number")]
    NonFiniteNumber {
        /// The value.
        value: f64,
    },
    /// A cutting move in an operation's toolpath carries no usable feed.
    #[error("operation `{op}` move {index} cuts without a feed rate")]
    MoveWithoutFeed {
        /// The operation.
        op: OperationId,
        /// Index of the move in the toolpath.
        index: usize,
    },
    /// An operation's toolpath starts with an arc, so the arc has no start.
    #[error("operation `{op}` move {index} is an arc with no known start point")]
    ArcWithoutStart {
        /// The operation.
        op: OperationId,
        /// Index of the move in the toolpath.
        index: usize,
    },
    /// A line of the emitted program could not be read back as G-code.
    #[error("emitted line {line} is not valid G-code: {reason}")]
    Unparseable {
        /// 1-based line number in the program.
        line: usize,
        /// What is wrong with it.
        reason: String,
    },
    /// A line of the emitted program contains characters the controller
    /// acts on immediately (`!`, `~`, `?`, control and non-ASCII bytes), or
    /// is longer than the controller's line buffer.
    #[error("emitted line {line} is unsafe to send: {reason}")]
    UnsafeLine {
        /// 1-based line number in the program.
        line: usize,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The emitted program contains a `G` or `M` code outside the set
    /// DreamCarve emits and its safety pass models.
    #[error("emitted line {line} contains `{word}`, which DreamCarve never sends")]
    ForbiddenWord {
        /// 1-based line number in the program.
        line: usize,
        /// The word.
        word: String,
    },
    /// #312: a setup code the definition's header writes (`G50`, `G69`)
    /// appears where `emit` never writes it: with other words on its line,
    /// or outside the header and the setup after a stop.
    #[error("emitted line {line} has `{word}` where DreamCarve never sends it: {reason}")]
    MisplacedSetupWord {
        /// 1-based line number in the program.
        line: usize,
        /// The word.
        word: String,
        /// Why it is refused.
        reason: &'static str,
    },
    /// S5: the program does not select units, a work-coordinate system, and
    /// absolute distance mode before its first motion or spindle start.
    #[error("the program does not set {what} before it moves")]
    MissingSetup {
        /// What is missing: units, work coordinates, or absolute distance
        /// mode.
        what: &'static str,
    },
    /// S5: after a pause the program moves, or starts the spindle, before
    /// it sets units, work coordinates, and absolute distance mode again.
    /// The user may change any of them at the controller during a pause.
    #[error(
        "emitted line {line} moves before the program sets {what} again after the pause on line {pause_line}"
    )]
    MissingSetupAfterPause {
        /// 1-based line number of the move or spindle start.
        line: usize,
        /// 1-based line number of the pause.
        pause_line: usize,
        /// What is missing.
        what: &'static str,
    },
    /// S1: a move ends below the stock bottom minus the operation's
    /// through-cut allowance.
    #[error(
        "emitted line {line} moves to Z {z_mm:.4} mm, below the lowest permitted {floor_mm:.4} mm (stock bottom minus through-cut allowance)"
    )]
    BelowMaterialBottom {
        /// The operation the line belongs to, if any.
        op: Option<OperationId>,
        /// 1-based line number in the program.
        line: usize,
        /// The move's Z above stock bottom, mm.
        z_mm: f64,
        /// The lowest permitted Z above stock bottom, mm.
        floor_mm: f64,
    },
    /// S7: a cut, widened by its tool's radius, leaves the stock
    /// rectangle (#62).
    #[error("emitted line {line} cuts {overhang_mm:.3} mm past the stock's {side} edge")]
    OffStock {
        /// The operation the line belongs to, if any.
        op: Option<OperationId>,
        /// 1-based line number in the program.
        line: usize,
        /// The edge, in project axes: `-X`, `+X`, `-Y`, or `+Y`.
        side: &'static str,
        /// How far past it the cutter's edge reaches, mm.
        overhang_mm: f64,
    },
    /// S2: a rapid ends below safe Z, or travels in XY from below safe Z
    /// or from an unknown height.
    #[error("emitted line {line} is a rapid below safe Z ({safe_z_mm:.4} mm above stock bottom)")]
    RapidBelowSafeZ {
        /// 1-based line number in the program.
        line: usize,
        /// The offending height above stock bottom, mm; `None` when the
        /// height is not yet known.
        z_mm: Option<f64>,
        /// Safe Z above stock bottom, mm.
        safe_z_mm: f64,
    },
    /// S15: inside a Drill, a rapid in Z alone descends below the stock
    /// top deeper than any cut has reached at that XY, into uncut material.
    #[error(
        "emitted line {line} rapids down to {z_mm:.4} mm above stock bottom, into material no cut has opened at that point"
    )]
    RapidIntoUncut {
        /// 1-based line number in the program.
        line: usize,
        /// Where the rapid ends, above stock bottom, mm.
        z_mm: f64,
        /// The deepest a cut has reached at that XY, mm above stock bottom;
        /// `None` when no cut has been made there.
        cut_mm: Option<f64>,
    },
    /// S3: a cutting move has no active feed rate.
    #[error("emitted line {line} cuts with no feed rate set")]
    CutWithoutFeed {
        /// 1-based line number in the program.
        line: usize,
    },
    /// S3: a cutting move's feed is neither the tool's feed nor its plunge
    /// rate.
    #[error("emitted line {line} cuts at {feed_mm_min:.3} mm/min, which is not a rate of its tool")]
    FeedNotFromTool {
        /// 1-based line number in the program.
        line: usize,
        /// The active feed, mm/min.
        feed_mm_min: f64,
    },
    /// A cutting move (`G1`, `G2` or `G3`) is on a line of no operation
    /// (review 1.10): there is no toolpath to read it back against (S6),
    /// no material to hold it to (S9), and no tool whose rates and radius
    /// S3, S7 and S10 could check it by. DreamCarve writes every cut
    /// inside its operation's lines, so only a post-processor
    /// definition's header or footer line can be one.
    #[error(
        "emitted line {line} cuts outside every operation, so no rule can hold it to a toolpath, a material or a tool"
    )]
    CutOutsideOperation {
        /// 1-based line number in the program.
        line: usize,
    },
    /// S4: a cutting move happens while the spindle is off or without a
    /// speed.
    #[error("emitted line {line} cuts while the spindle is not running")]
    SpindleNotRunning {
        /// 1-based line number in the program.
        line: usize,
    },
    /// S4: a cutting move follows a spindle start with no spin-up dwell.
    #[error("emitted line {line} cuts before the spindle has had its spin-up dwell")]
    SpindleNotUpToSpeed {
        /// 1-based line number in the program.
        line: usize,
    },
    /// S4: the program ends without stopping the spindle after its last move.
    #[error("the program does not stop the spindle after its last move")]
    SpindleNotStopped,
    /// S4 (manual spindle control): a tool's first cut is not preceded by
    /// an `M0`, at safe Z and after the previous cut, for the user to turn
    /// the router on.
    #[error("emitted line {line} cuts before a pause, at safe Z, to turn the router on")]
    RouterNotStarted {
        /// 1-based line number of the cut.
        line: usize,
    },
    /// S4: an `M0` where Z is unknown or below safe Z. The user fits tools
    /// and switches the router at a pause, so the bit must be clear of the
    /// work.
    #[error("emitted line {line} pauses below safe Z, or where Z is not known")]
    PauseNotAtSafeZ {
        /// 1-based line number of the pause.
        line: usize,
    },
    /// S4: the spindle starts with no retract to safe Z since the last
    /// pause. The user may have fitted a tool and set Z zero at the pause,
    /// so Z is not known until the program moves to it again.
    #[error(
        "emitted line {line} starts the spindle without a retract to safe Z after the last pause"
    )]
    SpindleStartNotAtSafeZ {
        /// 1-based line number of the spindle start.
        line: usize,
    },
    /// S4 (manual spindle control): the program has no `M0` at safe Z after
    /// its last cut for the user to turn the router off.
    #[error("the program does not pause, at safe Z, to turn the router off after its last cut")]
    RouterNotStopped,
    /// A G2/G3 line whose start and end radii differ by more than GRBL and
    /// grblHAL accept (0.005 mm and 0.1 % of the radius).
    #[error(
        "emitted line {line} is an arc the controller would reject (radius error {delta_mm:.4} mm)"
    )]
    ArcRejected {
        /// 1-based line number in the program.
        line: usize,
        /// Difference between start and end radius, mm.
        delta_mm: f64,
    },
    /// A G2/G3 line whose end is its start within the written precision.
    /// The controller cuts a full circle, which DreamCarve never emits on
    /// purpose, and whose reach S7 and the extents would have to guess.
    #[error(
        "emitted line {line} is an arc that ends where it starts, which the controller cuts as a full circle"
    )]
    FullCircleArc {
        /// 1-based line number in the program.
        line: usize,
    },
    /// S12: a `G2`/`G3` written in place of straight toolpath moves does
    /// not follow them: its start or end is not a toolpath vertex, a vertex
    /// between lies off the arc by more than the arc-fit tolerance, it
    /// sweeps more than 90°, or it turns against the vertices.
    #[error(
        "emitted line {line} is an arc in place of operation `{op}`'s straight moves that does not follow them"
    )]
    ArcFitViolation {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
    },
    /// S10: a cutting move descends faster than its tool's plunge rate:
    /// its feed times the sine of its slope is above the plunge rate. A
    /// ramp, a helix, a tab's down slope and a straight plunge are all
    /// held to it.
    #[error("emitted line {line} of operation `{op}` descends faster than its tool's plunge rate")]
    EntryTooSteep {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
    },
    /// S9: a cutting move takes the tool out of the material its operation
    /// may cut: past a Pocket's wall, its stock to leave, or into an island; off
    /// a Drill's holes; or off an Engrave's lines.
    #[error("emitted line {line} takes operation `{op}`'s tool outside the material it may cut")]
    OffMaterial {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
    },
    /// S17 (`docs/specs/phase-3/design.md`, "Safety pass"): a V-bit's cone
    /// crosses a wall of its carved region below the start plane, its tip
    /// leaves the region or is below the flat depth, or a cut above the
    /// start plane is not a vertical descent over the carve. The point is
    /// where the overlap is worst, project space, mm.
    #[error(
        "emitted line {line} takes operation `{op}`'s V-bit {overlap_mm:.3} mm past the material it may cut, at X {x_mm:.3} Y {y_mm:.3} Z {z_mm:.3} (project space)"
    )]
    ConeOffMaterial {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// X of the worst point, project space, mm.
        x_mm: f64,
        /// Y of the worst point, project space, mm.
        y_mm: f64,
        /// Z of the worst point, project space, mm.
        z_mm: f64,
        /// How far past the material the cone, the tip or the cut reaches
        /// there, mm.
        overlap_mm: f64,
    },
    /// S17, the shank (security review H4): the V-bit's flank is engaged
    /// deeper than its cone is tall, measured from the stock top (or from
    /// a start plane an enabled earlier Pocket has cleared), so the shank
    /// would cut. A tip below the cone height is this too.
    #[error(
        "emitted line {line} engages operation `{op}`'s V-bit {engaged_mm:.3} mm deep, past its {cone_mm:.3} mm cone, so its shank would cut"
    )]
    ConeHeightExceeded {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// The engagement, mm: from the stock top (or the cleared start
        /// plane) down to the tip.
        engaged_mm: f64,
        /// The cutting height, mm: a V-bit's cone height, `diameter / (2 ·
        /// tan(α/2))`, or a tapered ball nose's `min(flute_length_mm, h_R)`.
        cone_mm: f64,
    },
    /// S18 (`docs/specs/phase-3/design.md`, "Safety pass"; #427): a
    /// countersink cut is not a straight plunge at one of its holes'
    /// centres from at most the retract plane to exactly the derived
    /// depth, a rapid in its span ends below the retract plane, or the
    /// span writes a canned cycle. `expected_mm` is the derived bottom and
    /// `found_mm` where the line ends, both project space, mm; they agree
    /// when the line is at the right depth but off a centre, slanted, an
    /// arc or a cycle.
    #[error(
        "emitted line {line} breaks operation `{op}`'s countersink: every cut must be a straight plunge at a hole's center, from no higher than the retract plane to Z {expected_mm:.3}, written as plain moves, and every rapid must stay at or above the retract plane; this line ends at Z {found_mm:.3} (project space)"
    )]
    CountersinkDepth {
        /// The operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// The Z the line had to reach, project space, mm.
        expected_mm: f64,
        /// The Z it reaches, project space, mm.
        found_mm: f64,
    },
    /// S19 (format 27, #646): a cut of a Photo V-Carve ends outside its
    /// picture's footprint, below the start plane less its maximum depth,
    /// or above the start plane while it moves across, away from a link.
    /// The point is where the line ends, project space.
    #[error(
        "emitted line {line} takes operation `{op}`'s V-bit to ({x_mm:.3}, {y_mm:.3}) mm, outside its picture or deeper than its max_depth_mm; a Photo V-Carve's grooves stay in the picture's footprint, between its start plane and its maximum depth below it"
    )]
    GrooveOffPicture {
        /// The Photo V-Carve.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the line ends, project X, mm.
        x_mm: f64,
        /// Where the line ends, project Y, mm.
        y_mm: f64,
    },
    /// S19 (format 27, #646): a move across below safe Z between two of a
    /// Photo V-Carve's grooves is a rapid, or is fed at another height
    /// than its link height (`stepover_retract_mm` above the start plane,
    /// or the stock top plus the entry clearance when the start plane is
    /// only vouched for).
    #[error(
        "emitted line {line} moves operation `{op}`'s V-bit between two grooves as a rapid or away from its link height; a Photo V-Carve crosses between grooves fed, at stepover_retract_mm above its start plane"
    )]
    GrooveLinkRapid {
        /// The Photo V-Carve.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
    },
    /// S23 (`docs/specs/phase-7/design.md`, "The safety pass"): a cutting
    /// move of a Surface Rough or a Surface Finish goes below the
    /// operation's floor: the stock's bottom, its models' bottom, the
    /// floor of the Pocket they stand in, or a tab's top over a tab. The
    /// point is where it is lowest, project space, mm.
    #[error(
        "emitted line {line} takes operation `{op}`'s tool to Z {z_mm:.3} at X {x_mm:.3} Y {y_mm:.3} (project space, mm), below the operation's floor at {floor_z_mm:.3}; a surface operation never cuts below the stock's bottom, its models' bottom or the floor of the Pocket they stand in, and over a model's tab never below the tab's top, which it leaves standing"
    )]
    BelowSurfaceFloor {
        /// The surface operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the tip is, project X, mm.
        x_mm: f64,
        /// Where the tip is, project Y, mm.
        y_mm: f64,
        /// Where the tip is, project Z, mm.
        z_mm: f64,
        /// The floor there, project Z, mm.
        floor_z_mm: f64,
    },
    /// S24: a cutting move of a surface operation puts the cutter in the
    /// model, or nearer it than the operation's stock to leave: a finish's
    /// tip is below the lowest its cutter's shape may be over the model
    /// there, or a rough's cutter is over or beside the model at its
    /// level. The point is where the tip is, project space, mm; `by_mm`
    /// is how far below the allowed height it is, when that is a height.
    #[error(
        "emitted line {line} takes operation `{op}`'s cutter into the model, or nearer it than the operation leaves, at X {x_mm:.3} Y {y_mm:.3} Z {z_mm:.3} (project space, mm){}; a surface operation's cutter stays out of its models",
        by_mm.map(|by| format!(", {by:.3} mm too low")).unwrap_or_default()
    )]
    InsideModel {
        /// The surface operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the tip is, project X, mm.
        x_mm: f64,
        /// Where the tip is, project Y, mm.
        y_mm: f64,
        /// Where the tip is, project Z, mm.
        z_mm: f64,
        /// How far below the lowest allowed height the tip is, mm; `None`
        /// for a rough, whose cutter is beside the model at its level.
        by_mm: Option<f64>,
    },
    /// S35: a cutting move of a carve on the model's surface (a V-Carve
    /// or an Inlay with *On the model's surface*) puts its bit below the
    /// carved surface outside the design, or below the floor inside it,
    /// by more than 0.01 mm. The point is the tool's tip, project space,
    /// mm.
    #[error(
        "emitted line {line} takes operation `{op}`'s bit {below_mm:.3} mm below the carved surface outside its design, or below its floor, with its tip at X {x_mm:.3} Y {y_mm:.3} Z {z_mm:.3} (project space, mm); a carve on the surface stays in its design (S35)"
    )]
    OutsideCarve {
        /// The carve.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the tip is, project X, mm.
        x_mm: f64,
        /// Where the tip is, project Y, mm.
        y_mm: f64,
        /// Where the tip is, project Z, mm.
        z_mm: f64,
        /// How far below, mm.
        below_mm: f64,
    },
    /// S25: a cutting move of a surface operation puts the cutter in
    /// material the operation must keep: outside its boundary, in a shape
    /// it keeps out of, over a model it does not name, or in the wall of
    /// the Pocket its models stand in. The point is where the tip is,
    /// project space, mm.
    #[error(
        "emitted line {line} takes operation `{op}`'s cutter into material it must keep, at X {x_mm:.3} Y {y_mm:.3} Z {z_mm:.3} (project space, mm): outside the operation's boundary, in a shape it keeps out of, over another model, or in the wall of the Pocket its models stand in"
    )]
    InKeptMaterial {
        /// The surface operation.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the tip is, project X, mm.
        x_mm: f64,
        /// Where the tip is, project Y, mm.
        y_mm: f64,
        /// Where the tip is, project Z, mm.
        z_mm: f64,
    },
    /// S37: a move of a rest rough below the stock top leaves the areas
    /// it cuts (rest-rough functional spec): a rapid that moves across,
    /// a feed at a level outside what the rest cuts at that level, or a
    /// descent outside every level's at or below it. The rest relies on
    /// the rough before it for how much it cuts, never for where it
    /// moves: such a move would cross stock that rough may not have
    /// cut. The point is where the move ends, project space, mm.
    #[error(
        "emitted line {line} moves operation `{op}`, a rest rough, outside what it cuts at that height, to X {x_mm:.3} Y {y_mm:.3} Z {z_mm:.3} (project space, mm): it would cross stock the rough before it may not have cut"
    )]
    RestOutsideItsAreas {
        /// The rest rough.
        op: OperationId,
        /// 1-based line number in the program.
        line: usize,
        /// Where the move ends, project X, mm.
        x_mm: f64,
        /// Where the move ends, project Y, mm.
        y_mm: f64,
        /// Where the move ends, project Z, mm.
        z_mm: f64,
    },
    /// S6: reading the program back does not reproduce the toolpath: a
    /// move is missing, ends elsewhere, is the wrong kind, turns the wrong
    /// way, has the wrong centre, or has moves the toolpath does not.
    #[error("the program does not reproduce operation `{op}` move {index}")]
    MotionMismatch {
        /// The operation.
        op: OperationId,
        /// Index of the first toolpath move not reproduced; the number of
        /// moves if extra motion follows the last.
        index: usize,
    },
    /// The safety pass could not finish one of its own checks: a lookup
    /// into data the pass built itself missed (code review 1.1, #711;
    /// `crate::material`'s module docs, "Fail closed"). A defect in
    /// DreamCarve, never in the project. A check that could not be
    /// finished has not passed, so no program is produced.
    #[error(
        "the safety pass could not finish its own check ({check}); this is a defect in DreamCarve, not in the project, and no program was written"
    )]
    SafetyCheckDefect {
        /// The rule and what missed, in words.
        check: &'static str,
    },
    /// #283: the project's clearance height is below an operation's safe
    /// Z, so a link between parts would run lower than one between passes.
    /// Validation refuses such a project first.
    #[error(
        "the clearance height {clearance_mm} mm is below operation `{op}`'s safe Z of {safe_z_mm} mm"
    )]
    ClearanceBelowSafeZ {
        /// The operation.
        op: OperationId,
        /// `heights.clearance_mm`, mm above the stock top.
        clearance_mm: f64,
        /// The operation's `safe_z_mm`, mm above the stock top.
        safe_z_mm: f64,
    },
    /// #283: the tool-change machine Z is 0 or above, or not a number.
    /// grblHAL and GRBL, and LinuxCNC as its configuration tools set it up
    /// (#306), home Z to machine Z 0 or a negative position, so the lift
    /// would go past the limit switch. Validation refuses it first.
    #[error("the tool-change machine Z {machine_z_mm} mm is not below 0, where Z homes")]
    MachineZNotBelowHome {
        /// `heights.tool_change_machine_z_mm`.
        machine_z_mm: f64,
    },
    /// #283: the project sets a tool-change machine Z, but the definition
    /// documents no machine-coordinate move. Validation refuses it first.
    #[error(
        "post-processor `{post}` documents no machine-coordinate move (G53), so it cannot lift to the tool-change machine Z"
    )]
    MachineZNeedsG53 {
        /// The post-processor's id.
        post: String,
    },
    /// #283: the park point is not a finite number within the coordinate
    /// limit. Validation refuses it first.
    #[error("the park point ({x_mm}, {y_mm}) mm is not a point the program can move to")]
    InvalidPark {
        /// X, mm.
        x_mm: f64,
        /// Y, mm.
        y_mm: f64,
    },
    /// S2 as changed for #283: with a clearance height, an operation's
    /// first move across the work, or one outside every operation such as
    /// the move to the park point, runs below it.
    #[error(
        "emitted line {line} moves across the work below the clearance height ({clearance_z_mm} mm above the stock bottom)"
    )]
    RapidBelowClearance {
        /// 1-based line number in the program.
        line: usize,
        /// The height above stock bottom, mm; `None` when not known.
        z_mm: Option<f64>,
        /// The clearance height above stock bottom, mm.
        clearance_z_mm: f64,
    },
    /// S16: a machine-coordinate lift (`G53 G0 Z`) comes with the tool not
    /// known to be at or above safe Z in work coordinates.
    #[error(
        "emitted line {line} lifts in machine coordinates (G53) without a retract to safe Z first"
    )]
    MachineLiftNotAtSafeZ {
        /// 1-based line number of the lift.
        line: usize,
    },
    /// S16: a machine-coordinate lift is to another Z than the project's
    /// `tool_change_machine_z_mm`, or to one not below 0.
    #[error(
        "emitted line {line} lifts to machine Z {z_mm} mm; the project's tool-change machine Z is {expected_mm} mm"
    )]
    MachineLiftWrongZ {
        /// 1-based line number of the lift.
        line: usize,
        /// The machine Z written, mm.
        z_mm: f64,
        /// `heights.tool_change_machine_z_mm`.
        expected_mm: f64,
    },
    /// S16: the program moves after a machine-coordinate lift before a
    /// tool-change stop or the end; a lift comes only right before one.
    #[error(
        "emitted line {line} moves after the machine-coordinate lift on line {lift_line} without a stop between"
    )]
    MachineLiftNotBeforeStop {
        /// 1-based line number of the move.
        line: usize,
        /// 1-based line number of the lift.
        lift_line: usize,
    },
}
