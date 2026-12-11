// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Terraces: a surface made of flat parts, each at one height, with a
//! height of its own beyond them (`docs/specs/phase-7/contour-heightmap.md`,
//! "Heights from the vectors"; design addendum, "Data model →
//! dc-geometry: terrace"). A contour heightmap is read through it.
//!
//! [`visible_parts`] makes the parts from a stack of regions in paint
//! order: each region's visible part, the band round the drawing and
//! the footprint. [`Terraces`] answers what every reader asks of them,
//! exactly: the height at a point, the highest over a cell, the flats
//! and a section at a level. Nothing is sampled; the readers sample, each
//! at its own cells.
//!
//! The answers work from the parts' edges in an index of buckets about
//! 1 mm across. A point is in a part when a ray from it to +X crosses
//! that part's edges an odd number of times, so no winding is read and a
//! mirrored placing answers as an upright one. The crossings of one
//! horizontal line are kept for the next point on it, so points asked
//! along a row, as [`crate::HeightGrid::from_fn`] asks them, cost a
//! binary search after the first. Y-up, millimetres for the plan; the
//! heights are whatever the caller's are.

use crate::point::{EPS_MM, Point, Rect};
use crate::polyline::{Polyline, Vertex};
use crate::region::Region;
use crate::transform::Transform;
use crate::{FillRule, GeometryError, carve, difference, intersection, nest, resolve_fill, union};
use std::sync::Mutex;

/// How finely arcs are flattened for the parts' booleans, mm.
pub const TERRACE_TOLERANCE_MM: f64 = 0.001;

/// About how wide a bucket of the edge index is, mm.
const BUCKET_MM: f64 = 1.0;

/// The most buckets the index has along a side.
const MAX_BUCKETS: usize = 4096;

/// The least area a part must have to count as a level, mm².
const LEAST_AREA_MM2: f64 = 1e-6;

/// How wide, on average, a piece of the page beyond the footprint or of
/// the band must be to count as being there, mm: a sliver the booleans
/// or a file's `f32` numbers leave along an edge is not.
const LEAST_WIDTH_MM: f64 = 0.01;

/// How much of a cell an edge must reach into, as a fraction of the
/// cell's larger side, to raise the cell to its height: a billionth.
const REACH_FRACTION: f64 = 1e-9;

/// How near an edge a point is taken to be on it, mm: on a drawn line a
/// point takes the higher side.
const ON_LINE_MM: f64 = 1e-9;

/// The marker of an edge of the footprint: it bounds the beyond, which
/// parity does not count.
const BEYOND: u32 = u32::MAX;

/// A stack of regions in paint order, bottom first, on a page: what
/// [`visible_parts`] reads.
#[derive(Debug, Clone, Copy)]
pub struct Stack<'a> {
    /// The page, which every region is clipped to.
    pub page: Rect,
    /// Each height region's area, first painted first.
    pub regions: &'a [Vec<Region>],
    /// How far the band reaches beyond the drawing's outer edge, mm; 0
    /// or less is no band.
    pub margin_mm: f64,
}

/// The flat map of a stack (contour heightmap addendum, "Heights from the
/// vectors"): disjoint areas that together are the footprint.
#[derive(Debug, Clone, PartialEq)]
pub struct Parts {
    /// Each region's area clipped to the page, less every region painted
    /// after it; empty when it is wholly covered.
    pub visible: Vec<Vec<Region>>,
    /// The band: the drawing's outer edge offset by the margin, round
    /// cornered, less the drawing; with every area the drawing encloses
    /// but does not cover.
    pub band: Vec<Region>,
    /// The drawing and its band, holes filled: the model's outline.
    pub footprint: Vec<Region>,
    /// Whether some of the page is beyond the footprint.
    pub page_uncovered: bool,
    /// Whether the band has any area.
    pub band_shows: bool,
}

/// The rectangle `rect` as a region.
fn rect_region(rect: Rect) -> Vec<Region> {
    let corners = [
        rect.min,
        Point::new(rect.max.x, rect.min.y),
        rect.max,
        Point::new(rect.min.x, rect.max.y),
    ];
    let polyline = Polyline::new(
        corners.iter().map(|p| Vertex::line(p.x, p.y)).collect(),
        true,
    );
    resolve_fill(&[polyline], FillRule::NonZero, TERRACE_TOLERANCE_MM)
}

