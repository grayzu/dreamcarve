// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Properties of a model (phase 7 functional spec, capabilities 131 and
//! 132; `docs/specs/phase-7/design.md`, "Visual design"): what the
//! Inspector shows of the one selected instance of a model, and the
//! command each of its fields makes.
//!
//! A mesh has its **Size** along X, Y and Z, locked together unless the
//! lock is opened, its **Top** with **Bottom** read back, its **Turn**
//! about X and about Y, and the units, the up axis and the flip chosen
//! when it was added. A heightmap has its **Width** and **Height**, its
//! **Top**, its **Depth** and **Invert** (the maintainer's decision of
//! 2026-12-09, which replaced White at and Black at), its **Curve** and
//! its **Smoothing**. Every edit is one [`Command::SetModel`], which is
//! `dc_job::model::edit`, the function `dreamcarve model set` runs; a
//! value that cannot be used comes back as the refusal the field shows.
//!
//! The numbers are the Scene's ([`crate::scene::SceneModel`]): nothing
//! here reads a mesh. The warnings for a model that stands above the
//! stock or reaches below it are validation's, shown at Top and Bottom.
//!
//! Where a model's file is and how it stands against the model is its
//! **Source** ([`SourceRows`]; capabilities 136, 137 and 139), read from
//! the session's links ([`crate::links`]).

use dc_job::model::{ModelEdit, SizeAxis, SizeLock, depth};
use dc_project::{InstanceId, MeshUnits, ModelId, ModelShape, UpAxis};

use crate::app::App;
use crate::command::Command;
use crate::error::CommandError;
use crate::problems::Problems;
use crate::strings::{StrKey, Strings};
use crate::units;

pub mod contour;

/// A field of a model's Properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelField {
    /// A mesh's size along its X.
    SizeX,
    /// A mesh's size along its Y.
    SizeY,
    /// A mesh's height.
    SizeZ,
    /// How far the highest point is below the stock top.
    Top,
    /// A mesh's turn about X, degrees.
    TurnX,
    /// A mesh's turn about Y, degrees.
    TurnY,
    /// A heightmap's width on the stock.
    Width,
    /// A heightmap's height on the stock.
    Height,
    /// A heightmap's Depth: its relief's height, top to bottom.
    Depth,
    /// A heightmap's curve.
    Curve,
    /// A heightmap's smoothing, pixels.
    Smoothing,
    /// A contour heightmap's Band margin.
    Margin,
}

impl ModelField {
    /// A name for the field that no other has, for a widget's id.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::SizeX => "size_x",
            Self::SizeY => "size_y",
            Self::SizeZ => "size_z",
            Self::Top => "top",
            Self::TurnX => "turn_x",
            Self::TurnY => "turn_y",
            Self::Width => "width",
            Self::Height => "height",
            Self::Depth => "depth",
            Self::Curve => "curve",
            Self::Smoothing => "smoothing",
            Self::Margin => "margin",
        }
    }

    const fn label(self) -> StrKey {
        match self {
            Self::SizeX => StrKey::ModelSizeX,
            Self::SizeY => StrKey::ModelSizeY,
            Self::SizeZ => StrKey::ModelSizeZ,
            Self::Top => StrKey::ModelTop,
            Self::TurnX => StrKey::ModelTurnX,
            Self::TurnY => StrKey::ModelTurnY,
            Self::Width => StrKey::ModelWidth,
            Self::Height => StrKey::ModelHeight,
            Self::Depth => StrKey::ModelDepth,
            Self::Curve => StrKey::ModelCurve,
            Self::Smoothing => StrKey::ModelSmoothing,
            Self::Margin => StrKey::ModelContourMargin,
        }
    }

    const fn help(self) -> StrKey {
        match self {
            Self::SizeX => StrKey::ModelSizeXHelp,
            Self::SizeY => StrKey::ModelSizeYHelp,
            Self::SizeZ => StrKey::ModelSizeZHelp,
            Self::Top => StrKey::ModelTopHelp,
            Self::TurnX => StrKey::ModelTurnXHelp,
            Self::TurnY => StrKey::ModelTurnYHelp,
            Self::Width => StrKey::ModelWidthHelp,
            Self::Height => StrKey::ModelHeightHelp,
            Self::Depth => StrKey::ModelDepthHelp,
            Self::Curve => StrKey::ModelCurveHelp,
            Self::Smoothing => StrKey::ModelSmoothingHelp,
            Self::Margin => StrKey::ModelContourMarginHelp,
        }
    }

    /// Whether the field is one instance's placing, which a locked
    /// instance refuses; the rest are the model's own.
    const fn places(self) -> bool {
        matches!(
            self,
            Self::SizeX | Self::SizeY | Self::SizeZ | Self::Top | Self::Depth
        )
    }
}

