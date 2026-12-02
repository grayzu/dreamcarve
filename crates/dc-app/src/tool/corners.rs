// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Fillet or Chamfer tool (**Shape ▸ Fillet or Chamfer Corners…**;
//! functional capability 93, after the maintainer's request of
//! 2026-11-29): any corner of any shape, rounded or cut off straight on
//! the Viewport.
//!
//! The pointer near a corner of a visible shape whose outline can be
//! changed marks it; a click picks it alone, `Shift` adds it, and a click
//! on a picked corner unpicks it, on the same shape or on others. The
//! bar's **Corners** choice turns to every corner of the selected
//! shapes instead, which is where the tool starts when it is armed with
//! shapes selected (what **Fillet Corners…** did). The bar has **Fillet**
//! or **Chamfer** and the **Radius** or the **Distance**, and the outlines
//! as they would be made are previewed. **Done** or `Enter` cuts them
//! all in one undo step and returns to Select with the shapes cut
//! selected; `Escape` drops the picks, then leaves.
//!
//! What a cut makes is [`crate::edit::cut_corners`]'s: a shape that keeps
//! its sizes becomes a plain path in the same step, as a trimmed one
//! does. A corner between lines and arcs is cut; one beside a curve, or
//! one the size does not fit, cannot be (after the maintainer's testing,
//! 2026-11-30): the pointer over it marks it muted, the prompt (and so
//! the status bar) says why in words, and a click does not pick it. A
//! picked corner that a new size no longer fits stays picked, muted, and
//! the bar says how many and why where Done would be, Done waiting until
//! it fits. With All of selected, such corners are skipped, counted in
//! the bar before Done. The size's field is marked only for a size that
//! is no size.
//!
//! PureCutCNC's fillet and chamfer pick one corner of the sketch being
//! edited and drag its size out; this picks any number on any shapes,
//! written from the functional spec, as the Edit nodes tool's Fillet
//! and Chamfer are its corner geometry.

use dc_geometry::Point;

use super::{
    Adjust, Choice, ChoiceOption, Draft, Event, Key, NODE_HIT_PX, NodeMark, Reply, SizeField,
    SizeRow, ToolBar, ToolOption,
};
use crate::edit::{self, CornerCut, CornerRef, CutCorners};
use crate::strings::StrKey;
use crate::{App, CommandError, Selection, Tool, units};

/// Which corners the Fillet or Chamfer tool cuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CornerScope {
    /// The corners picked on the Viewport.
    #[default]
    Picked,
    /// Every corner of the selected shapes.
    All,
}

/// What the Fillet or Chamfer tool holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct CornerDraft {
    /// The corners picked, in the order they were.
    picked: Vec<CornerRef>,
    /// The corner under the pointer.
    hovered: Option<CornerRef>,
    /// Which corners Done cuts.
    scope: CornerScope,
}

impl App {
    /// The corner of a visible shape whose outline can be changed
    /// nearest project point `at`, within [`NODE_HIT_PX`].
    fn corner_at(&self, at: Point) -> Option<CornerRef> {
        let project = self.project();
        let px_per_mm = self.view().camera.px_per_mm;
        let mut best: Option<(CornerRef, f64)> = None;
        for shape in self.scene().shapes() {
            let Some(instance) = project.instances.iter().find(|i| i.id == shape.instance) else {
                continue;
            };
            if !edit::outline_editable(project, instance) {
                continue;
            }
            let Some(definition) = project.definitions.get(&instance.definition) else {
                continue;
            };
            for (path, p) in edit::editable_paths(definition).iter().enumerate() {
                for (node, n) in p.nodes().iter().enumerate() {
                    let gap_px = instance.transform.apply(n.point()).distance_to(at) * px_per_mm;
                    if gap_px > NODE_HIT_PX
                        || best.as_ref().is_some_and(|(_, best)| *best <= gap_px)
                        || !p.is_corner(node)
                    {
                        continue;
                    }
                    let corner = CornerRef {
                        instance: instance.id.clone(),
                        path,
                        node,
                    };
                    best = Some((corner, gap_px));
                }
            }
        }
        best.map(|(corner, _)| corner)
    }

    /// Where `corner` is placed, mm.
    fn corner_point(&self, corner: &CornerRef) -> Option<Point> {
        let project = self.project();
        let instance = project.instances.iter().find(|i| i.id == corner.instance)?;
        let definition = project.definitions.get(&instance.definition)?;
        let paths = edit::editable_paths(definition);
        let node = paths.get(corner.path)?.nodes().get(corner.node)?;
        Some(instance.transform.apply(node.point()))
    }

