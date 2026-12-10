// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The generated layered pond (contour heightmap addendum, "Test part";
//! design addendum, "The generated pond", slice 37): a drawing
//! DreamCarve writes itself, so that every height a test reads has a
//! closed-form answer and no outside drawing is in the repository.
//!
//! On a 200 × 140 mm page, five nested closed curves about (100, 70),
//! each `r(θ) = Rₖ (1 + 0.15 cos 3θ)` with `Rₖ` from 65 to 15 mm, the
//! page rectangle, and a circular island 4 mm in radius inside the
//! second band that stands at the first band's level. Written as SVG in
//! the two habits of the functional spec: **stacked sheets** (the page
//! rectangle, then each sheet the page with the next curve cut out,
//! deepest first, read with Invert off) and **nested shapes** (the page,
//! then each curve, largest first, read with Invert on); in one file
//! and one file a region; with the page in millimetres or in inches.
//! Every file opens with a plain DOCTYPE and fills by CSS class from a
//! `<style>` CDATA block, as the layered maps it stands for do, and its
//! paths sit in a group with a transform.
//!
//! [`large_map`] is the map of "What it costs" (300 regions, 3,000
//! loops, 300,000 edges on an A3 page), for the benchmark.
//!
//! Y-up (ADR-0001): every point here is in DreamCarve's frame, the
//! page's bottom-left corner the origin, and is written to the SVG as
//! `y_svg = 140 − y`, which the reader flips back. Pure: strings out, no
//! I/O; `tests/contour_pond.rs` writes the committed files.

use dc_geometry::Point;
use std::f64::consts::TAU;
use std::fmt::Write as _;

/// The page, mm: width and height.
pub const PAGE_MM: (f64, f64) = (200.0, 140.0);

/// The curves' common centre, mm, Y-up.
pub const CENTRE_MM: Point = Point { x: 100.0, y: 70.0 };

/// Each curve's `Rₖ`, mm, outermost first: curve `k` bounds band
/// `k + 1`.
pub const RADII_MM: [f64; 5] = [65.0, 52.5, 40.0, 27.5, 15.0];

/// How far each curve swings from its circle, as a fraction of `Rₖ`.
const WOBBLE: f64 = 0.15;

/// How many lobes each curve has.
const LOBES: f64 = 3.0;

/// The island's centre, mm: on the line θ = 90° from the centre, half
/// way between curves 2 and 3 there (52.5 and 40 mm).
pub const ISLAND_CENTRE_MM: Point = Point {
    x: 100.0,
    y: 116.25,
};

/// The island's radius, mm.
pub const ISLAND_RADIUS_MM: f64 = 4.0;

/// How many cubic Béziers each curve is written as.
pub const SEGMENTS: usize = 96;

/// The band the island stands at.
const ISLAND_BAND: usize = 1;

/// The group's transform, user units: the paths are written this much
/// up and to the left, so a reader must apply it.
const SHIFT: (f64, f64) = (10.0, 5.0);

/// Each band's fill, band 0 (the land) first.
const COLOURS: [&str; 6] = [
    "#e8dcc0", "#b8d8e8", "#8cc0dc", "#5fa4cc", "#3a86b8", "#1f5f8f",
];

/// How the layers are drawn (functional spec, "Where this comes from").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Habit {
    /// Each layer the page with the next band's curve cut out
    /// (`evenodd`), painted deepest first: read with Invert off.
    Stacked,
    /// Each layer a closed shape inside the last, painted largest first:
    /// read with Invert on.
    Nested,
}

/// What the root's `width` and `height` are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageUnits {
    /// `200mm` by `140mm`.
    Mm,
    /// The same page in inches, `7.874015748in` by `5.511811024in`.
    Inch,
}

/// One of the pond's drawings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pond {
    /// How its layers are drawn.
    pub habit: Habit,
    /// What its page is measured in.
    pub units: PageUnits,
}

impl Pond {
    /// The file the whole drawing is committed as:
    /// `pond-stacked-mm.svg` and so on.
    #[must_use]
    pub fn file_name(&self) -> String {
        format!("{}-{}.svg", self.stem(), self.units_tag())
    }

