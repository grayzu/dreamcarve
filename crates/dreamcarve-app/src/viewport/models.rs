// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Models on the Viewport (phase 7 functional spec, capability 133;
//! `docs/specs/phase-7/design.md`, "Algorithms → Seeing a model"): each
//! visible instance of a model is its picture from above, a textured
//! quad over the model's own box, placed by the instance's transform
//! and drawn by the picture pipeline under the shapes ([`quads`]). A
//! mesh's picture is its shade, tinted between `model.tint.low` and
//! `model.tint.high` by each pixel's height where it is drawn, so a
//! change of theme tints it again without making it again; a
//! heightmap's is its own gray.
//!
//! A picture is `dc_job::model::top_view`'s, which reads the whole
//! model, so it is made on a thread of its own, once for a model's
//! geometry, and kept by `Model::key` ([`Views`]): moving, hiding or
//! copying an instance makes nothing again, and linked copies share one.
//! Until it lands the instance is its outline alone.
//!
//! The outline, the selection and the handles are the shape's, like any
//! other instance's: nothing of them is here.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use dc_app::scene::SceneModel;
use dc_job::model::{TOP_VIEW_MAX_PX, TopView, top_view};
use dc_project::Grayscale;

use super::renderer::{self, MipLevel, PictureQuad, PictureTint};
use crate::shell::theme::Palette;

/// A model's picture as the renderer takes it: shared with each frame's
/// quads, never copied for one.
#[derive(Debug)]
struct Made {
    /// The rectangle of definition space the picture covers, mm.
    plan: dc_geometry::Rect,
    shade: Arc<Grayscale>,
    mips: Arc<Vec<MipLevel>>,
    /// A mesh's heights, which tint it.
    heights: Option<Arc<Grayscale>>,
}

impl Made {
    fn of(view: TopView) -> Self {
        Self {
            plan: view.plan,
            mips: Arc::new(renderer::mips(&view.shade)),
            shade: Arc::new(view.shade),
            heights: view.heights.map(Arc::new),
        }
    }
}

/// A model's picture, made or on its way.
#[derive(Debug)]
enum View {
    Ready(Arc<Made>),
    Building(Receiver<Option<Made>>),
    /// The model could not be read: validation says why, and nothing is
    /// drawn but its outline.
    Failed,
}

/// The pictures of the Scene's models, by [`dc_project::Model::key`]:
/// made once each, and dropped with the model.
#[derive(Debug, Default)]
pub(super) struct Views {
    views: BTreeMap<u64, View>,
}

impl Views {
    /// Starts the picture of each visible model of `models` that has
    /// none, takes those that have landed, and forgets those of models
    /// that have gone. Returns whether one is still being made, so the
    /// caller looks again soon.
    pub(super) fn follow(&mut self, models: &[SceneModel]) -> bool {
        self.views
            .retain(|key, _| models.iter().any(|model| model.key == *key));
        let mut building = false;
        for model in models.iter().filter(|model| model.visible) {
            let view = self
                .views
                .remove(&model.key)
                .unwrap_or_else(|| start(model));
            let view = match view {
                View::Building(landing) => match landing.try_recv() {
                    Ok(Some(made)) => View::Ready(Arc::new(made)),
                    Ok(None) | Err(TryRecvError::Disconnected) => View::Failed,
                    Err(TryRecvError::Empty) => View::Building(landing),
                },
                other => other,
            };
            building |= matches!(view, View::Building(_));
            self.views.insert(model.key, view);
        }
        building
    }

    /// How many models' pictures are made: what the Viewport can draw.
    pub(super) fn ready(&self) -> usize {
        self.views
            .values()
            .filter(|view| matches!(view, View::Ready(_)))
            .count()
    }

    /// Whether a picture is still being made.
    pub(super) fn building(&self) -> bool {
        self.views
            .values()
            .any(|view| matches!(view, View::Building(_)))
    }

    fn of(&self, key: u64) -> Option<&Arc<Made>> {
        match self.views.get(&key) {
            Some(View::Ready(made)) => Some(made),
            _ => None,
        }
    }
}

/// The picture of `model`, made on a thread of its own: it reads every
/// triangle of a mesh.
fn start(model: &SceneModel) -> View {
    let (send, landing) = mpsc::channel();
    // The model's geometry is behind an `Arc`: this copies none of it.
    let model = model.model.clone();
    let spawned = std::thread::Builder::new()
        .name("dreamcarve-model-view".to_owned())
        .spawn(move || {
            let made = top_view(&model, TOP_VIEW_MAX_PX).ok().map(Made::of);
            // Nobody listens once the model has gone: fine.
            let _ = send.send(made);
        });
    if spawned.is_ok() {
        View::Building(landing)
    } else {
        View::Failed
    }
}

/// A colour as the picture shader takes it: sRGB, 0 to 1.
fn rgb(colour: eframe::egui::Color32) -> [f32; 3] {
    [
        f32::from(colour.r()) / 255.0,
        f32::from(colour.g()) / 255.0,
        f32::from(colour.b()) / 255.0,
    ]
}

/// The key of a model's heights texture: its picture's, changed, so the
/// two are two textures.
const fn heights_key(key: u64) -> u64 {
    key ^ 0x9e37_79b9_7f4a_7c15
}

/// The frame's model quads, bottom first: every visible instance of a
/// model whose picture is made, over the picture's rectangle of
/// definition space, placed by the instance's transform.
pub(super) fn quads(models: &[SceneModel], views: &Views, palette: &Palette) -> Vec<PictureQuad> {
    models
        .iter()
        .filter(|model| model.visible)
        .filter_map(|model| {
            let made = views.of(model.key)?;
            let plan = made.plan;
            Some(PictureQuad {
                key: model.key,
                pixels: Arc::clone(&made.shade),
                mips: Some(Arc::clone(&made.mips)),
                rect_mm: [
                    renderer::gpu_f32(plan.min.x),
                    renderer::gpu_f32(plan.min.y),
                    renderer::gpu_f32(plan.max.x),
                    renderer::gpu_f32(plan.max.y),
                ],
                opacity: 1.0,
                placement: model.transform.coeffs().map(renderer::gpu_f32),
                tint: made.heights.as_ref().map(|heights| PictureTint {
                    key: heights_key(model.key),
                    heights: Arc::clone(heights),
                    low: rgb(palette.model_tint_low),
                    high: rgb(palette.model_tint_high),
                }),
            })
        })
        .collect()
}