/// One field's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Which field.
    pub field: ModelField,
    /// Its label.
    pub label: String,
    /// Its help.
    pub help: String,
    /// Its value as the field shows it, without its unit.
    pub text: String,
    /// The unit after the value: `mm`, `in`, `°`, `px` or nothing.
    pub unit: &'static str,
    /// Whether it can be typed in: not while the instance is locked,
    /// for a field that places it.
    pub enabled: bool,
    /// What validation says at it: a model above or below the stock.
    pub problems: Problems,
}

/// What a mesh's Properties add: its turn, and how it was stood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshRows {
    /// Turn about X, then about Y.
    pub turn: [Row; 2],
    /// Whether it is turned at all: what *Reset* undoes.
    pub turned: bool,
    /// What its stored numbers are.
    pub units: MeshUnits,
    /// Which of the file's axes is up.
    pub up: UpAxis,
    /// Whether it is upside down.
    pub flipped: bool,
}

/// What a heightmap's Properties add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeightmapRows {
    /// Its Depth.
    pub depth: Row,
    /// Invert: white is the low end.
    pub inverted: bool,
    /// Its curve.
    pub curve: Row,
    /// Its smoothing.
    pub smoothing: Row,
    /// The values black and white stood for in a 32-bit source, said in
    /// a line.
    pub values: Option<String>,
}

/// What a contour heightmap's Properties add (contour heightmap
/// addendum, capability 180): its Depth, its Band margin, and the rows
/// the sheet shows too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContourRows {
    /// Its Depth.
    pub depth: Row,
    /// Its Band margin.
    pub margin: Row,
    /// Group by, Invert, Rest and the regions.
    pub shown: contour::ContourShown,
}

/// Properties of the one selected instance of a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelSection {
    /// The instance.
    pub instance: InstanceId,
    /// The model it places.
    pub model: ModelId,
    /// The section's heading: *Model* or *Heightmap*.
    pub title: String,
    /// The sizes: X, Y and Z of a mesh; Width and Height of a heightmap.
    pub sizes: Vec<Row>,
    /// Whether the sizes start locked together: a mesh scaled as a
    /// whole. A heightmap's two are its picture's proportions.
    pub even: bool,
    /// Top.
    pub top: Row,
    /// Bottom, read back: *Bottom 4 mm below the stock top*.
    pub bottom: String,
    /// What validation says of the bottom: below the stock.
    pub bottom_problems: Problems,
    /// A mesh's rows.
    pub mesh: Option<MeshRows>,
    /// A heightmap's rows.
    pub heightmap: Option<HeightmapRows>,
    /// A contour heightmap's rows.
    pub contour: Option<ContourRows>,
    /// Whether the instance is locked: its placing is read-only.
    pub locked: bool,
    /// The model's file (capabilities 136, 137 and 139).
    pub source: SourceRows,
    /// *Centre in thickness*, in a two-sided project with a thickness
    /// (two-sided functional spec, capability 158); `None` otherwise.
    pub centre: Option<CentreRow>,
}

/// *Centre in thickness* and what it reads back (capability 158).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CentreRow {
    /// The button's label.
    pub label: String,
    /// Its help.
    pub help: String,
    /// The stock above the model and below it: *3 mm of stock above the
    /// model, 3 mm below it*.
    pub read_back: String,
    /// Whether it can be pressed: not while the instance is locked.
    pub enabled: bool,
}

/// How a model's file stands, as Source shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceShown {
    /// The model records no file.
    None,
    /// The file holds what the model was made from, or has not been
    /// looked at yet.
    Same,
    /// The file holds something else: **Update** takes it.
    Changed,
    /// No file is there.
    Missing,
    /// The file is there and does not read as a model.
    Unreadable,
    /// The path is never opened unasked, or cannot be found until the
    /// project has a folder.
    NotFollowed,
}

