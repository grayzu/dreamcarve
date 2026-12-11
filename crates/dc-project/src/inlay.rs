// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A male Inlay's band (`docs/specs/phase-3/design.md`, "Algorithms →
//! Inlay", steps 4 and 6): which clearing pass, if any, cuts the band's
//! outer edge upright, how far the edge is rounded, and where the cut-out
//! runs. The generator, validation and the safety pass all need the rule,
//! and neither validation nor the safety pass may call `dc-cam`, so it
//! lives here, as [`crate::cleared_start_plane`] does.
//!
//! With `s = tan(α/2)` of the Inlay's V-bit, `P` its `plug_depth_mm`, `M`
//! its `margin_mm` and `r` an end mill's radius, the band's flat floor
//! runs from the plug's foot, the design grown by `P·s`, out to the band's
//! edge, at least `M` out. A clearing pass **fits** that ring when `M −
//! P·s ≥ 2r`. The edge is **open** when one fits (the first, the **edge
//! pass**) and the V-bit's flank at the plug's foot, `(D − G + P)·s` wide
//! at the stock top, stays inside the band: `M ≥ (D − G + 2P)·s`.
//!
//! With a tapered ball nose every V-bit width reads the
//! bit's profile `w`: the foot is `w(P)`, the flank at the stock top
//! `w(D − G + P)` from a tip `w(P)` out, so the edge is open when `M −
//! w(P) ≥ 2r` and `M ≥ w(P) + w(D − G + P)`. The design itself is rounded
//! for the bit on both boards ([`rounded_for_bit`]).
//!
//! Where the band runs past the board's edge it is clipped to the board
//! ([`MaleBand::board`]): an open edge to the board itself, a V
//! wall to the board less the V-bit's radius. The design must still
//! leave the band's own room there ([`MaleBand::board_room_mm`]).

mod surface;
mod tapered;

pub use surface::{FACE_CELL_MM, MALE_HOLD_MM, SurfaceMale, relief_finish, surface_male};

pub use tapered::{
    BitRounding, CornerKind, GlueGapBelowBall, PlugDepthBelowBall, RoundedDesign, RoundingChange,
    SEAT_TAPER_STEP_DEG, SEAT_TIP_STEP_MM, SeatSensitivity, TooNarrow, glue_gap_below_ball,
    plug_depth_below_ball, rounded_for_bit, seat_sensitivity,
};

use crate::ids::{InstanceId, ToolId};
use crate::model::{InlayOp, Operation, Project, Stock};
use crate::project::closed_outlines;
use crate::validate::MAX_FLATTEN_TOLERANCE_MM;
use dc_geometry::profile::BitProfile;
use dc_geometry::{
    BandClearance, Contour, EPS_MM, FLATTEN_TOLERANCE_DEFAULT_MM, Point, Rect, Region, Transform,
    area_mm2, band_clearance, closed_band, drawn_band, intersection, merge_near_parts, nest,
    rounded_band, wall_tolerance_mm,
};

impl Project {
    /// This project as Inlay `inlay`'s male board cuts it
    /// (`docs/specs/phase-3/design.md`, "Algorithms → Inlay", "Boards"): a
    /// copy whose stock is the male board ([`crate::MaleBoard::stock`]),
    /// everything else the same, so the origin preset, heights and
    /// tolerances apply to the male board as they do to the stock. The
    /// generator cuts the male on it and the safety pass checks the male's
    /// programs against it.
    ///
    /// On the model's surface (format 34) the board's unset sizes are
    /// computed and every instance is moved so that the male's mirror
    /// puts the area in the board's middle ([`surface_male`]; capability
    /// 209).
    #[must_use]
    pub fn on_male_board(&self, inlay: &InlayOp) -> Self {
        let mut project = self.clone();
        match surface_male(self, inlay) {
            Some(male) => {
                project.stock = male.board;
                let shift = Transform::translate(male.shift_mm.0, male.shift_mm.1);
                for instance in &mut project.instances {
                    instance.transform = instance.transform.then(shift);
                }
            }
            None => project.stock = inlay.male_board.stock(&self.stock),
        }
        project
    }

    /// The male board of `inlay` as stock: [`MaleBoard::stock`], or on
    /// the model's surface its computed size ([`surface_male`]).
    ///
    /// [`MaleBoard::stock`]: crate::MaleBoard::stock
    #[must_use]
    pub fn male_stock(&self, inlay: &InlayOp) -> Stock {
        surface_male(self, inlay).map_or_else(|| inlay.male_board.stock(&self.stock), |m| m.board)
    }

