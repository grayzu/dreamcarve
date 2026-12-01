// Copyright 2026 Franja (Frank) Povazanj (PureCutCNC)
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported to Rust and modified from PureCutCNC:
//   src/store/slices/pendingAddSlice.ts (setPendingGearRadiusAt,
//     setPendingGearParams, completePendingGear)
//   src/components/canvas/useClickPlacement.ts

//! The Gear tool (`docs/specs/phase-5/design.md`, "The tool state
//! machines"; functional capability 86): the gear's options in the tool
//! bar from the moment the tool is armed, a click at the centre, and one
//! on the outside circle that places the gear, previewed as the pointer
//! moves.
//!
//! The options are kept for the gears that follow
//! ([`crate::prefs::GearPrefs`]), as the Polygon's sides are. The
//! whole depth, the root fillet and the crest radius follow the module
//! of the gear being drawn, at upstream's ratios
//! (`defaultGearCreationParams`), until one is typed; emptied, it
//! follows the module again. A size out of its own range is refused at
//! its field as it is typed; one that does not fit the gear's diameter
//! is said at its field as the gear is previewed, and the gear is not
//! placed while one stands.
//!
//! Changed from upstream, at the maintainer's request of 2026-11-30:
//! upstream takes the radius first and then shows the sizes until
//! *Create*; here they come first and the radius places the gear. A
//! radius under the least size is not taken, where upstream's is raised
//! to it; the limits in a reason are in project units.

use dc_geometry::shapes::gear::{
    Gear, GearProblem, MAX_PRESSURE_ANGLE_DEG, MAX_TEETH, MIN_PRESSURE_ANGLE_DEG, MIN_TEETH,
};
use dc_geometry::{Point, Polyline, Transform, shapes};
use dc_project::Shape;

use super::draw::{DRAG_PX, MIN_SIZE_MM, field_label, size_text};
use super::{Draft, Drawing, Event, Key, Label, Reply, SizeField, SizeRow, ToolBar};
use crate::command::{NewShape, next_name};
use crate::snap::Snapped;
use crate::strings::StrKey;
use crate::{App, Command, Tool, shape, units};

/// How far the Gear tool has got.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) enum GearDraft {
    /// Nothing begun: the next point is the centre.
    #[default]
    Idle,
    /// The centre is taken: the next point is on the outside circle,
    /// and places the gear.
    Centre(Point),
}

/// Whether `drawing` is this module's tool.
pub(super) const fn draws(drawing: Drawing) -> bool {
    matches!(drawing, Drawing::Gear)
}

/// Whether `field` is one of the gear's options, kept between gears,
/// and no size of the step in hand.
const fn is_option(field: SizeField) -> bool {
    matches!(
        field,
        SizeField::Teeth
            | SizeField::PressureAngle
            | SizeField::WholeDepth
            | SizeField::RootFillet
            | SizeField::CrestRadius
            | SizeField::Bore
    )
}

impl App {
    /// Hands `event` to the Gear tool.
    pub(super) fn gear_event(&mut self, event: Event) -> Reply {
        let reply = match event {
            Event::Move(pointer) => {
                self.tool.pointer = Some(pointer);
                Reply::default()
            }
            Event::Leave => {
                self.tool.pointer = None;
                Reply::default()
            }
            Event::Press(pointer) => {
                self.tool.pointer = Some(pointer);
                self.tool.pressed_at = Some(pointer.at_mm);
                self.gear_point()
            }
            Event::Release(pointer) => {
                self.tool.pointer = Some(pointer);
                let dragged = self.tool.pressed_at.take().is_some_and(|pressed| {
                    pressed.distance_to(pointer.at_mm) * self.view().camera.px_per_mm > DRAG_PX
                });
                // A drag from the centre gives the radius.
                if dragged && matches!(self.tool.gear, GearDraft::Centre(_)) {
                    self.gear_point()
                } else {
                    Reply::default()
                }
            }
            Event::DoubleClick(_) | Event::Node(_) => Reply::default(),
            Event::Key(Key::Enter) | Event::Done => self.gear_point(),
            Event::Key(Key::Escape) => {
                if self.tool.gear == GearDraft::Idle {
                    self.arm(Tool::Select);
                    return Reply::default();
                }
                self.restart_gear(GearDraft::Idle);
                Reply::default()
            }
            Event::Key(Key::Backspace | Key::Delete) => {
                self.restart_gear(GearDraft::Idle);
                Reply::default()
            }
            Event::Field { field, text } => {
                if is_option(field) {
                    self.type_gear_option(field, &text);
                } else {
                    self.type_size(field, &text);
                }
                Reply::default()
            }
            Event::Option(option) => {
                self.set_option(option);
                Reply::default()
            }
            // Words are the Text tool's.
            Event::Text(_) => Reply::default(),
        };
        self.refresh_gear_draft();
        reply
    }

