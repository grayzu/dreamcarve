// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The sides of a two-sided project in the window
//! (`docs/specs/phase-7/two-sided.md`, capabilities 155 to 157 and 160;
//! `docs/specs/phase-7/two-sided-design.md`, "Visual design" and "The
//! window, sides"): which side is being looked at ([`App::face`], session
//! state, never saved), what the Stock step's **Sides** and **Turned
//! over** rows say and do, and how the Viewport shows the bottom side.
//!
//! **One mirror, in the camera.** On the bottom side the Viewport shows
//! the stock as it lies on the machine after the turn. Every shape,
//! model, tab and point the app handles stays in project space, the top
//! side's: [`crate::Camera::turned`] draws that space mirrored about the
//! pane's centre, and `turn_camera` keeps the same point of the table
//! at the centre when the side changes, so the stock does not move on
//! the screen. So a shape is one thing: moving it on either side moves
//! it on both, by the commands that move it on the top. What is made in
//! the bottom side's own frame, its toolpaths, the [`crate::Scene`]
//! brings back to project space through [`dc_project::Turn`], the one
//! formula (S30). What is read in that frame, the cursor's read-out and
//! the origin mark, goes through the same turn ([`read_out`],
//! [`origin_shown`]).

use dc_geometry::Point;
use dc_job::{Finding, Tier};
use dc_project::{Face, Flip, InstanceId, OperationId, Project, Sides, Stock, TabId, Turn};

use crate::command::Command;
use crate::error::KeepsTwoSides;
use crate::project::OriginPreset;
use crate::scene::Scene;
use crate::strings::{StrKey, Strings};
use crate::viewport::camera::Camera;
use crate::{App, CommandError};

/// The flip a project switched to two sides starts with: left to right,
/// the first the Stock step offers.
pub const DEFAULT_FLIP: Flip = dc_job::sides::DEFAULT_FLIP;

impl App {
    /// The side being looked at: the top, but in a two-sided project
    /// whose bottom side is shown ([`App::set_face`]). The Operations
    /// list, a new operation, a new tab and the Viewport read it.
    #[must_use]
    pub const fn face(&self) -> Face {
        self.face
    }

    /// *Place tabs*, the loose part's button (capability 164; slice 34):
    /// the model `instance` selected and the Tab tool armed, so the next
    /// click on its outline places a tab on it.
    pub fn place_model_tabs(&mut self, instance: &InstanceId) {
        self.select(crate::Selection::Instances(vec![instance.clone()]));
        self.arm(crate::Tool::Tab);
    }

    /// Looks at side `face`: the side switch (capability 156). Not an
    /// undo step, and nothing of it is saved. A project with one side
    /// has only its top. The editor closes on an operation of the other
    /// side, and the Viewport shows the stock as the side has it, about
    /// the same point of the table. Nothing while an operation's targets
    /// are being edited.
    pub fn set_face(&mut self, face: Face) {
        let face = if self.project().stock.sides.is_two() {
            face
        } else {
            Face::Top
        };
        if face == self.face || self.target_editing().is_some() {
            return;
        }
        self.show_side(face);
    }
}

/// Whether the side switch is shown: only in a two-sided project.
#[must_use]
pub fn switched(project: &Project) -> bool {
    project.stock.sides.is_two()
}

/// A side's name on the switch: *Top* or *Bottom*.
#[must_use]
pub fn face_text(strings: &Strings, face: Face) -> &str {
    strings.get(match face {
        Face::Top => StrKey::OperationsSideTop,
        Face::Bottom => StrKey::OperationsSideBottom,
    })
}

/// A flip in a sentence: *left to right* or *front to back*.
#[must_use]
pub fn flip_text(strings: &Strings, flip: Flip) -> &str {
    strings.get(match flip {
        Flip::LeftToRight => StrKey::AppViewportFlipLeftToRight,
        Flip::FrontToBack => StrKey::AppViewportFlipFrontToBack,
    })
}

/// A flip as the **Turned over** row offers it: *Left to right* or
/// *Front to back*.
#[must_use]
pub fn flip_label(strings: &Strings, flip: Flip) -> &str {
    strings.get(match flip {
        Flip::LeftToRight => StrKey::ProjectSidesLeftToRight,
        Flip::FrontToBack => StrKey::ProjectSidesFrontToBack,
    })
}

