// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! S39 (public rule 28; `docs/specs/phase-7/twins-and-through.md`,
//! capability 276): no cutting move of any operation of a program goes
//! into a tab. S9's tab rule ([`super::keeps_tabs`]) holds a Profile's
//! own plunges at its tabs; this holds every cutting move of the
//! program, of every operation, at every height, to the tab's body.
//!
//! **The body.** A tab is crossed by each enabled Profile of the
//! program's project whose bit's path round the tab's outline passes
//! within the tool radius and half the tab's width of the tab
//! (ADR-0005), and whose cut goes below the tab's top. Each such
//! Profile's path on the side it cuts (the waste side of an Inside or
//! Outside Profile, the outline of an On line one, the side of an open
//! path of a Left or Right one) is its **lap**: at a height `h` above
//! its floor the lap is *high* where the span rule holds the bit above
//! `h` (the tab's width plus the bit's diameter along the lap, centred
//! on the lap's point nearest the tab; a smooth tab's slope above `h`
//! too, the outline's tabs merged) and *low* everywhere else. The tab's
//! body at `h` is every point within its radius of a high stretch of
//! some lap and at least its radius from every low stretch of every
//! lap of that outline: what the crossing Profiles leave standing at
//! `h` by the span rule. Below every crossing Profile's floor there is
//! no body: that is stock no Profile cut round. An Inlay's cut-out, the
//! On line Profile of its own paths, crosses its own tabs so on the
//! male board, where nothing else does. Only cuts that cut something
//! cross: a Profile that cuts nothing leaves no tab. Everything is made
//! from the project ([`super::tab_spines`]), never from a toolpath.
//!
//! **The cutter.** Every tool is taken as a cylinder of its radius from
//! its tip up, a V-bit's and a ball nose's too, which reach less far
//! below their full width: the rule is stricter for them, never less
//! strict. A move is read at both ends and at most every
//! [`SAMPLE_STEP_MM`] (a quarter of the tool's radius if that is less)
//! between, each point at its own height; the cutter there must miss
//! the body at its tip's height and at every crossing Profile's floor
//! above it, where more of the tab may stand.
//!
//! **Tolerance.** The program may already differ from the toolpath by
//! S9's slack ([`super::slack_mm`]): the cutter is taken that much
//! narrower and that much higher. The body is taken thinner on every
//! side by the slack and [`TAB_SPAN_MARGIN`] of the crossing cut's
//! radius, the most S9 lets a plunge come inside a tab's span: where a
//! tab's end meets the far edge of the trench the body is a cusp whose
//! width grows with the square of the distance from its tip, and a ramp
//! or a relief notch in the waste grazes it by hundredths of a
//! millimetre. So a cut that reaches into a tab by more than that and
//! twice the slack is refused; one that, so narrowed, misses the body so
//! thinned passes.
//!
//! **A model's tabs.** In a two-sided project every cutting move of an
//! operation that is not a surface operation also misses each model's
//! tab (capability 280): its bar across the cut round the model, up to
//! its top as the program's side sees it, made by `dc_cam` as for the
//! surface operations ([`dc_cam::surface::model_tab_bodies`]). The cutter
//! is taken narrower and the bar thinner each by the slack; the bar has
//! square sides and no cusp, so no margin of a radius is allowed. The
//! surface operations are held to it by S23 to S25 (public rule 17).
//!
//! **Fail closed.** A Profile whose tabs do not resolve, or a lap a tab
//! cannot be found on, is [`ExportError::SafetyCheckDefect`]; a cut
//! whose position is not known in a program with tabs is
//! [`ExportError::OffMaterial`], as S9 refuses it; a search that needs
//! more than [`BODY_SEARCH_CELLS`] cells is a defect, never a pass.

use std::collections::HashMap;

use dc_cam::RunLabel;
use dc_geometry::point_segment_distance_mm;
use dc_geometry::{EPS_MM, Point, Polyline, Rect, Region, Segment, Vec2, nearest_point};
use dc_project::{Operation, OperationId, PostProcessor, Project, Side};

