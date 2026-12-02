// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The surface test parts' arithmetic, the same on every build and
//! platform (`docs/rust-guidelines.md`, determinism): the benchmark's
//! parts (`surface_bench.rs`) and the reduced case of its mushrooms
//! (`surface_links.rs`) are made from these.
//!
//! The standard library's `sin`, `cos` and `exp` call the platform's
//! maths library, whose last bit is not specified, and an optimised
//! build may compute a sine and a cosine of one angle together: the
//! benchmark's mushroom field came out with 158 of one mushroom's
//! numbers a bit apart in a plain build and in the tests' build, and two
//! moves apart after it. Here they are series of additions and
//! multiplications in a fixed order, which IEEE 754 rounds the same
//! everywhere and Rust neither reorders nor fuses.

#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "each test binary uses the parts it needs; test arithmetic on small counts"
)]

use std::f64::consts::{LN_2, PI, TAU};

/// The sine and the cosine of `x`, radians, to about 1e-16: `x` brought
/// within a half turn of 0, then each series summed to its 27th power.
#[must_use]
pub fn sin_cos(x: f64) -> (f64, f64) {
    let turns = (x / TAU).round();
    let x = x - turns * TAU;
    let x = x.clamp(-PI, PI);
    let square = x * x;
    let (mut sin, mut cos) = (0.0, 0.0);
    let (mut sin_term, mut cos_term) = (x, 1.0);
    for n in 1..=14_u32 {
        sin += sin_term;
        cos += cos_term;
        let n = f64::from(n);
        sin_term *= -square / ((2.0 * n) * (2.0 * n + 1.0));
        cos_term *= -square / ((2.0 * n - 1.0) * (2.0 * n));
    }
    (sin, cos)
}

/// The sine of `x`, radians.
#[must_use]
pub fn sin(x: f64) -> f64 {
    sin_cos(x).0
}

/// The cosine of `x`, radians.
#[must_use]
pub fn cos(x: f64) -> f64 {
    sin_cos(x).1
}

/// `e` to the power `x`, for `x` from -700 to 700: `2^k · e^r` with `r`
/// within half of `ln 2` of 0, its series summed to the 24th power.
#[must_use]
pub fn exp(x: f64) -> f64 {
    let k = (x / LN_2).round().clamp(-1000.0, 1000.0);
    let r = x - k * LN_2;
    let (mut sum, mut term) = (0.0, 1.0);
    for n in 1..=24_u32 {
        sum += term;
        term *= r / f64::from(n);
    }
    sum * 2.0_f64.powi(k as i32)
}

/// A mushroom as a surface of revolution about `(cx, cy)`: a stem of
/// radius 2 mm from 0 to 5 mm, a flat underside out to its cap's 7 mm,
/// and a domed cap to 9 mm, with `segments` round and `cap_points` up
/// the dome. Closed, wound counter-clockwise from outside.
pub fn add_mushroom(
    positions: &mut Vec<[f32; 3]>,
    triangles: &mut Vec<[u32; 3]>,
    (cx, cy): (f32, f32),
    segments: u32,
    cap_points: u32,
) {
    // The profile from the underside's middle out, up and back to the
    // top's middle, (r, z).
    let mut profile: Vec<(f32, f32)> = vec![(0.0, 0.0), (2.0, 0.0), (2.0, 5.0), (7.0, 5.0)];
    for k in 0..=cap_points {
        let (s, c) = sin_cos(PI / 2.0 * f64::from(k) / f64::from(cap_points));
        profile.push(((7.0 * c) as f32, (5.0 + 4.0 * s) as f32));
    }
    // Rings between the two poles.
    let rings = &profile[1..profile.len() - 1];
    let bottom = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[0].1]);
    let first = bottom + 1;
    for &(r, z) in rings {
        for s in 0..segments {
            let (sin, cos) = sin_cos(TAU * f64::from(s) / f64::from(segments));
            positions.push([cx + r * cos as f32, cy + r * sin as f32, z]);
        }
    }
    let top = u32::try_from(positions.len()).unwrap();
    positions.push([cx, cy, profile[profile.len() - 1].1]);
    let ring = |i: u32, s: u32| first + i * segments + (s % segments);
    let n = u32::try_from(rings.len()).unwrap();
    for s in 0..segments {
        triangles.push([bottom, ring(0, s + 1), ring(0, s)]);
        for i in 0..n - 1 {
            let (a, b, c, d) = (
                ring(i, s),
                ring(i, s + 1),
                ring(i + 1, s + 1),
                ring(i + 1, s),
            );
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        triangles.push([ring(n - 1, s), ring(n - 1, s + 1), top]);
    }
}

/// Where the mushroom of column `i` and row `j` of the benchmark's 8 × 6
/// field stands, mm.
#[must_use]
pub fn mushroom_at(i: u32, j: u32) -> (f32, f32) {
    (9.0 + 18.75 * i as f32, 8.5 + 16.6 * j as f32)
}

/// A digest of `positions`' bits, FNV-1a: two meshes made alike have
/// the same.
#[must_use]
pub fn digest(positions: &[[f32; 3]]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for p in positions {
        for c in p {
            for byte in c.to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    hash
}

/// The series against the standard library's, which is within a few
/// units of the last place on every platform: the parts are the shapes
/// they are said to be.
pub fn check_series() {
    for k in -4000..=4000 {
        let x = f64::from(k) * 0.0017;
        let (s, c) = sin_cos(x);
        assert!((s - x.sin()).abs() < 1e-14, "sin {x}");
        assert!((c - x.cos()).abs() < 1e-14, "cos {x}");
        let e = exp(x * 20.0);
        assert!(((e - (x * 20.0).exp()) / e).abs() < 1e-13, "exp {x}");
    }
}