    /// `pond-stacked` or `pond-nested`.
    fn stem(&self) -> &'static str {
        match self.habit {
            Habit::Stacked => "pond-stacked",
            Habit::Nested => "pond-nested",
        }
    }

    /// `mm` or `inch`.
    fn units_tag(&self) -> &'static str {
        match self.units {
            PageUnits::Mm => "mm",
            PageUnits::Inch => "inch",
        }
    }
}

/// [`large_map`]'s drawing and what it holds.
#[derive(Debug, Clone)]
pub struct LargeMap {
    /// The SVG.
    pub svg: String,
    /// How many paths, each one height region.
    pub regions: usize,
    /// How many closed loops.
    pub loops: usize,
    /// How many straight edges.
    pub edges: usize,
}

/// Curve `k`'s distance from the centre at angle `theta` (radians,
/// counter-clockwise from +X, Y-up), mm; 0 for a `k` past the last.
#[must_use]
pub fn curve_radius_mm(k: usize, theta: f64) -> f64 {
    RADII_MM
        .get(k)
        .map_or(0.0, |r| r * (1.0 + WOBBLE * (LOBES * theta).cos()))
}

/// `d r / d θ` of curve `k`, mm per radian.
fn curve_radius_slope(k: usize, theta: f64) -> f64 {
    RADII_MM
        .get(k)
        .map_or(0.0, |r| -r * WOBBLE * LOBES * (LOBES * theta).sin())
}

/// Curve `k`'s point at `theta`, mm, Y-up.
fn curve_point(k: usize, theta: f64) -> Point {
    let r = curve_radius_mm(k, theta);
    Point::new(CENTRE_MM.x + r * theta.cos(), CENTRE_MM.y + r * theta.sin())
}

/// Curve `k` as [`SEGMENTS`] cubic Béziers, counter-clockwise from
/// θ = 0, each the Hermite cubic of the formula between its ends with
/// the formula's exact tangents: within 4 × 10⁻⁵ mm of the curve.
#[must_use]
pub fn curve_beziers(k: usize) -> Vec<[Point; 4]> {
    // `SEGMENTS` is 96: exact as an `f64`.
    #[expect(clippy::cast_precision_loss, reason = "96 is exact in an f64")]
    let step = TAU / SEGMENTS as f64;
    let tangent = |theta: f64| {
        let (r, dr) = (curve_radius_mm(k, theta), curve_radius_slope(k, theta));
        let (s, c) = theta.sin_cos();
        Point::new(dr * c - r * s, dr * s + r * c)
    };
    (0..SEGMENTS)
        .map(|j| {
            #[expect(clippy::cast_precision_loss, reason = "under 96, exact")]
            let a = step * j as f64;
            let b = a + step;
            let (p0, p3) = (curve_point(k, a), curve_point(k, b));
            let (t0, t1) = (tangent(a), tangent(b));
            let third = step / 3.0;
            [
                p0,
                Point::new(p0.x + third * t0.x, p0.y + third * t0.y),
                Point::new(p3.x - third * t1.x, p3.y - third * t1.y),
                p3,
            ]
        })
        .collect()
}

/// The band at `p` (mm, Y-up), by the closed form: how many curves hold
/// it (0 outside the first, 5 inside the last), except inside the
/// island, which stands at band 1. Exact away from the drawn lines.
#[must_use]
pub fn band_at(p: Point) -> usize {
    if (p.x - ISLAND_CENTRE_MM.x).hypot(p.y - ISLAND_CENTRE_MM.y) < ISLAND_RADIUS_MM {
        return ISLAND_BAND;
    }
    let (dx, dy) = (p.x - CENTRE_MM.x, p.y - CENTRE_MM.y);
    let (r, theta) = (dx.hypot(dy), dy.atan2(dx));
    (0..RADII_MM.len())
        .take_while(|&k| r < curve_radius_mm(k, theta))
        .count()
}

/// A number as the files write it: four decimals (0.1 µm), trailing
/// zeros dropped, and never `-0`.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" | "" => "0".to_owned(),
        _ => text.to_owned(),
    }
}

