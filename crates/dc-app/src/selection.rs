// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The selection (`docs/specs/phase-4/design.md`, "Data model → dc-app"):
//! instances, tabs, or one operation. View state, not project state
//! (functional spec, capability 52): selecting is never an undo step. When
//! a snapshot drops what was selected, the selection drops it too.
//!
//! Pictures are selected too (slice 15, #544; capability 57):
//! [`Selection::Bitmaps`], read through [`crate::App::selected_pictures`]
//! and changed by a click ([`Selection::clicked`] on a [`Hit::Bitmap`],
//! [`pictures_clicked`]) or a marquee ([`Selection::boxed_pictures`]).
//! They were selected alone, as tabs are, until the maintainer's testing
//! of 2026-11-29 ("a user should be able to select them all and modify
//! them together"; capability 58b): shapes and pictures are now one
//! selection, [`Selection::Mixed`], which Shift and Ctrl/⌘ build across
//! the two kinds ([`Selection::clicked`]) and a marquee takes at once
//! ([`Selection::boxed_items`]). What acts on both is [`crate::items`].

use dc_project::{BitmapId, InstanceId, OperationId, Project, TabId};

use crate::viewport::pick::Hit;

/// How a click on the Viewport changes the selection (functional spec,
/// capability 75; `experience.md`, section 8, "Selection").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// A plain click: the hit alone, or nothing.
    Replace,
    /// Shift-click: the hit added.
    Add,
    /// Ctrl/⌘-click: the hit in or out.
    Toggle,
}