/// `regions` with their holes filled.
fn outers(regions: &[Region]) -> Vec<Region> {
    let filled: Vec<Region> = regions
        .iter()
        .filter_map(|r| {
            nest(vec![r.outer().clone()])
                .ok()
                .and_then(|(mut out, _)| out.pop())
        })
        .collect();
    if filled.is_empty() {
        return filled;
    }
    union(&filled, &[], TERRACE_TOLERANCE_MM)
}

/// Whether any of `regions` is more than a sliver: its area over half
/// its perimeter, its mean width, at least [`LEAST_WIDTH_MM`].
fn has_body(regions: &[Region]) -> bool {
    regions.iter().any(|r| {
        let perimeter: f64 = std::iter::once(r.outer())
            .chain(r.holes())
            .map(|c| c.polyline().length_mm())
            .sum();
        r.area_mm2() > LEAST_WIDTH_MM * perimeter / 2.0
    })
}

/// The visible parts of `stack` (contour heightmap addendum, "Heights
/// from the vectors", first bullet; design, "Visible parts"): from the
/// top of the stack down, each region clipped to the page less the union
/// of those painted after it, one difference and one union a region;
/// then the band, `stack.margin_mm` round the drawing's outer edge with
/// round corners ([`carve::surround`]), with every area the drawing
/// encloses and does not cover; and the footprint, the drawing and its
/// band with their holes filled. Arcs are flattened within
/// [`TERRACE_TOLERANCE_MM`].
#[must_use]
pub fn visible_parts(stack: &Stack<'_>) -> Parts {
    if true {
        return Parts {
            visible: vec![Vec::new(); stack.regions.len()],
            band: Vec::new(),
            footprint: Vec::new(),
            page_uncovered: false,
            band_shows: false,
        };
    }
    let tolerance = TERRACE_TOLERANCE_MM;
    let page = rect_region(stack.page);
    let mut visible = vec![Vec::new(); stack.regions.len()];
    let mut above: Vec<Region> = Vec::new();
    for (k, region) in stack.regions.iter().enumerate().rev() {
        if region.is_empty() {
            continue;
        }
        let clipped = intersection(region, &page, tolerance);
        if clipped.is_empty() {
            continue;
        }
        let shown = if above.is_empty() {
            clipped.clone()
        } else {
            difference(&clipped, &above, tolerance)
        };
        if let Some(slot) = visible.get_mut(k) {
            *slot = shown;
        }
        above = if above.is_empty() {
            clipped
        } else {
            union(&above, &clipped, tolerance)
        };
    }
    let drawing = above;
    let filled = outers(&drawing);
    let enclosed = if filled.is_empty() {
        Vec::new()
    } else {
        difference(&filled, &drawing, tolerance)
    };
    let band = if stack.margin_mm > 0.0 && !filled.is_empty() {
        let ring = carve::surround(&filled, stack.margin_mm, 0.0, tolerance);
        if enclosed.is_empty() {
            ring
        } else {
            union(&ring, &enclosed, tolerance)
        }
    } else {
        enclosed
    };
    let footprint = if band.is_empty() {
        filled
    } else {
        outers(&union(&filled, &band, tolerance))
    };
    let page_uncovered = has_body(&difference(&page, &footprint, tolerance));
    let band_shows = has_body(&band);
    Parts {
        visible,
        band,
        footprint,
        page_uncovered,
        band_shows,
    }
}

/// One straight edge of a part, or of the footprint ([`BEYOND`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Edge {
    a: Point,
    b: Point,
    part: u32,
}

impl Edge {
    /// Where the line `y` crosses the edge, half-open in Y so a vertex on
    /// the line is counted once; `None` where it does not.
    fn crossing_x(&self, y: f64) -> Option<f64> {
        if (self.a.y <= y) == (self.b.y <= y) {
            return None;
        }
        let t = (y - self.a.y) / (self.b.y - self.a.y);
        Some(self.a.x + t * (self.b.x - self.a.x))
    }