    /// The tool bar for the Gear tool: the step's fields, then the
    /// gear's options, in every step.
    pub(super) fn gear_bar(&self) -> ToolBar {
        let strings = self.strings();
        let units = self.project().display_units;
        let tool = Tool::Draw(Drawing::Gear);
        let options = self.prefs().drawing.gear;
        let preview = self.gear_preview();
        let problems = preview
            .as_ref()
            .map(|(_, gear)| gear.problems())
            .unwrap_or_default();
        // What the gear cannot be, at the field of the size at fault.
        let gear_problem = |field: SizeField| {
            problems
                .iter()
                .find(|problem| shape::gear_problem_field(problem.size()) == field)
                .map(|problem| self.gear_problem_text(problem))
        };
        // The centre, then the radius: fields the pointer fills and a
        // typed value pins, as the other tools' are.
        let (prompt, shown): (_, &[SizeField]) = match self.tool.gear {
            GearDraft::Idle => (StrKey::DrawPromptGearFirst, &[SizeField::X, SizeField::Y]),
            GearDraft::Centre(_) => (StrKey::DrawPromptGearSecond, &[SizeField::Diameter]),
        };
        let values = self.gear_step_values();
        let mut fields: Vec<SizeRow> = shown
            .iter()
            .map(|&field| {
                let pinned = self.tool.pins.get(&field).copied();
                let value = pinned.or_else(|| {
                    values
                        .iter()
                        .find(|(shown, _)| *shown == field)
                        .map(|(_, value)| *value)
                });
                SizeRow {
                    field,
                    label: strings.get(gear_label(field)).to_owned(),
                    help: strings.get(field.help()).to_owned(),
                    text: value.map_or_else(String::new, |v| units::field_text(v, units)),
                    quantity: field.quantity(),
                    pinned: pinned.is_some(),
                    problem: self
                        .tool
                        .problems
                        .get(&field)
                        .cloned()
                        .or_else(|| gear_problem(field)),
                    option: false,
                }
            })
            .collect();
        // The gear's options, as the gear the pointer gives reads them;
        // before it has a diameter, a size that follows the module is
        // empty.
        let reading = preview.map(|(_, gear)| gear);
        let typed = |field: SizeField| match field {
            SizeField::WholeDepth => options.whole_depth_mm,
            SizeField::RootFillet => options.root_fillet_mm,
            SizeField::CrestRadius => options.crest_radius_mm,
            _ => None,
        };
        let follows_module = |field: SizeField| {
            matches!(
                field,
                SizeField::WholeDepth | SizeField::RootFillet | SizeField::CrestRadius
            )
        };
        let shape_of = options.gear(1.0);
        fields.extend(
            shape::gear_fields(&shape_of)
                .into_iter()
                .filter(|&field| is_option(field))
                .map(|field| {
                    let value = typed(field).or_else(|| match (&reading, field) {
                        (Some(gear), _) => shape::gear_size(gear, field),
                        (None, field) if follows_module(field) => None,
                        (None, field) => shape::gear_size(&shape_of, field),
                    });
                    SizeRow {
                        field,
                        label: strings.get(gear_label(field)).to_owned(),
                        help: strings.get(field.help()).to_owned(),
                        text: value
                            .map_or_else(String::new, |value| size_text(field, value, units)),
                        quantity: field.quantity(),
                        // A typed depth, fillet or crest radius is held;
                        // emptied, it follows the module again.
                        pinned: typed(field).is_some(),
                        // Text that was no number first, then what the
                        // gear cannot be.
                        problem: self
                            .tool
                            .problems
                            .get(&field)
                            .cloned()
                            .or_else(|| gear_problem(field)),
                        option: true,
                    }
                }),
        );
        let choices = shape::gear_choices(strings, &shape_of);
        // The module, derived: shown while the pointer gives a gear.
        let note = reading
            .as_ref()
            .and_then(|gear| shape::module_note(strings, units, gear, 1.0));
        ToolBar {
            readings: Vec::new(),
            tool,
            prompt: strings.get(prompt).to_owned(),
            fields,
            choices,
            actions: Vec::new(),
            note,
            can_finish: reading.is_some() && problems.is_empty(),
            text: None,
        }
    }

