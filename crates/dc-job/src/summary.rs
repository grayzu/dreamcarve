// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The lines of the export summary that both shells show
//! (`docs/specs/phase-4/design.md`, "Data model → dc-job"), moved from
//! `crates/dreamcarve/src/export.rs` with their text unchanged: each
//! exported operation and its depth, a carve's deepest cut and floor
//! ridges (as [`CarveFacts`], which the app lays out as labelled facts and
//! [`describe_carves`] words as `check` prints them; capability 76a), a
//! program's extents (#62) and cycle-time estimate (functional
//! spec, capability 30), the board headings (#498), and what to do before
//! a program starts (#57). Lengths are stated in the project's display
//! units with the post-processor's decimals (addendum A6).

use dc_cam::RunLabel;
use dc_gcode::format::format_number;
use dc_gcode::transform::mm_per_unit;
use dc_gcode::{AxisRange, EmitOp, Estimate, ExportWarning, Extents, Program, ProgramSplit};
use dc_project::{
    Board, DrillCycle, DrillOp, Face, Operation, OperationId, Project, ToolChangeMode, ToolId,
    Units,
};
use serde::Deserialize;

/// The `[estimate]` table of the user config: facts about the user's
/// machine that the printed cycle-time estimate uses, and nothing else
/// (functional spec, capability 30). No program depends on it.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct EstimateConfig {
    /// The machine's rapid rate, mm/min, finite and above 0. Unset, rapids
    /// are reported as a distance and left out of the time, rather than
    /// guessed.
    #[serde(deserialize_with = "positive_some")]
    pub rapid_mm_min: Option<f64>,
    /// What every time is multiplied by, as VCarve's "Scale Factor": the
    /// user's correction for acceleration and the like. Finite and above
    /// 0; 1 unless set.
    #[serde(deserialize_with = "positive")]
    pub scale_factor: f64,
}

impl Default for EstimateConfig {
    fn default() -> Self {
        Self {
            rapid_mm_min: None,
            scale_factor: 1.0,
        }
    }
}

/// A number that is finite and above 0; anything else is an error at the
/// value, which the config reader locates.
fn positive<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    let value = f64::deserialize(deserializer)?;
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(serde::de::Error::custom(format!(
            "must be a number above 0, not {value}"
        )))
    }
}

/// [`positive`], for a key that may be left out.
fn positive_some<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<f64>, D::Error> {
    positive(deserializer).map(Some)
}

/// The cycle-time estimate of each program (functional spec, capability
/// 30), with the user's `[estimate]` settings to print them with. It reads
/// the programs and changes nothing.
#[derive(Debug, Clone)]
pub struct Estimates {
    /// Each program's estimate, in program order, or why there is none.
    per_program: Vec<Result<Estimate, String>>,
    settings: EstimateConfig,
}

impl Estimates {
    /// The estimates of `programs`, emitted from `project`.
    #[must_use]
    pub fn new(project: &Project, programs: &[Program], settings: EstimateConfig) -> Self {
        let post = project.post_processor.resolve().map_err(|e| e.to_string());
        let per_program = programs
            .iter()
            .map(|program| {
                let post = post.as_ref().map_err(Clone::clone)?;
                dc_gcode::estimate(program, post).map_err(|e| e.to_string())
            })
            .collect();
        Self {
            per_program,
            settings,
        }
    }

    /// The estimate of program `k`, when it could be read.
    #[must_use]
    pub fn estimate(&self, k: usize) -> Option<Estimate> {
        self.per_program
            .get(k)
            .and_then(|e| e.as_ref().ok())
            .copied()
    }

    /// The `Estimated time: …` line of program `k`.
    #[must_use]
    pub fn program_line(&self, k: usize) -> String {
        match self.per_program.get(k) {
            Some(Ok(estimate)) => describe_estimate("Estimated time", estimate, &self.settings),
            Some(Err(reason)) => format!("Estimated time: not available ({reason})."),
            None => "Estimated time: not available.".to_owned(),
        }
    }

    /// The `<label>: …` line over the programs `ks` (#498: one board's);
    /// `None` when `ks` is empty.
    #[must_use]
    pub fn total_of(&self, ks: &[usize], label: &str) -> Option<String> {
        if ks.is_empty() {
            return None;
        }
        let total = ks.iter().try_fold(Estimate::default(), |sum, &k| {
            self.per_program
                .get(k)
                .and_then(|e| e.as_ref().ok())
                .map(|e| sum + *e)
        });
        Some(match total {
            Some(total) => describe_estimate(label, &total, &self.settings),
            None => format!("{label}: not available."),
        })
    }

    /// The `Estimated total time: …` line over every program, when there
    /// is more than one.
    #[must_use]
    pub fn total_line(&self) -> Option<String> {
        if self.per_program.len() < 2 {
            return None;
        }
        let total = self
            .per_program
            .iter()
            .try_fold(Estimate::default(), |sum, e| {
                e.as_ref().ok().map(|e| sum + *e)
            });
        Some(match total {
            Some(total) => describe_estimate("Estimated total time", &total, &self.settings),
            None => "Estimated total time: not available.".to_owned(),
        })
    }
}

/// `estimate` as one line, as capability 30 shows it: the total, then the
/// cutting and dwell times, the rapids' time when the user has given a
/// rapid rate or else their distance and how to include it, the scale
/// factor when it is not 1, and what is left out: acceleration, and the
/// time at each pause and tool change, counted. Every time is multiplied
/// by the scale factor.
#[must_use]
pub fn describe_estimate(label: &str, estimate: &Estimate, settings: &EstimateConfig) -> String {
    let scale = settings.scale_factor;
    let cutting_s = estimate.feed_s * scale;
    let dwells_s = estimate.dwell_s * scale;
    let rapids = settings
        .rapid_mm_min
        .map(|rate| (estimate.rapid_mm / rate * SECONDS_PER_MINUTE * scale, rate));
    let total_s = estimated_s(estimate, settings);
    let mut parts = format!(
        "cutting {}, dwells {}",
        duration(cutting_s),
        duration(dwells_s)
    );
    if let Some((rapids_s, rate)) = rapids {
        parts.push_str(&format!(", rapids {} at {rate} mm/min", duration(rapids_s)));
    }
    if (scale - 1.0).abs() > f64::EPSILON {
        parts.push_str(&format!("; scale factor {scale}"));
    }
    let mut line = format!("{label}: {} ({parts})", duration(total_s));
    if rapids.is_none() && estimate.rapid_mm > 0.0 {
        line.push_str(&format!(
            "; {} of rapids not included: set [estimate] rapid_mm_min in config.toml",
            distance(estimate.rapid_mm)
        ));
    }
    line.push_str(". Excludes acceleration");
    match estimate.stops {
        0 => {}
        1 => line.push_str(" and 1 pause"),
        n => line.push_str(&format!(" and {n} pauses")),
    }
    line.push('.');
    line
}

const SECONDS_PER_MINUTE: f64 = 60.0;

/// The total time of `estimate` with the user's `settings`, s: what
/// [`describe_estimate`]'s line starts with. Cutting and dwells, and the
/// rapids when a rapid rate is set, times the scale factor.
#[must_use]
pub fn estimated_s(estimate: &Estimate, settings: &EstimateConfig) -> f64 {
    let scale = settings.scale_factor;
    let rapids_s = settings.rapid_mm_min.map_or(0.0, |rate| {
        estimate.rapid_mm / rate * SECONDS_PER_MINUTE * scale
    });
    estimate.feed_s * scale + estimate.dwell_s * scale + rapids_s
}