    /// The project's male board: the first enabled Inlay that cuts
    /// its male, and its board as stock. Validation holds every other
    /// such Inlay to the same board (`inlay_male_boards_differ`). `None`
    /// when no Inlay cuts a male.
    #[must_use]
    pub fn male_board(&self) -> Option<(&InlayOp, Stock)> {
        self.operations.iter().find_map(|op| match op {
            Operation::Inlay(inlay) if inlay.enabled && inlay.cuts_male() => {
                Some((inlay, self.male_stock(inlay)))
            }
            _ => None,
        })
    }
}

/// The clearing pass that cuts a male Inlay's band edge upright:
/// the first whose end mill fits the band's floor ring.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePass {
    /// Its place in the Inlay's `clearing` list.
    pub index: usize,
    /// Its end mill.
    pub tool: ToolId,
    /// The end mill's radius, mm.
    pub radius_mm: f64,
}

/// What a male Inlay's band's outer edge is.
#[derive(Debug, Clone, PartialEq)]
pub enum BandEdge {
    /// Cut upright by the edge pass's end mill, out to the band's edge.
    Open(EdgePass),
    /// A V wall, cut by the V-bit as the plug's walls are.
    VWall {
        /// The least margin that would open the edge, mm, when the Inlay
        /// has clearing passes but none fits (or the V-bit's flank would
        /// reach past the band); `None` without clearing passes.
        margin_needed_mm: Option<f64>,
    },
}

/// Where a male Inlay's band edge comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum BandSource {
    /// The design grown by `margin_mm` and closed by
    /// `outline_rounding_mm` (0 when unset).
    Computed {
        /// `margin_mm`, mm.
        margin_mm: f64,
        /// `outline_rounding_mm`, mm; 0 when unset.
        outline_rounding_mm: f64,
    },
    /// The drawn boundary ([`InlayOp::boundary`]); `margin_mm` and
    /// `outline_rounding_mm` are ignored.
    Drawn {
        /// The least distance, mm, from the design's outlines to the
        /// drawn edge ([`DrawnBoundary::narrowest`]).
        narrowest_mm: f64,
    },
}

/// A male Inlay's band, as the generator, validation and the safety pass
/// derive it.
#[derive(Debug, Clone, PartialEq)]
pub struct MaleBand {
    /// Where the edge comes from.
    pub source: BandSource,
    /// `margin_mm`, `M`: with a drawn boundary, the narrowest band
    /// ([`BandSource::Drawn`]), which every rule reads in its place.
    pub margin_mm: f64,
    /// `plug_depth_mm · tan(α/2)`, `P·s`: how far the plug's foot stands
    /// out from the design at the floor, mm; a tapered ball nose's `w(P)`.
    pub foot_mm: f64,
    /// `outline_rounding_mm`, `R`, 0 when unset.
    pub outline_rounding_mm: f64,
    /// The band edge's rounding, `R'`, mm: `max(R, r)` of the edge pass
    /// when the edge is open, so its end mill reaches every inward corner;
    /// `R` with a V wall.
    pub edge_rounding_mm: f64,
    /// Open or a V wall.
    pub edge: BandEdge,
    /// The V-bit's radius, `R_v`, mm: the stock-boundary rule (S7) holds
    /// a V-bit to its full radius, wherever its cone reaches; a
    /// tapered ball nose's cut radius, `min(w(L), R)`.
    pub v_bit_radius_mm: f64,
    /// How far the V-bit's flank at the plug's foot reaches from the
    /// design at the stock top, `(D − G + 2P)·s`, mm; a tapered ball
    /// nose's `w(P) + w(D − G + P)`.
    pub flank_mm: f64,
}

impl MaleBand {
    /// The edge pass, when the edge is open.
    #[must_use]
    pub fn edge_pass(&self) -> Option<&EdgePass> {
        match &self.edge {
            BandEdge::Open(pass) => Some(pass),
            BandEdge::VWall { .. } => None,
        }
    }