    /// Why the gear cannot be, in project units where the reason names a
    /// limit.
    fn gear_problem_text(&self, problem: &GearProblem) -> String {
        shape::gear_problem_text(self.strings(), self.project().display_units, problem, 1.0)
    }

    /// To `state`, with nothing typed for its step.
    fn restart_gear(&mut self, state: GearDraft) {
        self.tool.gear = state;
        self.tool.pins.clear();
        self.tool.problems.clear();
    }

    /// The pointer's point for the step in hand, snapped, the centre its
    /// reference.
    fn gear_pointer(&self) -> Option<Snapped> {
        let pointer = self.tool.pointer?;
        let reference = match self.tool.gear {
            GearDraft::Centre(centre) => Some(centre),
            GearDraft::Idle => None,
        };
        Some(self.snap_at(&pointer, reference, &[]))
    }

    /// The centre as the first step would take it: the pointer's, with a
    /// typed X or Y from the origin in its place.
    fn gear_centre(&self) -> Option<Point> {
        let project = self.project();
        let origin = project.origin.xy.point_mm(&project.stock);
        let pin = |field: SizeField| self.tool.pins.get(&field).copied();
        let pointer = self.gear_pointer().map(|snapped| snapped.at_mm);
        let x = pin(SizeField::X)
            .map(|x| origin.x + x)
            .or(pointer.map(|p| p.x))?;
        let y = pin(SizeField::Y)
            .map(|y| origin.y + y)
            .or(pointer.map(|p| p.y))?;
        Some(Point::new(x, y))
    }

    /// The outside radius as the second step would take it: half the
    /// typed diameter, else the pointer's distance from the centre.
    fn gear_radius_mm(&self, centre: Point) -> Option<f64> {
        self.tool
            .pins
            .get(&SizeField::Diameter)
            .map(|diameter| diameter / 2.0)
            .or_else(|| {
                self.gear_pointer()
                    .map(|snapped| centre.distance_to(snapped.at_mm))
            })
    }

    /// The gear the second step would place now, with its centre: the
    /// options at the radius the pointer or the typed diameter gives.
    /// `None` before the centre, and while the radius is under the least
    /// size.
    fn gear_preview(&self) -> Option<(Point, Gear)> {
        let GearDraft::Centre(centre) = self.tool.gear else {
            return None;
        };
        let radius = self
            .gear_radius_mm(centre)
            .filter(|radius| radius.is_finite() && radius * 2.0 >= MIN_SIZE_MM)?;
        Some((centre, self.prefs().drawing.gear.gear(radius)))
    }

    /// What the fields of the two steps read.
    fn gear_step_values(&self) -> Vec<(SizeField, f64)> {
        let project = self.project();
        let origin = project.origin.xy.point_mm(&project.stock);
        match self.tool.gear {
            GearDraft::Idle => self
                .gear_centre()
                .map(|centre| {
                    vec![
                        (SizeField::X, centre.x - origin.x),
                        (SizeField::Y, centre.y - origin.y),
                    ]
                })
                .unwrap_or_default(),
            GearDraft::Centre(centre) => self
                .gear_radius_mm(centre)
                .map(|radius| vec![(SizeField::Diameter, radius * 2.0)])
                .unwrap_or_default(),
        }
    }

    /// Takes the step's point: the centre, then the outside radius
    /// (`setPendingGearRadiusAt`), which places the gear
    /// (`completePendingGear`). A radius under the least size is not
    /// taken.
    fn gear_point(&mut self) -> Reply {
        match self.tool.gear {
            GearDraft::Idle => {
                if let Some(centre) = self.gear_centre() {
                    self.restart_gear(GearDraft::Centre(centre));
                }
                Reply::default()
            }
            GearDraft::Centre(_) => match self.gear_preview() {
                Some((centre, gear)) => self.make_gear(centre, &gear),
                None => Reply::default(),
            },
        }
    }