/// [`estimated_s`] as [`describe_estimate`] writes it: `14 min 5 s`.
#[must_use]
pub fn describe_estimated_time(estimate: &Estimate, settings: &EstimateConfig) -> String {
    duration(estimated_s(estimate, settings))
}

/// The time of each of `shares`, the tool runs' shares of one program's
/// estimate `total` ([`crate::RunSummary::estimate`]), in whole seconds
/// that add up to `total`'s time as [`describe_estimated_time`] writes it.
/// Each share rounded on its own can leave the list a second off its
/// total (45.6 s and 173.6 s are 46 s and 174 s, and their sum 219 s), so
/// each is rounded down and the seconds then missing go one each to the
/// shares that lost the most, the earlier first. A share is within a
/// second of its own time.
#[must_use]
pub fn share_seconds(shares: &[Estimate], total: &Estimate, settings: &EstimateConfig) -> Vec<u64> {
    let exact: Vec<f64> = shares
        .iter()
        .map(|share| estimated_s(share, settings).max(0.0))
        .collect();
    let mut seconds: Vec<u64> = exact.iter().map(|s| whole_seconds(s.floor())).collect();
    let whole = whole_seconds(estimated_s(total, settings).max(0.0).round());
    let mut missing = whole.saturating_sub(seconds.iter().sum());
    // The largest lost fraction first; a stable sort keeps run order
    // among equals.
    let mut order: Vec<usize> = (0..exact.len()).collect();
    order.sort_by(|&a, &b| {
        let lost = |k: usize| exact.get(k).map_or(0.0, |s| s - s.floor());
        lost(b).total_cmp(&lost(a))
    });
    for k in order {
        if missing == 0 {
            break;
        }
        if let Some(share) = seconds.get_mut(k) {
            *share += 1;
            missing -= 1;
        }
    }
    seconds
}

/// [`share_seconds`], each as [`describe_estimated_time`] writes a time:
/// `46 s`, `2 min 53 s`.
#[must_use]
pub fn describe_share_times(
    shares: &[Estimate],
    total: &Estimate,
    settings: &EstimateConfig,
) -> Vec<String> {
    share_seconds(shares, total, settings)
        .into_iter()
        .map(|seconds| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "a run time in seconds is far below 2^52"
            )]
            let seconds = seconds as f64;
            duration(seconds)
        })
        .collect()
}

/// `seconds`, a whole number that is not negative, as an integer.
fn whole_seconds(seconds: f64) -> u64 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "rounded and not negative; a time beyond u64 seconds saturates"
    )]
    let whole = seconds as u64;
    whole
}

/// `seconds`, rounded to the second, as `1 h 2 min 3 s`, `14 min 5 s` or
/// `13 s`.
fn duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round();
    let hours = (total / 3600.0).floor();
    let minutes = ((total - hours * 3600.0) / 60.0).floor();
    let secs = total - hours * 3600.0 - minutes * 60.0;
    if hours > 0.0 {
        format!("{hours:.0} h {minutes:.0} min {secs:.0} s")
    } else if minutes > 0.0 {
        format!("{minutes:.0} min {secs:.0} s")
    } else {
        format!("{secs:.0} s")
    }
}

/// `mm` as `50 mm`, or from a metre up as `4.3 m`.
fn distance(mm: f64) -> String {
    if mm < 1000.0 {
        format!("{mm:.0} mm")
    } else {
        format!("{:.1} m", mm / 1000.0)
    }
}

/// An export warning as `check` and `export` print it.
pub(crate) fn describe_export_warning(warning: &ExportWarning) -> String {
    match warning {
        ExportWarning::DisabledOperationSkipped { op } => {
            format!("operation `{op}` is disabled and was left out")
        }
        ExportWarning::ArcsFlattened { op, count } => format!(
            "operation `{op}`: {count} arc(s) written as short straight moves because the controller would reject them once rounded"
        ),
        ExportWarning::CannedCycleExpanded { op, reason } => {
            format!("operation `{op}`: written as plain moves, not canned cycles, because {reason}")
        }
        ExportWarning::UnitsSetByController { post, units } => {
            let units = match units {
                Units::Mm => "millimeters",
                Units::Inch => "inches",
            };
            format!(
                "post-processor `{post}` has no units words (G20/G21), so the program has none; it is in {units}, so run it only on a machine set up in {units}"
            )
        }
        ExportWarning::ArcFitFallback { op, runs } => format!(
            "operation `{op}`: {runs} run(s) of straight moves kept as written because, once rounded, the arc fitted to them would be rejected by the controller or stray from them"
        ),
    }
}

/// The deepest cut of operation `op` among `generated`, mm below the
/// stock top (`docs/specs/phase-3/design.md`, "CLI": the summary prints
/// it for a carve, whose depth follows its shapes); `None` when it cuts
/// nothing or the stock has no thickness. A male Inlay's cut-out (#443)
/// is not the carve: it goes through the board, and its line says so.
/// An Inlay's female's runs only: its male's are on their own board
/// ([`deepest_cut_on_mm`]).
#[must_use]
pub fn deepest_cut_mm(project: &Project, generated: &[EmitOp], op: &OperationId) -> Option<f64> {
    deepest_cut_on_mm(project, generated, op, Board::Female)
}

/// [`deepest_cut_mm`] on `board` (#498), mm below that board's top:
/// `project` is the project as given, its male board resolved for an
/// Inlay's male runs.
#[must_use]
pub fn deepest_cut_on_mm(
    project: &Project,
    generated: &[EmitOp],
    op: &OperationId,
    board: Board,
) -> Option<f64> {
    generated
        .iter()
        .filter(|e| e.op.id() == op && e.board == board && !matches!(e.label, RunLabel::CutOut(_)))
        .filter_map(|e| deepest_mm(&on_board(project, e), &e.toolpath))
        .reduce(f64::max)
}

/// `project` as entry `entry`'s board cuts it (#498): itself, or on the
/// male board of `entry`'s Inlay.
fn on_board<'p>(project: &'p Project, entry: &EmitOp) -> std::borrow::Cow<'p, Project> {
    match (&entry.op, entry.board) {
        (Operation::Inlay(inlay), Board::Male) => {
            std::borrow::Cow::Owned(project.on_male_board(inlay))
        }
        _ => std::borrow::Cow::Borrowed(project),
    }
}

/// The kind of a carving operation, as its summary names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarveKind {
    /// A V-Carve: one board, the stock.
    VCarve,
    /// An Inlay: a female board, a male board, or both (#498).
    Inlay,
    /// A Photo V-Carve (#646): one board, the stock.
    Photo,
}

/// Whose top a deepest cut is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Top {
    /// The stock's: a V-Carve's, an Inlay's female.
    Stock,
    /// The male board's (#498).
    MaleBoard,
}

/// What a [`Fact`] states, the label a shell puts beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactKey {
    /// [`Fact::DeepestCut`].
    DeepestCut,
    /// [`Fact::FlatDepth`].
    FlatDepth,
    /// [`Fact::FlatFloor`].
    FlatFloor,
    /// [`Fact::StartPlane`].
    StartPlane,
    /// [`Fact::SurroundFloor`].
    SurroundFloor,
    /// [`Fact::FloorRidges`].
    FloorRidges,
    /// [`Fact::Band`].
    Band,
    /// [`Fact::BandEdge`].
    BandEdge,
    /// [`Fact::CutOut`].
    CutOut,
    /// [`Fact::Picture`].
    Picture,
    /// [`Fact::Footprint`].
    Footprint,
    /// [`Fact::Grooves`].
    Grooves,
}