use super::{
    TAB_SPAN_MARGIN, TabSpine, bounds_of, near, project_path, regions_of, run_tab_spines, slack_mm,
    split_lap,
};
use crate::ExportError;
use crate::emit::EmitOp;
use crate::parse::Block;
use crate::safety::{OpSpan, Tolerances, defect};
use crate::transform::MachineTransform;

/// A model's tab as every cut but a surface operation's must miss it,
/// made from the project by `dc_cam` (capability 280): a description of
/// the stock, no toolpath.
pub(crate) type ModelTabBody = dc_cam::surface::ModelTabBody;

/// The most a move is read at, between its ends, mm.
const SAMPLE_STEP_MM: f64 = 0.05;

/// How many cells the search for a cutter's point in a tab's body looks
/// at before it gives up, as a defect: it halves cells only along the
/// body's edge, so a cutter that misses the body by more than the slack
/// needs a few thousand.
const BODY_SEARCH_CELLS: usize = 200_000;

/// The bodies of every tab a program's cuts must miss (S39).
#[derive(Debug, Clone, Default)]
pub(crate) struct TabBodies {
    /// Each crossing cut's lap round one outline that carries tabs.
    laps: Vec<Lap>,
    /// The highest tab top, mm above stock bottom.
    top_z_mm: f64,
    /// Where any body can be.
    bounds: Option<Rect>,
    /// The models' tabs every cut but a surface operation's must miss.
    models: Vec<ModelTabBody>,
}

/// One crossing cut's lap round one outline with tabs.
#[derive(Debug, Clone)]
struct Lap {
    /// The bit's paths round the outline on the side the cut takes off,
    /// project space.
    paths: Vec<Polyline>,
    /// The cut's tool radius, mm.
    radius_mm: f64,
    /// The cut's floor, mm above stock bottom.
    floor_z_mm: f64,
    /// The outline's tabs this cut crosses.
    tabs: Vec<TabSpine>,
    /// Where its body can be: each tab's point grown by its reach, its
    /// hold, its slope and the radius.
    bounds: Rect,
}

/// A lap's stretches at one height, each segment with its bounds.
#[derive(Debug, Clone, Default)]
struct Pieces {
    high: Vec<(Segment, Rect)>,
    low: Vec<(Segment, Rect)>,
}

/// One crossing cut's lap near a cutter, at one height.
struct Reach {
    /// The cut's tool radius, mm.
    radius_mm: f64,
    /// How much thinner than the span rule leaves it the body is taken,
    /// on every side, mm: the slack and [`TAB_SPAN_MARGIN`] of the
    /// radius, the most S9 lets a plunge come inside a tab's span.
    thinner_mm: f64,
    /// The high stretches near the cutter.
    high: Vec<Segment>,
    /// The low stretches near the cutter.
    low: Vec<Segment>,
}

/// What the search for a cutter's point in a body found.
enum Found {
    /// No point of the cutter is in the body.
    Clear,
    /// This point of the cutter is in the body.
    Into(Point),
    /// The search gave up.
    Undecided,
}

impl TabBodies {
    /// The tab bodies a program cut in `project` (the side's view, or
    /// the board's project) must miss: those of every run in `cutting`,
    /// which are the runs that cut something on the program's side and
    /// board, in every program of it. A Profile's are its placed tabs,
    /// those its tab request places, and a drawn shape's two-sided tabs
    /// as the side's view holds them ([`super::tab_spines`]); an Inlay's
    /// cut-out's on the male board are those its request places there
    /// ([`run_tab_spines`]); no other run crosses a tab.
    ///
    /// # Errors
    ///
    /// [`ExportError::SafetyCheckDefect`] when a run's tabs, or the
    /// regions that say which side of an outline a Profile cuts, do not
    /// resolve.
    pub(crate) fn of(project: &Project, cutting: &[&EmitOp]) -> Result<Self, ExportError> {
        let mut bodies = Self::default();
        let mut seen: Vec<(&OperationId, &RunLabel)> = Vec::new();
        for entry in cutting {
            let key = (entry.op.id(), &entry.label);
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            let side = match (&entry.op, &entry.label) {
                (Operation::Profile(profile), RunLabel::Main) => profile.side,
                (Operation::Inlay(_), RunLabel::CutOut(_)) => Side::OnLine,
                _ => continue,
            };
            let spines = run_tab_spines(project, &entry.op, &entry.label, &entry.tool, entry.board)
                .ok_or_else(|| defect("S39 tabs"))?;
            if spines.is_empty() {
                continue;
            }
            let regions = match (&entry.op, side) {
                (Operation::Profile(profile), Side::Inside | Side::Outside) => Some(
                    regions_of(project, &profile.targets).ok_or_else(|| defect("S39 regions"))?,
                ),
                _ => None,
            };
            bodies.add(side, regions.as_deref(), &spines)?;
        }
        Ok(bodies)
    }