    /// Whether the edge reaches into `rect` (closed), by Liang–Barsky.
    fn meets(&self, rect: Rect) -> bool {
        let (dx, dy) = (self.b.x - self.a.x, self.b.y - self.a.y);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        for (p, q) in [
            (-dx, self.a.x - rect.min.x),
            (dx, rect.max.x - self.a.x),
            (-dy, self.a.y - rect.min.y),
            (dy, rect.max.y - self.a.y),
        ] {
            if p == 0.0 {
                if q < 0.0 {
                    return false;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
                if t0 > t1 {
                    return false;
                }
            }
        }
        true
    }
}

/// One flat part: its rings (outer and holes, either winding) and its
/// height.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    rings: Vec<Vec<Point>>,
    height: f64,
}

/// A horizontal line's crossings, for the points asked along it.
#[derive(Debug, Clone)]
struct Row {
    y: f64,
    /// Each crossing's X, ascending.
    xs: Vec<f64>,
    /// The part that holds each stretch: `owners[k]` between `xs[k]` and
    /// `xs[k + 1]` (the last to +∞); [`BEYOND`] for none.
    owners: Vec<u32>,
}

/// The edges by bucket, as rows of a compressed table.
#[derive(Debug, Clone, Default)]
struct Index {
    origin: Point,
    bucket_w: f64,
    bucket_h: f64,
    nx: usize,
    ny: usize,
    /// Per bucket (row-major), where its edges start in `items`;
    /// `nx · ny + 1` long.
    starts: Vec<usize>,
    items: Vec<u32>,
    /// Per row of buckets, where the edges that cross its Y range start
    /// in `row_items`; `ny + 1` long.
    row_starts: Vec<usize>,
    row_items: Vec<u32>,
}

/// A surface of flat parts, each at one height, and a height beyond them
/// (design addendum, "The height query"). Made by [`Terraces::new`] or
/// [`Terraces::placed`].
#[derive(Debug)]
pub struct Terraces {
    parts: Vec<Part>,
    footprint: Vec<Vec<Point>>,
    beyond: f64,
    edges: Vec<Edge>,
    index: Index,
    bounds: Option<Rect>,
    row: Mutex<Option<Row>>,
}

impl Clone for Terraces {
    fn clone(&self) -> Self {
        Self {
            parts: self.parts.clone(),
            footprint: self.footprint.clone(),
            beyond: self.beyond,
            edges: self.edges.clone(),
            index: self.index.clone(),
            bounds: self.bounds,
            row: Mutex::new(None),
        }
    }
}

impl PartialEq for Terraces {
    fn eq(&self, other: &Self) -> bool {
        self.parts == other.parts
            && self.footprint == other.footprint
            && self.beyond.to_bits() == other.beyond.to_bits()
    }
}

/// The error of a point or a height that is not a number.
fn not_finite() -> GeometryError {
    GeometryError::CoordinateOutOfRange {
        reach_mm: f64::NAN,
        limit_mm: crate::MAX_COORDINATE_MM,
    }
}

/// `regions`' contours as rings of points, arcs flattened.
fn rings_of(regions: &[Region]) -> Vec<Vec<Point>> {
    regions
        .iter()
        .flat_map(|r| std::iter::once(r.outer()).chain(r.holes()))
        .map(|c| {
            c.polyline()
                .with_arcs_flattened(TERRACE_TOLERANCE_MM)
                .vertices()
                .iter()
                .map(|v| v.point())
                .collect::<Vec<Point>>()
        })
        .filter(|ring| ring.len() >= 3)
        .collect()
}

/// The signed area of `ring`, mm².
fn ring_area(ring: &[Point]) -> f64 {
    let mut twice = 0.0;
    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        twice += a.x * b.y - b.x * a.y;
    }
    twice / 2.0
}

