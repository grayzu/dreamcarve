// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The slider (`docs/specs/phase-6/design.md`, "Visual design", Stock
//! opacity): a whole number in a range, in steps.

use std::ops::RangeInclusive;

/// The value at `fraction` of the way along the track, held to `range`
/// and to its steps of `step` from the range's start.
fn value_at(fraction: f32, range: &RangeInclusive<u32>, step: u32) -> u32 {
    let _ = (fraction, step);
    *range.start()
}

/// `value` moved `steps` steps of `step` (back when negative), held to
/// `range` and on its steps.
fn stepped(value: u32, steps: i64, range: &RangeInclusive<u32>, step: u32) -> u32 {
    let _ = (value, steps, step);
    *range.start()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Capability 117a's slider, 10 to 100 % in steps of 5: the track's
    /// ends are the range's ends, a point between takes the nearest step
    /// (its middle is 55 %), the arrow keys move a step and stop at the
    /// ends, and a value off the steps (a hand-edited `gui.toml`) moves
    /// onto them.
    #[test]
    fn a_value_is_held_to_the_range_and_the_step() {
        let range = 10..=100;
        for (fraction, want) in [
            (-0.5, 10),
            (0.0, 10),
            (0.02, 10),
            (0.04, 15),
            (0.5, 55),
            (0.97, 95),
            (0.99, 100),
            (1.0, 100),
            (3.0, 100),
        ] {
            assert_eq!(value_at(fraction, &range, 5), want, "at {fraction}");
        }
        for (value, steps, want) in [
            (100, 1, 100),
            (100, -1, 95),
            (55, -9, 10),
            (55, -10, 10),
            (10, -1, 10),
            (10, 2, 20),
            (57, 1, 60),
            (57, -1, 55),
            (3, 0, 10),
            (250, 0, 100),
        ] {
            assert_eq!(
                stepped(value, steps, &range, 5),
                want,
                "{value} moved {steps}"
            );
        }
    }
}
