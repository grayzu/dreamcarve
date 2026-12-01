// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A running hash for keys: numbers that change when what they are a key
//! of does, so that a caller can tell what to work out again
//! (`docs/specs/phase-6/design.md`, "Runs in order, and what is reused";
//! `docs/specs/phase-7/design.md`, "Data model → dc-geometry").
//!
//! It is 64-bit FNV-1a, as the app's operation digests are: fixed by its
//! definition, the same on every build and every machine, with no crate
//! behind it. It came here from `dc-sim`, which keys its runs with it,
//! when a mesh needed a key too ([`crate::TriMesh::key`]).

use crate::point::Point3;

/// A running FNV-1a hash of what is fed to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Self::new()
    }
}

impl Digest {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    /// A hash of nothing yet.
    #[must_use]
    pub const fn new() -> Self {
        Self(Self::OFFSET)
    }

    /// Feeds bytes.
    pub fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    /// Feeds a whole number.
    pub fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    /// Feeds a number by its bits, so that 0 and −0 differ and every
    /// value has one encoding.
    pub fn f64(&mut self, value: f64) {
        self.u64(value.to_bits());
    }

    /// Feeds a point: its X, Y and Z, each as [`Digest::f64`] feeds it.
    pub fn point3(&mut self, p: Point3) {
        self.f64(p.x);
        self.f64(p.y);
        self.f64(p.z);
    }

    /// The hash so far.
    #[must_use]
    pub const fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key is fixed by its definition: FNV-1a of nothing is its
    /// offset basis, and of the byte `a` the published value.
    #[test]
    fn the_hash_is_fnv_1a() {
        assert_eq!(Digest::new().finish(), 0xcbf2_9ce4_8422_2325);
        let mut d = Digest::new();
        d.bytes(b"a");
        assert_eq!(d.finish(), 0xaf63_dc4c_8601_ec8c);
    }

    /// A point is its three numbers in order, so two points that differ
    /// in one coordinate, or hold the same numbers in another order,
    /// hash apart.
    #[test]
    fn a_point_is_fed_as_its_three_numbers() {
        let hash = |p: Point3| {
            let mut d = Digest::new();
            d.point3(p);
            d.finish()
        };
        let mut by_hand = Digest::new();
        by_hand.f64(1.0);
        by_hand.f64(2.0);
        by_hand.f64(3.0);
        assert_eq!(hash(Point3::new(1.0, 2.0, 3.0)), by_hand.finish());
        assert_ne!(
            hash(Point3::new(1.0, 2.0, 3.0)),
            hash(Point3::new(3.0, 2.0, 1.0))
        );
        assert_ne!(
            hash(Point3::new(0.0, 0.0, 0.0)),
            hash(Point3::new(0.0, 0.0, -0.0))
        );
    }
}