    /// Whether the edge is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.edge_pass().is_some()
    }

    /// How far inside the band's edge `B` the centre of a cut-out
    /// `diameter_mm` wide runs, mm (design step 6): as far out as the
    /// floor reaches, so the tool's edge runs along the floor's outer edge
    /// and above the floor it cuts only what the carve removed. With an
    /// open edge the floor reaches `B`, which the edge pass cuts upright:
    /// the radius `r`. With a V wall the floor ends at the slope's foot,
    /// `P·s` inside `B`: `P·s + r`, so the freed plug has no knife edge.
    #[must_use]
    pub fn cut_out_inset_mm(&self, diameter_mm: f64) -> f64 {
        let radius_mm = diameter_mm / 2.0;
        if self.is_open() {
            radius_mm
        } else {
            self.foot_mm + radius_mm
        }
    }

    /// The least margin whose floor ring holds a cut-out `diameter_mm`
    /// wide, mm: `P·s + d` with an open edge, `2·P·s + d` with a V wall.
    /// With it the cut-out's path ([`Self::cut_out_inset_mm`] inside the
    /// band's edge, at least `M` out from the design) keeps the tool its
    /// radius outside the plug's foot, the design grown by `P·s`.
    #[must_use]
    pub fn cut_out_margin_needed_mm(&self, diameter_mm: f64) -> f64 {
        if self.is_open() {
            self.foot_mm + diameter_mm
        } else {
            2.0 * self.foot_mm + diameter_mm
        }
    }

    /// How far inside the board's edge the band is clipped, mm:
    /// 0 with an open edge, whose end mill clears to the board's edge, its
    /// cutting edge on it; the V-bit's radius `R_v` with a V wall, so the
    /// V-bit, which runs down the wall to its top, keeps its full radius
    /// on the board.
    #[must_use]
    pub fn board_inset_mm(&self) -> f64 {
        if self.is_open() {
            0.0
        } else {
            self.v_bit_radius_mm
        }
    }

    /// The rectangle the band is clipped to: `stock`'s, `[0,
    /// width] × [0, height]`, inset by [`Self::board_inset_mm`].
    #[must_use]
    pub fn board(&self, stock: &Stock) -> Rect {
        let inset_mm = self.board_inset_mm();
        Rect {
            min: Point::new(inset_mm, inset_mm),
            max: Point::new(stock.width_mm - inset_mm, stock.height_mm - inset_mm),
        }
    }

    /// The least distance, mm, from the design to a board edge that
    /// clips the band: the band left there must still hold what
    /// the margin holds. The V-bit runs along the plug's foot, `P·s` out,
    /// and keeps its full radius on the board: `P·s + R_v` (which holds
    /// its flank too, as the cone check keeps `(D − G + P)·s ≤ R_v`). With
    /// an open edge the edge pass's end mill fits the floor ring, `P·s +
    /// 2r`, and the flank stays inside the band, `(D − G + 2P)·s`. A
    /// cut-out `cut_out_diameter_mm` wide needs
    /// [`Self::cut_out_margin_needed_mm`] of band, from the clipped edge,
    /// [`Self::board_inset_mm`] inside the board's.
    #[must_use]
    pub fn board_room_mm(&self, cut_out_diameter_mm: Option<f64>) -> f64 {
        let v_bit_mm = self.foot_mm + self.v_bit_radius_mm;
        let band_mm = match &self.edge {
            BandEdge::Open(pass) => (self.foot_mm + 2.0 * pass.radius_mm).max(self.flank_mm),
            BandEdge::VWall { .. } => 0.0,
        };
        let cut_out_mm = cut_out_diameter_mm.map_or(0.0, |d| self.cut_out_margin_needed_mm(d));
        v_bit_mm.max(self.board_inset_mm() + band_mm.max(cut_out_mm))
    }
}

/// The flank's slope of Inlay `op`'s bit ([`BitProfile::slope`]):
/// `tan(α/2)` of a V-bit, `tan β` of a tapered ball nose.
fn slope_of(project: &Project, op: &InlayOp) -> Option<f64> {
    carve_bit_of(project, op).map(|(profile, _)| profile.slope())
}

/// Inlay `op`'s carving bit: its profile ([`crate::Tool::carve_profile`],
/// a V-bit with an angle in (0°, 180°) or a tapered ball nose with every
/// value set and usable) and its radius on the board, mm
/// ([`crate::Tool::cut_radius_mm`]: half a V-bit's diameter as the tool
/// gives it, which `dc-cam` and the safety pass refuse when it is not above
/// 0 before they use it; a tapered ball nose's widest cut).
fn carve_bit_of(project: &Project, op: &InlayOp) -> Option<(BitProfile, f64)> {
    let tool = project.tools.iter().find(|t| t.id == op.tool)?;
    Some((tool.carve_profile()?, tool.cut_radius_mm()))
}