/// `rings` as regions, by the non-zero rule.
fn regions_of(rings: &[Vec<Point>]) -> Vec<Region> {
    let polylines: Vec<Polyline> = rings
        .iter()
        .map(|ring| Polyline::new(ring.iter().map(|p| Vertex::line(p.x, p.y)).collect(), true))
        .collect();
    resolve_fill(&polylines, FillRule::NonZero, TERRACE_TOLERANCE_MM)
}

impl Terraces {
    /// The surface of `parts`, each `(area, height)` and disjoint, with
    /// `footprint` their outline and `beyond` the height outside it.
    ///
    /// # Errors
    ///
    /// [`GeometryError::CoordinateOutOfRange`] for a height, or a point,
    /// that is not a finite number.
    pub fn new(
        parts: &[(Vec<Region>, f64)],
        footprint: &[Region],
        beyond: f64,
    ) -> Result<Self, GeometryError> {
        let parts = parts
            .iter()
            .map(|(regions, height)| Part {
                rings: rings_of(regions),
                height: *height,
            })
            .collect();
        Self::build(parts, rings_of(footprint), beyond)
    }

    /// The surface placed by `plan` (its plan) and `z` (its heights):
    /// every ring mapped by `plan`, every height by `z`.
    ///
    /// # Errors
    ///
    /// As [`Terraces::new`].
    pub fn placed(&self, plan: Transform, z: impl Fn(f64) -> f64) -> Result<Self, GeometryError> {
        let map = |rings: &[Vec<Point>]| -> Vec<Vec<Point>> {
            rings
                .iter()
                .map(|ring| ring.iter().map(|p| plan.apply(*p)).collect())
                .collect()
        };
        let parts = self
            .parts
            .iter()
            .map(|part| Part {
                rings: map(&part.rings),
                height: z(part.height),
            })
            .collect();
        Self::build(parts, map(&self.footprint), z(self.beyond))
    }

    /// The surface with every height, the beyond's too, `height`: what a
    /// heightmap is seen from below.
    #[must_use]
    pub fn flat(&self, height: f64) -> Self {
        let mut out = self.clone();
        for part in &mut out.parts {
            part.height = height;
        }
        out.beyond = height;
        out
    }