/// What the Viewport's chip says while the bottom side is shown: *Bottom
/// side · turned over left to right*. `None` on the top side, which
/// needs no saying.
#[must_use]
pub fn chip(app: &App) -> Option<String> {
    let flip = app.project().stock.sides.flip()?;
    (app.face() == Face::Bottom).then(|| {
        app.strings().fmt(
            StrKey::AppViewportBottomSide,
            &[("flip", flip_text(app.strings(), flip))],
        )
    })
}

/// What keeps `project` two-sided, when something does (capability 155):
/// [`dc_job::sides::keeps_two_sides`], the one definition the window and
/// the command line share.
#[must_use]
pub fn keeps_two_sides(project: &Project) -> Option<KeepsTwoSides> {
    dc_job::sides::keeps_two_sides(project)
}

/// The Stock step's **Sides** and **Turned over** rows (capability 155;
/// design, "Visual design → Stock step").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows {
    /// How many sides the stock is cut from.
    pub sides: Sides,
    /// Why *One* cannot be chosen, said beside it, while something of
    /// the project means nothing with one side; `None` when it can, and
    /// with one side.
    pub one_refused: Option<String>,
    /// Under **Turned over**, with two sides: what must stay put between
    /// the sides for the chosen work zero, then that Z zero is set
    /// again (capability 157). Empty with one side.
    pub notes: Vec<String>,
}

/// The rows for `project`.
#[must_use]
pub fn rows(project: &Project, strings: &Strings) -> Rows {
    let sides = project.stock.sides;
    let two = sides.is_two();
    Rows {
        sides,
        one_refused: keeps_two_sides(project)
            .filter(|_| two)
            .map(|kept| CommandError::KeepsTwoSides(kept).at_field()),
        notes: if two {
            vec![
                zero_note(project, strings),
                strings.get(StrKey::ProjectSidesZeroZ).to_owned(),
            ]
        } else {
            Vec::new()
        },
    }
}

/// The one line that says, for `project`'s work zero, what must stay put
/// between the sides.
fn zero_note(project: &Project, strings: &Strings) -> String {
    let corner = match OriginPreset::of(&project.origin.xy) {
        OriginPreset::Centre => return strings.get(StrKey::ProjectSidesZeroCentre).to_owned(),
        OriginPreset::Custom => return strings.get(StrKey::ProjectSidesZeroCustom).to_owned(),
        OriginPreset::BottomLeft => StrKey::ProjectSidesCornerBottomLeft,
        OriginPreset::BottomRight => StrKey::ProjectSidesCornerBottomRight,
        OriginPreset::TopLeft => StrKey::ProjectSidesCornerTopLeft,
        OriginPreset::TopRight => StrKey::ProjectSidesCornerTopRight,
    };
    strings.fmt(
        StrKey::ProjectSidesZeroCorner,
        &[("corner", strings.get(corner))],
    )
}

/// Choosing *One* or *Two* on the **Sides** row: `None` when the project
/// is so already. *Two* starts with [`DEFAULT_FLIP`]. *One* is refused
/// by the command while [`keeps_two_sides`] names something.
#[must_use]
pub fn set_two(project: &Project, two: bool) -> Option<Command> {
    (project.stock.sides.is_two() != two).then(|| {
        Command::SetSides(if two {
            Sides::Two { flip: DEFAULT_FLIP }
        } else {
            Sides::One
        })
    })
}

/// Choosing a flip on the **Turned over** row: `None` when it is the
/// project's already, and with one side.
#[must_use]
pub fn set_flip(project: &Project, flip: Flip) -> Option<Command> {
    let current = project.stock.sides.flip()?;
    (current != flip).then_some(Command::SetSides(Sides::Two { flip }))
}

/// Moving operation `id` to the side it is not on (a row's *Move to the
/// bottom side*, or *top*): the command and the side it goes to. `None`
/// with one side, and for an operation the project does not have.
#[must_use]
pub fn move_over(project: &Project, id: &dc_project::OperationId) -> Option<(Command, Face)> {
    if !project.stock.sides.is_two() {
        return None;
    }
    let op = project.operations.iter().find(|op| op.id() == id)?;
    let side = op.face().other();
    Some((
        Command::MoveOperationToSide {
            id: id.clone(),
            side,
        },
        side,
    ))
}

/// The diameter **Add alignment holes** offers before one is typed, mm:
/// the tool a new Drill would have, else a quarter inch, a common dowel
/// ([`dc_job::sides::hole_diameter_mm`]).
#[must_use]
pub fn hole_diameter_mm(project: &Project) -> f64 {
    dc_job::sides::hole_diameter_mm(project)
}

/// The diameter offered when no Drill's tool says one, mm: a quarter
/// inch.
pub const DEFAULT_HOLE_MM: f64 = dc_job::sides::DEFAULT_HOLE_MM;