/// The profile of Inlay `op`'s carving bit, when it is a V-bit or a
/// tapered ball nose with every value usable.
#[must_use]
pub fn inlay_profile(project: &Project, op: &InlayOp) -> Option<BitProfile> {
    carve_bit_of(project, op).map(|(profile, _)| profile)
}

/// Inlay `op`'s design `design` (nested, its near parts merged, the male's
/// mirrored) rounded for its bit ([`rounded_for_bit`]), with its
/// `D − G` and the project's flatten tolerance. A design carved by a
/// V-bit, or whose bit, depth or glue gap is not usable, comes back as it
/// is.
///
/// # Errors
///
/// [`TooNarrow`] where the rounding would change the design's topology.
pub fn rounded_design(
    project: &Project,
    op: &InlayOp,
    design: &[Region],
) -> Result<RoundedDesign, TooNarrow> {
    let rise_mm = op
        .depth_mm
        .zip(op.glue_gap_mm)
        .map(|(d, g)| d - g)
        .filter(|r| r.is_finite() && *r >= 0.0);
    match (inlay_profile(project, op), rise_mm) {
        (Some(profile), Some(rise_mm)) => {
            rounded_for_bit(design, &profile, rise_mm, tolerance_mm(project))
        }
        _ => rounded_for_bit(
            design,
            &BitProfile::VBit { slope: 1.0 },
            0.0,
            tolerance_mm(project),
        ),
    }
}

/// How far the seat of Inlay `op` moves for an error in its tapered ball
/// nose's taper and tip radius (`check`'s seat line), from its own
/// `depth_mm` and `plug_depth_mm`; `None` for a V-bit or an unusable
/// value.
#[must_use]
pub fn inlay_seat_sensitivity(project: &Project, op: &InlayOp) -> Option<SeatSensitivity> {
    let depth_mm = positive(op.depth_mm)?;
    let plug_depth_mm = positive(op.plug_depth_mm)?;
    seat_sensitivity(&inlay_profile(project, op)?, depth_mm, plug_depth_mm)
}

/// A positive finite length.
fn positive(mm: Option<f64>) -> Option<f64> {
    mm.filter(|v| v.is_finite() && *v > 0.0)
}

