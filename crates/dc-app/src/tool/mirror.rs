// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/slices/pendingActionsSlice.ts
//   src/components/canvas/SketchCanvas.tsx

//! **Arrange ▸ Mirror…** as a mode of the Viewport (functional spec,
//! phase 5, capability 98c; added 2026-11-29, after the maintainer's
//! request): PureCutCNC's pending mirror, whose first click is the
//! line's first point and whose second, previewed as the pointer moves,
//! mirrors. The bar adds what upstream has not: the point typed as X
//! and Y, an Angle typed so one click gives the line, the quick
//! Vertical and Horizontal through the selection's origin, and Keep or
//! Move ([`crate::mirror::mirror`] makes the command).
//!
//! A click is taken on its release, not its press: the mirror hands the
//! Viewport back to Select, and a release left over would reach Select
//! as a click of its own.

use dc_geometry::{Point, Polyline, Vertex};

use super::draw::angle_text;
use super::{
    Adjust, BarAction, Choice, ChoiceOption, Draft, Event, Key, NodeAction, Reply, SizeField,
    SizeRow, Tool, ToolBar, ToolOption,
};
use crate::app::App;
use crate::arrange::Disabled;
use crate::command::selection_bounds;
use crate::mirror::{self, Line, Quick};
use crate::strings::StrKey;
use crate::units;

/// How far the dashed line runs past what it is drawn across, a share
/// of its length.
const LINE_MARGIN: f64 = 0.1;

/// How far the Mirror tool has got.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct MirrorDraft {
    /// The line's first point, clicked or typed, mm.
    first: Option<Point>,
    /// Where the button went down, snapped, mm: its release takes it.
    pressed: Option<Point>,
}

impl App {
    /// Where the pointer would put a point now, snapped; the first
    /// point is the reference, and the selection's own nodes are
    /// targets.
    fn mirror_pointer(&self) -> Option<Point> {
        let pointer = self.tool.pointer?;
        Some(self.snap_at(&pointer, self.tool.mirror.first, &[]).at_mm)
    }

    /// The typed angle, degrees, when one is.
    fn mirror_angle(&self) -> Option<f64> {
        self.tool.pins.get(&SizeField::Angle).copied()
    }

    /// The line the bar reads now: through the first point (or the
    /// pointer) at the typed angle, else from the first point to the
    /// pointer.
    fn mirror_line(&self) -> Option<Line> {
        let first = self.tool.mirror.first;
        if let Some(angle_deg) = self.mirror_angle() {
            return Line::through(first.or_else(|| self.mirror_pointer())?, angle_deg);
        }
        Line::new(first?, self.mirror_pointer()?)
    }

    /// Why the selection cannot be mirrored, when it cannot: the flips'
    /// reason.
    fn mirror_disabled(&self) -> Option<Disabled> {
        crate::arrange::disabled(
            self.project(),
            self.selection().instances(),
            self.selected_pictures().len(),
        )
    }

    /// Mirrors the selection about `line` and hands back to Select; or
    /// says why not, the tool still armed.
    fn run_mirror(&mut self, line: Line) -> Reply {
        let made = mirror::mirror(
            self.project(),
            self.selection().instances(),
            self.selected_pictures().len(),
            line,
            self.prefs().adjust.mirror_keep_original,
            self.tool.copy_link,
        );
        let arranged = match made {
            Ok(arranged) => arranged,
            Err(why) => {
                return Reply {
                    ran: None,
                    refused: Some(self.strings().get(why.reason()).to_owned()),
                };
            }
        };
        match self.run(arranged.command) {
            Ok(label) => {
                // What was made is selected; the mode is over.
                self.arm(Tool::Select);
                Reply {
                    ran: Some(label),
                    refused: mirror::locked_message(self.strings(), &arranged.locked),
                }
            }
            Err(error) => Reply {
                ran: None,
                refused: Some(error.to_string()),
            },
        }
    }