/// A model's Source: where its file is, how the file stands against
/// the model, and what can be done about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRows {
    /// The path, as the project records it; *No file* without one.
    pub path: String,
    /// How the file stands.
    pub shown: SourceShown,
    /// That, in words: *Up to date*, *Changed*, *Not found*, *Not
    /// followed: a network path is opened only when you name the file*.
    pub state: String,
    /// What validation says at the path: one that is never followed.
    pub problems: Problems,
    /// Whether the file is there, at a path that is followed: what
    /// *Show in folder* and *Open* need. Nothing else is ever handed to
    /// the system.
    pub on_disk: bool,
    /// Whether *Open* is offered: the file is a model file by its name
    /// and was read as a model in this session
    /// ([`dc_job::model::may_open`]). The system runs what it is handed
    /// when that is a program, and a project can record any name.
    pub can_open: bool,
    /// The Update automatically switch.
    pub follow: bool,
}

/// The Source of `model`, as the session's links find its file.
fn source_rows(app: &App, model: &dc_project::Model) -> SourceRows {
    use dc_job::model::{NotFollowed, Recorded, SourceState, classify};
    let strings = app.strings();
    let Some(source) = &model.source else {
        return SourceRows {
            path: strings.get(StrKey::ModelSourceNone).to_owned(),
            shown: SourceShown::None,
            state: String::new(),
            problems: Problems::none(),
            on_disk: false,
            can_open: false,
            follow: false,
        };
    };
    // A path below the project's folder is nowhere until there is one.
    let unsaved =
        app.source().is_none() && matches!(classify(&source.path), Recorded::InsideProject(_));
    let (shown, state) = match app.links().state(app.project(), &model.id) {
        _ if unsaved => (
            SourceShown::NotFollowed,
            strings.get(StrKey::ModelStateUnsaved).to_owned(),
        ),
        SourceState::Same => (
            SourceShown::Same,
            strings.get(StrKey::ModelStateSame).to_owned(),
        ),
        SourceState::Changed(_) => (
            SourceShown::Changed,
            strings.get(StrKey::ModelStateChanged).to_owned(),
        ),
        SourceState::Missing => (
            SourceShown::Missing,
            strings.get(StrKey::ModelStateMissing).to_owned(),
        ),
        SourceState::Unreadable(reason) => (
            SourceShown::Unreadable,
            strings.fmt(StrKey::ModelStateUnreadable, &[("reason", &reason)]),
        ),
        SourceState::NotFollowed(why) => {
            let reason = strings.get(match why {
                NotFollowed::Network => StrKey::ModelReasonNetwork,
                NotFollowed::Device => StrKey::ModelReasonDevice,
                NotFollowed::Outside => StrKey::ModelReasonOutside,
            });
            (
                SourceShown::NotFollowed,
                strings.fmt(StrKey::ModelStateNotFollowed, &[("reason", reason)]),
            )
        }
    };
    let at = format!("models[{}].source.path", model.id);
    SourceRows {
        path: source.path.clone(),
        shown,
        state,
        problems: Problems::found(
            strings,
            app.warnings()
                .iter()
                .filter(|finding| finding.field.as_deref() == Some(at.as_str())),
        ),
        on_disk: !unsaved && app.links().is_there(app.project(), &model.id),
        can_open: !unsaved
            && dc_job::model::may_open(
                &source.path,
                app.links().was_read(app.project(), &model.id),
            ),
        follow: source.follow,
    }
}