/// One fact of a carve's summary. Every length is already stated as the
/// summary states lengths ([`describe_length`]: `4.000 mm`, `0.1575 in`),
/// or `?` for a value validation would have refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fact {
    /// The deepest cut below `below`'s top; a male's is the carve's, not
    /// its cut-out's.
    DeepestCut {
        /// How deep.
        depth: String,
        /// Below whose top.
        below: Top,
    },
    /// A V-Carve's flat depth (capability 39), `None` when it has none.
    FlatDepth(Option<String>),
    /// An Inlay female's flat floor, at its `depth_mm`.
    FlatFloor {
        /// Its depth.
        depth: String,
    },
    /// An Inlay male's start plane, `depth_mm − glue_gap_mm` below the male
    /// board's top (#436).
    StartPlane {
        /// Its depth below the male board's top.
        depth: String,
    },
    /// An Inlay male surround's flat floor, `plug_depth_mm` below the
    /// start plane.
    SurroundFloor {
        /// Its depth below the start plane.
        depth: String,
    },
    /// The V-bit floor's ridges (design step 6, #522).
    FloorRidges {
        /// Their height between the rings.
        straight: String,
        /// Their height at the rings' corners, when it is higher.
        corner: Option<String>,
        /// Whether clearing passes cut the rest of the floor, so the
        /// ridges stand only where none reaches; without them, a clearing
        /// pass or a smaller `step_over_fraction` flattens them.
        cleared: bool,
    },
    /// Where a male's band edge comes from, when it is drawn (#603).
    Band {
        /// The drawn boundary's shape ids.
        boundary: Vec<String>,
        /// The narrowest band.
        narrowest: String,
        /// The edge pass's tool, for an open edge; `None` for a V wall.
        edge_pass: Option<String>,
    },
    /// The end mill's upright band edge and its rounding (#448).
    BandEdge {
        /// The clearing pass's tool.
        tool: String,
        /// The radius its inward curves are rounded to.
        rounding: String,
    },
    /// Where a male's cut-out frees the plug, and how deep (#443, #461).
    CutOut {
        /// Its centre's distance inside the band's edge.
        inset: String,
        /// The least distance out from the design.
        outside: String,
        /// How far it cuts below the board.
        through: String,
    },
    /// The picture a Photo V-Carve carves (#646).
    Picture {
        /// The bitmap's name.
        name: String,
        /// Its id.
        id: String,
    },
    /// Where a Photo V-Carve's grooves lie ([`dc_cam::photo::layout`]).
    Footprint {
        /// Its width.
        width: String,
        /// Its height.
        height: String,
        /// Its lower-left corner's X.
        x: String,
        /// Its lower-left corner's Y.
        y: String,
    },
    /// A Photo V-Carve's grooves: how many, a groove's width at the full
    /// depth, and that depth.
    Grooves {
        /// How many.
        count: usize,
        /// A groove's width at the full depth.
        width: String,
        /// The full depth, `max_depth_mm`.
        depth: String,
    },
}

impl Fact {
    /// What it states.
    #[must_use]
    pub fn key(&self) -> FactKey {
        match self {
            Self::DeepestCut { .. } => FactKey::DeepestCut,
            Self::FlatDepth(_) => FactKey::FlatDepth,
            Self::FlatFloor { .. } => FactKey::FlatFloor,
            Self::StartPlane { .. } => FactKey::StartPlane,
            Self::SurroundFloor { .. } => FactKey::SurroundFloor,
            Self::FloorRidges { .. } => FactKey::FloorRidges,
            Self::Band { .. } => FactKey::Band,
            Self::BandEdge { .. } => FactKey::BandEdge,
            Self::CutOut { .. } => FactKey::CutOut,
            Self::Picture { .. } => FactKey::Picture,
            Self::Footprint { .. } => FactKey::Footprint,
            Self::Grooves { .. } => FactKey::Grooves,
        }
    }

    /// The fact as `check`'s line words it, with what joins it to the
    /// fact before: nothing for the first, `, ` for the floor, ` and `
    /// between a male's two floors, `; ` for the rest.
    fn clause(&self) -> (&'static str, String) {
        match self {
            Self::DeepestCut { depth, below } => (
                "",
                format!(
                    "deepest cut {depth} below {}",
                    match below {
                        Top::Stock => "the stock top",
                        Top::MaleBoard => "the male board's top",
                    }
                ),
            ),
            Self::FlatDepth(None) => (", ", "no flat depth".to_owned()),
            Self::FlatDepth(Some(depth)) => (", ", format!("clamped at a flat depth of {depth}")),
            Self::FlatFloor { depth } => (", ", format!("a flat floor at depth_mm {depth}")),
            Self::StartPlane { depth } => (
                ", ",
                format!("the plug's start plane {depth} below the male board's top"),
            ),
            Self::SurroundFloor { depth } => (
                " and ",
                format!("the surround's flat floor plug_depth_mm {depth} below that"),
            ),
            Self::FloorRidges {
                straight,
                corner,
                cleared,
            } => {
                let heights = match corner {
                    Some(corner) => {
                        format!("{straight} along the rings and up to {corner} at their corners")
                    }
                    None => straight.clone(),
                };
                let text = if *cleared {
                    format!("V-bit floor ridges {heights} where no clearing pass reaches")
                } else {
                    format!(
                        "V-bit floor ridges {heights}; a clearing pass or a smaller step_over_fraction flattens them"
                    )
                };
                ("; ", text)
            }
            Self::Band {
                boundary,
                narrowest,
                edge_pass,
            } => {
                let edge = match edge_pass {
                    Some(tool) => format!("open edge, edge pass {tool}"),
                    None => "V wall".to_owned(),
                };
                (
                    "; ",
                    format!(
                        "band: drawn boundary {}, narrowest band {narrowest} ({edge})",
                        boundary.join(", ")
                    ),
                )
            }
            Self::BandEdge { tool, rounding } => (
                "; ",
                format!(
                    "clearing pass `{tool}` cuts the band's outer edge upright, its inward curves rounded to {rounding}"
                ),
            ),
            Self::CutOut {
                inset,
                outside,
                through,
            } => (
                "; ",
                format!(
                    "the cut-out frees the plug along the floor's outer edge, its center {inset} inside the band's edge and at least {outside} out from the design, through the board to {through} below it"
                ),
            ),
            Self::Picture { name, id } => ("", format!("picture `{name}` ({id})")),
            Self::Footprint {
                width,
                height,
                x,
                y,
            } => (", ", format!("{width} by {height} at ({x}, {y})")),
            Self::Grooves {
                count,
                width,
                depth,
            } => (
                ", ",
                format!("{count} grooves {width} wide at the full depth of {depth}"),
            ),
        }
    }
}

/// The facts of one board an operation carves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardFacts {
    /// The board: `None` for a V-Carve, which cuts the stock alone.
    pub board: Option<Board>,
    /// Its facts in `check`'s order, the deepest cut first.
    pub facts: Vec<Fact>,
}

/// The summary of one carving operation (functional spec, capability
/// 76a): what `check` prints for it, as facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarveFacts {
    /// The operation.
    pub op: OperationId,
    /// Its kind.
    pub kind: CarveKind,
    /// Its name.
    pub name: String,
    /// A board per line `check` prints for it: one for a V-Carve, one per
    /// board it cuts for an Inlay, the female first.
    pub boards: Vec<BoardFacts>,
}

impl CarveFacts {
    /// The lines `check` prints for it, one per board.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.boards
            .iter()
            .map(|board| {
                let head = match (self.kind, board.board) {
                    (CarveKind::Inlay, Some(b)) => {
                        format!("Inlay {} `{}` ({} board)", self.op, self.name, b.as_str())
                    }
                    (CarveKind::Inlay, None) => format!("Inlay {} `{}`", self.op, self.name),
                    (CarveKind::VCarve, _) => format!("V-Carve {} `{}`", self.op, self.name),
                    (CarveKind::Photo, _) => {
                        format!("Photo V-Carve {} `{}`", self.op, self.name)
                    }
                };
                let mut line = format!("{head}: ");
                for (k, fact) in board.facts.iter().enumerate() {
                    let (join, clause) = fact.clause();
                    if k > 0 {
                        line.push_str(join);
                    }
                    line.push_str(&clause);
                }
                line.push('.');
                line
            })
            .collect()
    }
}