/// The radii of Inlay `op`'s clearing passes' end mills, in list order;
/// `None` for a pass whose tool is missing, not flat, or has no usable
/// diameter.
fn pass_radii<'p>(
    project: &'p Project,
    op: &'p InlayOp,
) -> impl Iterator<Item = (usize, &'p ToolId, Option<f64>)> + 'p {
    op.clearing.iter().enumerate().map(|(index, pass)| {
        let radius_mm = project
            .tools
            .iter()
            .find(|t| t.id == pass.tool)
            .filter(|t| t.cutter.is_flat())
            .and_then(|t| positive(Some(t.diameter_mm)))
            .map(|d| d / 2.0);
        (index, &pass.tool, radius_mm)
    })
}

/// The edge pass of Inlay `op`'s male: its first clearing pass
/// whose flat end mill fits the band's floor ring, `M − P·tan(α/2) ≥ 2r`
/// (within [`EPS_MM`]). `None` without such a pass, or when the margin,
/// the plug depth or the V-bit is not usable.
#[must_use]
pub fn edge_pass(project: &Project, op: &InlayOp) -> Option<EdgePass> {
    edge_pass_at(project, op, band_source(project, op)?.margin_mm())
}

/// [`edge_pass`] for a band whose margin, or narrowest band, is
/// `margin_mm`.
fn edge_pass_at(project: &Project, op: &InlayOp, margin_mm: f64) -> Option<EdgePass> {
    let (profile, _) = carve_bit_of(project, op)?;
    let foot_mm = profile.half_width_mm(positive(op.plug_depth_mm)?);
    let ring_mm = margin_mm - foot_mm;
    pass_radii(project, op).find_map(|(index, tool, radius_mm)| {
        let radius_mm = radius_mm?;
        (2.0 * radius_mm <= ring_mm + EPS_MM).then(|| EdgePass {
            index,
            tool: tool.clone(),
            radius_mm,
        })
    })
}

impl BandSource {
    /// `M`: the margin, or the narrowest band, mm.
    #[must_use]
    pub const fn margin_mm(&self) -> f64 {
        match self {
            Self::Computed { margin_mm, .. } => *margin_mm,
            Self::Drawn { narrowest_mm } => *narrowest_mm,
        }
    }
}

/// Where Inlay `op`'s band edge comes from: the drawn boundary
/// when it has one that resolves with the design strictly inside, else
/// `margin_mm` and `outline_rounding_mm`. `None` when a value it needs is
/// unusable: a boundary with a problem ([`drawn_boundary`]), a margin or
/// a set rounding that is not above 0.
fn band_source(project: &Project, op: &InlayOp) -> Option<BandSource> {
    if op.has_boundary() {
        let drawn = drawn_boundary(project, op).ok()??;
        return positive(drawn.narrowest.map(|n| n.width_mm))
            .map(|narrowest_mm| BandSource::Drawn { narrowest_mm });
    }
    Some(BandSource::Computed {
        margin_mm: positive(op.margin_mm)?,
        outline_rounding_mm: match op.outline_rounding_mm {
            None => 0.0,
            some => positive(some)?,
        },
    })
}

/// Inlay `op`'s male band (module docs): its edge, open or a V
/// wall, and its roundings. `None` when a value the band needs is
/// unusable: the margin (or, with a drawn boundary, the boundary: it must
/// resolve with the design inside), depth, glue gap or plug depth, an
/// `outline_rounding_mm` that is set and not above 0 (without a boundary),
/// or the V-bit. It does not read the male board, which only clips it
/// ([`MaleBand::board`]).
#[must_use]
pub fn male_band(project: &Project, op: &InlayOp) -> Option<MaleBand> {
    let (profile, v_bit_radius_mm) = carve_bit_of(project, op)?;
    let source = band_source(project, op)?;
    let margin_mm = source.margin_mm();
    let plug_depth_mm = positive(op.plug_depth_mm)?;
    let depth_mm = positive(op.depth_mm)?;
    let glue_gap_mm = op
        .glue_gap_mm
        .filter(|g| g.is_finite() && *g >= 0.0 && *g < depth_mm)?;
    let outline_rounding_mm = match &source {
        BandSource::Computed {
            outline_rounding_mm,
            ..
        } => *outline_rounding_mm,
        BandSource::Drawn { .. } => 0.0,
    };
    // Every V-bit width reads the bit's profile: the plug's foot
    // `w(P)`, and the flank at the stock top `w(D − G + P)` from a tip
    // `w(P)` out.
    let foot_mm = profile.half_width_mm(plug_depth_mm);
    let flank_mm = match profile {
        // The V-bit's flank at the plug's foot reaches `(D − G + P)·s` from
        // its tip at the stock top, the tip `P·s` from the design: written
        // as before, so no V-bit band moves.
        BitProfile::VBit { slope } => (depth_mm - glue_gap_mm + 2.0 * plug_depth_mm) * slope,
        BitProfile::TaperedBall { .. } => {
            foot_mm + profile.half_width_mm(depth_mm - glue_gap_mm + plug_depth_mm)
        }
    };
    let flank_fits = flank_mm <= margin_mm + EPS_MM;
    let edge = match edge_pass_at(project, op, margin_mm) {
        Some(pass) if flank_fits => BandEdge::Open(pass),
        _ => BandEdge::VWall {
            margin_needed_mm: pass_radii(project, op)
                .filter_map(|(_, _, r)| r)
                .reduce(f64::min)
                .map(|r| (foot_mm + 2.0 * r).max(flank_mm)),
        },
    };
    let edge_rounding_mm = match &edge {
        BandEdge::Open(pass) => outline_rounding_mm.max(pass.radius_mm),
        BandEdge::VWall { .. } => outline_rounding_mm,
    };
    Some(MaleBand {
        source,
        margin_mm,
        foot_mm,
        outline_rounding_mm,
        edge_rounding_mm,
        edge,
        v_bit_radius_mm,
        flank_mm,
    })
}

/// The male Inlay `op`'s band edge `B` before it is clipped to the board,
/// in project space (`docs/specs/phase-3/design.md`, "Drawn boundary", "The
/// band's source"): the one function the generator's step 4 and the safety
/// pass both derive the band by, in place of their two direct
/// [`rounded_band`] calls. `None` when the band is unusable
/// ([`male_band`]).
///
/// `mirror` is the male's mirror ([`Transform::mirror_x_about`] the
/// targets' joint bounding-box centre; `None` for none), and `design` the
/// male's mirrored design, nested, its near parts merged, which each
/// caller already holds.
///
/// - **Computed:** [`rounded_band`] of `design`, `M` out and closed by the
///   edge rounding `R'`: exactly what the two callers computed before,
///   so a project with no boundary is unchanged.
/// - **Drawn:** the boundary's drawn band ([`drawn_boundary`]) mirrored
///   with the design, closed by `R'` ([`closed_band`]): `R'` is the edge
///   pass's radius with an open edge (a notch narrower than the end mill
///   fills) and 0 with a V wall (the edge exactly as drawn);
///   `margin_mm` and `outline_rounding_mm` are not read, and `design` is
///   not read.
#[must_use]
pub fn band_edge(
    project: &Project,
    op: &InlayOp,
    mirror: Option<Transform>,
    design: &[Region],
) -> Option<Vec<Region>> {
    let band = male_band(project, op)?;
    band_edge_of(project, op, &band, mirror, design)
}

/// [`band_edge`] for the Inlay's band `band` ([`male_band`]), which the
/// caller already holds.
#[must_use]
pub fn band_edge_of(
    project: &Project,
    op: &InlayOp,
    band: &MaleBand,
    mirror: Option<Transform>,
    design: &[Region],
) -> Option<Vec<Region>> {
    let tolerance_mm = project.flatten_tolerance_mm;
    match band.source {
        BandSource::Computed { .. } => Some(rounded_band(
            design,
            band.margin_mm,
            band.edge_rounding_mm,
            tolerance_mm,
        )),
        BandSource::Drawn { .. } => {
            let drawn = drawn_boundary(project, op).ok()??;
            let mirrored = mirrored(&drawn.band, mirror)?;
            Some(closed_band(&mirrored, band.edge_rounding_mm, tolerance_mm))
        }
    }
}

/// `regions` moved by `mirror`, nested again (a reflection reverses their
/// winding); `None` when it cannot be placed.
fn mirrored(regions: &[Region], mirror: Option<Transform>) -> Option<Vec<Region>> {
    let Some(mirror) = mirror else {
        return Some(regions.to_vec());
    };
    let contours: Vec<Contour> = regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| {
            mirror
                .apply_polyline(c.polyline())
                .ok()
                .and_then(|p| Contour::new(p).ok())
        })
        .collect::<Option<_>>()?;
    nest(contours).ok().map(|(regions, _)| regions)
}