    /// These bodies with the models' tabs `models` of the program's side
    /// (capability 280), which every cut but a surface operation's must
    /// miss.
    pub(crate) fn with_model_tabs(mut self, models: Vec<ModelTabBody>) -> Self {
        self.models = models;
        self
    }

    /// Adds the laps of one cut whose tabs are `spines`, cut on `side`
    /// of their outlines, `regions` its targets' regions for an Inside
    /// or Outside cut.
    fn add(
        &mut self,
        side: Side,
        regions: Option<&[Region]>,
        spines: &[TabSpine],
    ) -> Result<(), ExportError> {
        let mut outlines: Vec<&(dc_project::InstanceId, usize)> = Vec::new();
        for spine in spines {
            if !outlines.contains(&&spine.outline_id) {
                outlines.push(&spine.outline_id);
            }
        }
        for outline in outlines {
            let on: Vec<&TabSpine> = spines.iter().filter(|s| &s.outline_id == outline).collect();
            let Some(&first) = on.first() else {
                continue;
            };
            let paths = cut_paths(first, side, regions);
            if paths.is_empty() {
                continue;
            }
            // The tabs whose point the lap passes within reach of.
            let mut tabs = Vec::new();
            for spine in on {
                let mut crossed = false;
                for path in &paths {
                    let at = nearest_point(path, spine.point)
                        .ok_or_else(|| defect("S39 a tab's lap"))?;
                    crossed |= at.gap_mm <= spine.reach_mm + EPS_MM;
                }
                if crossed {
                    tabs.push(spine.clone());
                }
            }
            let mut bounds: Option<Rect> = None;
            for tab in &tabs {
                let grow = tab.reach_mm + tab.hold_mm + tab.slope_mm + tab.radius_mm;
                let rect = Rect::from_point(tab.point + Vec2::new(-grow, -grow))
                    .including(tab.point + Vec2::new(grow, grow));
                bounds = Some(bounds.map_or(rect, |b| b.including(rect.min).including(rect.max)));
                self.top_z_mm = self.top_z_mm.max(tab.top_z_mm);
            }
            let Some(bounds) = bounds else {
                continue;
            };
            self.bounds = Some(
                self.bounds
                    .map_or(bounds, |b| b.including(bounds.min).including(bounds.max)),
            );
            self.laps.push(Lap {
                paths,
                radius_mm: first.radius_mm,
                floor_z_mm: first.floor_z_mm,
                tabs,
                bounds,
            });
        }
        Ok(())
    }