    /// Hands `event` to the Mirror mode.
    pub(super) fn mirror_event(&mut self, event: Event) -> Reply {
        let reply = match event {
            Event::Key(Key::Escape) => {
                // The first point goes back, then the tool.
                if self.tool.mirror.first.is_some() {
                    self.tool.mirror = MirrorDraft::default();
                    self.tool.pins.remove(&SizeField::X);
                    self.tool.pins.remove(&SizeField::Y);
                    Reply::default()
                } else {
                    self.arm(Tool::Select);
                    return Reply::default();
                }
            }
            Event::Key(Key::Enter) | Event::Done => match self.mirror_line() {
                Some(line) => self.run_mirror(line),
                None => Reply::default(),
            },
            Event::Node(NodeAction::Mirror(quick)) => self.quick_mirror(quick),
            Event::Press(pointer) => {
                self.tool.pointer = Some(pointer);
                let at = self.snap_at(&pointer, self.tool.mirror.first, &[]).at_mm;
                self.tool.mirror.pressed = Some(at);
                Reply::default()
            }
            Event::Release(pointer) => {
                self.tool.pointer = Some(pointer);
                self.mirror_release()
            }
            Event::Move(pointer) => {
                self.tool.pointer = Some(pointer);
                Reply::default()
            }
            Event::Leave => {
                self.tool.pointer = None;
                Reply::default()
            }
            Event::Field { field, text } => {
                self.type_mirror(field, &text);
                Reply::default()
            }
            Event::Option(ToolOption::KeepOriginal(keep)) => {
                self.prefs_mut().adjust.mirror_keep_original = keep;
                Reply::default()
            }
            Event::Option(ToolOption::LinkedCopies(linked)) => {
                // For this mirror alone: the option is left.
                self.tool.copy_link = crate::command::CopyLink::from_linked(linked);
                Reply::default()
            }
            _ => Reply::default(),
        };
        if self.tool.tool == Tool::Adjust(Adjust::Mirror) {
            self.refresh_mirror_draft();
        }
        reply
    }

    /// A click's release: the line's first point, or, with one, or with
    /// an angle typed, the mirror.
    fn mirror_release(&mut self) -> Reply {
        let Some(at) = self.tool.mirror.pressed.take() else {
            return Reply::default();
        };
        if let Some(angle_deg) = self.mirror_angle() {
            return Line::through(at, angle_deg)
                .map_or_else(Reply::default, |line| self.run_mirror(line));
        }
        match self.tool.mirror.first {
            None => {
                self.tool.mirror.first = Some(at);
                Reply::default()
            }
            // A second click on the first point is no line, and waits.
            Some(first) => {
                Line::new(first, at).map_or_else(Reply::default, |line| self.run_mirror(line))
            }
        }
    }

    /// The bar's Vertical or Horizontal: at once, through the
    /// selection's origin.
    fn quick_mirror(&mut self, quick: Quick) -> Reply {
        if let Some(why) = self.mirror_disabled() {
            return Reply {
                ran: None,
                refused: Some(self.strings().get(why.reason()).to_owned()),
            };
        }
        let origin = self.prefs().origin;
        match mirror::quick_line(self.project(), self.selection().instances(), origin, quick) {
            Some(line) => self.run_mirror(line),
            None => Reply::default(),
        }
    }

    /// A value typed in the bar: the first point's X or Y from the
    /// project's origin, which starts level with the selection's middle,
    /// or the angle. Empty text unpins it.
    fn type_mirror(&mut self, field: SizeField, text: &str) {
        self.tool.problems.remove(&field);
        if text.trim().is_empty() {
            self.tool.pins.remove(&field);
            return;
        }
        let value = match self.read_size(field, text) {
            Ok(value) => value,
            Err(problem) => {
                self.tool.problems.insert(field, problem);
                return;
            }
        };
        let project = self.project();
        let origin = project.origin.xy.point_mm(&project.stock);
        let middle = selection_bounds(project, self.selection().instances())
            .map(|b| {
                Point::new(
                    f64::midpoint(b.min.x, b.max.x),
                    f64::midpoint(b.min.y, b.max.y),
                )
            })
            .unwrap_or(origin);
        let first = self.tool.mirror.first.unwrap_or(middle);
        match field {
            SizeField::X => {
                self.tool.mirror.first = Some(Point::new(origin.x + value, first.y));
            }
            SizeField::Y => {
                self.tool.mirror.first = Some(Point::new(first.x, origin.y + value));
            }
            SizeField::Angle => {}
            _ => return,
        }
        self.tool.pins.insert(field, value);
    }

    /// The preview: the unlocked shapes mirrored about the line the bar
    /// reads, the line dashed across them, and where a click would be
    /// taken.
    pub(super) fn refresh_mirror_draft(&mut self) {
        let mut draft = Draft::default();
        if let Some(pointer) = self.tool.pointer {
            draft.snap = Some(self.snap_at(&pointer, self.tool.mirror.first, &[]));
        }
        let project = self.project();
        let ids = self.selection().instances();
        if let Some(line) = self.mirror_line() {
            let reflection = line.reflection();
            let mut reach = vec![line.from_mm(), line.to_mm()];
            for id in ids {
                let Some(instance) = project.instances.iter().find(|i| i.id == *id) else {
                    continue;
                };
                if instance.locked {
                    continue;
                }
                let Some(definition) = project.definitions.get(&instance.definition) else {
                    continue;
                };
                let placed = instance.transform.then(reflection);
                draft.outlines.extend(
                    definition
                        .profiles
                        .iter()
                        .filter_map(|profile| placed.apply_polyline(profile).ok()),
                );
            }
            if let Ok(bounds) = selection_bounds(project, ids) {
                reach.extend([bounds.min, bounds.max]);
                reach.extend(
                    draft
                        .outlines
                        .iter()
                        .filter_map(Polyline::bounds)
                        .flat_map(|b| [b.min, b.max]),
                );
            }
            draft.dashed.push(across(line, &reach));
        }
        if let Some(first) = self.tool.mirror.first {
            draft.nodes.push(super::NodeMark {
                at_mm: first,
                selected: false,
                smooth: true,
                blocked: false,
            });
        }
        self.tool.draft = draft;
    }

