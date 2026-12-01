// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A map of space that keeps straight lines straight: the turns, sizes
//! and moves a model takes between its file and the stock
//! (`docs/specs/phase-7/design.md`, "Data model → dc-geometry").
//!
//! Three rows of four numbers: a 3 × 3 part and a move. Turns are
//! right-handed in the Y-up, Z-up frame (ADR-0001): a positive turn about
//! an axis is counter-clockwise seen from that axis's positive end, so a
//! quarter turn about X carries +Y to +Z and one about Y carries +Z to +X.

use crate::point::Point3;
use crate::transform::Transform;

/// A turn within this of a whole number of quarter turns, degrees, is
/// that number of quarter turns, so its matrix holds 0 and ±1 and nothing
/// else.
const QUARTER_TURN_TOLERANCE_DEG: f64 = 1e-9;

/// An affine map of 3D points, millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine3 {
    /// Row `r` gives the output's coordinate `r`: three weights for the
    /// input's X, Y and Z, then a move in millimetres.
    rows: [[f64; 4]; 3],
}

impl Default for Affine3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine3 {
    /// The map that changes nothing.
    pub const IDENTITY: Affine3 = Affine3 {
        rows: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ],
    };

    /// The map with these rows: row `r` is the weights of the input's X,
    /// Y and Z in the output's coordinate `r`, then a move in millimetres.
    #[must_use]
    pub const fn from_rows(rows: [[f64; 4]; 3]) -> Self {
        Self { rows }
    }

    /// The rows, as [`Affine3::from_rows`] takes them.
    #[must_use]
    pub const fn rows(self) -> [[f64; 4]; 3] {
        self.rows
    }

    /// A move by (`dx_mm`, `dy_mm`, `dz_mm`).
    #[must_use]
    pub const fn translate(dx_mm: f64, dy_mm: f64, dz_mm: f64) -> Self {
        Self {
            rows: [
                [1.0, 0.0, 0.0, dx_mm],
                [0.0, 1.0, 0.0, dy_mm],
                [0.0, 0.0, 1.0, dz_mm],
            ],
        }
    }

    /// A scale about the origin, a factor an axis. A negative factor
    /// mirrors.
    #[must_use]
    pub const fn scale(sx: f64, sy: f64, sz: f64) -> Self {
        Self {
            rows: [
                [sx, 0.0, 0.0, 0.0],
                [0.0, sy, 0.0, 0.0],
                [0.0, 0.0, sz, 0.0],
            ],
        }
    }

    /// A turn of `angle_deg` about the X axis through the origin: positive
    /// carries +Y towards +Z. Exact for quarter turns.
    #[must_use]
    pub fn rotate_x(angle_deg: f64) -> Self {
        let (sin, cos) = sin_cos_deg(angle_deg);
        Self {
            rows: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, cos, -sin, 0.0],
                [0.0, sin, cos, 0.0],
            ],
        }
    }

    /// A turn of `angle_deg` about the Y axis through the origin: positive
    /// carries +Z towards +X. Exact for quarter turns.
    #[must_use]
    pub fn rotate_y(angle_deg: f64) -> Self {
        let (sin, cos) = sin_cos_deg(angle_deg);
        Self {
            rows: [
                [cos, 0.0, sin, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [-sin, 0.0, cos, 0.0],
            ],
        }
    }

    /// A plan transform lifted to space: X and Y as `plan` maps them, Z
    /// kept.
    #[must_use]
    pub fn from_plan(plan: Transform) -> Self {
        let [a, b, c, d, e, f] = plan.coeffs();
        Self {
            rows: [[a, c, 0.0, e], [b, d, 0.0, f], [0.0, 0.0, 1.0, 0.0]],
        }
    }

    /// `self` applied first, then `next`.
    #[must_use]
    pub fn then(self, next: Affine3) -> Self {
        let [[a, b, c, d], [e, f, g, h], [i, j, k, l]] = self.rows;
        // A row of `next` weighs `self`'s three rows, and adds its own
        // move to theirs.
        let row = |[wx, wy, wz, moved]: [f64; 4]| {
            [
                wx * a + wy * e + wz * i,
                wx * b + wy * f + wz * j,
                wx * c + wy * g + wz * k,
                wx * d + wy * h + wz * l + moved,
            ]
        };
        let [x, y, z] = next.rows;
        Self {
            rows: [row(x), row(y), row(z)],
        }
    }

    /// This map carried out about `centre` in place of the origin: for a
    /// turn or a scale, `centre` stays where it is.
    #[must_use]
    pub fn about(self, centre: Point3) -> Self {
        Self::translate(-centre.x, -centre.y, -centre.z)
            .then(self)
            .then(Self::translate(centre.x, centre.y, centre.z))
    }

    /// Where `p` goes, millimetres.
    #[must_use]
    pub fn apply(self, p: Point3) -> Point3 {
        let at = |[wx, wy, wz, moved]: [f64; 4]| wx * p.x + wy * p.y + wz * p.z + moved;
        let [x, y, z] = self.rows;
        Point3::new(at(x), at(y), at(z))
    }

    /// The determinant of the 3 × 3 part: the factor volumes change by,
    /// negative when the map mirrors and zero when it flattens.
    #[must_use]
    pub fn determinant(self) -> f64 {
        let [[a, b, c, _], [d, e, f, _], [g, h, i, _]] = self.rows;
        a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g)
    }

    /// True when the map turns a shape into its mirror image, so that a
    /// face wound counter-clockwise comes out clockwise.
    #[must_use]
    pub fn mirrors(self) -> bool {
        self.determinant() < 0.0
    }
}