    /// The corners Done would cut: those picked, or every corner of the
    /// selected shapes.
    fn corners_asked(&self) -> Vec<CornerRef> {
        match self.tool.corners.scope {
            CornerScope::Picked => self.tool.corners.picked.clone(),
            CornerScope::All => self
                .selection()
                .instances()
                .iter()
                .filter_map(|id| edit::corners_of(self.project(), id).ok())
                .flatten()
                .collect(),
        }
    }

    /// Whether the bar's cut and size fit `corner`; why not when they do
    /// not (a corner on a curve, sides too short).
    fn corner_fits(&self, corner: &CornerRef) -> Result<(), String> {
        let prefs = self.prefs().adjust;
        let size_mm = prefs.value_mm(Adjust::FilletCorners, self.project().display_units);
        edit::corner_fit(
            self.project(),
            self.strings(),
            corner,
            prefs.corner_cut,
            size_mm,
        )
    }

    /// Why each picked corner the bar's cut and size do not fit does not:
    /// picked while they fitted, they stay picked, and Done waits.
    fn misfits(&self) -> Vec<String> {
        self.tool
            .corners
            .picked
            .iter()
            .filter_map(|corner| self.corner_fits(corner).err())
            .collect()
    }

    /// What Done would make now. Picked corners must all take the cut;
    /// with All of selected, those that cannot are skipped and counted.
    fn corners_made(&self) -> Result<CutCorners, CommandError> {
        let corners = self.corners_asked();
        let strings = self.strings();
        if corners.is_empty() {
            return Err(CommandError::NotAQuantity {
                text: String::new(),
                reason: strings.get(StrKey::CornersRefusedNone).to_owned(),
            });
        }
        if self.tool.corners.scope == CornerScope::Picked {
            let misfits = self.misfits();
            if let Some(first) = misfits.first() {
                return Err(CommandError::NotAQuantity {
                    text: String::new(),
                    reason: strings.fmt(
                        StrKey::CornersMisfit,
                        &[("count", &misfits.len().to_string()), ("reason", first)],
                    ),
                });
            }
        }
        let prefs = self.prefs().adjust;
        let size_mm = prefs.value_mm(Adjust::FilletCorners, self.project().display_units);
        edit::cut_corners(self.project(), strings, &corners, prefs.corner_cut, size_mm)
    }

    /// The field the size is typed in: a fillet's radius, a chamfer's
    /// distance.
    fn corner_field(&self) -> SizeField {
        match self.prefs().adjust.corner_cut {
            CornerCut::Fillet => SizeField::Radius,
            CornerCut::Chamfer => SizeField::Distance,
        }
    }

    /// Arms the tool on the selection: every corner of the selected
    /// shapes when there are any, else the corners to be picked.
    pub(super) fn begin_corners(&mut self) {
        self.tool.corners.scope = if self.selection().instances().is_empty() {
            CornerScope::Picked
        } else {
            CornerScope::All
        };
        self.refresh_corners_draft();
    }

    /// Hands `event` to the Fillet or Chamfer tool.
    pub(super) fn corners_event(&mut self, event: Event) -> Reply {
        let reply = match event {
            Event::Move(pointer) => {
                self.tool.pointer = Some(pointer);
                self.tool.corners.hovered = self.corner_at(pointer.at_mm);
                Reply::default()
            }
            Event::Leave => {
                self.tool.pointer = None;
                self.tool.corners.hovered = None;
                Reply::default()
            }
            Event::Press(pointer) => {
                self.tool.pointer = Some(pointer);
                self.pick_corner(pointer.at_mm, pointer.shift);
                Reply::default()
            }
            Event::Key(Key::Escape) => {
                let draft = &mut self.tool.corners;
                if draft.scope == CornerScope::Picked && !draft.picked.is_empty() {
                    draft.picked.clear();
                } else {
                    self.arm(Tool::Select);
                    return Reply::default();
                }
                Reply::default()
            }
            Event::Key(Key::Enter) | Event::Done => return self.cut_picked_corners(),
            Event::Field { field, text } => {
                self.type_corner_size(field, &text);
                Reply::default()
            }
            Event::Option(ToolOption::CornerCut(cut)) => {
                self.prefs_mut().adjust.corner_cut = cut;
                self.hold_modify(super::Modify::of_cut(cut));
                self.tool.problems.clear();
                Reply::default()
            }
            Event::Option(ToolOption::CornerScope(scope)) => {
                self.tool.corners.scope = scope;
                Reply::default()
            }
            _ => Reply::default(),
        };
        self.refresh_corners_draft();
        reply
    }