    /// Reads one of the gear's options typed in the bar and keeps it for
    /// the gears that follow. Text that is no number, or a size out of
    /// its own range, leaves the option as it was and says why at its
    /// field. Empty text gives a depth, a fillet or a crest radius back
    /// to the module, and takes the bore away; it leaves the others.
    fn type_gear_option(&mut self, field: SizeField, text: &str) {
        self.tool.problems.remove(&field);
        if text.trim().is_empty() {
            let options = &mut self.prefs_mut().drawing.gear;
            match field {
                SizeField::WholeDepth => options.whole_depth_mm = None,
                SizeField::RootFillet => options.root_fillet_mm = None,
                SizeField::CrestRadius => options.crest_radius_mm = None,
                SizeField::Bore => options.bore_diameter_mm = None,
                _ => {}
            }
            return;
        }
        let value = match self.read_size(field, text) {
            Ok(value) => value,
            Err(problem) => {
                self.tool.problems.insert(field, problem);
                return;
            }
        };
        let out_of_range = match field {
            SizeField::Teeth => !(f64::from(MIN_TEETH)..=f64::from(MAX_TEETH)).contains(&value),
            SizeField::PressureAngle => {
                !(MIN_PRESSURE_ANGLE_DEG..=MAX_PRESSURE_ANGLE_DEG).contains(&value)
            }
            SizeField::WholeDepth => value <= 0.0,
            SizeField::RootFillet | SizeField::CrestRadius | SizeField::Bore => value < 0.0,
            _ => false,
        };
        if out_of_range {
            let problem = match field {
                SizeField::Teeth => GearProblem::Teeth,
                SizeField::PressureAngle => GearProblem::PressureAngle,
                SizeField::WholeDepth => GearProblem::WholeDepth,
                SizeField::RootFillet => GearProblem::RootFillet,
                SizeField::CrestRadius => GearProblem::CrestRadius,
                _ => GearProblem::Bore,
            };
            let text = self.gear_problem_text(&problem);
            self.tool.problems.insert(field, text);
            return;
        }
        let options = &mut self.prefs_mut().drawing.gear;
        match field {
            SizeField::Teeth => {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a whole number between 6 and 200"
                )]
                let teeth = value as u32;
                options.teeth = teeth;
            }
            SizeField::PressureAngle => options.pressure_angle_deg = value,
            SizeField::WholeDepth => options.whole_depth_mm = Some(value),
            SizeField::RootFillet => options.root_fillet_mm = Some(value),
            SizeField::CrestRadius => options.crest_radius_mm = Some(value),
            // A bore of 0 is no bore.
            SizeField::Bore => options.bore_diameter_mm = (value > 0.0).then_some(value),
            _ => {}
        }
    }

    /// Makes the gear a shape (`completePendingGear`), its bore a second
    /// outline, placed by its centre. Refused, with the first reason,
    /// while its sizes give no gear.
    fn make_gear(&mut self, centre: Point, gear: &Gear) -> Reply {
        let profiles = match gear.outline() {
            Ok(profiles) => profiles,
            Err(problem) => {
                return Reply {
                    ran: None,
                    refused: Some(self.gear_problem_text(&problem)),
                };
            }
        };
        let name = next_name(self.project(), self.strings().get(StrKey::DrawNameGear));
        let command = Command::AddShapes(vec![NewShape {
            name,
            shape: Some(Shape::from_gear(gear)),
            profiles,
            transform: Transform::translate(centre.x, centre.y),
            construction: self.tool.construction,
            group: self.selection_group(),
        }]);
        match self.run(command) {
            Ok(label) => {
                self.restart_gear(GearDraft::Idle);
                Reply {
                    ran: Some(label),
                    refused: None,
                }
            }
            Err(error) => Reply {
                ran: None,
                refused: Some(error.to_string()),
            },
        }
    }

    /// What the tool wants drawn: where the pointer snaps, and once the
    /// centre is taken the gear as it would be placed now; the outside
    /// circle alone while the sizes give no gear.
    fn refresh_gear_draft(&mut self) {
        let units = self.project().display_units;
        let mut draft = Draft {
            snap: self.gear_pointer(),
            ..Draft::default()
        };
        if let Some((centre, gear)) = self.gear_preview() {
            let outlines: Vec<Polyline> = gear.outline().unwrap_or_else(|_| {
                let diameter = gear.outside_radius_mm * 2.0;
                if diameter.is_finite() && diameter >= MIN_SIZE_MM {
                    vec![shapes::circle(diameter)]
                } else {
                    Vec::new()
                }
            });
            let place = Transform::translate(centre.x, centre.y);
            draft.outlines = outlines
                .iter()
                .filter_map(|outline| place.apply_polyline(outline).ok())
                .collect();
            draft.labels.push(Label {
                at_mm: Point::new(centre.x, centre.y - gear.outside_radius_mm),
                text: self.strings().fmt(
                    StrKey::DrawLabelDiameter,
                    &[(
                        "diameter",
                        &units::summary_text(gear.outside_radius_mm * 2.0, units),
                    )],
                ),
            });
        }
        self.tool.draft = draft;
    }
}

/// A field's label in the Gear tool: its diameter is the outside one.
const fn gear_label(field: SizeField) -> StrKey {
    match field {
        SizeField::Diameter => StrKey::DrawFieldOutsideDiameter,
        other => field_label(other),
    }
}