/// The V-bit floor's ridges (design step 6): their height between rings
/// and, where it is higher, at the rings' corners (#522); and whether
/// clearing passes cut the rest.
fn ridges_fact(project: &Project, ridges: dc_cam::vcarve::FloorRidges, cleared: bool) -> Fact {
    let straight = describe_length(project, ridges.straight_mm);
    let corner = describe_length(project, ridges.corner_mm);
    Fact::FloorRidges {
        corner: (corner != straight).then_some(corner),
        straight,
        cleared,
    }
}

/// The facts of Inlay `inlay`'s `board` (#498), when `generated` cuts
/// it: its deepest cut below the board's top, the female's flat floor or
/// the male's start plane and floor, its floor ridges, and on the male
/// its band's drawn edge, its upright edge and its cut-out.
fn inlay_facts(
    project: &Project,
    generated: &[EmitOp],
    inlay: &dc_project::InlayOp,
    board: Board,
) -> Option<BoardFacts> {
    let deepest = deepest_cut_on_mm(project, generated, &inlay.id, board)?;
    // Validation refuses an unset value, so an exported one is set.
    let length =
        |mm: Option<f64>| mm.map_or_else(|| "?".to_owned(), |mm| describe_length(project, mm));
    let mut facts = Vec::new();
    match board {
        Board::Female => {
            facts.push(Fact::DeepestCut {
                depth: describe_length(project, deepest),
                below: Top::Stock,
            });
            facts.push(Fact::FlatFloor {
                depth: length(inlay.depth_mm),
            });
        }
        Board::Male => {
            facts.push(Fact::DeepestCut {
                depth: describe_length(project, deepest),
                below: Top::MaleBoard,
            });
            facts.push(Fact::StartPlane {
                depth: length(inlay.depth_mm.zip(inlay.glue_gap_mm).map(|(d, g)| d - g)),
            });
            facts.push(Fact::SurroundFloor {
                depth: length(inlay.plug_depth_mm),
            });
        }
    }
    if let Some(ridges) = dc_cam::inlay::floor_ridges(project, inlay, board) {
        facts.push(ridges_fact(project, ridges, !inlay.clearing.is_empty()));
    }
    let band = (board == Board::Male)
        .then(|| dc_project::male_band(project, inlay))
        .flatten();
    // #603: where the band's edge comes from, when it is drawn.
    if let Some(band) = band.as_ref()
        && matches!(band.source, dc_project::BandSource::Drawn { .. })
    {
        facts.push(Fact::Band {
            boundary: inlay.boundary.iter().map(ToString::to_string).collect(),
            narrowest: describe_length(project, band.margin_mm),
            edge_pass: band.edge_pass().map(|pass| pass.tool.to_string()),
        });
    }
    // #448: the end mill's upright edge, and its rounding.
    if let Some(pass) = band.as_ref().and_then(|b| b.edge_pass()) {
        let rounding = band.as_ref().map_or(0.0, |b| b.edge_rounding_mm);
        facts.push(Fact::BandEdge {
            tool: pass.tool.to_string(),
            rounding: describe_length(project, rounding),
        });
    }
    // #443, #461: where the cut-out frees the plug, and how deep.
    if let (Some(cut_out), Some(band)) = (&inlay.cut_out, band.as_ref())
        && let Some(tool) = project.tools.iter().find(|t| t.id == cut_out.tool)
        && generated
            .iter()
            .any(|e| e.op.id() == &inlay.id && matches!(e.label, RunLabel::CutOut(_)))
    {
        let inset_mm = band.cut_out_inset_mm(tool.diameter_mm);
        facts.push(Fact::CutOut {
            inset: describe_length(project, inset_mm),
            outside: describe_length(project, band.margin_mm - inset_mm),
            through: describe_length(project, cut_out.through_cut_allowance_mm),
        });
    }
    Some(BoardFacts {
        board: Some(board),
        facts,
    })
}

/// The facts of each enabled V-Carve, Inlay or Photo V-Carve that
/// `generated` cuts, in
/// the project's order (functional spec, capability 76a; design spec,
/// "Warnings"): its deepest cut, whether it has a flat depth (capability
/// 39) and, when the V-bit cuts a floor, the height of the ridges it
/// leaves (design step 6) and whether clearing passes cut the rest. An
/// Inlay has a board per board it cuts (#498): the female's, and the
/// male's with its start plane, `depth_mm − glue_gap_mm` below the male
/// board's top (#436); a male with a cut-out says where it runs and how
/// far through the board (#443); its deepest cut is the carve's, not the
/// cut-out's. A Photo V-Carve (#646) gives its picture, its grooves'
/// footprint, and their count and width at its full depth.
/// [`describe_carves`] words them as `check` prints them.
#[must_use]
pub fn carve_facts(project: &Project, generated: &[EmitOp]) -> Vec<CarveFacts> {
    project
        .operations
        .iter()
        .filter(|op| op.enabled())
        .filter_map(|op| {
            let (kind, boards) = match op {
                Operation::VCarve(carve) => {
                    let deepest = deepest_cut_mm(project, generated, &carve.id)?;
                    let mut facts = vec![
                        Fact::DeepestCut {
                            depth: describe_length(project, deepest),
                            below: Top::Stock,
                        },
                        Fact::FlatDepth(carve.flat_depth_mm.map(|f| describe_length(project, f))),
                    ];
                    // Design step 6: the V-bit's floor is scalloped; with
                    // clearing passes, only where none of them reaches (#406).
                    if let Some(ridges) = dc_cam::vcarve::floor_ridges(project, carve) {
                        facts.push(ridges_fact(project, ridges, !carve.clearing.is_empty()));
                    }
                    (CarveKind::VCarve, vec![BoardFacts { board: None, facts }])
                }
                // #498: one board per board it cuts.
                Operation::Inlay(inlay) => (
                    CarveKind::Inlay,
                    [Board::Female, Board::Male]
                        .into_iter()
                        .filter_map(|board| inlay_facts(project, generated, inlay, board))
                        .collect(),
                ),
                // #646: its picture's footprint and its grooves.
                Operation::PhotoVCarve(photo) => (
                    CarveKind::Photo,
                    photo_facts(project, generated, photo).into_iter().collect(),
                ),
                _ => return None,
            };
            (!boards.is_empty()).then(|| CarveFacts {
                op: op.id().clone(),
                kind,
                name: op.name().to_owned(),
                boards,
            })
        })
        .collect()
}

/// The facts of Photo V-Carve `photo` (#646), when it generated and its
/// layout resolves: its picture, the footprint of its grooves, and their
/// count and width at the full depth ([`dc_cam::photo::layout`], the
/// figures the editor's status line reads, #544).
fn photo_facts(
    project: &Project,
    generated: &[EmitOp],
    photo: &dc_project::PhotoVCarveOp,
) -> Option<BoardFacts> {
    if !generated.iter().any(|e| e.op.id() == &photo.id) {
        return None;
    }
    let layout = dc_cam::photo::layout(project, photo)?;
    let bitmap = project.bitmaps.iter().find(|b| b.id == photo.image)?;
    let length = |mm: f64| describe_length(project, mm);
    let footprint = layout.footprint;
    Some(BoardFacts {
        board: None,
        facts: vec![
            Fact::Picture {
                name: bitmap.name.clone(),
                id: bitmap.id.to_string(),
            },
            Fact::Footprint {
                width: length(footprint.width_mm()),
                height: length(footprint.height_mm()),
                x: length(footprint.min.x),
                y: length(footprint.min.y),
            },
            Fact::Grooves {
                count: layout.grooves,
                width: length(layout.width_mm),
                depth: length(photo.max_depth_mm?),
            },
        ],
    })
}