    /// S39 on the parsed program `blocks`: no cutting move of any span
    /// goes into a tab's body, and none of a span that is not a surface
    /// operation's into a model's tab (module docs).
    ///
    /// # Errors
    ///
    /// [`ExportError::CutIntoTab`] or [`ExportError::CutIntoModelTab`] at
    /// the first move that does; [`ExportError::OffMaterial`] for a cut
    /// whose position is not known; [`ExportError::SafetyCheckDefect`]
    /// for a check that could not be finished.
    pub(crate) fn check(
        &self,
        blocks: &[Block],
        post: &PostProcessor,
        transform: &MachineTransform,
        tolerances: Tolerances,
        spans: &[OpSpan<'_>],
    ) -> Result<(), ExportError> {
        let model_bounds = self
            .models
            .iter()
            .map(ModelTabBody::bounds)
            .reduce(|all, b| all.including(b.min).including(b.max));
        if self.bounds.is_none() && model_bounds.is_none() {
            return Ok(());
        }
        let model_top_mm = self
            .models
            .iter()
            .map(ModelTabBody::top_z_mm)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut cache: HashMap<(usize, u64), Pieces> = HashMap::new();
        for span in spans {
            let radius_mm = span.tool.diameter_mm / 2.0;
            // A surface operation is held to a model's tab by rule 17.
            let surface = matches!(
                span.op,
                Operation::SurfaceRough(_) | Operation::SurfaceFinish(_)
            );
            let models: &[ModelTabBody] = if surface { &[] } else { &self.models };
            let model_bounds = model_bounds.filter(|_| !models.is_empty());
            let placed_top_mm = if self.bounds.is_some() {
                self.top_z_mm
            } else {
                f64::NEG_INFINITY
            };
            let top_mm = if model_bounds.is_some() {
                placed_top_mm.max(model_top_mm)
            } else {
                placed_top_mm
            };
            let moves = blocks
                .iter()
                .filter(|b| span.lines.contains(&b.line))
                .filter_map(|b| b.motion.as_ref())
                .filter(|mv| mv.kind.is_cut());
            for mv in moves {
                let unknown = || ExportError::OffMaterial {
                    op: span.op.id().clone(),
                    line: mv.line,
                };
                let slack_mm = slack_mm(post, mv.units, tolerances);
                let (Some(from_z), Some(to_z)) = (mv.from.z, mv.to.z) else {
                    return Err(unknown());
                };
                let (from_z, to_z) = (
                    transform.project_z(from_z, mv.units),
                    transform.project_z(to_z, mv.units),
                );
                if from_z.min(to_z) + slack_mm >= top_mm {
                    continue;
                }
                let path = project_path(mv, transform).ok_or_else(unknown)?;
                let near_placed = self.bounds.filter(|b| near(bounds_of(path), *b, radius_mm));
                let near_model = model_bounds.filter(|b| near(bounds_of(path), *b, radius_mm));
                if near_placed.is_none() && near_model.is_none() {
                    continue;
                }
                let cutter_mm = radius_mm - slack_mm;
                if cutter_mm <= 0.0 {
                    continue;
                }
                let length_mm = path.length_mm();
                let step_mm = SAMPLE_STEP_MM.min(radius_mm / 4.0);
                // At least both ends.
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a count of steps along one move, finite and at least 1"
                )]
                let steps = ((length_mm / step_mm).ceil() as usize).max(1);
                for k in 0..=steps {
                    #[allow(clippy::cast_precision_loss, reason = "a step count far below 2^52")]
                    let t = k as f64 / steps as f64;
                    let z_mm = from_z + (to_z - from_z) * t;
                    if z_mm + slack_mm >= top_mm {
                        continue;
                    }
                    let p = if length_mm > EPS_MM {
                        path.point_at(length_mm * t).map_or(path.end, |(p, _)| p)
                    } else {
                        path.end
                    };
                    if let Some(bounds) = near_placed
                        && z_mm + slack_mm < self.top_z_mm
                        && near(Rect::from_point(p), bounds, cutter_mm)
                        && let Some((tab, top_mm)) =
                            self.cut_at(p, z_mm + slack_mm, cutter_mm, slack_mm, &mut cache)?
                    {
                        return Err(ExportError::CutIntoTab {
                            line: mv.line,
                            op: span.op.id().clone(),
                            tab,
                            z_mm,
                            top_mm,
                        });
                    }
                    // The cutter narrowed by the slack reaches the bar
                    // thinned by it.
                    let within_mm = cutter_mm - slack_mm;
                    if near_model.is_none() || within_mm <= 0.0 {
                        continue;
                    }
                    if let Some(body) = models.iter().find(|body| {
                        z_mm + slack_mm < body.top_z_mm() && body.reaches(p, within_mm)
                    }) {
                        return Err(ExportError::CutIntoModelTab {
                            line: mv.line,
                            op: span.op.id().clone(),
                            tab: body.tab().clone(),
                            instance: body.instance().clone(),
                            z_mm,
                            top_mm: body.top_z_mm(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// The tab a cutter `cutter_mm` in radius at `p`, its tip at `h_mm`,
    /// cuts into, with its top; `None` when it misses every body at
    /// `h_mm` and at each crossing cut's floor above it.
    fn cut_at(
        &self,
        p: Point,
        h_mm: f64,
        cutter_mm: f64,
        slack_mm: f64,
        cache: &mut HashMap<(usize, u64), Pieces>,
    ) -> Result<Option<(dc_project::TabId, f64)>, ExportError> {
        let mut heights = vec![h_mm];
        for lap in &self.laps {
            if lap.floor_z_mm > h_mm && lap.floor_z_mm < self.top_z_mm {
                heights.push(lap.floor_z_mm);
            }
        }
        heights.sort_by(f64::total_cmp);
        heights.dedup();
        for h in heights {
            let mut near_laps: Vec<usize> = Vec::new();
            for (k, lap) in self.laps.iter().enumerate() {
                if lap.floor_z_mm > h + EPS_MM || !near(Rect::from_point(p), lap.bounds, cutter_mm)
                {
                    continue;
                }
                if let std::collections::hash_map::Entry::Vacant(e) = cache.entry((k, h.to_bits()))
                {
                    e.insert(lap.pieces(h).ok_or_else(|| defect("S39 a tab's lap"))?);
                }
                near_laps.push(k);
            }
            let active: Vec<Reach> = near_laps
                .iter()
                .filter_map(|&k| {
                    let lap = self.laps.get(k)?;
                    let pieces = cache.get(&(k, h.to_bits()))?;
                    let reach_mm = cutter_mm + 2.0 * lap.radius_mm + slack_mm;
                    let at = Rect::from_point(p);
                    let pick = |list: &[(Segment, Rect)]| -> Vec<Segment> {
                        list.iter()
                            .filter(|(_, b)| near(at, *b, reach_mm))
                            .map(|(s, _)| *s)
                            .collect()
                    };
                    let high = pick(&pieces.high);
                    (!high.is_empty()).then(|| Reach {
                        radius_mm: lap.radius_mm,
                        thinner_mm: slack_mm + TAB_SPAN_MARGIN * lap.radius_mm,
                        low: pick(&pieces.low),
                        high,
                    })
                })
                .collect();
            if active.is_empty() {
                continue;
            }
            // The whole cutter is in what one lap's low stretch cuts, or
            // reaches no high stretch's reach, the body made thinner.
            if active
                .iter()
                .any(|a| gap(&a.low, p) + cutter_mm < a.radius_mm + a.thinner_mm)
                || active
                    .iter()
                    .all(|a| gap(&a.high, p) >= cutter_mm + a.radius_mm - a.thinner_mm)
            {
                continue;
            }
            match search(p, cutter_mm, &active, slack_mm) {
                Found::Clear => {}
                Found::Undecided => return Err(defect("S39 a tab's body")),
                Found::Into(q) => {
                    let tab = near_laps
                        .iter()
                        .filter_map(|&k| self.laps.get(k))
                        .flat_map(|lap| lap.tabs.iter())
                        .min_by(|a, b| a.point.distance_to(q).total_cmp(&b.point.distance_to(q)))
                        .ok_or_else(|| defect("S39 a tab's body"))?;
                    return Ok(Some((tab.id.clone(), tab.top_z_mm)));
                }
            }
        }
        Ok(None)
    }
}

impl Lap {
    /// The lap's high and low stretches at `h_mm` above stock bottom;
    /// `None` when a tab cannot be found on a path or a path cannot be
    /// split whole.
    fn pieces(&self, h_mm: f64) -> Option<Pieces> {
        let mut pieces = Pieces::default();
        for path in &self.paths {
            let length_mm = path.length_mm();
            let mut held: Vec<(f64, f64)> = Vec::new();
            for tab in &self.tabs {
                let centre = nearest_point(path, tab.point)?;
                let half_mm = tab.held_mm(h_mm, 0.0);
                if centre.gap_mm <= tab.reach_mm + EPS_MM && half_mm > 0.0 {
                    held.push((centre.along_mm - half_mm, centre.along_mm + half_mm));
                }
            }
            let whole = split_lap(path, length_mm, &held, |piece, is_high| {
                let entry = (piece, bounds_of(piece));
                if is_high {
                    pieces.high.push(entry);
                } else {
                    pieces.low.push(entry);
                }
            });
            if !whole {
                return None;
            }
        }
        Some(pieces)
    }
}

/// The paths of `spine`'s outline a cut on `side` runs on: the outline
/// itself On line, the offset to its side beside an open path of a Left
/// or Right Profile (none round a closed outline, which those skip), and
/// of an Inside or Outside Profile the offset in its waste: inside one
/// of `regions` for Inside, outside all of them for Outside.
fn cut_paths(spine: &TabSpine, side: Side, regions: Option<&[Region]>) -> Vec<Polyline> {
    match side {
        Side::OnLine => spine.paths.first().cloned().into_iter().collect(),
        Side::Left | Side::Right => spine
            .laps
            .iter()
            .filter(|lap| !lap.is_closed())
            .cloned()
            .collect(),
        Side::Inside | Side::Outside => {
            let regions = regions.unwrap_or_default();
            spine
                .laps
                .iter()
                .filter(|lap| {
                    nearest_point(lap, spine.point).is_some_and(|at| {
                        regions.iter().any(|r| r.contains_point(at.point)) == (side == Side::Inside)
                    })
                })
                .cloned()
                .collect()
        }
    }
}

/// The distance from `p` to the nearest of `segments`, mm; infinite for
/// none.
fn gap(segments: &[Segment], p: Point) -> f64 {
    segments
        .iter()
        .map(|s| point_segment_distance_mm(*s, p))
        .fold(f64::INFINITY, f64::min)
}

/// Searches the cutter, `cutter_mm` about `p`, for a point of the body
/// of `laps` made thinner on every side: nearer a lap's high stretch
/// than its radius less its [`Reach::thinner_mm`], and at least each
/// lap's radius and its own from every low stretch. Halves square cells
/// over the cutter, dropping a cell no point of which can be in both,
/// down to cells whose half diagonal is `slack_mm`.
fn search(p: Point, cutter_mm: f64, laps: &[Reach], slack_mm: f64) -> Found {
    let tolerance_mm = slack_mm.max(EPS_MM);
    let mut cells: Vec<(Point, f64)> = vec![(p, cutter_mm)];
    let mut looked = 0;
    while let Some((q, half_mm)) = cells.pop() {
        looked += 1;
        if looked > BODY_SEARCH_CELLS {
            return Found::Undecided;
        }
        let blur_mm = half_mm * std::f64::consts::SQRT_2;
        let cutter = q.distance_to(p);
        if cutter - blur_mm >= cutter_mm {
            continue;
        }
        // Each lap's radius less and plus its thinning, and the gaps.
        let gaps: Vec<(f64, f64, f64, f64)> = laps
            .iter()
            .map(|a| {
                (
                    a.radius_mm - a.thinner_mm,
                    a.radius_mm + a.thinner_mm,
                    gap(&a.high, q),
                    gap(&a.low, q),
                )
            })
            .collect();
        if gaps
            .iter()
            .all(|&(near, _, high, _)| high - blur_mm >= near)
            || gaps.iter().any(|&(_, far, _, low)| low + blur_mm < far)
        {
            continue;
        }
        let in_body = gaps.iter().any(|&(near, _, high, _)| high < near)
            && gaps.iter().all(|&(_, far, _, low)| low >= far);
        if in_body && cutter < cutter_mm {
            return Found::Into(q);
        }
        if blur_mm <= tolerance_mm {
            continue;
        }
        let quarter = half_mm / 2.0;
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            cells.push((q + Vec2::new(dx * quarter, dy * quarter), quarter));
        }
    }
    Found::Clear
}
