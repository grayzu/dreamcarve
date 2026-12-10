// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The generated layered pond (stub).

use dc_geometry::Point;

/// The page, mm.
pub const PAGE_MM: (f64, f64) = (200.0, 140.0);
/// The curves' centre.
pub const CENTRE_MM: Point = Point { x: 100.0, y: 70.0 };
/// The curves' radii.
pub const RADII_MM: [f64; 5] = [65.0, 52.5, 40.0, 27.5, 15.0];
/// The island's centre.
pub const ISLAND_CENTRE_MM: Point = Point {
    x: 100.0,
    y: 116.25,
};
/// The island's radius.
pub const ISLAND_RADIUS_MM: f64 = 4.0;
/// Béziers a curve.
pub const SEGMENTS: usize = 96;

/// How the layers are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Habit {
    /// Stacked sheets.
    Stacked,
    /// Nested shapes.
    Nested,
}

/// The page's units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageUnits {
    /// Millimetres.
    Mm,
    /// Inches.
    Inch,
}

/// One pond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pond {
    /// The habit.
    pub habit: Habit,
    /// The units.
    pub units: PageUnits,
}

impl Pond {
    /// The file name.
    #[must_use]
    pub fn file_name(&self) -> String {
        String::new()
    }
}

/// The large map.
#[derive(Debug, Clone)]
pub struct LargeMap {
    /// Its SVG.
    pub svg: String,
    /// Regions.
    pub regions: usize,
    /// Loops.
    pub loops: usize,
    /// Edges.
    pub edges: usize,
}

/// Curve `k`'s radius.
#[must_use]
pub fn curve_radius_mm(_k: usize, _theta: f64) -> f64 {
    0.0
}

/// Curve `k`'s Béziers.
#[must_use]
pub fn curve_beziers(_k: usize) -> Vec<[Point; 4]> {
    Vec::new()
}

/// The band at `p`.
#[must_use]
pub fn band_at(_p: Point) -> usize {
    0
}

/// The pond in one file.
#[must_use]
pub fn pond_svg(_pond: &Pond) -> String {
    String::new()
}

/// The pond a file a layer.
#[must_use]
pub fn pond_layer_svgs(_pond: &Pond) -> Vec<(String, String)> {
    Vec::new()
}

/// The large map.
#[must_use]
pub fn large_map() -> LargeMap {
    LargeMap {
        svg: String::new(),
        regions: 0,
        loops: 0,
        edges: 0,
    }
}