/// `facts` as `check` prints them: a line per board of each.
#[must_use]
pub fn format_carves(facts: &[CarveFacts]) -> Vec<String> {
    facts.iter().flat_map(CarveFacts::lines).collect()
}

/// One line per enabled V-Carve, Inlay or Photo V-Carve of `generated`,
/// for `check` and `export`, and one per board an Inlay cuts: [`carve_facts`] as
/// [`format_carves`] words them.
#[must_use]
pub fn describe_carves(project: &Project, generated: &[EmitOp]) -> Vec<String> {
    format_carves(&carve_facts(project, generated))
}

/// The seat line of each enabled Inlay cut with a tapered ball nose
/// (slice 27e, #681; design spec, "The taper's ±0.5°, and calibration"):
/// how far its plug's seat moves for an error in the bit's taper and tip
/// radius, from its own `depth_mm` and `plug_depth_mm`, as `check` prints
/// it: `op1 `DC` seat: moves 0.40 mm per 0.5° of taper, 0.76 mm per
/// 0.05 mm of tip radius; test-fit before gluing`. Information for the
/// test fit, not a warning; in millimetres whatever the display units,
/// as the steps are.
#[must_use]
pub fn seat_lines(project: &Project) -> Vec<String> {
    project
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::Inlay(inlay) if inlay.enabled => {
                let seat = dc_project::inlay_seat_sensitivity(project, inlay)?;
                Some(format!(
                    "{} `{}` seat: moves {:.2} mm per {}° of taper, {:.2} mm per {} mm of tip radius; test-fit before gluing",
                    inlay.id,
                    inlay.name,
                    seat.taper_mm,
                    dc_project::SEAT_TAPER_STEP_DEG,
                    seat.tip_mm,
                    dc_project::SEAT_TIP_STEP_MM
                ))
            }
            _ => None,
        })
        .collect()
}

/// What the summary says of a run that is left out of what is written,
/// named `naming` (an operation's id, or `o6 (clearing t1)`), of the
/// operation called `name` (decided 2026-12-06).
fn left_out_line(naming: &str, name: &str) -> String {
    format!("{naming} `{name}` {LEFT_OUT}")
}

/// How a left-out run's line ends.
const LEFT_OUT: &str = "cuts nothing and is left out";

/// The runs of `generated` that are written, setup by setup, as the
/// emitter writes them: every enabled run but those of a tool run in
/// which nothing is cut ([`dc_gcode::written_by_setup`]).
fn written(generated: &[EmitOp]) -> Vec<&EmitOp> {
    dc_gcode::written_by_setup(generated)
        .into_iter()
        .flat_map(|(_, in_setup)| in_setup)
        .collect()
}

/// What each enabled rest rough of `project` assumes, in list order
/// (rest-rough spec, capability 228 and S37): ``o3 `Rough rest` assumes
/// o1 `Rough` was cut first``. *Program Details* lists these under the
/// programs; `export` prints them with the controller notes, the
/// Export step's result shows them so, and the setup sheet repeats
/// them ([`crate::report::notes`]).
#[must_use]
pub fn rest_assumptions(project: &Project) -> Vec<String> {
    project
        .operations
        .iter()
        .filter_map(|op| match op {
            Operation::SurfaceRough(rest) if rest.enabled => {
                let rest_of = rest.rest_of.as_ref()?;
                let rough = project.operations.iter().find(|o| o.id() == rest_of)?;
                Some(format!(
                    "{} `{}` assumes {} `{}` was cut first",
                    rest.id,
                    rest.name,
                    rough.id(),
                    rough.name()
                ))
            }
            _ => None,
        })
        .collect()
}

/// The operations of `project` that are left out of every program
/// because they cut nothing, each as the line the export's summary has
/// for it: what *Program Details* lists under the programs.
#[must_use]
pub fn left_out(project: &Project, generated: &[EmitOp]) -> Vec<String> {
    describe_operations(project, generated)
        .into_iter()
        .filter(|line| line.ends_with(LEFT_OUT))
        .collect()
}

/// Whether the runs of `generated` that are written change tools within
/// a setup (a side of a board): two consecutive ones have different
/// tools. A tool run that cuts nothing is not written and changes none.
#[must_use]
pub fn runs_change_tools(generated: &[EmitOp]) -> bool {
    dc_gcode::written_by_setup(generated)
        .into_iter()
        .any(|(_, in_setup)| {
            in_setup
                .windows(2)
                .any(|pair| pair.first().map(|e| &e.tool.id) != pair.get(1).map(|e| &e.tool.id))
        })
}

/// One line per exported tool run, in cut order: each enabled operation's
/// id, name, tool, target count (a Photo V-Carve's picture, #648) and
/// depth, a carve's clearing runs before
/// it named `o6 (clearing t1)` with their own tools and depths (#406), and
/// a male Inlay's cut-out after it, `op1 (cut-out t2)` (#443). A run
/// that is left out of what is written, its tool run cutting nothing
/// ([`dc_gcode::written_runs`]), has a line that says so: ``o2 `Rough`
/// cuts nothing and is left out``.
///
/// In a two-sided project the lines are in cut order too, every
/// top-side operation and then every bottom-side one, and each line of
/// a run that is written ends with its side, `, top side` or `, bottom
/// side`. A bottom-side depth is below the bottom face, the face that is
/// up when it is cut.
#[must_use]
pub fn describe_operations(project: &Project, generated: &[EmitOp]) -> Vec<String> {
    let tool_name = |id: &ToolId| {
        project
            .tools
            .iter()
            .find(|t| &t.id == id)
            .map_or("?", |t| t.name.as_str())
    };
    let mut lines = Vec::new();
    let written = written(generated);
    let is_written = |run: &EmitOp| written.iter().any(|w| std::ptr::eq(*w, run));
    let run_line = |op: &Operation, run: &EmitOp| {
        if !is_written(run) {
            return left_out_line(&run.label.naming(op.id().as_str()), op.name());
        }
        // #498: a male Inlay's run is as deep below its male board's top.
        let depth = deepest_mm(&on_board(project, run), &run.toolpath).map_or_else(
            || "? mm deep".to_owned(),
            |d| format!("{} deep", describe_length(project, d)),
        );
        let on = match run.board {
            Board::Female => "",
            Board::Male => " on the male board",
        };
        format!(
            "{} `{}`: tool `{}` ({}), {} target(s), {depth}{on}",
            run.label.naming(op.id().as_str()),
            op.name(),
            run.tool.id,
            tool_name(&run.tool.id),
            op.targets().len(),
        )
    };
    let two_sided = project.stock.sides.is_two();
    let in_cut_order = [Face::Top, Face::Bottom].into_iter().flat_map(|face| {
        project
            .operations
            .iter()
            .filter(move |op| op.enabled() && op.face() == face)
    });
    for op in in_cut_order {
        // S28: which side each of the operation's lines is cut from.
        let from = lines.len();
        describe_operation(project, generated, op, &run_line, &is_written, &mut lines);
        if two_sided {
            for line in lines.iter_mut().skip(from) {
                if !line.ends_with(LEFT_OUT) {
                    line.push_str(match op.face() {
                        Face::Top => ", top side",
                        Face::Bottom => ", bottom side",
                    });
                }
            }
        }
    }
    lines
}