/// **Add alignment holes** with `typed` in its Diameter field
/// (capability 159): one [`Command::AddAlignmentHoles`], with the names
/// and the Drill the window would give them. Only in a two-sided
/// project.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] when `typed` is not a length; what
/// [`dc_job::sides::alignment_holes`] refuses (one side, no thickness, a
/// diameter that is no length, no room), said at the field; and
/// [`CommandError::NothingToDo`] when no Drill can be made.
pub fn add_alignment_holes(
    project: &Project,
    strings: &Strings,
    typed: &str,
) -> Result<Command, CommandError> {
    let diameter_mm = crate::units::parse_length_mm(typed, project.display_units)?;
    // Refused here, so the field says why before anything is made.
    dc_job::sides::alignment_holes(project, diameter_mm)?;
    let drill =
        crate::operations::new_operation(project, strings, crate::operations::Kind::Drill, &[])
            .ok_or(CommandError::NothingToDo)?;
    Ok(Command::AddAlignmentHoles {
        diameter_mm,
        group: strings.get(StrKey::ProjectSidesHolesGroup).to_owned(),
        hole: strings.get(StrKey::ProjectSidesHolesName).to_owned(),
        drill: Box::new(drill),
    })
}

/// The hint under **Add alignment holes** while a two-sided project has
/// no pair of them (functional 159: a hint, since clamps against a fence
/// also put the stock back): `None` with one side and with a pair.
#[must_use]
pub fn alignment_hint<'s>(project: &Project, strings: &'s Strings) -> Option<&'s str> {
    dc_job::sides::alignment_hint(project).map(|_| strings.get(StrKey::ProjectSidesHolesNone))
}

/// The turn of `stock` by `flip` in plan, whatever its sides say and
/// whether or not its thickness is set: what the camera's centre goes
/// through. `None` for a stock with no size.
fn plan_turn(stock: &Stock, flip: Flip) -> Option<Turn> {
    Turn::of_stock(&Stock {
        sides: Sides::Two { flip },
        // Only heights read it, and the camera has none.
        thickness_mm: Some(stock.thickness_mm.unwrap_or(1.0)),
        ..stock.clone()
    })
    .ok()
}

/// Has `camera` draw `project`'s stock as side `face` has it
/// ([`Camera::turned`]), the point of the table at the pane's centre
/// staying there: turned over, the stock lies on the same rectangle of
/// the table, so it does not move on the screen. Nothing when the camera
/// draws it so already.
pub(crate) fn turn_camera(camera: &mut Camera, project: &Project, face: Face) {
    let turned = match face {
        Face::Top => None,
        Face::Bottom => project.stock.sides.flip(),
    };
    if camera.turned == turned {
        return;
    }
    let through = |flip: Option<Flip>, p: Point| {
        flip.and_then(|flip| plan_turn(&project.stock, flip))
            .map_or(p, |turn| turn.point(p))
    };
    // The turn is its own inverse: out of the frame the camera was in,
    // then into the one it is to draw.
    let on_table = through(camera.turned, camera.centre_mm);
    camera.centre_mm = through(turned, on_table);
    camera.turned = turned;
}

/// Project point `p` as the read-out shows it (capability 156:
/// "coordinates in the read-out are the machine's for the side shown"):
/// itself on the top side, its [`Turn::point`] on the bottom.
#[must_use]
pub fn read_out(scene: &Scene, p: Point) -> Point {
    scene.turn().map_or(p, |turn| turn.point(p))
}

/// Where the origin mark is drawn, in project space (capability 157):
/// work zero is the same point of the table on both sides, so on the
/// bottom side it is the project point that lies there once the stock
/// is turned over. A custom zero is a point of the table and goes
/// through the same turn.
#[must_use]
pub fn origin_shown(project: &Project, scene: &Scene) -> Point {
    read_out(scene, project.origin.xy.point_mm(&project.stock))
}

/// The flip line across the stock, in project space, while the bottom
/// side is shown: the centre line the stock was turned about. `None` on
/// the top side.
#[must_use]
pub fn flip_line(project: &Project, scene: &Scene) -> Option<(Point, Point)> {
    scene.turn()?;
    let (w, h) = (project.stock.width_mm, project.stock.height_mm);
    Some(match project.stock.sides.flip()? {
        Flip::LeftToRight => (Point::new(w / 2.0, 0.0), Point::new(w / 2.0, h)),
        Flip::FrontToBack => (Point::new(0.0, h / 2.0), Point::new(w, h / 2.0)),
    })
}