/// `selected` after a click on `id`: it alone, it added, or it in or out,
/// in selection order.
fn clicked_among<T: Clone + PartialEq>(selected: &[T], id: &T, mode: ClickMode) -> Vec<T> {
    let mut ids = selected.to_vec();
    match mode {
        ClickMode::Replace => ids = vec![id.clone()],
        ClickMode::Add => {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ClickMode::Toggle => {
            if ids.contains(id) {
                ids.retain(|i| i != id);
            } else {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// The selected pictures after a click on picture `id`, on its row or on
/// the Viewport (capability 57): it alone, added with Shift, or in or out
/// with Ctrl/⌘, as [`Selection::clicked`] treats a shape.
#[must_use]
pub fn pictures_clicked(selected: &[BitmapId], id: &BitmapId, mode: ClickMode) -> Vec<BitmapId> {
    clicked_among(selected, id, mode)
}

/// What the panels and the Viewport act on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Selection {
    /// Nothing.
    #[default]
    Nothing,
    /// One or more instances, in selection order.
    Instances(Vec<InstanceId>),
    /// One or more placed tabs.
    Tabs(Vec<TabId>),
    /// One operation (the Operations list's row).
    Operation(OperationId),
    /// One or more pictures, in selection order (capability 57).
    Bitmaps(Vec<BitmapId>),
    /// Shapes and pictures selected together, each kind in selection
    /// order (capability 58b, 2026-11-29). Neither list is empty:
    /// [`Selection::of_items`] makes [`Selection::Instances`] or
    /// [`Selection::Bitmaps`] when one is, so those two still mean one
    /// kind alone.
    Mixed {
        /// The shapes.
        instances: Vec<InstanceId>,
        /// The pictures.
        bitmaps: Vec<BitmapId>,
    },
}

impl Selection {
    /// The selected instances, alone or with pictures; or none.
    #[must_use]
    pub fn instances(&self) -> &[InstanceId] {
        match self {
            Self::Instances(ids) | Self::Mixed { instances: ids, .. } => ids,
            _ => &[],
        }
    }

    /// The selected pictures, alone or with shapes; or none.
    #[must_use]
    pub fn bitmaps(&self) -> &[BitmapId] {
        match self {
            Self::Bitmaps(ids) | Self::Mixed { bitmaps: ids, .. } => ids,
            _ => &[],
        }
    }

    /// The selection of the shapes `instances` and the pictures
    /// `bitmaps`: both together, the one kind that has some alone, or
    /// nothing (capability 58b).
    #[must_use]
    pub fn of_items(instances: Vec<InstanceId>, bitmaps: Vec<BitmapId>) -> Self {
        match (instances.is_empty(), bitmaps.is_empty()) {
            (true, true) => Self::Nothing,
            (false, true) => Self::Instances(instances),
            (true, false) => Self::Bitmaps(bitmaps),
            (false, false) => Self::Mixed { instances, bitmaps },
        }
    }

    /// The selection after a click that changed its shapes to `ids`: a
    /// plain click's are alone; Shift's and Ctrl/⌘'s keep the pictures
    /// selected (capability 58b).
    fn with_instances(&self, ids: Vec<InstanceId>, mode: ClickMode) -> Self {
        match mode {
            ClickMode::Replace => Self::of_items(ids, Vec::new()),
            ClickMode::Add | ClickMode::Toggle => Self::of_items(ids, self.bitmaps().to_vec()),
        }
    }

    /// Whether nothing is selected.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Nothing => true,
            Self::Instances(ids) => ids.is_empty(),
            Self::Tabs(ids) => ids.is_empty(),
            Self::Operation(_) => false,
            Self::Bitmaps(ids) => ids.is_empty(),
            Self::Mixed { instances, bitmaps } => instances.is_empty() && bitmaps.is_empty(),
        }
    }

    /// A selection of the pictures `ids`, or nothing when there are none.
    #[must_use]
    pub fn of_bitmaps(ids: Vec<BitmapId>) -> Self {
        if ids.is_empty() {
            Self::Nothing
        } else {
            Self::Bitmaps(ids)
        }
    }

    /// The selection after a click that hit `hit`. A plain click on
    /// nothing clears; Shift or Ctrl on nothing keeps what there is. Adding
    /// or toggling an instance to a selection of tabs or an operation
    /// starts an instance selection. A shape on the male inlay board
    /// selects its Inlay, whatever the modifier (capability 72). A plain
    /// click on a shape or a picture selects it alone; Shift adds and
    /// Ctrl/⌘ toggles it among the shapes and pictures selected, which
    /// stay (capability 58b; until 2026-11-29 a picture was selected among
    /// pictures only, as a tab among tabs).
    #[must_use]
    pub fn clicked(&self, hit: &Hit, mode: ClickMode) -> Self {
        if let Hit::MaleBoardShape(op) = hit {
            return Self::Operation(op.clone());
        }
        if let Hit::Tab(tab) = hit {
            return self.tab_clicked(tab, mode);
        }
        if let Hit::Bitmap(id) = hit {
            let bitmaps = pictures_clicked(self.bitmaps(), id, mode);
            return match mode {
                ClickMode::Replace => Self::of_bitmaps(bitmaps),
                ClickMode::Add | ClickMode::Toggle => {
                    Self::of_items(self.instances().to_vec(), bitmaps)
                }
            };
        }
        // A toolpath opens its operation in the editor (`App::edit`);
        // the shapes stay selected (#576).
        if let Hit::Toolpath(_) = hit {
            return self.clone();
        }
        let Hit::Instance(id) = hit else {
            return match mode {
                ClickMode::Replace => Self::Nothing,
                ClickMode::Add | ClickMode::Toggle => self.clone(),
            };
        };
        self.with_instances(clicked_among(self.instances(), id, mode), mode)
    }

    /// [`Selection::clicked`] on the Viewport, where a click on a shape
    /// of a group is a click on the group (phase 5, capability 99;
    /// CONTEXT: Group): its shapes are selected alone, added, or, with a
    /// toggle, taken out when every one was selected and added when not.
    #[must_use]
    pub fn clicked_in(&self, project: &Project, hit: &Hit, mode: ClickMode) -> Self {
        let Hit::Instance(id) = hit else {
            return self.clicked(hit, mode);
        };
        let members = crate::tree::with_groups(project, std::slice::from_ref(id));
        if members.len() < 2 {
            return self.clicked(hit, mode);
        }
        let held = self.instances();
        let ids: Vec<InstanceId> = match mode {
            ClickMode::Replace => members,
            ClickMode::Toggle if members.iter().all(|member| held.contains(member)) => held
                .iter()
                .filter(|id| !members.contains(id))
                .cloned()
                .collect(),
            ClickMode::Add | ClickMode::Toggle => {
                let mut ids = held.to_vec();
                for member in members {
                    if !ids.contains(&member) {
                        ids.push(member);
                    }
                }
                ids
            }
        };
        self.with_instances(ids, mode)
    }

    /// [`Selection::boxed`] on the Viewport: a marquee that touches a
    /// shape of a group takes the group.
    #[must_use]
    pub fn boxed_in(&self, project: &Project, ids: &[InstanceId], mode: ClickMode) -> Self {
        self.boxed(&crate::tree::with_groups(project, ids), mode)
    }

    /// The selected placed tabs, or none.
    #[must_use]
    pub fn tabs(&self) -> &[TabId] {
        match self {
            Self::Tabs(ids) => ids,
            _ => &[],
        }
    }

    /// The selection after a click on placed tab `tab` (slice 17): it
    /// alone, added, or toggled, as an instance is. Adding or toggling a
    /// tab to a selection of anything else starts a tab selection.
    fn tab_clicked(&self, tab: &TabId, mode: ClickMode) -> Self {
        let ids = clicked_among(self.tabs(), tab, mode);
        if ids.is_empty() {
            Self::Nothing
        } else {
            Self::Tabs(ids)
        }
    }

    /// The selection after a marquee took `ids`: those alone, those added,
    /// or each toggled, as [`Selection::clicked`] treats one.
    #[must_use]
    pub fn boxed(&self, ids: &[InstanceId], mode: ClickMode) -> Self {
        match mode {
            ClickMode::Replace if ids.is_empty() => Self::Nothing,
            ClickMode::Replace => Self::Instances(ids.to_vec()),
            ClickMode::Add | ClickMode::Toggle => ids.iter().fold(self.clone(), |sel, id| {
                sel.clicked(&Hit::Instance(id.clone()), mode)
            }),
        }
    }

    /// The selection after a marquee took the pictures `ids` and no
    /// shape: those alone, those added, or each toggled.
    #[must_use]
    pub fn boxed_pictures(&self, ids: &[BitmapId], mode: ClickMode) -> Self {
        match mode {
            ClickMode::Replace => Self::of_bitmaps(ids.to_vec()),
            ClickMode::Add | ClickMode::Toggle => ids.iter().fold(self.clone(), |sel, id| {
                sel.clicked(&Hit::Bitmap(id.clone()), mode)
            }),
        }
    }

    /// The selection after a marquee on the Viewport touched the shapes
    /// `instances` and the pictures `bitmaps` (capability 58b; until
    /// 2026-11-29 it took pictures only where it touched no shape): both
    /// alone, a shape of a group taking its group; both added; or each
    /// toggled.
    #[must_use]
    pub fn boxed_items(
        &self,
        project: &Project,
        instances: &[InstanceId],
        bitmaps: &[BitmapId],
        mode: ClickMode,
    ) -> Self {
        let instances = crate::tree::with_groups(project, instances);
        match mode {
            ClickMode::Replace => Self::of_items(instances, bitmaps.to_vec()),
            ClickMode::Add | ClickMode::Toggle => {
                self.boxed(&instances, mode).boxed_pictures(bitmaps, mode)
            }
        }
    }

    /// Drops whatever `project` no longer has; an emptied selection is
    /// [`Selection::Nothing`].
    pub(crate) fn retain_existing(&mut self, project: &Project) {
        match self {
            Self::Nothing => {}
            Self::Instances(ids) => {
                ids.retain(|id| project.instances.iter().any(|i| i.id == *id));
            }
            Self::Tabs(ids) => ids.retain(|id| project.tabs.iter().any(|t| t.id == *id)),
            Self::Operation(id) => {
                if !project.operations.iter().any(|o| o.id() == id) {
                    *self = Self::Nothing;
                }
            }
            Self::Bitmaps(ids) => {
                ids.retain(|id| project.bitmaps.iter().any(|b| b.id == *id));
            }
            Self::Mixed { instances, bitmaps } => {
                instances.retain(|id| project.instances.iter().any(|i| i.id == *id));
                bitmaps.retain(|id| project.bitmaps.iter().any(|b| b.id == *id));
                *self = Self::of_items(std::mem::take(instances), std::mem::take(bitmaps));
            }
        }
        if self.is_empty() {
            *self = Self::Nothing;
        }
    }
}