/// What is wrong with one of an Inlay's boundary instances (design spec,
/// "Drawn boundary"); validation reports each under its own code
/// (`inlay_boundary_*`), at the entry it names.
#[derive(Debug, Clone, PartialEq)]
pub enum BoundaryProblem {
    /// The id is no instance of the project (`inlay_boundary_unknown`).
    Unknown {
        /// The id listed.
        instance: InstanceId,
    },
    /// The instance has a profile that cannot be a closed outline: it is
    /// open, or it does not make a contour (`inlay_boundary_open`). An
    /// open profile is an error, not skipped, because a boundary the user
    /// meant and lost would silently fall back to nothing.
    Open {
        /// The instance.
        instance: InstanceId,
        /// The profile's place in its definition.
        profile: usize,
    },
    /// The instance is also one of the Inlay's targets
    /// (`inlay_boundary_is_target`).
    IsTarget {
        /// The instance.
        instance: InstanceId,
    },
    /// The drawn edge touches or crosses the design, or part of the
    /// design lies outside it (`inlay_boundary_crosses_design`); on the
    /// design after near parts are merged.
    CrossesDesign {
        /// X of the worst point, mm.
        x_mm: f64,
        /// Y of the worst point, mm.
        y_mm: f64,
        /// How far past the edge it is, mm; 0 for a touch.
        distance_mm: f64,
    },
}

/// One boundary instance of an Inlay, in project space.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryInstance {
    /// The instance.
    pub instance: InstanceId,
    /// Its display name.
    pub name: String,
    /// Its definition's closed profiles under its transform, nested
    /// even-odd as the targets are ([`nest`]).
    pub regions: Vec<Region>,
    /// The places, in its definition's profiles, of the profiles that are
    /// holes: ignored by the band (`inlay_boundary_hole_ignored`).
    pub holes: Vec<usize>,
}