/// [`describe_operations`]'s lines for the one enabled operation `op`,
/// added to `lines`.
fn describe_operation(
    project: &Project,
    generated: &[EmitOp],
    op: &Operation,
    run_line: &dyn Fn(&Operation, &EmitOp) -> String,
    is_written: &dyn Fn(&EmitOp) -> bool,
    lines: &mut Vec<String>,
) {
    let tool_name = |id: &ToolId| {
        project
            .tools
            .iter()
            .find(|t| &t.id == id)
            .map_or("?", |t| t.name.as_str())
    };
    {
        // #498: an Inlay's runs, board by board, each as it is cut.
        if matches!(op, Operation::Inlay(_)) {
            lines.extend(
                generated
                    .iter()
                    .filter(|e| e.op.id() == op.id() && e.board == Board::Female)
                    .chain(
                        generated
                            .iter()
                            .filter(|e| e.op.id() == op.id() && e.board == Board::Male),
                    )
                    .map(|run| run_line(op, run)),
            );
            return;
        }
        // Design "Clearing passes", step 4: a carve's clearing runs are cut
        // before it, each to the carve's floor.
        for run in generated
            .iter()
            .filter(|e| e.op.id() == op.id() && matches!(e.label, RunLabel::Clearing(_)))
        {
            lines.push(run_line(op, run));
        }
        // Its own run is in no program: a tool run with nothing to cut.
        let mut own = generated
            .iter()
            .filter(|e| e.op.id() == op.id() && e.label == RunLabel::Main)
            .peekable();
        if own.peek().is_some() && !own.any(is_written) {
            lines.push(left_out_line(op.id().as_str(), op.name()));
            lines.extend(
                generated
                    .iter()
                    .filter(|e| e.op.id() == op.id() && matches!(e.label, RunLabel::CutOut(_)))
                    .map(|run| run_line(op, run)),
            );
            return;
        }
        // Validation refuses an unset depth, so an exported one is set; a
        // carve's depth follows its shapes, so its deepest cut is stated,
        // and a countersink's follows its mouth and bit (format 21), so
        // its mouth and the depth its plunges reach are (#428).
        let deepest = || {
            generated
                .iter()
                .filter(|e| e.op.id() == op.id() && e.label == RunLabel::Main)
                .find_map(|e| deepest_mm(project, &e.toolpath))
        };
        let depth = match op {
            // A surface operation's depth follows its models (format
            // 33), as a V-Carve's follows its shapes.
            Operation::VCarve(_) | Operation::SurfaceRough(_) | Operation::SurfaceFinish(_) => {
                deepest().map_or_else(
                    || "? mm deep".to_owned(),
                    |d| format!("cut {} deep at most", describe_length(project, d)),
                )
            }
            // #648: black is carved `max_depth_mm` deep, lighter less.
            Operation::PhotoVCarve(photo) => photo.max_depth_mm.map_or_else(
                || "? mm deep".to_owned(),
                |d| format!("{} deep at most", describe_length(project, d)),
            ),
            Operation::Drill(DrillOp {
                cycle: DrillCycle::Countersink { diameter_mm, .. },
                ..
            }) => format!(
                "{} countersinks, {}",
                describe_length(project, *diameter_mm),
                deepest().map_or_else(
                    || "? mm deep".to_owned(),
                    |d| format!("{} deep", describe_length(project, d)),
                ),
            ),
            // A through cut is stated as deep as it is cut, its
            // allowance below the stock and all.
            _ => op.cut_depth_mm(&project.stock).map_or_else(
                || "? mm deep".to_owned(),
                |d| format!("{} deep", describe_length(project, d)),
            ),
        };
        // #648: a Photo V-Carve carves a picture, not targets, as deep as
        // its `max_depth_mm` where the picture is black.
        let carves = match op {
            Operation::PhotoVCarve(photo) => {
                let name = project
                    .bitmaps
                    .iter()
                    .find(|b| b.id == photo.image)
                    .map_or("?", |b| b.name.as_str());
                format!("picture `{name}` ({})", photo.image)
            }
            _ => format!("{} target(s)", op.targets().len()),
        };
        lines.push(format!(
            "{} `{}`: tool `{}` ({}), {carves}, {depth}",
            op.id(),
            op.name(),
            op.tool(),
            tool_name(op.tool()),
        ));
        // #443: a male Inlay's cut-out is cut after it, through the board.
        for run in generated
            .iter()
            .filter(|e| e.op.id() == op.id() && matches!(e.label, RunLabel::CutOut(_)))
        {
            lines.push(run_line(op, run));
        }
    }
}

/// The deepest cut of `toolpath`, mm below the stock top; `None` when it
/// cuts nothing or the stock has no thickness.
fn deepest_mm(project: &Project, toolpath: &dc_cam::Toolpath) -> Option<f64> {
    let thickness_mm = project.stock.thickness_mm?;
    toolpath
        .moves
        .iter()
        .filter(|m| m.is_cut())
        .map(|m| thickness_mm - m.to.z)
        .reduce(f64::max)
}

/// `length_mm` as the summary states a length (addendum A6): in the
/// project's display units, with the post-processor's decimal places for
/// them, then the unit: `12.000 mm`, `0.5000 in`, as VCarve states lengths
/// in its job units.
#[must_use]
pub fn describe_length(project: &Project, length_mm: f64) -> String {
    let units = project.display_units;
    let value = length_mm / mm_per_unit(units);
    let unit = match units {
        Units::Mm => "mm",
        Units::Inch => "in",
    };
    // The project was exported with this post-processor, so it resolves.
    let number = project
        .post_processor
        .resolve()
        .ok()
        .and_then(|post| format_number(value, &post.number_format, units).ok())
        .unwrap_or_else(|| value.to_string());
    format!("{number} {unit}")
}

/// Whether `project`'s programs are named and listed by board (#498): it
/// has an enabled Inlay, whose female is cut on the stock and whose male
/// on its male board.
#[must_use]
pub fn by_board(project: &Project) -> bool {
    project
        .operations
        .iter()
        .any(|op| matches!(op, Operation::Inlay(inlay) if inlay.enabled))
}

/// Whether `project`'s programs are named and listed by setup: by board
/// ([`by_board`]), by side (a two-sided project, S28), or both. Each
/// setup's programs are counted from 1 and the first of each says what
/// to zero.
#[must_use]
pub fn by_setup(project: &Project) -> bool {
    by_board(project) || project.stock.sides.is_two()
}

/// The heading of the programs of `program`'s setup: its board's
/// ([`board_heading`]) for a program of no side; for a side of a
/// two-sided project `Top side, the stock as set up, 100.000 mm ×
/// 60.000 mm × 18.000 mm:` or `Bottom side, the stock turned over left
/// to right, …:`, with `female board, ` before `the stock` when the
/// project has an Inlay too.
#[must_use]
pub fn setup_heading(project: &Project, program: &Program) -> String {
    let stock = &project.stock;
    let size = || {
        format!(
            "{} × {} × {}",
            describe_length(project, stock.width_mm),
            describe_length(project, stock.height_mm),
            stock
                .thickness_mm
                .map_or_else(|| "?".to_owned(), |t| describe_length(project, t)),
        )
    };
    let Some(face) = program.face else {
        // S34: the stock after the glue-up is a setup of its own.
        if program.glued {
            return format!("Female board, the stock after the glue-up, {}:", size());
        }
        return board_heading(project, program.board);
    };
    let after = if program.glued {
        " after the glue-up"
    } else {
        ""
    };
    let board = if by_board(project) {
        "female board, "
    } else {
        ""
    };
    let lies = match (face, project.stock.sides.flip()) {
        (Face::Bottom, Some(flip)) => format!("the stock turned over {}", flip.describe()),
        (Face::Bottom, None) => "the stock turned over".to_owned(),
        (Face::Top, _) => "the stock as set up".to_owned(),
    };
    format!(
        "{} side, {board}{lies}{after}, {}:",
        match face {
            Face::Top => "Top",
            Face::Bottom => "Bottom",
        },
        size(),
    )
}