/// A number as a field shows it: to `decimals` places, the zeros that
/// say nothing dropped.
fn number_text(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The Properties of instance `id`, when it places a model.
#[must_use]
pub fn section(app: &App, id: &InstanceId) -> Option<ModelSection> {
    let scene = app.scene().model(id)?;
    let strings = app.strings();
    let project = app.project();
    let display = project.display_units;
    let placement = scene.placement;
    let unit = units::suffix(display);
    let found = |path: String| {
        Problems::found(
            strings,
            app.warnings()
                .iter()
                .filter(|finding| finding.field.as_deref() == Some(path.as_str())),
        )
    };
    let row = |field: ModelField, text: String, unit: &'static str| Row {
        field,
        label: strings.get(field.label()).to_owned(),
        help: strings.get(field.help()).to_owned(),
        text,
        unit,
        enabled: !(scene.locked && field.places()),
        problems: Problems::none(),
    };
    let length = |field: ModelField, mm: f64| row(field, units::field_text(mm, display), unit);
    let [x, y, z] = placement.size_mm;
    let is_mesh = matches!(scene.model.shape, ModelShape::Mesh(_));
    let sizes = if is_mesh {
        vec![
            length(ModelField::SizeX, x),
            length(ModelField::SizeY, y),
            length(ModelField::SizeZ, z),
        ]
    } else {
        vec![length(ModelField::Width, x), length(ModelField::Height, y)]
    };
    let mut top = row(
        ModelField::Top,
        placement
            .top_mm
            .map_or_else(String::new, |mm| units::field_text(mm, display)),
        unit,
    );
    top.problems = found(format!("instances[{id}].z_top_mm"));
    let bottom = placement.bottom_mm.map_or_else(
        || strings.get(StrKey::ModelBottomUnknown).to_owned(),
        |mm| {
            strings.fmt(
                StrKey::ModelBottom,
                &[("depth", &units::format(mm, display, decimals_for(display)))],
            )
        },
    );
    let mut contour_rows = None;
    let (mesh, heightmap) = match &scene.model.shape {
        ModelShape::Contour(model) => {
            let depth_mm = depth(project, id).ok().flatten();
            let span = dc_job::model::Span {
                top_mm: placement.top_mm.unwrap_or(0.0),
                depth_mm: depth_mm.unwrap_or(1.0),
            };
            // Validation's findings, as the Warnings drawer has them:
            // S31 at the instance's Top, the rest at the model's rows.
            let rows_at = format!("models[{}].shape", scene.model.id);
            let top_at = format!("instances[{id}].z_top_mm");
            let problems: Vec<contour::Said> = app
                .warnings()
                .iter()
                .filter_map(|finding| {
                    let field = finding.field.as_deref()?;
                    let code = finding.code.as_deref().unwrap_or("");
                    let out_of_stock = code == "contour_depth_out_of_stock" && field == top_at;
                    (out_of_stock || (code.starts_with("contour_") && field.starts_with(&rows_at)))
                        .then(|| contour::Said {
                            message: finding.message.clone(),
                            error: finding.tier == dc_job::Tier::Error,
                            out_of_stock,
                        })
                })
                .collect();
            let mut depth_row = row(
                ModelField::Depth,
                depth_mm.map_or_else(String::new, |mm| units::field_text(mm, display)),
                unit,
            );
            depth_row.help = strings.get(StrKey::ModelContourDepthHelp).to_owned();
            contour_rows =
                contour::shown(strings, model, span, display, &problems).map(|shown| ContourRows {
                    depth: depth_row,
                    margin: row(
                        ModelField::Margin,
                        units::field_text(model.margin_mm, display),
                        unit,
                    ),
                    shown,
                });
            (None, None)
        }
        ModelShape::Mesh(mesh) => (
            Some(MeshRows {
                turn: [
                    row(ModelField::TurnX, number_text(mesh.turn_x_deg, 3), "°"),
                    row(ModelField::TurnY, number_text(mesh.turn_y_deg, 3), "°"),
                ],
                turned: mesh.turn_x_deg != 0.0 || mesh.turn_y_deg != 0.0,
                units: mesh.units,
                up: mesh.up,
                flipped: mesh.flipped,
            }),
            None,
        ),
        ModelShape::Heightmap(heightmap) => {
            let depth_mm = depth(project, id).ok().flatten();
            (
                None,
                Some(HeightmapRows {
                    depth: row(
                        ModelField::Depth,
                        depth_mm.map_or_else(String::new, |mm| units::field_text(mm, display)),
                        unit,
                    ),
                    inverted: !heightmap.white_is_high,
                    curve: row(ModelField::Curve, number_text(heightmap.gamma, 3), ""),
                    smoothing: row(
                        ModelField::Smoothing,
                        number_text(heightmap.smoothing_px, 2),
                        "px",
                    ),
                    values: heightmap.value_range.map(|(low, high)| {
                        strings.fmt(
                            StrKey::ModelValues,
                            &[
                                ("low", &number_text(low, 4).replace('-', "\u{2212}")),
                                ("high", &number_text(high, 4).replace('-', "\u{2212}")),
                            ],
                        )
                    }),
                }),
            )
        }
    };
    Some(ModelSection {
        instance: id.clone(),
        model: scene.model.id.clone(),
        title: strings
            .get(match scene.model.shape {
                ModelShape::Mesh(_) => StrKey::ModelTitleMesh,
                ModelShape::Heightmap(_) => StrKey::ModelTitleHeightmap,
                ModelShape::Contour(_) => StrKey::ModelTitleContour,
            })
            .to_owned(),
        sizes,
        even: placement.is_even(),
        top,
        bottom,
        bottom_problems: found(format!("instances[{id}].z_bottom_mm")),
        mesh,
        heightmap,
        contour: contour_rows,
        locked: scene.locked,
        source: source_rows(app, &scene.model),
        centre: centre_row(app, id, scene.locked),
    })
}

