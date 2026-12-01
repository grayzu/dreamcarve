// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The feed of a surface operation's cutting move (S26;
//! `docs/specs/phase-7/design.md`, "Feeds (S26)"). A surface pass can go
//! steeply down, and a cutter fed down at its cutting feed is plunging
//! faster than its plunge rate allows. Upstream runs every surface move
//! at the cutting feed; this is DreamCarve's own rule, the one a ramp
//! and a helix already keep (S10, [`crate::entry`]), extended to every
//! cutting move of a surface operation.

use dc_geometry::Point3;

/// The feed of a straight cutting move from `a` to `b`, mm/min, for a
/// tool whose cutting feed is `feed_mm_min` and plunge rate
/// `plunge_mm_min`: the cutting feed when the move is level or rises;
/// else the lower of the cutting feed and `plunge × length / descent`,
/// the feed at which the move's downward speed is the plunge rate. A
/// move straight down is therefore fed at the plunge rate, or at the
/// cutting feed if that is lower.
///
/// So the result is never above `feed_mm_min`, and a move fed at it
/// never descends faster than `plunge_mm_min`. Neither rate is invented:
/// both are the tool's own, and the caller has refused a tool without
/// them.
#[must_use]
pub fn descent_feed_mm_min(a: Point3, b: Point3, feed_mm_min: f64, plunge_mm_min: f64) -> f64 {
    let descent_mm = a.z - b.z;
    // A descent that is not a number fails this test, and is held below
    // to the lower of the two rates: never let through at the cutting
    // feed.
    if descent_mm <= 0.0 {
        return feed_mm_min;
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length_mm = (dx * dx + dy * dy + descent_mm * descent_mm).sqrt();
    let limited = plunge_mm_min * length_mm / descent_mm;
    if limited < feed_mm_min {
        limited
    } else if limited.is_nan() {
        feed_mm_min.min(plunge_mm_min)
    } else {
        feed_mm_min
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
    use dc_geometry::assert_approx_eq;
    use proptest::prelude::*;

    const FEED: f64 = 1000.0;
    const PLUNGE: f64 = 300.0;

    /// S26: a move that does not descend is cut at the cutting feed,
    /// however steeply it climbs.
    #[test]
    fn a_level_or_rising_move_keeps_its_feed() {
        let from = Point3::new(1.0, 2.0, 3.0);
        for to in [
            Point3::new(11.0, 2.0, 3.0),
            Point3::new(1.0, 2.0, 9.0),
            Point3::new(4.0, 6.0, 3.5),
            from,
        ] {
            assert_approx_eq!(descent_feed_mm_min(from, to, FEED, PLUNGE), FEED, 1e-12);
        }
    }

    /// S26: a move steeper than the tool's `plunge / feed` is slowed
    /// until it falls at the plunge rate; a shallower one is not slowed.
    /// A 3-4-5 move falls 4 in a length of 5, so it is fed at
    /// `300 × 5 / 4 = 375`, and its downward speed, `375 × 4 / 5`, is
    /// the plunge rate. A fall of 1 in a length of √101 would allow
    /// 3015, above the cutting feed, so it keeps the cutting feed.
    #[test]
    fn a_steep_descent_falls_at_the_plunge_rate() {
        let from = Point3::new(0.0, 0.0, 10.0);
        let steep = descent_feed_mm_min(from, Point3::new(3.0, 0.0, 6.0), FEED, PLUNGE);
        assert_approx_eq!(steep, 375.0, 1e-9);
        assert_approx_eq!(steep * 4.0 / 5.0, PLUNGE, 1e-9);
        let shallow = descent_feed_mm_min(from, Point3::new(0.0, 10.0, 9.0), FEED, PLUNGE);
        assert_approx_eq!(shallow, FEED, 1e-12);
        // Exactly at the tool's own slope the two rules agree.
        let slope = PLUNGE / FEED;
        let run = (1.0 - slope * slope).sqrt();
        let at = descent_feed_mm_min(from, Point3::new(run, 0.0, 10.0 - slope), FEED, PLUNGE);
        assert_approx_eq!(at, FEED, 1e-9);
    }

    /// S26: straight down is the plunge rate, and never more than the
    /// cutting feed for a tool whose plunge rate is the higher.
    #[test]
    fn a_plunge_is_the_plunge_rate() {
        let (from, to) = (Point3::new(5.0, 5.0, 10.0), Point3::new(5.0, 5.0, 2.0));
        assert_approx_eq!(descent_feed_mm_min(from, to, FEED, PLUNGE), PLUNGE, 1e-12);
        assert_approx_eq!(descent_feed_mm_min(from, to, 200.0, PLUNGE), 200.0, 1e-12);
    }

    proptest! {
        /// S26 as a property: whatever the move and the rates, the feed
        /// is never above the cutting feed, and the downward speed it
        /// gives is never above the plunge rate.
        #[test]
        fn no_move_is_faster_than_its_feed_or_falls_faster_than_its_plunge(
            ax in -500.0..500.0_f64, ay in -500.0..500.0_f64, az in -50.0..50.0_f64,
            dx in -200.0..200.0_f64, dy in -200.0..200.0_f64, dz in -60.0..60.0_f64,
            feed in 1.0..20_000.0_f64, plunge in 1.0..20_000.0_f64,
        ) {
            let (a, b) = (Point3::new(ax, ay, az), Point3::new(ax + dx, ay + dy, az + dz));
            let got = descent_feed_mm_min(a, b, feed, plunge);
            prop_assert!(got > 0.0 && got <= feed, "feed {got} of {feed}");
            let descent_mm = a.z - b.z;
            if descent_mm > 0.0 {
                let length_mm = (dx * dx + dy * dy + descent_mm * descent_mm).sqrt();
                let down_mm_min = got * descent_mm / length_mm;
                prop_assert!(
                    down_mm_min <= plunge * (1.0 + 1e-12),
                    "falls at {down_mm_min}, plunge {plunge}"
                );
            } else {
                prop_assert!((got - feed).abs() <= 1e-12 * feed);
            }
        }
    }
}