/// What the operator does between the sides of a two-sided project
/// (functional 157, 168): `Turn the stock over, left to right, and put
/// it back in the same place. Keep X and Y zero; set Z zero again.`
/// `None` for a project with one side.
#[must_use]
pub fn turn_instruction(project: &Project) -> Option<String> {
    let flip = project.stock.sides.flip()?;
    Some(format!(
        "Turn the stock over, {}, and put it back in the same place. Keep X and Y zero; set Z zero again.",
        flip.describe()
    ))
}

/// What the operator does at the glue-up of an Inlay on the model's
/// surface (carved-inlay addendum, capability 211; S34): glue the plug
/// in, saw its back to the stock top, and put the stock back. `None`
/// for a project with no enabled Inlay on the model's surface.
#[must_use]
pub fn glue_up_instruction(project: &Project) -> Option<String> {
    project
        .operations
        .iter()
        .any(|op| matches!(op, Operation::Inlay(inlay) if inlay.enabled && inlay.surface.is_some()))
        .then(|| {
            "Glue the plug in and let it cure. Leave the stock clamped if you can. Saw the plug's back down to the stock top or below. If the stock came off, put it back against the same stops and set Z zero on its uncut top.".to_owned()
        })
}

/// What the operator does at the stop `program` comes straight after
/// (stop-after spec, capability 241): ``Stop after o1 `Bore`: Pin the
/// stock through the four holes. Leave the stock where it is.``; `None`
/// for a program after no stop.
#[must_use]
pub fn stop_instruction(program: &Program) -> Option<String> {
    let stop = program.stop.as_ref()?;
    Some(stop_text(&stop.op, &stop.name, &stop.note))
}

/// What the operator does at the stop after operation `op`, named
/// `name`, with `note` (stop-after spec, capabilities 241 and 243): the
/// line the export report, *Program Details*, the setup sheet and
/// Simulate's pause all say.
#[must_use]
pub fn stop_text(op: &OperationId, name: &str, note: &str) -> String {
    let note = note.trim();
    if note.is_empty() {
        format!("Stop after {op} `{name}`. Leave the stock where it is.")
    } else {
        let end = if note.ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        };
        format!("Stop after {op} `{name}`: {note}{end} Leave the stock where it is.")
    }
}

/// What the operator does before the first program of `program`'s setup
/// (S28, S34): the glue-up's step before the stock's programs after a
/// glue-up ([`glue_up_instruction`]); the turn before the bottom side's
/// first ([`turn_instruction`]); nothing otherwise. A shell asks it at
/// each setup's first program.
#[must_use]
pub fn between_setups(project: &Project, program: &Program) -> Option<String> {
    if program.glued {
        glue_up_instruction(project)
    } else if program.face == Some(Face::Bottom) {
        turn_instruction(project)
    } else {
        None
    }
}

/// The heading of `board`'s programs (#498): `Female board, the stock,
/// 110.000 mm × 80.000 mm × 12.000 mm:`, or the male board's the same,
/// its size as the project's male board resolves it.
#[must_use]
pub fn board_heading(project: &Project, board: Board) -> String {
    let (name, stock) = match board {
        Board::Female => ("Female board, the stock", Some(project.stock.clone())),
        Board::Male => ("Male board", project.male_board().map(|(_, stock)| stock)),
    };
    match stock {
        Some(stock) => format!(
            "{name}, {} × {} × {}:",
            describe_length(project, stock.width_mm),
            describe_length(project, stock.height_mm),
            stock
                .thickness_mm
                .map_or_else(|| "?".to_owned(), |t| describe_length(project, t)),
        ),
        None => format!("{name}:"),
    }
}

/// ` <name>`, or nothing for an empty name.
fn name_suffix(name: &str) -> String {
    if name.is_empty() {
        String::new()
    } else {
        format!(" {name}")
    }
}

/// What to do before program `program` starts (#57): fit its first tool
/// and set work zero with it. `single` is a project's one program, which
/// sets work zero; among several, the first of a board (`k_in_board` 0)
/// sets work zero in X, Y and Z, and a later one keeps X and Y and sets Z
/// zero with its new bit, whose length differs (#43). The bottom side's
/// first program keeps X and Y too (functional 157): work zero is set
/// once for both sides, and only Z is set again once the stock is turned
/// over.
/// The first program after a stop that starts with the bit the program
/// before ended with keeps it and work zero as they are (stop-after
/// spec, capability 241).
#[must_use]
pub fn before_you_start(program: &Program, k_in_board: usize, single: bool) -> String {
    let tool = &program.first_tool;
    let fit = format!(
        "fit T{}{}",
        tool.number,
        name_suffix(&numbered_name(&tool.name, tool.numbered))
    );
    if program.stop.as_ref().is_some_and(|stop| stop.tool_kept) {
        // After a stop with the same bit (stop-after spec, capability
        // 241): nothing moved, so nothing is set again.
        format!(
            "keep T{}{} fitted and keep work zero (X, Y and Z).",
            tool.number,
            name_suffix(&numbered_name(&tool.name, tool.numbered))
        )
    } else if program.face == Some(Face::Bottom) {
        format!("{fit} and set Z zero with it. Keep X and Y zero.")
    } else if single {
        format!("{fit} and set work zero with it.")
    } else if k_in_board == 0 {
        format!("{fit} and set work zero (X, Y and Z) with it.")
    } else {
        format!("{fit} and set Z zero with it. Keep X and Y zero.")
    }
}

/// `name` as a program written with another number names the tool:
/// `1/4 end mill, numbered 55` when its own set number is `numbered`
/// (`tool_numbers` `"in_cut_order"`), so the user finds the bit by the
/// number on it; `name` otherwise.
#[must_use]
pub fn numbered_name(name: &str, numbered: Option<u32>) -> String {
    match numbered {
        Some(own) if name.is_empty() => format!("numbered {own}"),
        Some(own) => format!("{name}, numbered {own}"),
        None => name.to_owned(),
    }
}

/// Whether consecutive enabled operations of `project` use different tools.
#[must_use]
pub fn changes_tools(project: &Project) -> bool {
    // A carve's clearing passes are tool runs of their own (#406).
    let tools: Vec<_> = project
        .operations
        .iter()
        .filter(|op| op.enabled())
        .flat_map(Operation::run_tools)
        .collect();
    tools.windows(2).any(|pair| pair.first() != pair.get(1))
}

/// Whether `split` writes one program with `M6` tool changes (#95): the
/// `OneProgram` flag, or the project's own `m6` mode by default. Such a
/// program stops only if the sender lets `M6` through or stops for it
/// itself.
#[must_use]
pub fn one_program(project: &Project, split: ProgramSplit) -> bool {
    match split {
        ProgramSplit::OneProgram => true,
        ProgramSplit::ProgramPerTool => false,
        ProgramSplit::ProjectDefault => {
            project.post_processor.tool_change_mode == ToolChangeMode::M6
        }
    }
}

/// The radius of the largest tool an enabled operation uses, mm: how far
/// the cutter's edge reaches past the tool centre in a program that uses
/// them all.
#[must_use]
pub fn largest_tool_radius_mm(project: &Project) -> f64 {
    project
        .operations
        .iter()
        .filter(|op| op.enabled())
        .flat_map(Operation::run_tools)
        .filter_map(|tool| project.tools.iter().find(|t| &t.id == tool))
        .map(|t| t.diameter_mm / 2.0)
        .fold(0.0, f64::max)
}