/// *Centre in thickness* for instance `id`: only in a two-sided project
/// whose stock has a thickness, and an instance with both its heights.
fn centre_row(app: &App, id: &InstanceId, locked: bool) -> Option<CentreRow> {
    let project = app.project();
    let strings = app.strings();
    let display = project.display_units;
    if !project.stock.sides.is_two() {
        return None;
    }
    let thickness_mm = project.stock.thickness_mm?;
    let instance = project.instances.iter().find(|i| i.id == *id)?;
    let (top_mm, bottom_mm) = (instance.z_top_mm?, instance.z_bottom_mm?);
    let length = |mm: f64| units::format(mm, display, decimals_for(display));
    Some(CentreRow {
        label: strings.get(StrKey::ModelCentre).to_owned(),
        help: strings.get(StrKey::ModelCentreHelp).to_owned(),
        read_back: strings.fmt(
            StrKey::ModelCentreReadBack,
            &[
                ("above", &length(thickness_mm - top_mm)),
                ("below", &length(bottom_mm)),
            ],
        ),
        enabled: !locked,
    })
}

/// *Centre in thickness* pressed in `section`: one
/// [`Command::SetModel`].
#[must_use]
pub fn centre(section: &ModelSection) -> Command {
    set(
        section,
        ModelEdit::CentreInThickness {
            instance: section.instance.clone(),
        },
    )
}

/// The places a depth is read back to, in `display` units.
const fn decimals_for(display: dc_project::Units) -> usize {
    match display {
        dc_project::Units::Mm => 2,
        dc_project::Units::Inch => 3,
    }
}

/// A plain number typed in a field, a `°` or a `px` after it allowed.
fn parse_number(strings: &Strings, text: &str) -> Result<f64, CommandError> {
    let trimmed = text.trim();
    let bare = trimmed
        .trim_end_matches('°')
        .trim_end_matches("px")
        .trim()
        .replace('\u{2212}', "-");
    bare.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| CommandError::NotAQuantity {
            text: trimmed.to_owned(),
            reason: strings.get(StrKey::ModelNotANumber).to_owned(),
        })
}

/// A turn held to one turn: over −180° and up to 180°.
fn one_turn(deg: f64) -> f64 {
    let turned = deg.rem_euclid(360.0);
    if turned > 180.0 {
        turned - 360.0
    } else {
        turned
    }
}