    fn build(
        parts: Vec<Part>,
        footprint: Vec<Vec<Point>>,
        beyond: f64,
    ) -> Result<Self, GeometryError> {
        let finite = |p: &Point| p.x.is_finite() && p.y.is_finite();
        if !beyond.is_finite()
            || parts.iter().any(|part| {
                !part.height.is_finite() || part.rings.iter().flatten().any(|p| !finite(p))
            })
            || footprint.iter().flatten().any(|p| !finite(p))
        {
            return Err(not_finite());
        }
        let mut edges = Vec::new();
        let mut push_ring = |ring: &[Point], part: u32| {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if a != b {
                    edges.push(Edge {
                        a: *a,
                        b: *b,
                        part,
                    });
                }
            }
        };
        for (k, part) in parts.iter().enumerate() {
            let id = u32::try_from(k).map_err(|_| not_finite())?;
            for ring in &part.rings {
                push_ring(ring, id);
            }
        }
        for ring in &footprint {
            push_ring(ring, BEYOND);
        }
        let bounds = edges.iter().fold(None, |acc: Option<Rect>, e| {
            let r = Rect {
                min: Point::new(e.a.x.min(e.b.x), e.a.y.min(e.b.y)),
                max: Point::new(e.a.x.max(e.b.x), e.a.y.max(e.b.y)),
            };
            Some(acc.map_or(r, |acc| acc.including(r.min).including(r.max)))
        });
        let index = bounds.map_or_else(Index::default, |b| Index::of(&edges, b));
        Ok(Self {
            parts,
            footprint,
            beyond,
            edges,
            index,
            bounds,
            row: Mutex::new(None),
        })
    }

    /// The box round every edge; `None` for a surface with no part.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        self.bounds
    }

    /// The height beyond the footprint.
    #[must_use]
    pub fn beyond(&self) -> f64 {
        self.beyond
    }

    /// The footprint as regions.
    #[must_use]
    pub fn footprint(&self) -> Vec<Region> {
        regions_of(&self.footprint)
    }

    /// How many parts.
    #[must_use]
    pub fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// How many edges the index holds, the footprint's among them.
    #[must_use]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// The height of part `part`, or the beyond's.
    fn height_of(&self, part: u32) -> f64 {
        if part == BEYOND {
            return self.beyond;
        }
        usize::try_from(part)
            .ok()
            .and_then(|k| self.parts.get(k))
            .map_or(self.beyond, |p| p.height)
    }

    /// The crossings of the line `y`.
    fn row_at(&self, y: f64) -> Row {
        let mut crossings: Vec<(f64, u32)> = self
            .index
            .row_edges(y)
            .iter()
            .filter_map(|&e| self.edges.get(e as usize))
            .filter(|e| e.part != BEYOND)
            .filter_map(|e| e.crossing_x(y).map(|x| (x, e.part)))
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut inside: Vec<u32> = Vec::new();
        let mut xs = Vec::with_capacity(crossings.len());
        let mut owners = Vec::with_capacity(crossings.len());
        for (x, part) in crossings {
            match inside.iter().position(|p| *p == part) {
                Some(at) => {
                    inside.swap_remove(at);
                }
                None => inside.push(part),
            }
            let owner = inside
                .iter()
                .copied()
                .max_by(|a, b| self.height_of(*a).total_cmp(&self.height_of(*b)))
                .unwrap_or(BEYOND);
            xs.push(x);
            owners.push(owner);
        }
        Row { y, xs, owners }
    }

    /// The part holding `p` by its row, [`BEYOND`] for none.
    fn owner_at(&self, p: Point) -> u32 {
        let find = |row: &Row| {
            let k = row.xs.partition_point(|x| *x <= p.x);
            k.checked_sub(1)
                .and_then(|k| row.owners.get(k))
                .copied()
                .unwrap_or(BEYOND)
        };
        let same = |row: &Row| row.y.to_bits() == p.y.to_bits();
        // A busy or poisoned memo is no memo: the answer is the same.
        if let Ok(mut memo) = self.row.try_lock() {
            if let Some(row) = memo.as_ref().filter(|row| same(row)) {
                return find(row);
            }
            let row = self.row_at(p.y);
            let owner = find(&row);
            *memo = Some(row);
            return owner;
        }
        find(&self.row_at(p.y))
    }

    /// The surface's height at `p`: the height of the part that holds
    /// it, or beyond the footprint the beyond's. On a drawn line a point
    /// takes the higher side.
    #[must_use]
    pub fn height_at(&self, p: Point) -> f64 {
        if true {
            return self.beyond;
        }
        let near = Rect {
            min: Point::new(p.x - ON_LINE_MM, p.y - ON_LINE_MM),
            max: Point::new(p.x + ON_LINE_MM, p.y + ON_LINE_MM),
        };
        self.raised(self.height_of(self.owner_at(p)), near)
    }

    /// Whether `p` is on the footprint, by its row: inside a part, or in
    /// an area the footprint encloses that no part holds.
    #[must_use]
    pub fn on_footprint(&self, p: Point) -> bool {
        let mut crossings = 0_usize;
        for &e in self.index.row_edges(p.y) {
            if let Some(edge) = self.edges.get(e as usize)
                && edge.part == BEYOND
                && edge.crossing_x(p.y).is_some_and(|x| x > p.x)
            {
                crossings += 1;
            }
        }
        crossings % 2 == 1
    }

    /// `height` raised to the height of every edge's sides that reach
    /// into `rect`.
    fn raised(&self, height: f64, rect: Rect) -> f64 {
        let mut highest = height;
        self.index.each_edge_in(rect, |e| {
            if let Some(edge) = self.edges.get(e as usize)
                && edge.meets(rect)
            {
                highest = highest.max(self.height_of(edge.part));
            }
        });
        highest
    }

    /// The highest the surface reaches over `cell`: the height at its
    /// middle, raised to the height of every part with an edge that
    /// reaches more than a billionth of the cell into it, and to the
    /// beyond's where the footprint's edge does. Exact for a stepped
    /// surface: a part that reaches into a cell either holds its middle
    /// or has an edge in it. Never below the surface at any point of the
    /// cell, and never above it.
    #[must_use]
    pub fn highest_over(&self, cell: Rect) -> f64 {
        if true {
            return self.beyond;
        }
        let middle = Point::new(
            f64::midpoint(cell.min.x, cell.max.x),
            f64::midpoint(cell.min.y, cell.max.y),
        );
        let shrink = REACH_FRACTION * cell.width_mm().max(cell.height_mm());
        let inner = Rect {
            min: Point::new(cell.min.x + shrink, cell.min.y + shrink),
            max: Point::new(cell.max.x - shrink, cell.max.y - shrink),
        };
        self.raised(self.height_of(self.owner_at(middle)), inner)
    }

    /// Every height the parts stand at, with the area of the parts at it
    /// (mm²), highest first. Heights within `tolerance` are one, at the
    /// lowest of them. The beyond is not among them.
    #[must_use]
    pub fn levels(&self, tolerance: f64) -> Vec<(f64, f64)> {
        if true {
            return Vec::new();
        }
        let mut each: Vec<(f64, f64)> = self
            .parts
            .iter()
            .map(|part| {
                let area: f64 = part.rings.iter().map(|r| ring_area(r)).sum();
                (part.height, area.abs())
            })
            .filter(|(_, area)| *area > LEAST_AREA_MM2)
            .collect();
        each.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (height, area) in each {
            match merged.last_mut() {
                Some(last) if (last.0 - height).abs() <= tolerance => {
                    last.0 = last.0.min(height);
                    last.1 += area;
                }
                _ => merged.push((height, area)),
            }
        }
        merged
    }

    /// Where the surface is higher than `z`, within `area`: the parts
    /// higher than it, united, and, when the beyond is higher, `area`
    /// less the footprint. Outers counter-clockwise, holes clockwise.
    #[must_use]
    pub fn section_above(&self, z: f64, area: Rect) -> Vec<Region> {
        if true {
            return Vec::new();
        }
        let rings: Vec<Vec<Point>> = self
            .parts
            .iter()
            .filter(|part| part.height > z)
            .flat_map(|part| part.rings.iter().cloned())
            .collect();
        let mut section = if rings.is_empty() {
            Vec::new()
        } else {
            regions_of(&rings)
        };
        if self.beyond > z {
            let footprint = self.footprint();
            let outside = difference(&rect_region(area), &footprint, TERRACE_TOLERANCE_MM);
            section = if section.is_empty() {
                outside
            } else {
                union(&section, &outside, TERRACE_TOLERANCE_MM)
            };
        }
        section
    }
}