    /// The Mirror mode's tool bar.
    pub(super) fn mirror_bar(&self) -> ToolBar {
        let strings = self.strings();
        let project = self.project();
        let units = project.display_units;
        let prefs = self.prefs().adjust;
        let disabled = self.mirror_disabled();
        let first = self.tool.mirror.first;
        let angle = self.mirror_angle();
        let prompt = match (disabled, angle, first) {
            (Some(Disabled::NothingSelected), _, _) => {
                strings.get(StrKey::AdjustPromptSelect).to_owned()
            }
            (Some(why), _, _) => strings.get(why.reason()).to_owned(),
            (None, Some(_), None) => strings.get(StrKey::MirrorPromptThrough).to_owned(),
            (None, Some(_), Some(_)) => strings.get(StrKey::MirrorPromptDone).to_owned(),
            (None, None, None) => strings.get(StrKey::MirrorPromptFirst).to_owned(),
            (None, None, Some(_)) => strings.get(StrKey::MirrorPromptSecond).to_owned(),
        };
        let origin = project.origin.xy.point_mm(&project.stock);
        let line = self.mirror_line();
        let coordinate = |of: fn(Point) -> f64| {
            first.map_or_else(String::new, |at| {
                units::field_text(of(at) - of(origin), units)
            })
        };
        let angle_text = angle
            .or_else(|| first.and(line).map(Line::angle_deg))
            .map_or_else(String::new, angle_text);
        let row = |field: SizeField, help: StrKey, text: String| SizeRow {
            field,
            label: strings.get(field.label()).to_owned(),
            help: strings.get(help).to_owned(),
            text,
            quantity: field.quantity(),
            pinned: self.tool.pins.contains_key(&field),
            problem: self.tool.problems.get(&field).cloned(),
            option: false,
        };
        let keep = Choice {
            label: strings.get(StrKey::MirrorOriginal).to_owned(),
            help: strings.get(StrKey::MirrorOriginalHelp).to_owned(),
            list: false,
            selected: usize::from(!prefs.mirror_keep_original),
            options: [
                (StrKey::MirrorOriginalKeep, true),
                (StrKey::MirrorOriginalMove, false),
            ]
            .into_iter()
            .map(|(label, keep)| ChoiceOption {
                label: strings.get(label).to_owned(),
                option: ToolOption::KeepOriginal(keep),
            })
            .collect(),
        };
        let actions = [Quick::Vertical, Quick::Horizontal]
            .into_iter()
            .map(|quick| BarAction {
                label: strings.get(quick.name()).to_owned(),
                help: strings.get(quick.help()).to_owned(),
                action: NodeAction::Mirror(quick),
                enabled: disabled.is_none(),
            })
            .collect();
        ToolBar {
            tool: Tool::Adjust(Adjust::Mirror),
            prompt,
            fields: vec![
                row(SizeField::X, StrKey::MirrorXHelp, coordinate(|p| p.x)),
                row(SizeField::Y, StrKey::MirrorYHelp, coordinate(|p| p.y)),
                row(SizeField::Angle, StrKey::MirrorAngleHelp, angle_text),
            ],
            // The copies' choice, while there are copies to make.
            choices: if prefs.mirror_keep_original {
                vec![
                    keep,
                    self.linked_copies_choice(StrKey::CopiesLinkedMirrorHelp),
                ]
            } else {
                vec![keep]
            },
            actions,
            note: None,
            can_finish: disabled.is_none() && line.is_some() && self.tool.problems.is_empty(),
            text: None,
            readings: Vec::new(),
        }
    }
}

/// `line` drawn across every one of `reach`: from the least to the
/// greatest of their feet on it, a little further each way.
fn across(line: Line, reach: &[Point]) -> Polyline {
    let (from, to) = (line.from_mm(), line.to_mm());
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy);
    let (ux, uy) = (dx / length, dy / length);
    let along = |p: &Point| (p.x - from.x) * ux + (p.y - from.y) * uy;
    let least = reach.iter().map(along).fold(0.0, f64::min);
    let most = reach.iter().map(along).fold(length, f64::max);
    let margin = (most - least) * LINE_MARGIN;
    let at = |t: f64| Vertex::line(from.x + t * ux, from.y + t * uy);
    Polyline::new(vec![at(least - margin), at(most + margin)], false)
}