/// The loose part's error on an operation (two-sided functional spec,
/// capability 164; S29), as the editor shows it in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoosePart {
    /// The model's instance nothing holds once the operation is cut.
    pub instance: InstanceId,
    /// Its name.
    pub name: String,
    /// What the editor's strip says: *This cut would leave “Ball 1”
    /// loose: add tabs round it, or leave a skin.*
    pub message: String,
    /// For a part of drawn shapes (twins-and-through capability 200),
    /// the Profile whose tabs hold it, which *Place tabs* opens; `None`
    /// for a model, whose own tabs do.
    pub profile: Option<OperationId>,
    /// The strip's second line.
    pub line: String,
}

/// Whether a finding is the loose part's error: an error on an operation,
/// about a model (`dc_job::project_checks` names the model it frees), in
/// `dc_cam`'s words for a part nothing holds.
fn is_loose(finding: &Finding) -> bool {
    finding.tier == Tier::Error
        && finding.op.is_some()
        && finding.shape.is_some()
        && (finding.message.contains(" loose: add tabs round it")
            || finding.message.contains(" loose: add tabs to "))
}

/// The Profile whose tabs hold drawn part `instance` freed by `op`
/// (capability 200): the first enabled one set Outside or On the line
/// that targets it, on `op`'s side first.
fn holding_profile(
    project: &Project,
    op: &OperationId,
    instance: &InstanceId,
) -> Option<OperationId> {
    let face = project.operations.iter().find(|o| o.id() == op)?.face();
    let round = |o: &&dc_project::Operation| {
        matches!(o, dc_project::Operation::Profile(p)
            if p.enabled
                && matches!(p.side, dc_project::Side::Outside | dc_project::Side::OnLine)
                && p.targets.contains(instance))
    };
    project
        .operations
        .iter()
        .filter(round)
        .find(|o| o.face() == face)
        .or_else(|| project.operations.iter().find(round))
        .map(|o| o.id().clone())
}

/// The loose part's error on operation `op`, the first operation in cut
/// order after which nothing joins a model to the stock: the model and
/// what the editor says. `None` when `op` frees no part, and always in a
/// project cut from one side.
#[must_use]
pub fn loose_part(app: &App, op: &OperationId) -> Option<LoosePart> {
    let project = app.project();
    if !project.stock.sides.is_two() {
        return None;
    }
    let shape = app
        .warnings()
        .iter()
        .filter(|f| f.op.as_ref() == Some(op) && is_loose(f))
        .find_map(|f| f.shape.as_ref())?;
    let name = project
        .instances
        .iter()
        .find(|i| i.id == shape.instance)
        .map_or_else(|| shape.instance_name.clone(), |i| i.name.clone());
    let model = project
        .instances
        .iter()
        .find(|i| i.id == shape.instance)
        .and_then(|i| project.definitions.get(&i.definition))
        .is_some_and(|d| d.model.is_some());
    if model {
        return Some(LoosePart {
            instance: shape.instance.clone(),
            message: app
                .strings()
                .fmt(StrKey::OperationsLooseTitle, &[("name", &name)]),
            name,
            profile: None,
            line: app.strings().get(StrKey::OperationsLooseLine).to_owned(),
        });
    }
    let profile = holding_profile(project, op, &shape.instance);
    let profile_name = profile
        .as_ref()
        .and_then(|p| project.operations.iter().find(|o| o.id() == p))
        .map_or_else(String::new, |o| o.name().to_owned());
    Some(LoosePart {
        instance: shape.instance.clone(),
        message: app.strings().fmt(
            StrKey::OperationsLooseShapeTitle,
            &[("name", &name), ("profile", &profile_name)],
        ),
        name,
        profile,
        line: app
            .strings()
            .get(StrKey::OperationsLooseShapeLine)
            .to_owned(),
    })
}

/// What is wrong at model tab `id`'s fields, from the app's findings
/// (validation's `model_tab_not_on_model` and `model_tab_size`): each
/// with the field it is at (`width_mm`, `thickness_mm`, `instance`,
/// `profile`), for the Properties panel to show at that field.
#[must_use]
pub fn model_tab_problems<'a>(app: &'a App, id: &TabId) -> Vec<(String, &'a Finding)> {
    let at = format!("model_tabs[{id}].");
    app.warnings()
        .iter()
        .filter_map(|f| {
            let field = f.field.as_deref()?.strip_prefix(&at)?;
            Some((field.to_owned(), f))
        })
        .collect()
}
