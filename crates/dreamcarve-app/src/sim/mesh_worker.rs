// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! A large model's triangles, made for the GPU off the window's thread
//! (phase 7, capability 133; the review of 2026-12-06 found them made
//! on it: a tenth of a second for some tens of thousands of triangles,
//! more for a file at the 2 000 000 cap, with the window still).
//!
//! A model of [`ON_THREAD_TRIANGLES`] triangles or fewer is made where
//! it is asked for, so it is drawn in the frame that asks. A larger
//! one is read and laid out on a thread of its own, as a model's
//! picture for the 2D Viewport is (`viewport::models`), and the view
//! sends it to the GPU in the frame it lands; until then the model is
//! not drawn. A heightmap's drawn solid, at most half a million
//! triangles from heights already read, is made where it is asked for,
//! as before.

use std::sync::mpsc::{self, Receiver};

use dc_app::sim::model_surface;
use dc_project::{Model, ModelShape};

use super::renderer::MeshVertices;

/// The most triangles a model has to be made on the window's thread: a
/// few milliseconds of work.
pub(super) const ON_THREAD_TRIANGLES: usize = 20_000;

/// A model's vertices on their way: `None` lands for a model that
/// cannot be read.
pub(super) type Landing = Receiver<Option<MeshVertices>>;

/// How many triangles a mesh `model` has; 0 for one that cannot be
/// read, and for a heightmap, which has none of its own.
pub(super) fn triangles(model: &Model) -> usize {
    match &model.shape {
        ModelShape::Mesh(mesh) => mesh.data.counts().map_or(0, |counts| counts.triangles),
        ModelShape::Heightmap(_) | ModelShape::Contour(_) => 0,
    }
}

/// Whether `model` is made on a thread of its own.
pub(super) fn is_large(model: &Model) -> bool {
    triangles(model) > ON_THREAD_TRIANGLES
}

/// `model`'s vertices, made here: what [`start`] makes elsewhere.
pub(super) fn made(model: &Model) -> Option<MeshVertices> {
    model_surface(model).map(|mesh| MeshVertices::of(&mesh))
}

/// Starts making `model`'s vertices on a thread of its own; `None`
/// when no thread can be started, and the caller makes them itself.
pub(super) fn start(model: &Model) -> Option<Landing> {
    let (send, landing) = mpsc::channel();
    // The model's geometry is behind an `Arc`: this copies none of it.
    let model = model.clone();
    std::thread::Builder::new()
        .name("dreamcarve-model-mesh".to_owned())
        .spawn(move || {
            // Nobody listens once the model has gone: fine.
            let _ = send.send(made(&model));
        })
        .ok()
        .map(|_| landing)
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
    use dc_geometry::mesh::shapes;
    use dc_project::{MeshData, MeshModel, MeshUnits, ModelId, UpAxis};
    use std::sync::Arc;
    use std::time::Duration;

    /// A 20 mm cube as a model a file gave.
    fn block() -> Model {
        let cube = shapes::cube(20.0);
        #[allow(clippy::cast_possible_truncation, reason = "a file's f32")]
        let positions: Vec<[f32; 3]> = cube
            .mesh()
            .positions()
            .iter()
            .map(|p| [p.x as f32, p.y as f32, p.z as f32])
            .collect();
        Model {
            id: ModelId::new("m1"),
            name: "block".into(),
            source: None,
            shape: ModelShape::Mesh(MeshModel {
                units: MeshUnits::Mm,
                up: UpAxis::Z,
                flipped: false,
                turn_x_deg: 0.0,
                turn_y_deg: 0.0,
                data: Arc::new(MeshData::from_buffers(&positions, cube.mesh().triangles())),
            }),
            seen_from: dc_project::Face::Top,
        }
    }

    /// A small model is made where it is asked for and a large one is
    /// not: the bound is a number of triangles.
    #[test]
    fn a_models_size_says_where_it_is_made() {
        let block = block();
        assert_eq!(triangles(&block), 12);
        assert!(!is_large(&block));
        // The window's tests draw their models in the frame that asks:
        // the largest of them is 9 120 triangles.
        const { assert!(ON_THREAD_TRIANGLES >= 10_000) };
    }

    /// What a thread makes is what the window's thread would have: the
    /// same vertices, byte for byte, landed once.
    #[test]
    fn a_thread_makes_the_same_vertices() {
        let block = block();
        let here = made(&block).expect("a block has triangles");
        let landing = start(&block).expect("a thread starts");
        let there = landing
            .recv_timeout(Duration::from_secs(30))
            .expect("it lands")
            .expect("a block has triangles");
        assert_eq!(there, here);
        assert!(landing.recv_timeout(Duration::from_millis(50)).is_err());
    }
}