/// The sine and cosine of `angle_deg`, exactly 0 and ±1 for a whole
/// number of quarter turns.
fn sin_cos_deg(angle_deg: f64) -> (f64, f64) {
    let quarters = (angle_deg / 90.0).round();
    if (angle_deg - quarters * 90.0).abs() > QUARTER_TURN_TOLERANCE_DEG {
        return angle_deg.to_radians().sin_cos();
    }
    // 0, 1, 2 or 3 quarter turns, as a whole number held in a float.
    let quarter = quarters.rem_euclid(4.0);
    if quarter < 0.5 {
        (0.0, 1.0)
    } else if quarter < 1.5 {
        (1.0, 0.0)
    } else if quarter < 2.5 {
        (0.0, -1.0)
    } else {
        (-1.0, 0.0)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "test code reports failure by panicking"
    )]

    use super::*;
    use crate::assert_approx_eq;

    fn assert_point(got: Point3, want: (f64, f64, f64), tolerance_mm: f64) {
        assert_approx_eq!(got.x, want.0, tolerance_mm);
        assert_approx_eq!(got.y, want.1, tolerance_mm);
        assert_approx_eq!(got.z, want.2, tolerance_mm);
    }

    /// Right-handed turns in the Y-up, Z-up frame: about X, +Y goes to
    /// +Z; about Y, +Z goes to +X.
    #[test]
    fn a_positive_turn_is_counter_clockwise_from_the_axis_end() {
        let y = Point3::new(0.0, 1.0, 0.0);
        let z = Point3::new(0.0, 0.0, 1.0);
        assert_point(Affine3::rotate_x(90.0).apply(y), (0.0, 0.0, 1.0), 0.0);
        assert_point(Affine3::rotate_y(90.0).apply(z), (1.0, 0.0, 0.0), 0.0);
        assert_point(
            Affine3::rotate_x(30.0).apply(y),
            (0.0, 30f64.to_radians().cos(), 0.5),
            1e-12,
        );
    }

    /// A quarter turn holds 0 and ±1 alone, so four of them are the
    /// identity to the last bit, whichever way the angle is written.
    #[test]
    fn quarter_turns_are_exact() {
        for angle_deg in [90.0, -270.0, 450.0, 90.0 + 1e-12] {
            for turn in [Affine3::rotate_x(angle_deg), Affine3::rotate_y(angle_deg)] {
                let four = turn.then(turn).then(turn).then(turn);
                assert_eq!(four, Affine3::IDENTITY, "four turns of {angle_deg}");
                for row in turn.rows() {
                    for value in row {
                        assert!(
                            value.abs().to_bits() == 0f64.to_bits()
                                || value.abs().to_bits() == 1f64.to_bits(),
                            "{value} in a turn of {angle_deg}"
                        );
                    }
                }
            }
        }
        assert_eq!(Affine3::rotate_x(360.0), Affine3::IDENTITY);
        assert_eq!(Affine3::rotate_y(-180.0), Affine3::rotate_y(180.0));
    }

    #[test]
    fn then_applies_the_left_map_first() {
        let p = Point3::new(1.0, 2.0, 3.0);
        let moved_then_scaled =
            Affine3::translate(1.0, 0.0, 0.0).then(Affine3::scale(2.0, 3.0, 4.0));
        assert_point(moved_then_scaled.apply(p), (4.0, 6.0, 12.0), 1e-12);
        let scaled_then_moved =
            Affine3::scale(2.0, 3.0, 4.0).then(Affine3::translate(1.0, 0.0, 0.0));
        assert_point(scaled_then_moved.apply(p), (3.0, 6.0, 12.0), 1e-12);
    }

    #[test]
    fn a_turn_about_a_centre_keeps_the_centre() {
        let centre = Point3::new(5.0, 6.0, 7.0);
        let turn = Affine3::rotate_x(90.0).about(centre);
        assert_point(turn.apply(centre), (5.0, 6.0, 7.0), 1e-12);
        assert_point(
            turn.apply(Point3::new(5.0, 7.0, 7.0)),
            (5.0, 6.0, 8.0),
            1e-12,
        );
    }

    #[test]
    fn a_mirror_has_a_negative_determinant_and_a_turn_has_not() {
        assert_approx_eq!(Affine3::scale(2.0, 3.0, 4.0).determinant(), 24.0, 1e-12);
        assert!(Affine3::scale(-1.0, 1.0, 1.0).mirrors());
        assert!(!Affine3::scale(-1.0, -1.0, 1.0).mirrors());
        assert!(
            !Affine3::rotate_x(90.0)
                .then(Affine3::rotate_y(37.0))
                .mirrors()
        );
        assert_approx_eq!(
            Affine3::rotate_x(12.0)
                .then(Affine3::rotate_y(37.0))
                .determinant(),
            1.0,
            1e-12
        );
    }

    /// The lifted plan transform moves X and Y as the plan one does and
    /// leaves Z alone.
    #[test]
    fn a_plan_transform_keeps_z() {
        let plan = Transform::rotate(0.3)
            .then(Transform::scale(2.0, 2.0))
            .then(Transform::translate(4.0, -1.0));
        let p = Point3::new(1.5, 2.5, 9.0);
        let got = Affine3::from_plan(plan).apply(p);
        let want = plan.apply(p.xy());
        assert_point(got, (want.x, want.y, 9.0), 1e-12);
        assert!(Affine3::from_plan(Transform::mirror_x_about(2.0)).mirrors());
    }
}
