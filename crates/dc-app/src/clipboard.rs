// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/platform/featureClipboard.ts

//! Cut, copy and paste of shapes (functional spec, capability 98).
//!
//! The clipboard is the app's, not the system's: it holds each copied
//! shape with its definition, so what was cut pastes after the project
//! has let its definition go, and it is kept when another project is
//! opened in the same window, so shapes carry from one project to
//! another. In the project they were copied from, pasted shapes are
//! cut by what cut the originals, with their tabs, and are linked copies
//! as the Linked Copies option says (phase 6, capability 127a); in
//! another they are shapes of their own, cut by nothing.
//!
//! A model (phase 7) is copied as a shape is, with the model its
//! definition names. Pasted where the project holds that model, the new
//! definition names it and nothing is embedded twice; pasted where it
//! does not (after a cut, or in another project), the model comes with
//! it, its payload shared, under an id the project has free, and keeps
//! its Top against that project's stock.
//!
//! As in PureCutCNC, what is pasted at a point has the middle of its
//! joint bounding box there (`featureClipboardAnchor`). Where it leaves
//! PureCutCNC: a hidden shape that is selected is copied too, and pasted
//! visible; a paste with no point lands 10 mm off the originals and
//! 10 mm further each time, and what was cut pastes first where it was.

use dc_geometry::{Point, Rect, Transform};
use dc_project::{FeatureDefinition, FeatureInstance, Model, ModelTab, OperationId, PlacedTab};

use crate::app::App;
use crate::command::Command;
use crate::error::CommandError;

/// How far a paste with no point lands from the originals, and from the
/// paste before it, along X and Y: a duplicate's offset.
pub const PASTE_OFFSET_MM: f64 = 10.0;

/// One copied shape: the instance as it was placed, with the definition
/// it placed, the model that definition names (phase 7), and what cut
/// it when it was copied (phase 6, capability 127a).
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// The shape's outlines and sizes.
    pub definition: FeatureDefinition,
    /// Its name, placement and marks.
    pub instance: FeatureInstance,
    /// The model the definition names (phase 7), for a project that
    /// does not hold it: where it was cut, and any other project.
    pub model: Option<ClipModel>,
    /// The operations whose targets held it, which a paste into the same
    /// project joins; none once another project is opened. For a model,
    /// the surface operations that cut it.
    pub operations: Vec<OperationId>,
    /// The Inlays whose boundary held it, likewise.
    pub boundaries: Vec<OperationId>,
    /// The tabs placed on it, which a paste carries to the pasted shape;
    /// none once another project is opened.
    pub tabs: Vec<PlacedTab>,
    /// The tabs on its model (two-sided functional spec, capability
    /// 163), which a paste carries to the pasted model into any project
    /// with two sides: they are the model's, not an operation's.
    pub model_tabs: Vec<ModelTab>,
}

/// A copied shape's model. Its payload is shared, not copied
/// (`dc_project::Model`'s `Arc`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClipModel {
    /// The model as its project held it.
    pub model: Model,
    /// The thickness of the stock it stood in, mm: a paste keeps the
    /// model's Top against the stock it lands in.
    pub thickness_mm: Option<f64>,
}

/// What was last cut or copied.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clipboard {
    clips: Vec<Clip>,
    /// The clips' joint bounding box as they were placed.
    bounds: Option<Rect>,
    /// How many offsets the next paste with no point lands from the
    /// originals: one after a copy, none after a cut, one more with each
    /// such paste.
    steps: u32,
    /// The project the clips were copied from, as [`App::replaced`]
    /// counted it: a paste into another carries no operation and no tab,
    /// and is never linked.
    project: u64,
}

impl Clipboard {
    /// The shapes held, in the Design Tree's order when they were copied.
    #[must_use]
    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// Whether nothing is held.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }
}

impl App {
    /// Whether **Paste** has something to paste.
    #[must_use]
    pub const fn can_paste(&self) -> bool {
        !self.clipboard.is_empty()
    }

    /// **Copy**: the selected shapes go to the clipboard, in the Design
    /// Tree's order. The project is not changed. Returns how many were
    /// copied; with no shape selected the clipboard keeps what it held.
    pub fn copy_selection(&mut self) -> usize {
        self.fill_clipboard(1)
    }