/// Boundary instance `id` of Inlay `op`, resolved: its closed
/// profiles under its transform, nested as the targets are. A problem
/// when `id` is no instance (or its definition is missing), is a target,
/// or has a profile that is not a closed outline.
///
/// # Errors
///
/// The [`BoundaryProblem`] of the entry.
pub fn boundary_instance(
    project: &Project,
    op: &InlayOp,
    id: &InstanceId,
) -> Result<BoundaryInstance, BoundaryProblem> {
    let unknown = || BoundaryProblem::Unknown {
        instance: id.clone(),
    };
    let instance = project
        .instances
        .iter()
        .find(|i| &i.id == id)
        .ok_or_else(unknown)?;
    if op.targets.contains(id) {
        return Err(BoundaryProblem::IsTarget {
            instance: id.clone(),
        });
    }
    let definition = project
        .definitions
        .get(&instance.definition)
        .ok_or_else(unknown)?;
    let open = |profile: usize| BoundaryProblem::Open {
        instance: id.clone(),
        profile,
    };
    let mut contours = Vec::new();
    for (index, profile) in definition.profiles.iter().enumerate() {
        if !profile.is_closed() {
            return Err(open(index));
        }
        let placed = instance
            .transform
            .apply_polyline(profile)
            .map_err(|_| open(index))?;
        contours.push(Contour::new(placed).map_err(|_| open(index))?);
    }
    if contours.is_empty() {
        return Err(open(0));
    }
    // Contours and profiles are in step: every profile made one.
    let (regions, _) = nest(contours).map_err(|_| open(0))?;
    let holes = regions
        .iter()
        .flat_map(|r| r.hole_indices().iter().copied())
        .collect();
    Ok(BoundaryInstance {
        instance: id.clone(),
        name: instance.name.clone(),
        regions,
        holes,
    })
}

/// The regions of every instance of Inlay `op`'s `boundary`, in list order
/// and in project space (design spec, "Drawn boundary", step 1): the
/// function the targets' regions are collected by, per entry.
///
/// # Errors
///
/// The first entry's [`BoundaryProblem`] (`Unknown`, `Open` or
/// `IsTarget`); an open profile is an error, not skipped.
pub fn boundary_regions(
    project: &Project,
    op: &InlayOp,
) -> Result<Vec<BoundaryInstance>, BoundaryProblem> {
    op.boundary
        .iter()
        .map(|id| boundary_instance(project, op, id))
        .collect()
}

/// Inlay `op`'s drawn boundary, derived (design spec, "Drawn boundary",
/// steps 1 to 3), in project space: not mirrored, which is an isometry that
/// moves the design with it.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnBoundary {
    /// The drawn band `B`: the boundary instances' outer contours united,
    /// holes dropped ([`dc_geometry::drawn_band`]).
    pub band: Vec<Region>,
    /// Where the design comes nearest the band's edge; `None` for a
    /// design with no outline, which stands nowhere in the band.
    pub narrowest: Option<NarrowestBand>,
    /// The instances, in list order.
    pub instances: Vec<BoundaryInstance>,
    /// The places, in the list, of the instances none of whose shapes
    /// holds any part of the design (`inlay_boundary_empty`).
    pub empty: Vec<usize>,
}

/// Where a design comes nearest its drawn band's edge
/// ([`DrawnBoundary::narrowest`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NarrowestBand {
    /// The least distance, mm, from the design's outlines to the band's
    /// edge: the narrowest band, `M`.
    pub width_mm: f64,
    /// X of the design's point nearest the edge, mm.
    pub x_mm: f64,
    /// Y of the design's point nearest the edge, mm.
    pub y_mm: f64,
}