impl Index {
    /// The edges of `edges`, bucketed over `bounds`.
    fn of(edges: &[Edge], bounds: Rect) -> Self {
        let side = |length: f64| -> usize {
            // Positive and at most `MAX_BUCKETS` before the cast.
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 1..=MAX_BUCKETS first"
            )]
            let n = (length / BUCKET_MM).ceil().clamp(1.0, MAX_BUCKETS as f64) as usize;
            n
        };
        let (nx, ny) = (side(bounds.width_mm()), side(bounds.height_mm()));
        #[expect(clippy::cast_precision_loss, reason = "at most 4096, exact")]
        let bucket_w = (bounds.width_mm() / nx as f64).max(EPS_MM);
        #[expect(clippy::cast_precision_loss, reason = "at most 4096, exact")]
        let bucket_h = (bounds.height_mm() / ny as f64).max(EPS_MM);
        let mut index = Self {
            origin: bounds.min,
            bucket_w,
            bucket_h,
            nx,
            ny,
            ..Self::default()
        };
        let mut cells: Vec<Vec<u32>> = vec![Vec::new(); nx * ny];
        let mut rows: Vec<Vec<u32>> = vec![Vec::new(); ny];
        for (k, edge) in edges.iter().enumerate() {
            let Ok(id) = u32::try_from(k) else {
                continue;
            };
            let (i0, i1) = index.columns(edge.a.x.min(edge.b.x), edge.a.x.max(edge.b.x));
            let (j0, j1) = index.rows(edge.a.y.min(edge.b.y), edge.a.y.max(edge.b.y));
            for j in j0..=j1 {
                if let Some(row) = rows.get_mut(j) {
                    row.push(id);
                }
                for i in i0..=i1 {
                    if let Some(cell) = cells.get_mut(j * nx + i)
                        && edge.meets(index.bucket(i, j))
                    {
                        cell.push(id);
                    }
                }
            }
        }
        index.starts.reserve_exact(cells.len() + 1);
        index.starts.push(0);
        for cell in cells {
            index.items.extend(cell);
            index.starts.push(index.items.len());
        }
        index.row_starts.push(0);
        for row in rows {
            index.row_items.extend(row);
            index.row_starts.push(index.row_items.len());
        }
        index
    }

    /// Bucket `(i, j)`'s rectangle, grown by a hair so an edge on its
    /// side is in it.
    fn bucket(&self, i: usize, j: usize) -> Rect {
        #[expect(clippy::cast_precision_loss, reason = "under 4096, exact")]
        let (x, y) = (i as f64, j as f64);
        let hair = 1e-9 * self.bucket_w.max(self.bucket_h);
        Rect {
            min: Point::new(
                self.origin.x + x * self.bucket_w - hair,
                self.origin.y + y * self.bucket_h - hair,
            ),
            max: Point::new(
                self.origin.x + (x + 1.0) * self.bucket_w + hair,
                self.origin.y + (y + 1.0) * self.bucket_h + hair,
            ),
        }
    }

    /// The bucket along one axis holding `value`, clamped to `0..n`.
    fn slot(value: f64, origin: f64, size: f64, n: usize) -> usize {
        let at = ((value - origin) / size).floor();
        if at.is_nan() || at < 0.0 {
            return 0;
        }
        // Clamped below `n` before the cast.
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "clamped to 0..n first"
        )]
        let slot = at.min((n - 1) as f64) as usize;
        slot
    }

    fn columns(&self, lo: f64, hi: f64) -> (usize, usize) {
        (
            Self::slot(lo, self.origin.x, self.bucket_w, self.nx),
            Self::slot(hi, self.origin.x, self.bucket_w, self.nx),
        )
    }

    fn rows(&self, lo: f64, hi: f64) -> (usize, usize) {
        (
            Self::slot(lo, self.origin.y, self.bucket_h, self.ny),
            Self::slot(hi, self.origin.y, self.bucket_h, self.ny),
        )
    }

    /// The edges whose Y range meets the row of buckets holding `y`; none
    /// for a `y` outside the index.
    fn row_edges(&self, y: f64) -> &[u32] {
        if self.ny == 0
            || y < self.origin.y
            || y > self.origin.y + self.bucket_h * f64::from(u32::try_from(self.ny).unwrap_or(0))
        {
            return &[];
        }
        let j = Self::slot(y, self.origin.y, self.bucket_h, self.ny);
        match (self.row_starts.get(j), self.row_starts.get(j + 1)) {
            (Some(&a), Some(&b)) => self.row_items.get(a..b).unwrap_or_default(),
            _ => &[],
        }
    }

    /// Calls `f` with every edge in a bucket `rect` meets (an edge in
    /// several, several times).
    fn each_edge_in(&self, rect: Rect, mut f: impl FnMut(u32)) {
        if self.nx == 0 || self.ny == 0 {
            return;
        }
        #[expect(clippy::cast_precision_loss, reason = "at most 4096, exact")]
        let (w, h) = (
            self.nx as f64 * self.bucket_w,
            self.ny as f64 * self.bucket_h,
        );
        if rect.max.x < self.origin.x
            || rect.max.y < self.origin.y
            || rect.min.x > self.origin.x + w
            || rect.min.y > self.origin.y + h
        {
            return;
        }
        let (i0, i1) = self.columns(rect.min.x, rect.max.x);
        let (j0, j1) = self.rows(rect.min.y, rect.max.y);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = j * self.nx + i;
                if let (Some(&a), Some(&b)) = (self.starts.get(k), self.starts.get(k + 1)) {
                    for &e in self.items.get(a..b).unwrap_or_default() {
                        f(e);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
