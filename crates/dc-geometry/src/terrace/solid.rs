// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The drawn solid of a terraced surface (contour heightmap addendum,
//! capability 180): not built yet.

use super::Terraces;
use crate::mesh::TriMesh;

impl Terraces {
    /// The solid under the surface down to `bottom`: not built yet, so
    /// none.
    #[must_use]
    pub fn solid(&self, bottom: f64) -> Option<TriMesh> {
        let _ = (self.part_count(), bottom);
        None
    }
}