/// The radius of the one tool of `program`, a tool run's program (#95), mm.
/// The tool is found by id: its `T` number, once set, is no place in the
/// tool list (#120).
#[must_use]
pub fn tool_radius_mm(project: &Project, program: &Program) -> f64 {
    project
        .tools
        .iter()
        .find(|t| t.id == program.first_tool.id)
        .map_or(0.0, |t| t.diameter_mm / 2.0)
}

/// `extents` widened in X and Y by `radius_mm`, the radius of the
/// program's largest tool: where the cutter's edge reaches (#62). Z is the
/// tool centre's.
#[must_use]
pub fn edge_extents(extents: &Extents, radius_mm: f64) -> Extents {
    let widen = radius_mm / mm_per_unit(extents.units);
    let wider = |range: Option<AxisRange>| {
        range.map(|r| AxisRange {
            min: r.min - widen,
            max: r.max + widen,
        })
    };
    Extents {
        units: extents.units,
        x: wider(extents.x),
        y: wider(extents.y),
        z: extents.z,
    }
}

/// The program's extents in machine coordinates (#62), written as the
/// program writes numbers: first the tool centre's, every axis, then in X
/// and Y widened by `radius_mm`, the largest radius of the program's tools,
/// which is where the cutter's edge reaches. Users place clamps from them.
/// Empty for a program that never moves.
#[must_use]
pub fn describe_extents(project: &Project, program: &Program, radius_mm: f64) -> Vec<String> {
    let extents = &program.extents;
    let units = extents.units;
    // The program was emitted with this post-processor, so it resolves.
    let post = project.post_processor.resolve().ok();
    let number = |value: f64| {
        post.as_ref()
            .and_then(|post| format_number(value, &post.number_format, units).ok())
            .unwrap_or_else(|| value.to_string())
    };
    let ranges = |widen: f64, axes: &[(&str, Option<AxisRange>)]| -> Vec<String> {
        axes.iter()
            .filter_map(|(axis, range)| {
                range.map(|r| {
                    format!(
                        "{axis} {}..{}",
                        number(r.min - widen),
                        number(r.max + widen)
                    )
                })
            })
            .collect()
    };
    let centre = ranges(0.0, &[("X", extents.x), ("Y", extents.y), ("Z", extents.z)]);
    if centre.is_empty() {
        return Vec::new();
    }
    let unit = match units {
        Units::Mm => "mm",
        Units::Inch => "in",
    };
    let mut lines = vec![format!(
        "Extents (machine coordinates, {unit}, tool center): {}",
        centre.join(", ")
    )];
    let edge = ranges(
        radius_mm / mm_per_unit(units),
        &[("X", extents.x), ("Y", extents.y)],
    );
    if radius_mm > 0.0 && !edge.is_empty() {
        lines.push(format!(
            "  The cutter's edge reaches {}; keep clamps outside that.",
            edge.join(", ")
        ));
    }
    lines
}

/// A program's XY extents (#62) back in its board's project space, mm,
/// Y-up: the boxes the app's Viewport draws (phase 4 functional spec,
/// capability 74).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectExtents {
    /// Where the tool centre goes.
    pub centre: dc_geometry::Rect,
    /// Where the cutter's edge reaches: `centre` widened by the radius of
    /// the program's largest tool.
    pub edge: dc_geometry::Rect,
}

/// `summary`'s extents, read in machine coordinates from its program as
/// `check` prints them, mapped back through the post-processor's axes and
/// the origin to project space; `None` when the program never moves in X
/// and Y or its post-processor no longer resolves. A male board program's
/// (#498) are on the male board's own project space. A bottom side's
/// program is read in its side's frame and brought back by the turn
/// ([`dc_project::Turn::point`]): where its cuts are in the stock as the
/// project draws it.
#[must_use]
pub fn project_extents(
    project: &Project,
    summary: &crate::ProgramSummary,
) -> Option<ProjectExtents> {
    let on_board = match summary.program.board {
        Board::Female => std::borrow::Cow::Borrowed(project),
        Board::Male => {
            let (inlay, _) = project.male_board()?;
            std::borrow::Cow::Owned(project.on_male_board(inlay))
        }
    };
    let post = on_board.post_processor.resolve().ok()?;
    let transform = dc_gcode::transform::MachineTransform::new(&on_board, &post).ok()?;
    // Work zero is the same point of the table on both sides, so one
    // transform reads both; the bottom's points are then in its frame.
    let turn = match summary.program.face {
        Some(Face::Bottom) => Some(dc_project::Turn::of(project).ok()?),
        Some(Face::Top) | None => None,
    };
    let back = |p: dc_geometry::Point3| turn.as_ref().map_or(p.xy(), |turn| turn.point(p.xy()));
    let rect = |extents: &Extents| -> Option<dc_geometry::Rect> {
        let (x, y) = (extents.x?, extents.y?);
        let z = extents.z.map_or(0.0, |z| z.min);
        let a =
            back(transform.to_project(dc_geometry::Point3::new(x.min, y.min, z), extents.units));
        let b =
            back(transform.to_project(dc_geometry::Point3::new(x.max, y.max, z), extents.units));
        Some(dc_geometry::Rect {
            min: dc_geometry::Point::new(a.x.min(b.x), a.y.min(b.y)),
            max: dc_geometry::Point::new(a.x.max(b.x), a.y.max(b.y)),
        })
    };
    Some(ProjectExtents {
        centre: rect(&summary.program.extents)?,
        edge: rect(&summary.edge_extents)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An estimate that is `feed_s` of cutting and nothing else.
    fn cutting(feed_s: f64) -> Estimate {
        Estimate {
            feed_s,
            ..Estimate::default()
        }
    }

    /// The times a program's entry lists for its tool runs add up to the
    /// time it shows for the program. Two runs of 45.6 s and 173.6 s
    /// make a 219.2 s program: rounded each on its own they read 46 s
    /// and 2 min 54 s under 3 min 39 s, a second too many. The second
    /// then missing after rounding down goes to the run that lost the
    /// most, the earlier of two that lost the same.
    #[test]
    fn share_times_add_up_to_the_time_shown_for_the_program() {
        let settings = EstimateConfig::default();
        let shares = [cutting(45.6), cutting(173.6)];
        let total = cutting(219.2);
        assert_eq!(describe_estimated_time(&total, &settings), "3 min 39 s");
        assert_eq!(share_seconds(&shares, &total, &settings), [46, 173]);
        assert_eq!(
            describe_share_times(&shares, &total, &settings),
            ["46 s", "2 min 53 s"]
        );

        // The larger lost fraction first, whatever its place.
        let shares = [cutting(10.2), cutting(20.7), cutting(30.4)];
        let total = cutting(61.3);
        assert_eq!(share_seconds(&shares, &total, &settings), [10, 21, 30]);

        // Whole seconds are left as they are, and so is a sum a rounding
        // error short of its total.
        let shares = [cutting(10.0), cutting(20.0 - 1e-9)];
        assert_eq!(share_seconds(&shares, &cutting(30.0), &settings), [10, 20]);

        // The scale factor applies to each share as to the total.
        let doubled = EstimateConfig {
            scale_factor: 2.0,
            ..EstimateConfig::default()
        };
        let shares = [cutting(45.6), cutting(173.6)];
        let seconds = share_seconds(&shares, &cutting(219.2), &doubled);
        assert_eq!(seconds, [91, 347]);
        assert_eq!(seconds.iter().sum::<u64>(), 438, "219.2 s twice over");
    }
}