/// Inlay `op`'s drawn boundary, derived and checked against its design: the
/// instances' regions ([`boundary_regions`]), their drawn band, and the
/// band's clearance from the design after near parts are merged (the design
/// the female and the male both use). `Ok(None)` when `op` has no boundary.
/// A design that does not resolve (a target that is not an instance) is
/// empty here; validation reports that.
///
/// # Errors
///
/// A [`BoundaryProblem`]: one of an entry, or `CrossesDesign` when the
/// edge touches or crosses the design or part of it lies outside.
pub fn drawn_boundary(
    project: &Project,
    op: &InlayOp,
) -> Result<Option<DrawnBoundary>, BoundaryProblem> {
    if !op.has_boundary() {
        return Ok(None);
    }
    let instances = boundary_regions(project, op)?;
    let tolerance_mm = tolerance_mm(project);
    let all: Vec<Region> = instances
        .iter()
        .flat_map(|i| i.regions.iter().cloned())
        .collect();
    let band = drawn_band(&all, tolerance_mm);
    let design = merged_design_of(project, op);
    let narrowest = match band_clearance(&design, &band, tolerance_mm) {
        BandClearance::NoDesign => None,
        BandClearance::Inside {
            narrowest_mm,
            x_mm,
            y_mm,
        } => Some(NarrowestBand {
            width_mm: narrowest_mm,
            x_mm,
            y_mm,
        }),
        BandClearance::Crosses {
            x_mm,
            y_mm,
            depth_mm,
        } => {
            return Err(BoundaryProblem::CrossesDesign {
                x_mm,
                y_mm,
                distance_mm: depth_mm,
            });
        }
    };
    let empty = instances
        .iter()
        .enumerate()
        .filter(|(_, instance)| {
            // A shape that holds no part of the design shares no area with
            // it.
            let shapes = drawn_band(&instance.regions, tolerance_mm);
            !design.is_empty()
                && area_mm2(&intersection(&shapes, &design, tolerance_mm)) <= EPS_MM * EPS_MM
        })
        .map(|(index, _)| index)
        .collect();
    Ok(Some(DrawnBoundary {
        band,
        narrowest,
        instances,
        empty,
    }))
}

/// The flatten tolerance the geometry here is drawn within: the
/// project's, held to what validation allows (a bad value is reported
/// there, not trusted here).
fn tolerance_mm(project: &Project) -> f64 {
    if project.flatten_tolerance_mm.is_finite() && project.flatten_tolerance_mm > 0.0 {
        project.flatten_tolerance_mm.min(MAX_FLATTEN_TOLERANCE_MM)
    } else {
        FLATTEN_TOLERANCE_DEFAULT_MM
    }
}

/// Inlay `op`'s design in project space: its targets' closed outlines
/// nested even-odd, with the parts that come closer than
/// [`INLAY_MERGE_MM`] merged into one shape, drawn within its V-bit's wall
/// tolerance ([`wall_tolerance_mm`]), as the generator and the
/// safety pass merge them. Empty when the targets do not resolve.
fn merged_design_of(project: &Project, op: &InlayOp) -> Vec<Region> {
    let Some(outlines) = closed_outlines(project, &op.targets) else {
        return Vec::new();
    };
    let Ok((design, _)) = nest(outlines) else {
        return Vec::new();
    };
    let tolerance_mm = tolerance_mm(project);
    let plug_tolerance_mm =
        slope_of(project, op).map_or(tolerance_mm, |slope| wall_tolerance_mm(tolerance_mm, slope));
    let merged = merge_near_parts(&design, INLAY_MERGE_MM, plug_tolerance_mm).regions;
    // Rounded for a tapered ball nose as both boards cut it; a design
    // the rounding refuses is the generator's error, and is measured here
    // as drawn.
    match rounded_design(project, op, &merged) {
        Ok(rounded) => rounded.regions,
        Err(_) => merged,
    }
}

/// How close two parts of an Inlay's design may come before both sides cut
/// them as one shape (`docs/specs/phase-3/design.md`, "Algorithms → Inlay",
/// step 2), mm: 0.05, the most the maintainer allows. The generator, and
/// the safety pass that re-derives the design, both use it.
///
/// A gap narrower than twice the flatten tolerance plus `√2` units in the
/// last place written (0.0214 mm by default) cannot be carved at all:
/// each outline is carved as chords up to the tolerance off it, and a
/// V-bit's tip path keeps `quantum / √2` from each wall. But that
/// distance is not enough. Near touches up to 0.044 mm wide still held
/// the plug up to 1.6 mm proud, where the carve does not reach into the
/// narrow wedge either side of the gap (the stress sweep's line art seed
/// `0x32`, 0.0436 mm; a square's corner beside a circle, 0.022 to
/// 0.035 mm), and merged at 0.0214 mm, the wedge the closing leaves past
/// the fill was still too narrow at some gaps (the corner, 0.016 mm). At
/// 0.05 mm every one of them, the issue's two squares and the circle
/// beside the square seat at every gap tried.
pub const INLAY_MERGE_MM: f64 = 0.05;

#[cfg(test)]
mod tests;