/// `p` (mm, Y-up) in the group's user units: flipped to the SVG's Y-down
/// and less the group's shift.
fn user(p: Point) -> String {
    format!(
        "{} {}",
        number(p.x - SHIFT.0),
        number(PAGE_MM.1 - p.y - SHIFT.1)
    )
}

/// The page rectangle as a closed subpath.
fn page_subpath() -> String {
    let corners = [
        Point::new(0.0, 0.0),
        Point::new(PAGE_MM.0, 0.0),
        Point::new(PAGE_MM.0, PAGE_MM.1),
        Point::new(0.0, PAGE_MM.1),
    ];
    let mut d = format!("M{}", user(corners[0]));
    for corner in &corners[1..] {
        let _ = write!(d, " L{}", user(*corner));
    }
    d.push_str(" Z");
    d
}

/// Curve `k` as a closed subpath of Béziers.
fn curve_subpath(k: usize) -> String {
    let segments = curve_beziers(k);
    let mut d = String::new();
    if let Some(first) = segments.first() {
        let _ = write!(d, "M{}", user(first[0]));
    }
    for [_, a, b, end] in &segments {
        let _ = write!(d, " C{} {} {}", user(*a), user(*b), user(*end));
    }
    d.push_str(" Z");
    d
}

/// The island as a closed subpath of two half-circle arcs.
fn island_subpath() -> String {
    let r = ISLAND_RADIUS_MM;
    let east = Point::new(ISLAND_CENTRE_MM.x + r, ISLAND_CENTRE_MM.y);
    let west = Point::new(ISLAND_CENTRE_MM.x - r, ISLAND_CENTRE_MM.y);
    let radius = number(r);
    format!(
        "M{} A{radius} {radius} 0 1 0 {} A{radius} {radius} 0 1 0 {} Z",
        user(east),
        user(west),
        user(east)
    )
}

/// One painted region of a drawing: its band, its fill rule and its
/// path data.
struct Layer {
    band: usize,
    d: String,
}

/// The pond's regions in paint order.
fn layers(habit: Habit) -> Vec<Layer> {
    let with_island = |d: String| format!("{d} {}", island_subpath());
    match habit {
        // The page (the deepest band, inside curve 5), then the page less
        // curve 5, 4, 3, 2 (the island filled again) and 1.
        Habit::Stacked => {
            let mut out = vec![Layer {
                band: RADII_MM.len(),
                d: page_subpath(),
            }];
            for k in (0..RADII_MM.len()).rev() {
                let d = format!("{} {}", page_subpath(), curve_subpath(k));
                out.push(Layer {
                    band: k,
                    d: if k == 1 { with_island(d) } else { d },
                });
            }
            out
        }
        // The page (the land), then each curve, curve 2 with the island
        // as a hole.
        Habit::Nested => {
            let mut out = vec![Layer {
                band: 0,
                d: page_subpath(),
            }];
            for k in 0..RADII_MM.len() {
                let d = curve_subpath(k);
                out.push(Layer {
                    band: k + 1,
                    d: if k == 1 { with_island(d) } else { d },
                });
            }
            out
        }
    }
}

/// The fill rule of band `band`'s class.
fn fill_rule(habit: Habit, band: usize) -> &'static str {
    match habit {
        Habit::Stacked => "evenodd",
        // Curve 2 with its island is the one path read by even–odd.
        Habit::Nested if band == 2 => "evenodd",
        Habit::Nested => "nonzero",
    }
}