    /// A click at `at`: the corner there picked alone, or with `add`
    /// beside those picked; a picked one unpicked. A corner the cut does
    /// not fit is not picked: the bar says why. A click on no corner
    /// drops the picks, unless `add`.
    fn pick_corner(&mut self, at: Point, add: bool) {
        let hit = self.corner_at(at);
        let fits = hit
            .as_ref()
            .is_some_and(|corner| self.corner_fits(corner).is_ok());
        let draft = &mut self.tool.corners;
        let Some(corner) = hit else {
            if !add {
                draft.picked.clear();
            }
            return;
        };
        if let Some(index) = draft.picked.iter().position(|c| *c == corner) {
            draft.picked.remove(index);
            draft.scope = CornerScope::Picked;
            return;
        }
        if !fits {
            return;
        }
        draft.scope = CornerScope::Picked;
        if add {
            draft.picked.push(corner);
        } else {
            draft.picked = vec![corner];
        }
    }

    /// Done: the corners cut, one undo step; the tool is put down with
    /// the shapes cut selected.
    fn cut_picked_corners(&mut self) -> Reply {
        let made = match self.corners_made() {
            Ok(made) => made,
            Err(error) => {
                return Reply {
                    ran: None,
                    refused: Some(error.to_string()),
                };
            }
        };
        let note = made
            .reason
            .as_ref()
            .filter(|_| made.left > 0)
            .map(|reason| {
                self.strings().fmt(
                    StrKey::CornersLeft,
                    &[("count", &made.left.to_string()), ("reason", reason)],
                )
            });
        match self.run(made.command) {
            Ok(label) => {
                self.arm(Tool::Select);
                self.select(Selection::Instances(made.shapes));
                Reply {
                    ran: Some(label),
                    refused: note,
                }
            }
            Err(error) => Reply {
                ran: None,
                refused: Some(error.to_string()),
            },
        }
    }

    /// A size typed in the bar: kept, or refused at its field.
    fn type_corner_size(&mut self, field: SizeField, text: &str) {
        self.tool.problems.remove(&field);
        if field != self.corner_field() || text.trim().is_empty() {
            return;
        }
        match self.read_size(field, text) {
            Ok(value) if value > 0.0 => {
                let prefs = &mut self.prefs_mut().adjust;
                match prefs.corner_cut {
                    CornerCut::Fillet => prefs.fillet_mm = Some(value),
                    CornerCut::Chamfer => prefs.chamfer_mm = Some(value),
                }
            }
            Ok(_) => {
                let problem = self
                    .strings()
                    .get(StrKey::DrawProblemNotPositive)
                    .to_owned();
                self.tool.problems.insert(field, problem);
            }
            Err(problem) => {
                self.tool.problems.insert(field, problem);
            }
        }
    }

    /// What the tool draws: a mark on each corner Done would cut and on
    /// the one under the pointer, and the outlines as they would be made.
    pub(super) fn refresh_corners_draft(&mut self) {
        // Picks on a shape that is gone, or changed under them (an undo),
        // are dropped.
        let picked = std::mem::take(&mut self.tool.corners.picked);
        let still: Vec<CornerRef> = picked
            .into_iter()
            .filter(|corner| self.is_corner_now(corner))
            .collect();
        self.tool.corners.picked = still;
        let mut draft = Draft::default();
        let asked = self.corners_asked();
        let picking = self.tool.corners.scope == CornerScope::Picked;
        // A corner the cut does not fit is drawn muted: a picked one stays
        // picked; one of All of selected is skipped.
        for corner in &asked {
            if let Some(at_mm) = self.corner_point(corner) {
                let blocked = self.corner_fits(corner).is_err();
                draft.nodes.push(NodeMark {
                    at_mm,
                    selected: picking || !blocked,
                    smooth: false,
                    blocked,
                });
            }
        }
        if let Some(hovered) = &self.tool.corners.hovered
            && !asked.contains(hovered)
            && let Some(at_mm) = self.corner_point(hovered)
        {
            draft.nodes.push(NodeMark {
                at_mm,
                selected: false,
                smooth: false,
                blocked: self.corner_fits(hovered).is_err(),
            });
        }
        if let Ok(made) = self.corners_made() {
            draft.outlines = made.preview;
        }
        self.tool.draft = draft;
    }