/// The command typing `typed` in `field` of `section` makes: one
/// [`Command::SetModel`]. `free` is the sizes' lock opened: a mesh's Z
/// is then set alone, and a heightmap's width and height each on its
/// own.
///
/// # Errors
///
/// [`CommandError::NotAQuantity`] when the text is not a length (a
/// number, for a turn, a curve and the smoothing), and
/// [`CommandError::NothingToDo`] for a field that is not this model's.
/// What the value itself cannot be is the command's to refuse.
pub fn typed(
    app: &App,
    section: &ModelSection,
    field: ModelField,
    typed: &str,
    free: bool,
) -> Result<Command, CommandError> {
    let strings = app.strings();
    let project = app.project();
    let display = project.display_units;
    let scene = app
        .scene()
        .model(&section.instance)
        .ok_or(CommandError::NothingToDo)?;
    let instance = section.instance.clone();
    let lock = if free {
        SizeLock::Unlocked
    } else {
        SizeLock::Locked
    };
    let size = |axis: SizeAxis| -> Result<ModelEdit, CommandError> {
        Ok(ModelEdit::Size {
            instance: instance.clone(),
            axis,
            size_mm: units::parse_length_mm(typed, display)?,
            lock,
        })
    };
    let edit = match field {
        ModelField::SizeX => size(SizeAxis::X)?,
        ModelField::SizeY => size(SizeAxis::Y)?,
        ModelField::SizeZ => size(SizeAxis::Z)?,
        ModelField::Top => ModelEdit::Top {
            instance,
            top_mm: units::parse_length_mm(typed, display)?,
        },
        ModelField::TurnX | ModelField::TurnY => {
            let ModelShape::Mesh(mesh) = &scene.model.shape else {
                return Err(CommandError::NothingToDo);
            };
            let deg = one_turn(parse_number(strings, typed)?);
            if field == ModelField::TurnX {
                ModelEdit::Turn {
                    x_deg: deg,
                    y_deg: mesh.turn_y_deg,
                }
            } else {
                ModelEdit::Turn {
                    x_deg: mesh.turn_x_deg,
                    y_deg: deg,
                }
            }
        }
        ModelField::Width | ModelField::Height
            if matches!(scene.model.shape, ModelShape::Contour(_)) =>
        {
            // A contour heightmap keeps its drawing's proportions.
            let mm = units::parse_length_mm(typed, display)?;
            let [scale_x, scale_y, _] = scene.placement.scale;
            let own = |mm: f64, scale: f64| if scale > 0.0 { mm / scale } else { mm };
            if field == ModelField::Width {
                ModelEdit::Footprint {
                    width_mm: Some(own(mm, scale_x)),
                    height_mm: None,
                }
            } else {
                ModelEdit::Footprint {
                    width_mm: None,
                    height_mm: Some(own(mm, scale_y)),
                }
            }
        }
        ModelField::Width | ModelField::Height => {
            let ModelShape::Heightmap(heightmap) = &scene.model.shape else {
                return Err(CommandError::NothingToDo);
            };
            // The footprint is the model's own; the instance may scale
            // it, and what is typed is the size as placed.
            let mm = units::parse_length_mm(typed, display)?;
            let [scale_x, scale_y, _] = scene.placement.scale;
            let own = |mm: f64, scale: f64| if scale > 0.0 { mm / scale } else { mm };
            match (field, free) {
                (ModelField::Width, false) => ModelEdit::Footprint {
                    width_mm: Some(own(mm, scale_x)),
                    height_mm: None,
                },
                (ModelField::Width, true) => ModelEdit::Footprint {
                    width_mm: Some(own(mm, scale_x)),
                    height_mm: Some(heightmap.height_mm),
                },
                (_, false) => ModelEdit::Footprint {
                    width_mm: None,
                    height_mm: Some(own(mm, scale_y)),
                },
                (_, true) => ModelEdit::Footprint {
                    width_mm: Some(heightmap.width_mm),
                    height_mm: Some(own(mm, scale_y)),
                },
            }
        }
        ModelField::Margin => ModelEdit::Contour {
            instance,
            change: contour::margin(typed, display)?,
        },
        ModelField::Depth => {
            if !matches!(
                scene.model.shape,
                ModelShape::Heightmap(_) | ModelShape::Contour(_)
            ) {
                return Err(CommandError::NothingToDo);
            }
            ModelEdit::Depth {
                instance,
                depth_mm: units::parse_length_mm(typed, display)?,
            }
        }
        ModelField::Curve => ModelEdit::Gamma(parse_number(strings, typed)?),
        ModelField::Smoothing => ModelEdit::Smoothing {
            smoothing_px: parse_number(strings, typed)?,
        },
    };
    Ok(Command::SetModel {
        id: section.model.clone(),
        edit,
    })
}

/// A change of `section`'s contour heightmap (Group by, Rest, the order,
/// Include, a custom height, Space evenly): one [`Command::SetModel`].
#[must_use]
pub fn contour_change(section: &ModelSection, change: dc_job::model::ContourEdit) -> Command {
    set(
        section,
        ModelEdit::Contour {
            instance: section.instance.clone(),
            change,
        },
    )
}

/// A quarter turn more or less about X or about Y (the ±90° buttons):
/// `field` is [`ModelField::TurnX`] or [`ModelField::TurnY`].
///
/// # Errors
///
/// [`CommandError::NothingToDo`] for a heightmap, which is not turned.
pub fn turn_by(
    app: &App,
    section: &ModelSection,
    field: ModelField,
    by_deg: f64,
) -> Result<Command, CommandError> {
    let scene = app
        .scene()
        .model(&section.instance)
        .ok_or(CommandError::NothingToDo)?;
    let ModelShape::Mesh(mesh) = &scene.model.shape else {
        return Err(CommandError::NothingToDo);
    };
    let (x_deg, y_deg) = if field == ModelField::TurnY {
        (mesh.turn_x_deg, one_turn(mesh.turn_y_deg + by_deg))
    } else {
        (one_turn(mesh.turn_x_deg + by_deg), mesh.turn_y_deg)
    };
    Ok(Command::SetModel {
        id: section.model.clone(),
        edit: ModelEdit::Turn { x_deg, y_deg },
    })
}

/// A change of `section`'s model that is no typed value: *Reset* of its
/// turn ([`ModelEdit::Turn`] to 0 and 0), its units, its up axis, its
/// flip, a heightmap's *Invert*.
#[must_use]
pub fn set(section: &ModelSection, edit: ModelEdit) -> Command {
    Command::SetModel {
        id: section.model.clone(),
        edit,
    }
}
