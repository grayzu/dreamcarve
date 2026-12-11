// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A run's key (`docs/specs/phase-6/design.md`, "Runs in order, and what
//! is reused"): a number that changes when anything the simulation reads
//! of the run does, so a shell can tell which runs to cut again.
//!
//! It is a 64-bit FNV-1a hash, as the app's operation digests are: fixed
//! by its definition, the same on every build. Two runs with one key
//! are taken to cut alike; an unlisted input would be a bug, and the
//! test that changes each field in turn is the check.
//!
//! The hash itself is `dc_geometry::Digest`, where it moved in phase 7
//! so that a mesh could have a key too; this crate still exports it, and
//! keeps here what it feeds of a run.

pub use dc_geometry::Digest;

use crate::build::SimRun;
use crate::cut::{Motion, SimMove, Turn};
use crate::cutter::Cutter;

/// Feeds a move: its ends, its arc, whether it cuts and its time.
fn feed_move(digest: &mut Digest, mv: &SimMove) {
    digest.point3(mv.from);
    digest.point3(mv.to);
    match mv.arc {
        None => digest.u64(0),
        Some(arc) => {
            digest.u64(match arc.turn {
                Turn::Cw => 1,
                Turn::Ccw => 2,
            });
            digest.f64(arc.centre.x);
            digest.f64(arc.centre.y);
        }
    }
    digest.u64(match mv.motion {
        Motion::Cut => 1,
        Motion::Travel => 0,
        Motion::Fill => 2,
    });
    digest.f64(mv.seconds);
}

/// Feeds a cutter: its kind and each of its sizes.
fn feed_cutter(digest: &mut Digest, cutter: &Cutter) {
    match *cutter {
        Cutter::Flat { radius_mm } => {
            digest.u64(1);
            digest.f64(radius_mm);
        }
        Cutter::Ball { radius_mm } => {
            digest.u64(2);
            digest.f64(radius_mm);
        }
        Cutter::Vee { slope, radius_mm } => {
            digest.u64(3);
            digest.f64(slope);
            digest.f64(radius_mm);
        }
        Cutter::TaperedBall {
            tip_radius_mm,
            slope,
            radius_mm,
        } => {
            digest.u64(4);
            digest.f64(tip_radius_mm);
            digest.f64(slope);
            digest.f64(radius_mm);
        }
    }
}

impl SimRun {
    /// The run's key: a hash of its cutter, whether it is shown plain,
    /// and every move.
    #[must_use]
    pub fn key(&self) -> u64 {
        let mut digest = Digest::new();
        feed_cutter(&mut digest, &self.cutter.cutter);
        digest.u64(u64::from(self.cutter.plain));
        digest.u64(self.moves.len() as u64);
        for mv in &self.moves {
            feed_move(&mut digest, mv);
        }
        digest.finish()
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
    use crate::cutter::CutterShape;
    use dc_geometry::{Point, Point3};

    fn run() -> SimRun {
        let (a, b) = (Point3::new(1.0, 2.0, 3.0), Point3::new(4.0, 5.0, 6.0));
        SimRun {
            cutter: CutterShape {
                cutter: Cutter::Vee {
                    slope: 1.0,
                    radius_mm: 3.0,
                },
                plain: false,
            },
            moves: vec![
                SimMove::travel(a, a, 0.0),
                SimMove::cut(a, b, 2.0),
                SimMove::cut(b, a, 2.0).along(Point::new(2.5, 3.5), Turn::Ccw),
            ],
        }
    }

    /// The key is fixed by its definition: FNV-1a of nothing is its
    /// offset basis, and of the byte `a` the published value.
    #[test]
    fn the_hash_is_fnv_1a() {
        assert_eq!(Digest::new().finish(), 0xcbf2_9ce4_8422_2325);
        let mut d = Digest::new();
        d.bytes(b"a");
        assert_eq!(d.finish(), 0xaf63_dc4c_8601_ec8c);
    }

    /// Every input the simulation reads of a run changes its key: the
    /// cutter's kind and each of its sizes, the plain mark, each move's
    /// ends, arc, motion and time, and the moves' count and order.
    #[test]
    fn every_input_changes_the_key() {
        let base = run();
        assert_eq!(base.key(), run().key());
        let mut changed: Vec<(&str, SimRun)> = Vec::new();
        let mut edit = |name: &'static str, f: &dyn Fn(&mut SimRun)| {
            let mut r = run();
            f(&mut r);
            changed.push((name, r));
        };
        edit("slope", &|r| {
            r.cutter.cutter = Cutter::Vee {
                slope: 1.1,
                radius_mm: 3.0,
            }
        });
        edit("radius", &|r| {
            r.cutter.cutter = Cutter::Vee {
                slope: 1.0,
                radius_mm: 3.1,
            }
        });
        edit("kind", &|r| {
            r.cutter.cutter = Cutter::Flat { radius_mm: 3.0 }
        });
        edit("ball", &|r| {
            r.cutter.cutter = Cutter::Ball { radius_mm: 3.0 }
        });
        edit("plain", &|r| r.cutter.plain = true);
        edit("from", &|r| r.moves[1].from.x = 1.5);
        edit("to", &|r| r.moves[1].to.z = 6.5);
        edit("seconds", &|r| r.moves[1].seconds = 3.0);
        edit("motion", &|r| r.moves[1].motion = Motion::Travel);
        edit("arc gone", &|r| r.moves[2].arc = None);
        edit("turn", &|r| {
            r.moves[2] = r.moves[2].along(Point::new(2.5, 3.5), Turn::Cw);
        });
        edit("centre", &|r| {
            r.moves[2] = r.moves[2].along(Point::new(2.5, 3.6), Turn::Ccw);
        });
        edit("one fewer", &|r| {
            r.moves.pop();
        });
        edit("order", &|r| r.moves.swap(0, 1));
        let mut keys = vec![base.key()];
        for (name, run) in &changed {
            let key = run.key();
            assert!(!keys.contains(&key), "{name} left the key as another's");
            keys.push(key);
        }
    }
}