    /// Whether `corner` is still a corner of its shape.
    fn is_corner_now(&self, corner: &CornerRef) -> bool {
        let project = self.project();
        project
            .instances
            .iter()
            .find(|i| i.id == corner.instance)
            .and_then(|instance| project.definitions.get(&instance.definition))
            .is_some_and(|definition| {
                edit::editable_paths(definition)
                    .get(corner.path)
                    .is_some_and(|p| p.is_corner(corner.node))
            })
    }

    /// The corners picked, in the order they were.
    #[must_use]
    pub fn picked_corners(&self) -> &[CornerRef] {
        &self.tool.corners.picked
    }

    /// The tool bar for the Fillet or Chamfer tool.
    pub(super) fn corners_bar(&self) -> ToolBar {
        let strings = self.strings();
        let units = self.project().display_units;
        let prefs = self.prefs().adjust;
        let draft = &self.tool.corners;
        let field = self.corner_field();
        let made = self.corners_made();
        // Over a corner the cut does not fit, the prompt says why, and
        // the status bar with it.
        let hovered_misfit = draft
            .hovered
            .as_ref()
            .and_then(|corner| self.corner_fits(corner).err());
        let prompt = match (draft.scope, hovered_misfit) {
            (_, Some(why)) => why,
            (CornerScope::All, None) if self.selection().instances().is_empty() => {
                strings.get(StrKey::AdjustPromptSelect).to_owned()
            }
            (CornerScope::All, None) => strings.get(StrKey::CornersPromptAll).to_owned(),
            (CornerScope::Picked, None) if draft.picked.is_empty() => {
                strings.get(StrKey::CornersPromptPick).to_owned()
            }
            (CornerScope::Picked, None) => strings.fmt(
                StrKey::CornersPromptPicked,
                &[("count", &draft.picked.len().to_string())],
            ),
        };
        let choice = |label: StrKey,
                      help: StrKey,
                      options: [(StrKey, ToolOption); 2],
                      chosen: &ToolOption| Choice {
            label: strings.get(label).to_owned(),
            help: strings.get(help).to_owned(),
            list: false,
            selected: options
                .iter()
                .position(|(_, option)| option == chosen)
                .unwrap_or(0),
            options: options
                .into_iter()
                .map(|(label, option)| ChoiceOption {
                    label: strings.get(label).to_owned(),
                    option,
                })
                .collect(),
        };
        let choices = vec![
            choice(
                StrKey::CornersCut,
                StrKey::CornersCutHelp,
                [
                    (
                        StrKey::CornersCutFillet,
                        ToolOption::CornerCut(CornerCut::Fillet),
                    ),
                    (
                        StrKey::CornersCutChamfer,
                        ToolOption::CornerCut(CornerCut::Chamfer),
                    ),
                ],
                &ToolOption::CornerCut(prefs.corner_cut),
            ),
            choice(
                StrKey::CornersWhich,
                StrKey::CornersWhichHelp,
                [
                    (
                        StrKey::CornersWhichPicked,
                        ToolOption::CornerScope(CornerScope::Picked),
                    ),
                    (
                        StrKey::CornersWhichAll,
                        ToolOption::CornerScope(CornerScope::All),
                    ),
                ],
                &ToolOption::CornerScope(draft.scope),
            ),
        ];
        // What Done would leave, or what stands in its way, said in the
        // bar where Done is (capability 81): the field's own mark is for
        // a size that is no size.
        let note = match &made {
            Ok(made) if made.left > 0 => made.reason.as_ref().map(|reason| {
                strings.fmt(
                    StrKey::CornersSkipped,
                    &[("count", &made.left.to_string()), ("reason", reason)],
                )
            }),
            Ok(_) => None,
            Err(_) if self.corners_asked().is_empty() => None,
            Err(error) => Some(error.to_string()),
        };
        let help = match prefs.corner_cut {
            CornerCut::Fillet => StrKey::CornersRadiusHelp,
            CornerCut::Chamfer => StrKey::CornersDistanceHelp,
        };
        ToolBar {
            readings: Vec::new(),
            tool: Tool::Adjust(Adjust::FilletCorners),
            prompt,
            fields: vec![SizeRow {
                field,
                label: strings.get(field.label()).to_owned(),
                help: strings.get(help).to_owned(),
                text: units::field_text(prefs.value_mm(Adjust::FilletCorners, units), units),
                quantity: field.quantity(),
                pinned: false,
                problem: self.tool.problems.get(&field).cloned(),
                option: true,
            }],
            choices,
            actions: Vec::new(),
            note,
            can_finish: made.is_ok(),
            text: None,
        }
    }
}