/// A whole file holding `layers` of `pond`.
fn document(pond: &Pond, layers: &[Layer]) -> String {
    let size = match pond.units {
        PageUnits::Mm => "width=\"200mm\" height=\"140mm\"",
        PageUnits::Inch => "width=\"7.874015748in\" height=\"5.511811024in\"",
    };
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">\n");
    out.push_str("<!-- A layered pond, generated by DreamCarve (dc_import::contour::pond). -->\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" version=\"1.1\" {size} viewBox=\"0 0 {} {}\">",
        number(PAGE_MM.0),
        number(PAGE_MM.1)
    );
    out.push_str("<style type=\"text/css\"><![CDATA[\n");
    for (band, colour) in COLOURS.iter().enumerate() {
        let _ = writeln!(
            out,
            ".b{band}{{fill:{colour};fill-rule:{}}}",
            fill_rule(pond.habit, band)
        );
    }
    out.push_str("]]></style>\n");
    let _ = writeln!(
        out,
        "<g id=\"pond\" transform=\"translate({} {})\">",
        number(SHIFT.0),
        number(SHIFT.1)
    );
    for layer in layers {
        let _ = writeln!(
            out,
            "<path id=\"band-{}\" class=\"b{}\" d=\"{}\"/>",
            layer.band, layer.band, layer.d
        );
    }
    out.push_str("</g>\n</svg>\n");
    out
}

/// The pond in one file.
#[must_use]
pub fn pond_svg(pond: &Pond) -> String {
    document(pond, &layers(pond.habit))
}

/// The pond as one file a region, in paint order: `pond-stacked-L1.svg`
/// to `L6`, each on the same page as [`pond_svg`]'s.
#[must_use]
pub fn pond_layer_svgs(pond: &Pond) -> Vec<(String, String)> {
    layers(pond.habit)
        .into_iter()
        .enumerate()
        .map(|(index, layer)| {
            (
                format!("{}-L{}.svg", pond.stem(), index + 1),
                document(pond, std::slice::from_ref(&layer)),
            )
        })
        .collect()
}

/// A pseudo-random number in `[0, 1)` from `state`, which it advances: a
/// 64-bit linear congruential generator (Knuth's MMIX constants), the
/// same numbers on every machine.
fn next_unit(state: &mut u64) -> f64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    // The top 53 bits, exactly an `f64` in [0, 1).
    #[expect(clippy::cast_precision_loss, reason = "53 bits are exact")]
    let unit = (*state >> 11) as f64 / (1_u64 << 53) as f64;
    unit
}

/// The large map of the functional spec's "What it costs": on an A3 page
/// (297 × 420 mm), 300 regions, each a path of ten closed blobs of 100
/// straight edges (nonzero), each its own colour, overlapping in paint
/// order: 3,000 loops and 300,000 edges. The same text in every build.
#[must_use]
pub fn large_map() -> LargeMap {
    const REGIONS: usize = 300;
    const LOOPS: usize = 10;
    const VERTICES: usize = 100;
    let (width, height) = (297.0, 420.0);
    let mut state = 0x0c0f_fee0_dc0d_e000_u64;
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"297mm\" height=\"420mm\" viewBox=\"0 0 297 420\">"
    );
    for region in 0..REGIONS {
        // Distinct for every index under 302: 55,555 × 301 < 2²⁴.
        let colour = (region * 55_555) & 0x00ff_ffff;
        let _ = write!(
            out,
            "<path id=\"r{region}\" fill=\"#{colour:06x}\" fill-rule=\"nonzero\" d=\""
        );
        for _ in 0..LOOPS {
            let cx = 20.0 + next_unit(&mut state) * (width - 40.0);
            let cy = 20.0 + next_unit(&mut state) * (height - 40.0);
            let rho = 5.0 + next_unit(&mut state) * 15.0;
            let phase = next_unit(&mut state) * TAU;
            for v in 0..VERTICES {
                #[expect(clippy::cast_precision_loss, reason = "under 100, exact")]
                let phi = TAU * v as f64 / VERTICES as f64;
                let r = rho * (1.0 + 0.2 * (5.0 * phi + phase).sin());
                let (x, y) = (cx + r * phi.cos(), cy + r * phi.sin());
                let _ = write!(
                    out,
                    "{}{} {} ",
                    if v == 0 { "M" } else { "L" },
                    number(x),
                    number(y)
                );
            }
            out.push_str("Z ");
        }
        out.push_str("\"/>\n");
    }
    out.push_str("</svg>\n");
    LargeMap {
        svg: out,
        regions: REGIONS,
        loops: REGIONS * LOOPS,
        edges: REGIONS * LOOPS * VERTICES,
    }
}