    /// **Cut**: the selected shapes go to the clipboard and leave the
    /// project, as Delete removes them, in one undo step.
    ///
    /// # Errors
    ///
    /// [`CommandError::NothingSelected`] with no shape selected, or the
    /// command's refusal; nothing changes, the clipboard included.
    pub fn cut_selection(&mut self) -> Result<String, CommandError> {
        let ids = self.selection().instances().to_vec();
        if ids.is_empty() {
            return Err(CommandError::NothingSelected);
        }
        let held = self.clipboard.clone();
        self.fill_clipboard(0);
        let ran = self.run(Command::CutInstances(ids));
        if ran.is_err() {
            self.clipboard = held;
        }
        ran
    }

    /// **Paste**: the clipboard's shapes as new shapes, selected, in one
    /// undo step: cut by the operations that cut what was copied, with
    /// its tabs, and linked copies of it as Linked Copies says, in the
    /// project they were copied from; shapes of their own, cut by
    /// nothing, in another (phase 6, capability 127a). With `at_mm`, the middle of what was
    /// copied goes there; with none, each lands [`PASTE_OFFSET_MM`] off
    /// where it was copied from, and that much further with each paste.
    ///
    /// # Errors
    ///
    /// [`CommandError::NothingToDo`] when the clipboard is empty, or the
    /// command's refusal; nothing changes.
    pub fn paste(&mut self, at_mm: Option<Point>) -> Result<String, CommandError> {
        let moved = match (at_mm, self.clipboard.bounds) {
            (Some(at), Some(bounds)) => {
                let centre_x = f64::midpoint(bounds.min.x, bounds.max.x);
                let centre_y = f64::midpoint(bounds.min.y, bounds.max.y);
                Transform::translate(at.x - centre_x, at.y - centre_y)
            }
            _ => {
                let off = PASTE_OFFSET_MM * f64::from(self.clipboard.steps);
                Transform::translate(off, off)
            }
        };
        // In another project the operations of the same ids are others,
        // and an outline of the same id is another shape.
        let here = self.clipboard.project == self.replaced();
        let clips: Vec<Clip> = self
            .clipboard
            .clips
            .iter()
            .map(|clip| Clip {
                instance: FeatureInstance {
                    transform: clip.instance.transform.then(moved),
                    ..clip.instance.clone()
                },
                model: clip.model.clone(),
                operations: if here {
                    clip.operations.clone()
                } else {
                    Vec::new()
                },
                boundaries: if here {
                    clip.boundaries.clone()
                } else {
                    Vec::new()
                },
                tabs: if here { clip.tabs.clone() } else { Vec::new() },
                model_tabs: clip.model_tabs.clone(),
                definition: clip.definition.clone(),
            })
            .collect();
        let link = if here {
            self.prefs().copy_link
        } else {
            crate::command::CopyLink::Own
        };
        let label = self.run(Command::PasteShapes { clips, link })?;
        if at_mm.is_none() {
            self.clipboard.steps = self.clipboard.steps.saturating_add(1);
        }
        Ok(label)
    }

    /// Fills the clipboard from the selection, the next paste with no
    /// point `steps` offsets off; how many shapes it took.
    fn fill_clipboard(&mut self, steps: u32) -> usize {
        let project = self.project();
        let selected = self.selection().instances();
        let clips: Vec<Clip> = project
            .instances
            .iter()
            .filter(|instance| selected.contains(&instance.id))
            .filter_map(|instance| {
                let definition = project.definitions.get(&instance.definition)?.clone();
                let model = definition
                    .model
                    .as_ref()
                    .and_then(|id| project.models.iter().find(|model| model.id == *id))
                    .map(|model| ClipModel {
                        model: model.clone(),
                        thickness_mm: project.stock.thickness_mm,
                    });
                let (operations, boundaries, tabs) = crate::command::cut_by(project, &instance.id);
                Some(Clip {
                    definition,
                    instance: instance.clone(),
                    model,
                    operations,
                    boundaries,
                    tabs,
                    model_tabs: crate::command::model_tabs_of(project, &instance.id),
                })
            })
            .collect();
        if clips.is_empty() {
            return 0;
        }
        let mut bounds: Option<Rect> = None;
        for clip in &clips {
            for profile in &clip.definition.profiles {
                let placed = clip
                    .instance
                    .transform
                    .apply_polyline(profile)
                    .ok()
                    .and_then(|outline| outline.bounds());
                bounds = match (bounds, placed) {
                    (Some(a), Some(b)) => Some(a.including(b.min).including(b.max)),
                    (a, b) => a.or(b),
                };
            }
        }
        let count = clips.len();
        self.clipboard = Clipboard {
            clips,
            bounds,
            steps,
            project: self.replaced(),
        };
        count
    }
}
