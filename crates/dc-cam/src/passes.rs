// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Depth passes (`docs/specs/phase-1/design.md`, "Algorithms → Profile
//! contour", step 5): the Z levels an operation cuts at, top to bottom.
//!
//! PureCutCNC steps down by whole step-downs and leaves the remainder to
//! the last level (`generateStepLevels` in
//! `src/engine/toolpaths/pocket.ts`), which is
//! [`DepthPasses::FullStepsFirst`] here. [`DepthPasses::Even`] is
//! DreamCarve's own (the maintainer's request, 2026-11-29): the same
//! number of passes, all the same depth.

use crate::error::CamError;
use dc_geometry::EPS_MM;
use dc_project::{DepthPasses, OperationId};

/// Most depth passes one operation may have. Bounds the work a mistyped
/// step-down (0.0001 mm for 0.1 mm) can cause; a real job needs far fewer.
pub const MAX_PASSES: u32 = 10_000;

/// Absolute Z of each depth pass, mm, shallowest first, for a cut
/// `depth_mm` below the top of stock `thickness_mm` thick (stock bottom at
/// Z = 0) with steps of at most `step_down_mm`, divided as `passes` says.
///
/// The number of passes `n` is the fewest whose steps of at most
/// `step_down_mm` reach the depth in the stock: the first `k` with
/// `k · step` within [`dc_geometry::EPS_MM`] of it. Either way no pass is
/// deeper than a step-down.
///
/// - [`DepthPasses::FullStepsFirst`]: pass k cuts to depth
///   `d_k = min(k · step, depth)`, so only the final pass can be
///   shallower than a full step (12 mm at 4.5 mm: 4.5, 9, 12).
/// - [`DepthPasses::Even`]: pass k cuts to `d_k = k · depth / n`, every
///   pass the same depth (12 mm at 4.5 mm: 4, 8, 12).
///
/// Pass Z is `thickness − d_k`; each is computed from `k`, not summed, so
/// rounding does not accumulate.
///
/// What a through cut goes below the stock bottom gets no pass of its
/// own (the maintainer's decision, 2026-11-24): the passes are those of
/// the depth in the stock, and the last of them goes on to `depth_mm`.
/// Below the bottom there is spoilboard, not stock, so a whole lap for a
/// few tenths of a millimetre of it was a lap wasted; PureCutCNC's
/// vertical overcut lowers its final level the same way.
///
/// Fails with [`CamError::BelowMaterialBottom`] when `depth_mm` exceeds
/// `thickness_mm + through_cut_allowance_mm` by more than
/// [`dc_geometry::EPS_MM`], and with [`CamError::InvalidDepth`] or
/// [`CamError::InvalidStepDown`] when either is not a positive finite
/// number or the depth would need more than [`MAX_PASSES`] passes. `op` names the operation in the error.
pub fn pass_z_mm(
    op: &OperationId,
    thickness_mm: f64,
    depth_mm: f64,
    step_down_mm: f64,
    through_cut_allowance_mm: f64,
    passes: DepthPasses,
) -> Result<Vec<f64>, CamError> {
    if !(depth_mm.is_finite() && depth_mm > 0.0) {
        return Err(CamError::InvalidDepth {
            op: op.clone(),
            depth_mm,
        });
    }
    let invalid_step = || CamError::InvalidStepDown {
        op: op.clone(),
        step_down_mm,
    };
    let max_passes = f64::from(MAX_PASSES);
    if !(step_down_mm.is_finite() && step_down_mm > 0.0)
        || (depth_mm - EPS_MM) / step_down_mm >= max_passes
    {
        return Err(invalid_step());
    }
    let limit_mm = thickness_mm + through_cut_allowance_mm;
    if depth_mm > limit_mm + EPS_MM {
        return Err(CamError::BelowMaterialBottom {
            op: op.clone(),
            depth_mm,
            limit_mm,
        });
    }
    // The depth that is in the stock: the passes step down through that.
    let in_stock_mm = if depth_mm > thickness_mm + EPS_MM && thickness_mm > EPS_MM {
        thickness_mm
    } else {
        depth_mm
    };
    // k · step rather than a running sum, so rounding does not accumulate.
    let Some(count) = (1..=MAX_PASSES)
        .find(|&k| in_stock_mm - (f64::from(k) * step_down_mm).min(in_stock_mm) <= EPS_MM)
    else {
        // Unreachable: the pass count was checked against MAX_PASSES above.
        return Err(invalid_step());
    };
    let d_mm = |k: u32| match passes {
        DepthPasses::FullStepsFirst => (f64::from(k) * step_down_mm).min(in_stock_mm),
        // k · D / n, so the last is D to the bit and none is summed.
        DepthPasses::Even => in_stock_mm * f64::from(k) / f64::from(count),
    };
    // The last pass goes on to the depth, below the stock for a through
    // cut.
    Ok((1..count)
        .map(|k| thickness_mm - d_mm(k))
        .chain(std::iter::once(thickness_mm - depth_mm))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_geometry::assert_approx_eq;

    const TOL: f64 = 1e-9;

    fn op() -> OperationId {
        OperationId::new("o1")
    }

    fn assert_z(actual: &[f64], expected: &[f64]) {
        assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
        for (a, e) in actual.iter().zip(expected) {
            assert_approx_eq!(*a, *e, TOL);
        }
    }

    /// [`pass_z_mm`] with full step-downs and the remainder last, as
    /// every operation cut before format 32.
    fn full(
        thickness_mm: f64,
        depth_mm: f64,
        step_down_mm: f64,
        allowance_mm: f64,
    ) -> Result<Vec<f64>, CamError> {
        pass_z_mm(
            &op(),
            thickness_mm,
            depth_mm,
            step_down_mm,
            allowance_mm,
            DepthPasses::FullStepsFirst,
        )
    }

    /// [`pass_z_mm`] with even passes, a new operation's.
    fn even(
        thickness_mm: f64,
        depth_mm: f64,
        step_down_mm: f64,
        allowance_mm: f64,
    ) -> Result<Vec<f64>, CamError> {
        pass_z_mm(
            &op(),
            thickness_mm,
            depth_mm,
            step_down_mm,
            allowance_mm,
            DepthPasses::Even,
        )
    }

    /// The depth each pass of `z` cuts below the one above it, the first
    /// below the stock top `thickness_mm`.
    fn steps(thickness_mm: f64, z: &[f64]) -> Vec<f64> {
        std::iter::once(thickness_mm)
            .chain(z.iter().copied())
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w[0] - w[1])
            .collect()
    }

    /// The maintainer's example (2026-11-29): 12 mm at 4.5 mm per pass is
    /// three passes of 4 mm, where full steps cut 4.5, 4.5 and 3.
    #[test]
    fn even_passes_divide_the_depth_equally() {
        let z = even(12.0, 12.0, 4.5, 0.0).unwrap();
        assert_z(&z, &[8.0, 4.0, 0.0]);
        let z = full(12.0, 12.0, 4.5, 0.0).unwrap();
        assert_z(&z, &[7.5, 3.0, 0.0]);
    }

    /// A depth the step-down divides exactly is the same passes either
    /// way: 12 mm at 4 mm is 8, 4, 0.
    #[test]
    fn even_passes_of_an_exact_multiple_are_full_steps() {
        assert_z(&even(12.0, 12.0, 4.0, 0.0).unwrap(), &[8.0, 4.0, 0.0]);
        assert_z(&even(12.0, 6.0, 2.0, 0.0).unwrap(), &[10.0, 8.0, 6.0]);
        // 0.1 · 3 is 0.30000000000000004 in f64; no fourth pass follows.
        assert_z(&even(12.0, 0.3, 0.1, 0.0).unwrap(), &[11.9, 11.8, 11.7]);
    }

    /// With a remainder, the passes are the fewest no deeper than the
    /// step-down, the same count as full steps, each the depth over
    /// that count: 10 mm at 3 mm is four passes of 2.5 mm (full steps:
    /// 3, 3, 3, 1); 5 mm at 3 mm two of 2.5 (3, 2).
    #[test]
    fn even_passes_with_a_remainder_share_it() {
        let z = even(12.0, 10.0, 3.0, 0.0).unwrap();
        assert_z(&z, &[9.5, 7.0, 4.5, 2.0]);
        assert_eq!(z.len(), full(12.0, 10.0, 3.0, 0.0).unwrap().len());
        let z = even(12.0, 5.0, 3.0, 0.0).unwrap();
        assert_z(&z, &[9.5, 7.0]);
        // No pass deeper than the step-down, every pass the same.
        for (depth_mm, step_mm) in [(12.0, 4.5), (10.0, 3.0), (7.3, 2.0), (11.99, 4.0)] {
            let z = even(12.0, depth_mm, step_mm, 0.0).unwrap();
            let steps = steps(12.0, &z);
            for s in &steps {
                assert!(*s <= step_mm + EPS_MM, "{depth_mm} at {step_mm}: {steps:?}");
                assert_approx_eq!(*s, steps[0], TOL);
            }
            assert_approx_eq!(*z.last().unwrap(), 12.0 - depth_mm, TOL);
        }
    }

    /// A depth shallower than one step-down is one pass to the depth.
    #[test]
    fn even_depth_smaller_than_one_step_is_one_pass() {
        assert_z(&even(12.0, 3.0, 4.0, 0.0).unwrap(), &[9.0]);
        // Within EPS_MM of one step: still one pass.
        assert_z(&even(12.0, 4.000_000_5, 4.0, 0.0).unwrap(), &[7.999_999_5]);
    }

    /// A through cut's allowance gets no pass of its own with even passes
    /// either (2026-11-24): the passes divide the thickness, and the last
    /// goes on to the depth. 12 mm stock at 4.5 mm with 0.2 mm through:
    /// 8, 4, −0.2.
    #[test]
    fn even_through_cut_divides_the_stock_and_goes_on_through() {
        let z = even(12.0, 12.2, 4.5, 0.2).unwrap();
        assert_z(&z, &[8.0, 4.0, -0.2]);
        let z = even(12.0, 12.2, 4.0, 0.2).unwrap();
        assert_z(&z, &[8.0, 4.0, -0.2]);
        let err = even(12.0, 12.3, 4.0, 0.2).unwrap_err();
        assert!(
            matches!(err, CamError::BelowMaterialBottom { .. }),
            "{err:?}"
        );
    }

    /// Even passes refuse what full steps refuse, with the same errors.
    #[test]
    fn even_passes_keep_the_errors() {
        let err = even(12.0, 12.1, 4.0, 0.0).unwrap_err();
        assert!(
            matches!(err, CamError::BelowMaterialBottom { ref op, .. } if op.as_str() == "o1"),
            "{err:?}"
        );
        for step in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let err = even(12.0, 6.0, step, 0.0).unwrap_err();
            assert!(matches!(err, CamError::InvalidStepDown { .. }), "{err:?}");
        }
        for depth in [0.0, -1.0, f64::NAN] {
            let err = even(12.0, depth, 4.0, 0.0).unwrap_err();
            assert!(matches!(err, CamError::InvalidDepth { .. }), "{err:?}");
        }
        // MAX_PASSES: 12 mm at 1 µm is 12 000 passes, too many.
        let err = even(12.0, 12.0, 1e-6, 0.0).unwrap_err();
        assert!(matches!(err, CamError::InvalidStepDown { .. }), "{err:?}");
        // Exactly MAX_PASSES is allowed, and is that many even passes.
        let step_mm = 12.0 / f64::from(MAX_PASSES);
        let z = even(12.0, 12.0, step_mm, 0.0).unwrap();
        assert_eq!(z.len(), MAX_PASSES as usize);
        assert_approx_eq!(z[0], 12.0 - step_mm, TOL);
        assert_approx_eq!(*z.last().unwrap(), 0.0, TOL);
    }

    #[test]
    fn even_division() {
        let z = full(12.0, 12.0, 4.0, 0.0).unwrap();
        assert_z(&z, &[8.0, 4.0, 0.0]);
    }

    #[test]
    fn uneven_final_pass_is_shallower() {
        let z = full(12.0, 12.0, 5.0, 0.0).unwrap();
        assert_z(&z, &[7.0, 2.0, 0.0]);
    }

    #[test]
    fn depth_beyond_bottom_is_error() {
        let err = full(12.0, 12.1, 4.0, 0.0).unwrap_err();
        assert!(
            matches!(err, CamError::BelowMaterialBottom { ref op, .. } if op.as_str() == "o1"),
            "{err:?}"
        );
    }

    /// A through cut's depth: the stock's thickness and the allowance,
    /// for a depth that reaches the bottom; the depth itself short of it,
    /// at the allowance already, or past it (which the passes refuse).
    #[test]
    fn a_depth_that_reaches_the_bottom_is_a_through_cut() {
        use dc_project::through_cut_depth_mm as cut;
        assert_approx_eq!(cut(12.0, 12.0, 0.3), 12.3, TOL);
        assert_approx_eq!(cut(12.1, 12.0, 0.3), 12.3, TOL);
        assert_approx_eq!(cut(11.9, 12.0, 0.3), 11.9, TOL);
        assert_approx_eq!(cut(12.0, 12.0, 0.0), 12.0, TOL);
        assert_approx_eq!(cut(3.0, 12.0, 0.3), 3.0, TOL);
        // At the allowance, the depth as typed, to the last bit.
        assert_eq!(cut(12.0, 11.8, 0.2).to_bits(), 12.0_f64.to_bits());
        // Past it: unchanged, for the passes to refuse.
        assert_approx_eq!(cut(12.5, 12.0, 0.3), 12.5, TOL);
        assert!(full(12.0, cut(12.5, 12.0, 0.3), 4.0, 0.3).is_err());
        let z = full(12.0, cut(12.0, 12.0, 0.3), 4.0, 0.3).unwrap();
        assert_z(&z, &[8.0, 4.0, -0.3]);
    }

    #[test]
    fn through_cut_allowance_permits_exactly_that_much() {
        // The last pass in the stock goes on through: no pass of 0.2 mm.
        let z = full(12.0, 12.2, 4.0, 0.2).unwrap();
        assert_z(&z, &[8.0, 4.0, -0.2]);
        let z = full(12.0, 12.2, 5.0, 0.2).unwrap();
        assert_z(&z, &[7.0, 2.0, -0.2]);
        let err = full(12.0, 12.3, 4.0, 0.2).unwrap_err();
        assert!(
            matches!(err, CamError::BelowMaterialBottom { .. }),
            "{err:?}"
        );
    }

    #[test]
    fn non_positive_step_down_is_error() {
        for step in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let err = full(12.0, 6.0, step, 0.0).unwrap_err();
            assert!(matches!(err, CamError::InvalidStepDown { .. }), "{err:?}");
        }
    }

    #[test]
    fn step_down_needing_too_many_passes_is_error() {
        let err = full(12.0, 12.0, 1e-6, 0.0).unwrap_err();
        assert!(matches!(err, CamError::InvalidStepDown { .. }), "{err:?}");
    }

    #[test]
    fn non_positive_depth_is_error() {
        for depth in [0.0, -1.0, f64::NAN] {
            let err = full(12.0, depth, 4.0, 0.0).unwrap_err();
            assert!(matches!(err, CamError::InvalidDepth { .. }), "{err:?}");
        }
    }

    #[test]
    fn step_larger_than_depth_is_one_pass() {
        let z = full(12.0, 3.0, 4.0, 0.0).unwrap();
        assert_z(&z, &[9.0]);
    }

    #[test]
    fn rounding_does_not_add_a_hair_pass() {
        // 0.1 · 3 is 0.30000000000000004 in f64; no fourth pass may follow.
        let z = full(12.0, 0.3, 0.1, 0.0).unwrap();
        assert_z(&z, &[11.9, 11.8, 11.7]);
    }
}
