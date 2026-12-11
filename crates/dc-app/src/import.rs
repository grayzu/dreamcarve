// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Import drawing sheet's model (functional spec, capabilities 51 and
//! 55; mock-up `02-import-dialog.svg`; `docs/specs/phase-4/design.md`,
//! "Test plan → Import"). The shell reads the file and hands the bytes
//! here; `dc-import` parses them with the options the sheet shows, which
//! are `dreamcarve init`'s flags: for a DXF the units (`--units`, required
//! when the file declares none), the join tolerance (`--join-tolerance`)
//! and the layers (`--layer`). An SVG has no options. Every change of an
//! option reads the bytes again, so what the sheet shows (the counts, the
//! layer list, the preview, the notes) is what *Import* adds.
//!
//! The sheet also lists the artwork checks of the drawing
//! ([`DrawingImport::checks`]; capability 55, acceptance 106), in the
//! CLI's words: for an SVG the checks `dreamcarve init` prints for the
//! file, for a DXF the two `dreamcarve check` reads from the shapes the
//! import would add. They are read once with each read of the bytes,
//! never when the sheet is drawn, and never disable *Import*. The app
//! does not clean a drawing: [`DrawingImport::advises_prep`] says when
//! the sheet points to `dreamcarve image-prep` and the book's chapter
//! ([`PREPARING_ARTWORK_URL`]).
//!
//! The sheet imports into the open project ([`Purpose::Import`], through
//! [`crate::App::import_drawing`]) or makes a new project from the drawing
//! ([`Purpose::New`], [`crate::App::new_from_drawing`]).
//!
//! The Add picture sheet's model is [`PictureImport`] (capabilities 51 and
//! 56): the picture decoded once to the grayscale a bitmap stores
//! (`dc_import::bitmap`, as `dreamcarve image add` decodes it), and the one
//! thing the sheet asks, the width *or* the height, with the other
//! following the pixels. It adds a bitmap to the open project
//! ([`crate::App::import_picture`]) or makes a new project round the
//! picture ([`crate::App::new_from_picture`]).
//!
//! The model sheet's model is [`ModelImport`] (phase 7 functional spec,
//! capabilities 128 to 134): a mesh (STL, OBJ, 3MF) or a picture of
//! heights (PNG, JPEG, TIFF), read once by `dc_import::model` as
//! `dreamcarve model add` reads it, with what the sheet asks: for a mesh
//! its units, where the file does not state them, and which way is up;
//! for a heightmap its size on the stock, how far below the stock top
//! its brightest and its darkest pixel are, its curve and its smoothing.
//! It adds models to the open project ([`crate::App::import_model`]) or
//! makes a new project round one ([`crate::App::new_from_model`]).
//!
//! [`FileKind::of`] says what a file is by its name, and
//! [`crate::App::drop_file`] what a file dropped on the window becomes
//! ([`Dropped`]): the project opened, or the sheet for its kind.

use std::collections::BTreeSet;
use std::sync::Arc;

use dc_geometry::{Point, Polyline, Rect};
use dc_import::model::{Gray16, HeightsFile, MeshFile, ModelFormat};
use dc_import::{
    DxfImportOptions, DxfLayer, DxfUnits, ImageFormat, ImportError, ImportWarning,
    JOIN_TOLERANCE_DEFAULT_MM, SvgImportOptions,
};
use dc_job::model::{HeightmapChoice, MeshChoice, Placed, SourceFile, Standing, TopView};
use dc_job::picture::PictureSize;
use dc_job::{Check, Drawing, JobError, Tier, checks};
use dc_project::{
    Grayscale, HeightmapModel, MeshData, MeshModel, MeshUnits, Model, ModelId, ModelShape,
    PictureData, PostProcessorRef, Project, Units, UpAxis,
};

use crate::app::Opened;
use crate::command::Command;
use crate::strings::{StrKey, Strings};

/// The *Preparing artwork* chapter of the book, which says what each
/// artwork check means and what `dreamcarve image-prep` does about it:
/// where the sheet's line under its checks leads.
pub const PREPARING_ARTWORK_URL: &str =
    "https://grayzu.github.io/dreamcarve/user-guide/preparing-artwork.html";

/// What a file is, by its name's extension in any case: what the window
/// does with one dropped on it, passed on the command line or chosen
/// (capabilities 51, 55 and 56).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// A `.dcv` project: it opens.
    Project,
    /// An `.svg` or `.dxf` drawing: the Add drawing sheet.
    Drawing(DrawingFormat),
    /// A `.png`, `.jpg` or `.jpeg` picture: the Add picture sheet. A
    /// picture is a bitmap to trace or to carve as a Photo V-Carve
    /// unless the user says it is a heightmap: by choosing it from *Add
    /// model*, or with the picture sheet's *Add as a model*.
    Picture(ImageFormat),
    /// A `.stl`, `.obj` or `.3mf` mesh, or a `.tif` or `.tiff` picture
    /// of heights: the model sheet (phase 7, capabilities 128 and 132).
    Model(ModelFormat),
}

impl FileKind {
    /// The kind of the file named `name`, or `None` when its extension
    /// names nothing DreamCarve reads.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        // `.svg` alone is a hidden file with no extension, as a path
        // reads it.
        let (_, extension) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())?;
        if extension.eq_ignore_ascii_case("dcv") {
            Some(Self::Project)
        } else if extension.eq_ignore_ascii_case("svg") {
            Some(Self::Drawing(DrawingFormat::Svg))
        } else if extension.eq_ignore_ascii_case("dxf") {
            Some(Self::Drawing(DrawingFormat::Dxf))
        } else if let Some(picture) = ImageFormat::from_extension(extension) {
            Some(Self::Picture(picture))
        } else {
            // What is left that `dc_import::model` knows by its name: a
            // mesh, and a TIFF, which is a model and nothing else.
            dc_import::model::sniff(name, &[])
                .filter(|format| format.is_mesh() || *format == ModelFormat::Tiff)
                .map(Self::Model)
        }
    }

    /// The model `name` is read as when the user says it is one (*Add
    /// model*, *New from model…*): a mesh, a TIFF, and a PNG or a JPEG
    /// too, as a picture of heights.
    #[must_use]
    pub fn as_model(name: &str) -> Option<ModelFormat> {
        dc_import::model::sniff(name, &[])
    }
}

/// What a file dropped on the window became ([`crate::App::drop_file`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Dropped {
    /// A `.dcv`: the project is open, and this is what opening reported.
    Project(Opened),
    /// A drawing: the Add drawing sheet's model, for the window to show.
    Drawing(Box<DrawingImport>),
    /// A picture: the Add picture sheet's model, for the window to show.
    Picture(Box<PictureImport>),
    /// A mesh or a TIFF of heights: the model sheet's model, for the
    /// window to show.
    Model(Box<ModelImport>),
}

/// `name` without its last extension: a new project's name and a bitmap's,
/// as `init` and `image add` name them from the file.
pub(crate) fn stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// The drawing formats the sheet reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingFormat {
    /// An SVG, from Inkscape or a browser: no options.
    Svg,
    /// A DXF, from CAD: units, join tolerance, layers.
    Dxf,
}

/// What the sheet's *Import* does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Adds the shapes to the open project, placed as drawn (File ▸
    /// Import…, a drop).
    Import,
    /// Makes a new project round the drawing, as `init` does without its
    /// placeholder tool and Profile (File ▸ New from drawing…).
    New,
}

/// The counts the sheet's header shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// Shapes with a closed outline, which Profile and Pocket can cut.
    pub closed: usize,
    /// Shapes that are open paths only.
    pub open: usize,
    /// Layers in the file (a DXF's); 0 for an SVG.
    pub layers: usize,
}

/// What the sheet's preview draws (capability 55): the drawing's outlines
/// as drawn and their bounds, and nothing else, so no stock outline.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// The shapes' outlines, mm, Y-up, the drawing's origin at 0,0.
    pub outlines: Vec<Polyline>,
    /// Their bounds, mm: the drawing's.
    pub bounds: Rect,
}

/// The sheet's state: the file, the options, and the last read.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawingImport {
    format: DrawingFormat,
    name: String,
    bytes: Vec<u8>,
    purpose: Purpose,
    /// The units chosen in the dropdown; `None` reads the file's.
    units: Option<Units>,
    join_tolerance_mm: f64,
    /// The layers unticked. A layer starts ticked, as `init` without
    /// `--layer` imports every layer.
    unticked: BTreeSet<String>,
    /// Whether the file declares no units DreamCarve scales from, as found
    /// by the first read.
    units_required: bool,
    /// The units `$INSUNITS` declares, when it declares usable ones.
    declared: Option<DxfUnits>,
    /// The file's layers, from the last read that worked.
    layers: Vec<DxfLayer>,
    /// The last read: the drawing and its warnings, or the importer's
    /// refusal.
    read: Result<(Drawing, Vec<ImportWarning>), String>,
    /// The artwork checks of the last read ([`DrawingImport::checks`]).
    checks: Vec<Check>,
}

impl DrawingImport {
    /// The sheet over `bytes`, the file `name` (with its extension), read
    /// at once with the importer's defaults: the file's units, the 0.01 mm
    /// join tolerance, every layer.
    #[must_use]
    pub fn open(format: DrawingFormat, name: &str, bytes: Vec<u8>, purpose: Purpose) -> Self {
        let mut sheet = Self {
            format,
            name: name.to_owned(),
            bytes,
            purpose,
            units: None,
            join_tolerance_mm: JOIN_TOLERANCE_DEFAULT_MM,
            unticked: BTreeSet::new(),
            units_required: false,
            declared: None,
            layers: Vec::new(),
            read: Err(String::new()),
            checks: Vec::new(),
        };
        let first = sheet.import();
        sheet.units_required = matches!(first, Err(ImportError::UnitsUnknown { .. }));
        sheet.take(first);
        sheet
    }

    /// The file's format.
    #[must_use]
    pub fn format(&self) -> DrawingFormat {
        self.format
    }

    /// The file's name, with its extension, as the undo label names it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's name without its extension: a new project's name, as
    /// `init` names it.
    #[must_use]
    pub fn stem(&self) -> &str {
        stem(&self.name)
    }

    /// What *Import* does.
    #[must_use]
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// Whether the file declares no units, so the dropdown must be set
    /// before *Import* (`init --units`).
    #[must_use]
    pub fn units_required(&self) -> bool {
        self.units_required
    }

    /// The units the file declares in `$INSUNITS`, when it declares
    /// usable ones.
    #[must_use]
    pub fn declared_units(&self) -> Option<DxfUnits> {
        self.declared
    }

    /// The units chosen in the dropdown; `None` reads the file's.
    #[must_use]
    pub fn units(&self) -> Option<Units> {
        self.units
    }

    /// Chooses the drawing's units, overriding the file's; `None` reads
    /// the file's again.
    pub fn set_units(&mut self, units: Option<Units>) {
        self.units = units;
        self.reread();
    }

    /// The join tolerance, mm.
    #[must_use]
    pub fn join_tolerance_mm(&self) -> f64 {
        self.join_tolerance_mm
    }

    /// Sets the join tolerance, mm. A negative or non-finite one is the
    /// importer's refusal, shown as [`DrawingImport::blocked`].
    pub fn set_join_tolerance_mm(&mut self, tolerance_mm: f64) {
        self.join_tolerance_mm = tolerance_mm;
        self.reread();
    }

    /// The file's layers, in name order, with what each holds: empty for
    /// an SVG, or until the file can be read. The list does not change
    /// with the ticks.
    #[must_use]
    pub fn layers(&self) -> &[DxfLayer] {
        &self.layers
    }

    /// Whether layer `name` is ticked for import.
    #[must_use]
    pub fn is_ticked(&self, name: &str) -> bool {
        !self.unticked.contains(name)
    }

    /// Ticks or unticks layer `name`.
    pub fn set_layer(&mut self, name: &str, ticked: bool) {
        let changed = if ticked {
            self.unticked.remove(name)
        } else {
            self.unticked.insert(name.to_owned())
        };
        if changed {
            self.reread();
        }
    }

    /// What the last read holds, or `None` when the file could not be
    /// read with these options.
    #[must_use]
    pub fn summary(&self) -> Option<Summary> {
        let (drawing, _) = self.read.as_ref().ok()?;
        let definitions = match drawing {
            Drawing::Svg(import) => &import.definitions,
            Drawing::Dxf(import) => &import.definitions,
        };
        let closed = definitions
            .iter()
            .filter(|d| d.profiles.iter().any(Polyline::is_closed))
            .count();
        Some(Summary {
            closed,
            open: definitions.len() - closed,
            layers: self.layers.len(),
        })
    }

    /// Why *Import* is disabled: the importer's refusal (for a DXF with no
    /// units, the message `init` prints without `--units`), or that the
    /// options leave nothing to import. `None` when it is enabled.
    #[must_use]
    pub fn blocked(&self) -> Option<String> {
        match &self.read {
            Err(message) => Some(message.clone()),
            Ok((drawing, _)) if drawing.bounds().is_none() => Some(JobError::NoShapes.to_string()),
            Ok(_) => None,
        }
    }

    /// The importer's warnings for the last read: what the Warnings panel
    /// lists after the import. For an SVG they are the ones `init` prints
    /// beside its checks: the importer's own about text, images, clip
    /// paths and masks are left out, since a check counts each of those
    /// over the whole document ([`DrawingImport::checks`]).
    #[must_use]
    pub fn warnings(&self) -> &[ImportWarning] {
        self.read.as_ref().map_or(&[], |(_, warnings)| warnings)
    }

    /// The artwork checks that fired on the last read, in the CLI's order
    /// and words (capability 55): for an SVG the checks `dreamcarve init`
    /// prints for the file ([`checks::svg`]), or the one line that says
    /// they could not run; for a DXF, which has no paint, the two
    /// `dreamcarve check` reads from shapes ([`checks::drawing`]), read
    /// from the shapes the import would add with the units, the join
    /// tolerance and the layers chosen. Empty while the file cannot be
    /// read. Held from the read, so listing them costs nothing; none of
    /// them disables *Import* ([`DrawingImport::blocked`]).
    #[must_use]
    pub fn checks(&self) -> &[Check] {
        &self.checks
    }

    /// Whether the sheet points to `dreamcarve image-prep` and the
    /// *Preparing artwork* chapter under its checks: when one fired. The
    /// app does not clean a drawing itself.
    #[must_use]
    pub fn advises_prep(&self) -> bool {
        self.checks
            .iter()
            .any(|check| check.code != checks::SKIPPED)
    }

    /// What the import leaves in the Warnings panel as notes, each under
    /// the file's name ([`crate::App::import_drawing`]): the importer's
    /// warnings as it words them, then each check that cannot be read
    /// again from the project, with its code. The two that can
    /// (`shapes_overlap`, `feature_below_size`) are not notes: the panel
    /// lists them from the shapes for as long as they hold
    /// ([`crate::App::artwork_checks`]).
    #[must_use]
    pub fn notes(&self, strings: &Strings) -> Vec<String> {
        let importer = self.warnings().iter().map(|warning| {
            strings.fmt(
                StrKey::AppImportNote,
                &[("name", &self.name), ("note", &warning.to_string())],
            )
        });
        let checks = self
            .checks
            .iter()
            .filter(|check| !check.read_from_shapes())
            .map(|check| {
                strings.fmt(
                    StrKey::AppImportCheckNote,
                    &[
                        ("name", &self.name),
                        ("code", check.code),
                        ("note", &check.message),
                    ],
                )
            });
        importer.chain(checks).collect()
    }

    /// How many of [`DrawingImport::notes`] say the import left part of
    /// the drawing out or changed it: the importer's warnings, and the
    /// checks that stand in for the ones it leaves to them (text, images,
    /// clip paths, masks). These mark the Design step until the file is
    /// saved ([`crate::steps::Session::import_warnings`]), as the
    /// importer's warnings always have. The other notes of a drawing's
    /// paint are advice about shapes imported whole and mark nothing: a
    /// cut-out's outline drawn as a hairline has one and needs no fix.
    #[must_use]
    pub fn left_out(&self) -> usize {
        self.warnings().len()
            + self
                .checks
                .iter()
                .filter(|check| check.says_something_was_left_out())
                .count()
    }

    /// The drawing *Import* adds, when it is enabled.
    #[must_use]
    pub fn drawing(&self) -> Option<&Drawing> {
        match &self.read {
            Ok((drawing, _)) if drawing.bounds().is_some() => Some(drawing),
            _ => None,
        }
    }

    /// The command *Import* runs into the open project, when it is
    /// enabled: one undo step, *Import plaque.dxf*.
    #[must_use]
    pub fn command(&self) -> Option<Command> {
        Some(Command::ImportDrawing {
            drawing: self.drawing()?.clone(),
            name: self.name.clone(),
        })
    }

    /// The shapes' outlines as drawn (mm, Y-up, the drawing's origin at
    /// 0,0), for the preview: empty when nothing would be imported.
    #[must_use]
    pub fn outlines(&self) -> Vec<Polyline> {
        let Ok((drawing, _)) = &self.read else {
            return Vec::new();
        };
        let (definitions, instances) = match drawing {
            Drawing::Svg(import) => (&import.definitions, &import.instances),
            Drawing::Dxf(import) => (&import.definitions, &import.instances),
        };
        instances
            .iter()
            .filter_map(|instance| {
                let definition = definitions.iter().find(|d| d.id == instance.definition)?;
                Some(
                    definition
                        .profiles
                        .iter()
                        .filter_map(|p| instance.transform.apply_polyline(p).ok()),
                )
            })
            .flatten()
            .collect()
    }

    /// The bounds of [`DrawingImport::outlines`], mm.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        self.read.as_ref().ok()?.0.bounds()
    }

    /// The sheet's preview: the drawing alone, as drawn (capability 55),
    /// with no stock outline and no origin, for the sheet to fit to its
    /// box. `None` when nothing would be imported.
    #[must_use]
    pub fn preview(&self) -> Option<Preview> {
        Some(Preview {
            bounds: self.bounds()?,
            outlines: self.outlines(),
        })
    }

    /// Reads the bytes with the current options and keeps the result.
    fn reread(&mut self) {
        let read = self.import();
        self.take(read);
    }

    fn take(&mut self, mut read: Result<(Drawing, Vec<ImportWarning>), ImportError>) {
        // The checks are read here, once for each read of the bytes: the
        // sheet lists what is held.
        self.checks = match &mut read {
            Ok((Drawing::Svg(_), warnings)) => {
                warnings.retain(|warning| !checks::counted_by_svg_checks(warning));
                checks::svg(&self.bytes).unwrap_or_else(|skipped| vec![skipped])
            }
            Ok((drawing @ Drawing::Dxf(_), _)) => checks::drawing(drawing),
            Err(_) => Vec::new(),
        };
        if let Ok((Drawing::Dxf(import), _)) = &read {
            self.declared = import.units;
            self.layers.clone_from(&import.layers);
        }
        self.read = read.map_err(|e| e.to_string());
    }

    fn import(&self) -> Result<(Drawing, Vec<ImportWarning>), ImportError> {
        match self.format {
            DrawingFormat::Svg => dc_import::import_svg(&self.bytes, &SvgImportOptions::new())
                .map(|(import, warnings)| (Drawing::Svg(import), warnings)),
            DrawingFormat::Dxf => {
                let layers = (!self.unticked.is_empty()).then(|| {
                    self.layers
                        .iter()
                        .map(|l| l.name.clone())
                        .filter(|name| !self.unticked.contains(name))
                        .collect()
                });
                let options = DxfImportOptions {
                    units: self.units,
                    join_tolerance_mm: self.join_tolerance_mm,
                    layers,
                    ..DxfImportOptions::new()
                };
                dc_import::import_dxf(&self.bytes, &options)
                    .map(|(import, warnings)| (Drawing::Dxf(import), warnings))
            }
        }
    }
}

/// Which side of the picture the sheet's size gives; the other follows
/// the pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureSide {
    /// The footprint's width (`image add --width`).
    Width,
    /// The footprint's height (`image add --height`).
    Height,
}

/// Why the Add picture sheet's *Import* is disabled.
enum Refusal<'a> {
    /// The file could not be decoded: the importer's message.
    Unreadable(&'a str),
    /// Neither the width nor the height is typed yet.
    SizeMissing,
    /// The size cannot be placed: `image add`'s refusal, or `init`'s.
    Placement(JobError),
}

/// The Add picture sheet's state (capabilities 51 and 56): the picture,
/// decoded once, and the size typed. A picture has no other option.
#[derive(Debug, Clone, PartialEq)]
pub struct PictureImport {
    format: ImageFormat,
    name: String,
    purpose: Purpose,
    /// The picture as a bitmap stores it and what decoding converted, or
    /// the importer's refusal.
    read: Result<(Arc<Grayscale>, Vec<ImportWarning>), String>,
    /// The side last typed.
    side: PictureSide,
    /// Its length, mm; `None` until one is typed. Never defaulted: the
    /// file does not say how big the picture is on the stock.
    size_mm: Option<f64>,
}

impl PictureImport {
    /// The sheet over `bytes`, the file `name` (with its extension), a
    /// picture in `format` ([`FileKind::of`] reads it from the name),
    /// decoded at once as `image add` decodes it. The bytes are not kept.
    /// Decoding a large picture takes a moment: the shell may open the
    /// sheet on a worker thread.
    #[must_use]
    pub fn open(format: ImageFormat, name: &str, bytes: &[u8], purpose: Purpose) -> Self {
        Self {
            format,
            name: name.to_owned(),
            purpose,
            read: dc_import::bitmap::import(bytes, format)
                .map(|(pixels, warnings)| (Arc::new(pixels), warnings))
                .map_err(|e| e.to_string()),
            side: PictureSide::Width,
            size_mm: None,
        }
    }

    /// The file's format.
    #[must_use]
    pub fn format(&self) -> ImageFormat {
        self.format
    }

    /// The file's name, with its extension, as the undo label names it.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's name without its extension: the bitmap's name, and a
    /// new project's, as `image add` and `init` name them.
    #[must_use]
    pub fn stem(&self) -> &str {
        stem(&self.name)
    }

    /// What *Import* does.
    #[must_use]
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// The picture as the bitmap will store it: 8-bit gray, top row
    /// first, for the sheet's preview. `None` when the file could not be
    /// decoded.
    #[must_use]
    pub fn pixels(&self) -> Option<&Arc<Grayscale>> {
        self.read.as_ref().ok().map(|(pixels, _)| pixels)
    }

    /// The picture's size, `(width_px, height_px)`.
    #[must_use]
    pub fn size_px(&self) -> Option<(u32, u32)> {
        self.pixels().map(|p| (p.width_px, p.height_px))
    }

    /// What decoding converted (16-bit samples, transparency, colour to
    /// grayscale), in the importer's order: what `image add` warns of.
    #[must_use]
    pub fn warnings(&self) -> &[ImportWarning] {
        self.read.as_ref().map_or(&[], |(_, warnings)| warnings)
    }

    /// [`PictureImport::warnings`] as the notes the Warnings panel lists
    /// after the import, each under the file's name with its code, as
    /// `image add` prints it: `photo.jpg: image_colour_converted: the
    /// picture is in colour; …`. The sheet shows them before the import.
    #[must_use]
    pub fn notes(&self, strings: &Strings) -> Vec<String> {
        self.warnings()
            .iter()
            .map(|warning| {
                strings.fmt(
                    StrKey::AppPictureNote,
                    &[
                        ("name", &self.name),
                        ("code", warning.code()),
                        ("note", &warning.to_string()),
                    ],
                )
            })
            .collect()
    }

    /// The side last typed; the width before any is.
    #[must_use]
    pub fn side(&self) -> PictureSide {
        self.side
    }

    /// The size typed, as `image add` takes it; `None` until one is.
    #[must_use]
    pub fn size(&self) -> Option<PictureSize> {
        let size_mm = self.size_mm?;
        Some(match self.side {
            PictureSide::Width => PictureSize::Width { width_mm: size_mm },
            PictureSide::Height => PictureSize::Height { height_mm: size_mm },
        })
    }

    /// Sets the footprint's width, mm; the height follows the pixels. A
    /// width that is not a positive length is `image add`'s refusal,
    /// shown as [`PictureImport::blocked`].
    pub fn set_width_mm(&mut self, width_mm: f64) {
        self.side = PictureSide::Width;
        self.size_mm = Some(width_mm);
    }

    /// Sets the footprint's height, mm; the width follows the pixels.
    pub fn set_height_mm(&mut self, height_mm: f64) {
        self.side = PictureSide::Height;
        self.size_mm = Some(height_mm);
    }

    /// Forgets the size, as when the field is emptied.
    pub fn clear_size(&mut self) {
        self.size_mm = None;
    }

    /// The footprint the picture gets, `(width_mm, height_mm)`: the side
    /// typed and the other in the pixels' proportion, as
    /// [`PictureSize::footprint_mm`] rounds it. `None` while *Import* is
    /// disabled.
    #[must_use]
    pub fn footprint_mm(&self) -> Option<(f64, f64)> {
        self.placed(self.purpose).ok()
    }

    /// Why *Import* is disabled: the importer's refusal of the file (the
    /// message `image add` prints after `cannot import <file>: `), that no
    /// size is typed yet, or the refusal of the size (`image add`'s for
    /// the open project, `init`'s for a new one, whose stock is the
    /// picture's with a margin). `None` when it is enabled.
    #[must_use]
    pub fn blocked(&self, strings: &Strings) -> Option<String> {
        match self.placed(self.purpose) {
            Ok(_) => None,
            Err(Refusal::Unreadable(message)) => Some(message.to_owned()),
            Err(Refusal::SizeMissing) => {
                Some(strings.get(StrKey::AppPictureSizeMissing).to_owned())
            }
            Err(Refusal::Placement(error)) => Some(error.to_string()),
        }
    }

    /// The command *Import* runs into the open project, when it is
    /// enabled: one undo step, *Import photo.png*, adding the bitmap
    /// `image add` adds at the stock's bottom-left corner.
    #[must_use]
    pub fn command(&self) -> Option<Command> {
        self.placed(Purpose::Import).ok()?;
        Some(Command::ImportPicture {
            name: self.name.clone(),
            pixels: Arc::clone(self.pixels()?),
            size: self.size()?,
        })
    }

    /// The footprint for `purpose`, checked as the function that will
    /// place the picture checks it, from the pixel counts alone.
    fn placed(&self, purpose: Purpose) -> Result<(f64, f64), Refusal<'_>> {
        let (pixels, _) = self
            .read
            .as_ref()
            .map_err(|message| Refusal::Unreadable(message))?;
        let size = self.size().ok_or(Refusal::SizeMissing)?;
        let (width_px, height_px) = (pixels.width_px, pixels.height_px);
        match purpose {
            Purpose::Import => {
                dc_job::picture::footprint_at(width_px, height_px, size, PICTURE_CORNER)
            }
            Purpose::New => dc_job::project_from::picture_stock(width_px, height_px, size)
                .and_then(|_| size.footprint_mm(width_px, height_px)),
        }
        .map_err(Refusal::Placement)
    }
}

/// Where *Add picture* puts a picture's bottom-left corner, project mm:
/// the stock's (capability 56, "at the origin"; `image add` without
/// `--at`).
pub(crate) const PICTURE_CORNER: Point = Point::new(0.0, 0.0);

/// The longer side of the model sheet's preview, pixels: as many cells
/// as the Simulate step's Draft divides a board into.
pub const MODEL_PREVIEW_PX: u32 = 512;

/// The curve a heightmap has until another is typed: linear.
const LINEAR_GAMMA: f64 = 1.0;

/// The six ways a mesh can stand: each of the file's axes up, or down.
const STANDS: [(UpAxis, bool); 6] = [
    (UpAxis::Z, false),
    (UpAxis::Z, true),
    (UpAxis::Y, false),
    (UpAxis::Y, true),
    (UpAxis::X, false),
    (UpAxis::X, true),
];

/// A field of the model sheet, for what is wrong at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelField {
    /// The file itself: it could not be read.
    File,
    /// A mesh's units.
    Units,
    /// A heightmap's width.
    Width,
    /// A heightmap's height.
    Height,
    /// A heightmap's Top: how far below the stock top its highest point
    /// is.
    Top,
    /// A heightmap's Depth: its relief's height, top to bottom.
    Depth,
    /// A heightmap's curve.
    Curve,
    /// A heightmap's smoothing.
    Smoothing,
}

/// A mesh whose longest side comes to less than this, mm, is likely in
/// the wrong units, and the model sheet says so.
pub const MESH_SMALL_MM: f64 = 1.0;

/// A mesh whose longest side comes to more than this, mm (3 m), is
/// likely in the wrong units, and the model sheet says so: longer than
/// a full sheet of plywood (2.44 m), and half of the 6 m a project can
/// hold at all, past which a model is refused. (It was 10 m, which no
/// model that can be added reaches.)
pub const MESH_LARGE_MM: f64 = 3_000.0;

/// Why the model sheet's button is disabled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelBlocked {
    /// The field it is about, when it is about one.
    pub field: Option<ModelField>,
    /// The reason, as the reader or the placing words it.
    pub reason: String,
    /// Whether it only waits for something not typed yet (a heightmap's
    /// width, Top and Depth): a hint under the fields, not a mark on one.
    /// Units not chosen are not this: the control is marked until they
    /// are.
    pub waiting: bool,
}

/// One line the sheet says about the file before it is added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelNote {
    /// How it is marked.
    pub tier: Tier,
    /// What it says.
    pub text: String,
}

/// What the sheet's preview draws: the model as the choices stand it.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelPreview {
    /// Its picture from above, with each pixel's height for a mesh.
    pub view: Arc<TopView>,
    /// Each pixel's height as the model will stand: 0 where there is no
    /// surface, else 1 at its lowest to 255 at its highest. A mesh's is
    /// its picture's own; a heightmap's follows Invert.
    pub relief: Arc<Grayscale>,
    /// Its size along X, Y and Z, mm; for a mesh whose units are not
    /// chosen yet, in the file's own numbers.
    pub size: [f64; 3],
}

/// A mesh file, read, and what was worked out from it once.
#[derive(Debug, Clone, PartialEq)]
struct MeshRead {
    file: Arc<MeshFile>,
    triangles: usize,
    /// Whether a body has holes in its skin.
    open: bool,
    /// The mesh standing each of the [`STANDS`] ways, or why it cannot.
    stands: Vec<Result<Arc<Standing>, String>>,
    /// The bodies as one mesh, in the file's own numbers: what the
    /// preview's triangles are made from ([`ModelImport::preview_mesh`]).
    data: Arc<MeshData>,
}

/// A picture of heights, read, with a small copy for the preview.
#[derive(Debug, Clone, PartialEq)]
struct HeightsRead {
    file: Arc<HeightsFile>,
    /// The picture thinned to at most [`MODEL_PREVIEW_PX`] a side, as a
    /// model stores one.
    small: Arc<PictureData>,
    /// How many of the file's pixels one of `small`'s stands for.
    step: u32,
}

#[derive(Debug, Clone, PartialEq)]
enum ModelRead {
    Mesh(MeshRead),
    Heights(HeightsRead),
    /// An SVG's filled regions: a contour heightmap.
    Contour(contour::ContourRead),
}

mod contour;
pub use contour::{CONTOUR_DEPTH_MM, ContourInput};

/// The model sheet's state (phase 7 functional spec, capabilities 128 to
/// 134): the file, read once, and the choices.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelImport {
    format: ModelFormat,
    name: String,
    purpose: Purpose,
    /// Where the file is and what it held, for the model's source.
    source: Option<SourceFile>,
    read: Result<ModelRead, String>,
    /// A mesh's units as chosen; `None` leaves them to the file.
    units: Option<MeshUnits>,
    up: UpAxis,
    flipped: bool,
    /// A heightmap's width, mm; never defaulted.
    width_mm: Option<f64>,
    /// Its height, mm, when the proportions are free.
    height_mm: Option<f64>,
    proportions_free: bool,
    /// A heightmap's Top, mm: 0, the stock top, until another is typed;
    /// `None` while the field is empty.
    top_mm: Option<f64>,
    /// Its Depth, mm; never defaulted, as the width is not.
    depth_mm: Option<f64>,
    /// Invert: white is the low end.
    inverted: bool,
    gamma: f64,
    smoothing_px: f64,
}

/// A whole number with a narrow space between its thousands: *48 212*.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(digit);
    }
    out
}

/// A file's own number, to four decimals with the zeros that say
/// nothing dropped: *3.2*, *0.4*.
fn plain_number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text.is_empty() || text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

impl ModelImport {
    /// The sheet over `bytes`, the file `name` (with its extension), a
    /// model in `format` ([`FileKind::as_model`]), read at once as
    /// `dreamcarve model add` reads it. `source` is what the project will
    /// record of the file, when it came from one. The bytes are not kept.
    ///
    /// Reading a mesh stands it each of the six ways it can stand, so
    /// that the sheet follows a choice without reading it again: this is
    /// the long part, and the shell calls it on a thread of its own.
    #[must_use]
    pub fn open(
        format: ModelFormat,
        name: &str,
        bytes: &[u8],
        source: Option<SourceFile>,
        purpose: Purpose,
    ) -> Self {
        let read = if format == ModelFormat::Svg {
            contour::read(vec![(name.to_owned(), bytes.to_vec(), source.clone())])
                .map(ModelRead::Contour)
        } else if format.is_mesh() {
            dc_import::model::read_mesh(bytes, format)
                .map_err(|e| e.to_string())
                .map(|file| ModelRead::Mesh(mesh_read(name, file)))
        } else {
            dc_import::model::read_heights(bytes, format)
                .map_err(|e| e.to_string())
                .and_then(|file| heights_read(file).map(ModelRead::Heights))
        };
        Self {
            format,
            name: name.to_owned(),
            purpose,
            source,
            read,
            units: None,
            up: UpAxis::Z,
            flipped: false,
            width_mm: None,
            height_mm: None,
            proportions_free: false,
            top_mm: Some(0.0),
            // A contour heightmap's Depth starts at 6 mm (capability 174);
            // a picture's is never guessed.
            depth_mm: (format == ModelFormat::Svg).then_some(CONTOUR_DEPTH_MM),
            inverted: false,
            gamma: LINEAR_GAMMA,
            smoothing_px: 0.0,
        }
    }

    /// The file's format.
    #[must_use]
    pub fn format(&self) -> ModelFormat {
        self.format
    }

    /// The file's name, with its extension.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file's name without its extension: the model's name, and a
    /// new project's.
    #[must_use]
    pub fn stem(&self) -> &str {
        stem(&self.name)
    }

    /// What the sheet's button does.
    #[must_use]
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    /// Whether the file is a mesh; `false` for a picture of heights.
    #[must_use]
    pub fn is_mesh(&self) -> bool {
        self.format.is_mesh()
    }

    /// Whether the file was read.
    #[must_use]
    pub fn is_read(&self) -> bool {
        self.read.is_ok()
    }

    fn mesh(&self) -> Option<&MeshRead> {
        match &self.read {
            Ok(ModelRead::Mesh(mesh)) => Some(mesh),
            _ => None,
        }
    }

    fn heights(&self) -> Option<&HeightsRead> {
        match &self.read {
            Ok(ModelRead::Heights(heights)) => Some(heights),
            _ => None,
        }
    }

    /// The mesh as the choices stand it, or why it cannot stand so.
    fn stand(&self) -> Option<&Result<Arc<Standing>, String>> {
        let at = STANDS
            .iter()
            .position(|stand| *stand == (self.up, self.flipped))?;
        self.mesh()?.stands.get(at)
    }

    /// How many models the button adds: one a body of a mesh, one for a
    /// picture. 0 while the file is not read.
    #[must_use]
    pub fn count(&self) -> usize {
        match &self.read {
            Ok(ModelRead::Mesh(mesh)) => mesh.file.bodies.len(),
            Ok(ModelRead::Heights(_) | ModelRead::Contour(_)) => 1,
            Err(_) => 0,
        }
    }

    /// The units the file states: a 3MF's. `None` for an STL and an
    /// OBJ, which state none, and for a picture.
    #[must_use]
    pub fn file_units(&self) -> Option<MeshUnits> {
        self.mesh().and_then(|mesh| mesh.file.units)
    }

    /// Whether the user must choose the units before the model can be
    /// added: a mesh whose file does not state them. DreamCarve does not
    /// guess a size.
    #[must_use]
    pub fn units_required(&self) -> bool {
        self.mesh().is_some_and(|mesh| mesh.file.units.is_none())
    }

    /// The units chosen; `None` until they are, and for a file that
    /// states its own.
    #[must_use]
    pub fn units(&self) -> Option<MeshUnits> {
        self.units
    }

    /// Chooses what a mesh's numbers are.
    pub fn set_units(&mut self, units: Option<MeshUnits>) {
        self.units = units;
    }

    /// Which of the file's axes points out of the stock.
    #[must_use]
    pub fn up(&self) -> UpAxis {
        self.up
    }

    /// Chooses which of the file's axes is up.
    pub fn set_up(&mut self, up: UpAxis) {
        self.up = up;
    }

    /// Whether the mesh is turned upside down.
    #[must_use]
    pub fn flipped(&self) -> bool {
        self.flipped
    }

    /// Turns the mesh upside down, or back.
    pub fn set_flipped(&mut self, flipped: bool) {
        self.flipped = flipped;
    }

    /// A heightmap's picture size, `(width_px, height_px)`.
    #[must_use]
    pub fn size_px(&self) -> Option<(u32, u32)> {
        self.heights().map(|heights| {
            (
                heights.file.picture.width_px,
                heights.file.picture.height_px,
            )
        })
    }

    /// The values black and white stand for in a 32-bit TIFF.
    #[must_use]
    pub fn value_range(&self) -> Option<(f64, f64)> {
        self.heights().and_then(|heights| heights.file.value_range)
    }

    /// A heightmap's width as typed, mm.
    #[must_use]
    pub fn width_mm(&self) -> Option<f64> {
        self.contour().map(|c| c.draft.width_mm).or(self.width_mm)
    }

    /// A heightmap's height, mm: as typed while the proportions are
    /// free, else what follows from the width and the pixels.
    #[must_use]
    pub fn height_mm(&self) -> Option<f64> {
        if let Some(contour) = self.contour() {
            return Some(contour.draft.height_mm);
        }
        if self.proportions_free {
            return self.height_mm;
        }
        let (width_px, height_px) = self.size_px()?;
        let width_mm = self.width_mm?;
        (width_px > 0).then(|| {
            dc_project::round_length_mm(width_mm * f64::from(height_px) / f64::from(width_px))
        })
    }

    /// Sets a heightmap's width, mm; `None` when the field is emptied.
    pub fn set_width_mm(&mut self, width_mm: Option<f64>) {
        self.width_mm = width_mm;
        self.size_contour(width_mm);
    }

    /// Sets a heightmap's height, mm. With the proportions locked the
    /// width follows the pixels.
    pub fn set_height_mm(&mut self, height_mm: Option<f64>) {
        if self.proportions_free {
            self.height_mm = height_mm;
            return;
        }
        self.width_mm = height_mm.zip(self.size_px()).and_then(|(mm, (w, h))| {
            (h > 0).then(|| dc_project::round_length_mm(mm * f64::from(w) / f64::from(h)))
        });
    }

    /// Whether the height is typed on its own, and not the picture's
    /// proportion of the width.
    #[must_use]
    pub fn proportions_free(&self) -> bool {
        self.proportions_free
    }

    /// Frees the height from the picture's proportions, or locks it to
    /// them again. Freed, it starts as what it was.
    pub fn set_proportions_free(&mut self, free: bool) {
        if free && !self.proportions_free {
            self.height_mm = self.height_mm();
        }
        self.proportions_free = free;
    }

    /// Top: how far below the stock top the model's highest point is,
    /// mm.
    #[must_use]
    pub fn top_mm(&self) -> Option<f64> {
        self.top_mm
    }

    /// Sets Top, mm; `None` when the field is emptied.
    pub fn set_top_mm(&mut self, top_mm: Option<f64>) {
        self.top_mm = top_mm;
    }

    /// Depth: the relief's height from its highest point to its lowest,
    /// mm.
    #[must_use]
    pub fn depth_mm(&self) -> Option<f64> {
        self.depth_mm
    }

    /// Sets Depth, mm; `None` when the field is emptied.
    pub fn set_depth_mm(&mut self, depth_mm: Option<f64>) {
        self.depth_mm = depth_mm;
    }

    /// Invert: white is the low end.
    #[must_use]
    pub const fn inverted(&self) -> bool {
        self.inverted
    }

    /// Sets Invert.
    pub fn set_inverted(&mut self, inverted: bool) {
        if inverted != self.inverted {
            self.invert_contour();
        }
        self.inverted = inverted;
    }

    /// The curve: 1 is linear.
    #[must_use]
    pub fn gamma(&self) -> f64 {
        self.gamma
    }

    /// Sets the curve. One outside 0.1 to 10 is refused when the model
    /// is placed, shown as [`ModelImport::blocked`].
    pub fn set_gamma(&mut self, gamma: f64) {
        self.gamma = gamma;
    }

    /// The smoothing's radius, pixels.
    #[must_use]
    pub fn smoothing_px(&self) -> f64 {
        self.smoothing_px
    }

    /// A hint that the units chosen for a mesh are likely wrong
    /// (capability 129; the maintainer's decision of 2026-12-06): what
    /// the model's longest side comes to, in `display` units, when that
    /// is under [`MESH_SMALL_MM`] or over [`MESH_LARGE_MM`]. Not a
    /// refusal: the model can still be added. `None` for a size between
    /// the two, for a mesh whose units are not known yet, and for a
    /// picture.
    #[must_use]
    pub fn size_hint(&self, strings: &Strings, display: Units) -> Option<String> {
        if !self.is_mesh() {
            return None;
        }
        let standing = self.stand()?.as_ref().ok()?;
        let factor = self.mesh_units()?.mm_per_unit();
        let longest_mm = standing
            .size_mm
            .iter()
            .map(|side| side * factor)
            .fold(0.0, f64::max);
        let key = if longest_mm < MESH_SMALL_MM {
            StrKey::AppModelSizeSmall
        } else if longest_mm > MESH_LARGE_MM {
            StrKey::AppModelSizeLarge
        } else {
            return None;
        };
        let size = format!(
            "{} {}",
            crate::units::summary_text(longest_mm, display),
            crate::units::suffix(display)
        );
        Some(strings.fmt(key, &[("size", &size)]))
    }

    /// Sets the smoothing, pixels: 0 to 50.
    pub fn set_smoothing_px(&mut self, smoothing_px: f64) {
        self.smoothing_px = smoothing_px;
    }

    /// The units a mesh's numbers are in: the file's, else those chosen.
    fn mesh_units(&self) -> Option<MeshUnits> {
        self.file_units().or(self.units)
    }

    /// The sheet's one line of facts (capability 128): *STL · 48 212
    /// triangles · 1 body · 3.2 × 2.4 × 0.4, no units* for a mesh, its
    /// size in `display` units once its own are known; *PNG · 640 × 480
    /// px* for a picture, with the values a 32-bit TIFF's black and
    /// white stand for; or that the file could not be read.
    #[must_use]
    pub fn facts(&self, strings: &Strings, display: Units) -> String {
        let format = self.format.name();
        if let Some(line) = self.contour_facts(strings, display) {
            return line;
        }
        match &self.read {
            Err(_) => strings.fmt(StrKey::AppImportSummaryUnread, &[("format", format)]),
            Ok(ModelRead::Contour(_)) => String::new(),
            Ok(ModelRead::Mesh(mesh)) => {
                let size = match (self.stand(), self.mesh_units()) {
                    (Some(Ok(standing)), Some(units)) => {
                        let factor = units.mm_per_unit();
                        let [x, y, z] = standing
                            .size_mm
                            .map(|side| crate::units::summary_text(side * factor, display));
                        strings.fmt(
                            StrKey::AppModelSize,
                            &[
                                ("x", &x),
                                ("y", &y),
                                ("z", &z),
                                ("unit", crate::units::suffix(display)),
                            ],
                        )
                    }
                    (Some(Ok(standing)), None) => {
                        let [x, y, z] = standing.size_mm.map(plain_number);
                        strings.fmt(
                            StrKey::AppModelSizeNoUnits,
                            &[("x", &x), ("y", &y), ("z", &z)],
                        )
                    }
                    _ => strings.get(StrKey::AppModelSizeUnknown).to_owned(),
                };
                strings.fmt(
                    StrKey::AppModelFactsMesh,
                    &[
                        ("format", format),
                        ("count", &grouped(mesh.triangles)),
                        ("bodies", &mesh.file.bodies.len().to_string()),
                        ("size", &size),
                    ],
                )
            }
            Ok(ModelRead::Heights(heights)) => {
                let picture = &heights.file.picture;
                let line = strings.fmt(
                    StrKey::AppPictureSummary,
                    &[
                        ("format", format),
                        ("width", &picture.width_px.to_string()),
                        ("height", &picture.height_px.to_string()),
                    ],
                );
                match heights.file.value_range {
                    Some((low, high)) => strings.fmt(
                        StrKey::AppModelFactsValues,
                        &[
                            ("facts", &line),
                            ("low", &plain_number(low).replace('-', "\u{2212}")),
                            ("high", &plain_number(high).replace('-', "\u{2212}")),
                        ],
                    ),
                    None => line,
                }
            }
        }
    }

    /// What the sheet says of the file before it is added (capabilities
    /// 128, 130, 132 and 134): that a mesh has overhangs as it stands,
    /// that its skin has holes, and each of the reader's notes (ignored
    /// 3MF extensions, a colour picture read by its brightness, a
    /// TIFF's cells with no data).
    #[must_use]
    pub fn notes(&self, strings: &Strings) -> Vec<ModelNote> {
        let mut notes = Vec::new();
        let said = |tier, key: StrKey| ModelNote {
            tier,
            text: strings.get(key).to_owned(),
        };
        let read: &[ImportWarning] = match &self.read {
            Ok(ModelRead::Mesh(mesh)) => {
                if matches!(self.stand(), Some(Ok(standing)) if standing.overhang) {
                    notes.push(said(Tier::Hint, StrKey::AppModelNoteOverhang));
                }
                if mesh.open {
                    notes.push(said(Tier::Warning, StrKey::AppModelNoteOpen));
                }
                &mesh.file.notes
            }
            Ok(ModelRead::Heights(heights)) => &heights.file.notes,
            Ok(ModelRead::Contour(_)) | Err(_) => &[],
        };
        notes.extend(read.iter().map(|warning| ModelNote {
            tier: Tier::Warning,
            text: warning.to_string(),
        }));
        let several = self.contour().is_some_and(|c| c.files.len() > 1);
        notes.extend(
            self.contour_notes()
                .into_iter()
                .map(|(file, warning)| ModelNote {
                    tier: Tier::Warning,
                    text: if several {
                        format!("{file}: {warning}")
                    } else {
                        warning.to_string()
                    },
                }),
        );
        notes
    }

    /// The reader's notes as the Warnings panel lists them after the
    /// model is added, each under the file's name with its code, as
    /// `model add` prints it.
    #[must_use]
    pub fn panel_notes(&self, strings: &Strings) -> Vec<String> {
        let read: Vec<(String, ImportWarning)> = match &self.read {
            Ok(ModelRead::Mesh(mesh)) => mesh
                .file
                .notes
                .iter()
                .map(|w| (self.name.clone(), w.clone()))
                .collect(),
            Ok(ModelRead::Heights(heights)) => heights
                .file
                .notes
                .iter()
                .map(|w| (self.name.clone(), w.clone()))
                .collect(),
            Ok(ModelRead::Contour(_)) => self.contour_notes(),
            Err(_) => Vec::new(),
        };
        read.iter()
            .map(|(name, warning)| {
                strings.fmt(
                    StrKey::AppPictureNote,
                    &[
                        ("name", name),
                        ("code", warning.code()),
                        ("note", &warning.to_string()),
                    ],
                )
            })
            .collect()
    }

    /// What the mesh is added with.
    fn mesh_choice(&self) -> MeshChoice {
        MeshChoice {
            name: self.stem().to_owned(),
            units: self.units,
            up: self.up,
            flipped: self.flipped,
        }
    }

    /// What the heightmap is added with, once its width, its Top and its
    /// Depth are typed.
    fn heightmap_choice(&self) -> Option<HeightmapChoice> {
        Some(HeightmapChoice {
            name: self.stem().to_owned(),
            width_mm: self.width_mm?,
            height_mm: self.height_mm.filter(|_| self.proportions_free),
            top_mm: self.top_mm?,
            depth_mm: self.depth_mm?,
            inverted: self.inverted,
            gamma: self.gamma,
            smoothing_px: self.smoothing_px,
        })
    }

    /// Why the sheet's button is disabled, for `project` (the open one;
    /// a new project asks nothing of it): the reader's refusal of the
    /// file, units not chosen, a size or a depth not typed yet, or what
    /// placing the model would refuse. `None` when it is enabled.
    /// Nothing is placed to find out: this is asked every frame.
    #[must_use]
    pub fn blocked(&self, strings: &Strings, project: &Project) -> Option<ModelBlocked> {
        let refused = |field, reason: String| {
            Some(ModelBlocked {
                field,
                reason,
                waiting: false,
            })
        };
        let waiting = |field, key: StrKey| {
            Some(ModelBlocked {
                field: Some(field),
                reason: strings.get(key).to_owned(),
                waiting: true,
            })
        };
        // The open project's stock top is where a model stands: its
        // bottom while it has no thickness, since a model is added before
        // the thickness is set as a drawing is.
        let top_mm = project.stock.thickness_mm.unwrap_or(0.0);
        match &self.read {
            Err(reason) => refused(Some(ModelField::File), reason.clone()),
            Ok(ModelRead::Contour(_)) => {
                if self.top_mm.is_none() {
                    return waiting(ModelField::Top, StrKey::AppModelTopMissing);
                }
                if self.depth_mm.is_none() {
                    return waiting(ModelField::Depth, StrKey::AppModelDepthMissing);
                }
                let checked = match self.purpose {
                    Purpose::Import => self.placed_contour(project).map(|_| ()),
                    Purpose::New => self
                        .contour_project(project.post_processor.clone())
                        .map(|_| ()),
                };
                if let Err(reason) = checked {
                    let field = if reason.contains("`depth_mm`") {
                        Some(ModelField::Depth)
                    } else if reason.contains("`top_mm`") {
                        Some(ModelField::Top)
                    } else if reason.contains("`width_mm`") {
                        Some(ModelField::Width)
                    } else {
                        None
                    };
                    return refused(field, reason);
                }
                self.contour_problems(project)
                    .into_iter()
                    .find(dc_project::Problem::is_error)
                    .and_then(|p| refused(None, p.to_string()))
            }
            Ok(ModelRead::Mesh(_)) => {
                if self.mesh_units().is_none() {
                    return refused(
                        Some(ModelField::Units),
                        strings.get(StrKey::AppModelUnitsMissing).to_owned(),
                    );
                }
                if let Some(Err(reason)) = self.stand() {
                    return refused(None, reason.clone());
                }
                None
            }
            Ok(ModelRead::Heights(heights)) => {
                if self.width_mm.is_none() {
                    return waiting(ModelField::Width, StrKey::AppModelWidthMissing);
                }
                if self.top_mm.is_none() {
                    return waiting(ModelField::Top, StrKey::AppModelTopMissing);
                }
                if self.depth_mm.is_none() {
                    return waiting(ModelField::Depth, StrKey::AppModelDepthMissing);
                }
                let choice = self.heightmap_choice()?;
                let top_mm = match self.purpose {
                    Purpose::Import => Ok(top_mm),
                    Purpose::New => dc_job::project_from::heightmap_thickness_mm(&choice),
                };
                let picture = &heights.file.picture;
                let checked = top_mm.and_then(|top_mm| {
                    dc_job::model::check_heightmap(
                        picture.width_px,
                        picture.height_px,
                        &choice,
                        top_mm,
                    )
                });
                match checked {
                    Ok(_) => None,
                    Err(error) => {
                        let field = match &error {
                            JobError::ModelSetting { field, .. } => match *field {
                                "width_mm" => Some(ModelField::Width),
                                "height_mm" => Some(ModelField::Height),
                                "top_mm" => Some(ModelField::Top),
                                "depth_mm" => Some(ModelField::Depth),
                                "gamma" => Some(ModelField::Curve),
                                "smoothing_px" => Some(ModelField::Smoothing),
                                _ => None,
                            },
                            _ => None,
                        };
                        refused(field, error.to_string())
                    }
                }
            }
        }
    }

    /// The models placed for `project` as it is now: what the button
    /// adds. A [`Placed`] is for one snapshot, so this is asked when the
    /// button is pressed and its result run at once.
    ///
    /// # Errors
    ///
    /// The reader's refusal of the file, or what placing refuses, as
    /// [`ModelImport::blocked`] words it.
    pub fn placed(&self, project: &Project) -> Result<Placed, String> {
        let source = self.source.as_ref();
        match &self.read {
            Err(reason) => Err(reason.clone()),
            Ok(ModelRead::Contour(_)) => self.placed_contour(project),
            Ok(ModelRead::Mesh(mesh)) => {
                dc_job::model::place_mesh(project, &mesh.file, &self.mesh_choice(), source)
                    .map_err(|e| e.to_string())
            }
            Ok(ModelRead::Heights(heights)) => {
                let choice = self
                    .heightmap_choice()
                    .ok_or_else(|| JobError::ModelUnits.to_string())?;
                dc_job::model::place_heightmap(project, &heights.file, &choice, source)
                    .map_err(|e| e.to_string())
            }
        }
    }

    /// The command the button runs into `project`: one undo step, *Add
    /// model “leaf”* or *Add 3 models*.
    ///
    /// # Errors
    ///
    /// As [`ModelImport::placed`].
    pub fn command(&self, project: &Project) -> Result<Command, String> {
        self.placed(project).map(Command::AddModels)
    }

    /// The project *New from model…* makes round the model, on
    /// `post_processor`: what `dreamcarve init` writes for the file, its
    /// stock sized round the model and as thick as the model is high. A
    /// mesh in inches makes a project shown in inches.
    ///
    /// # Errors
    ///
    /// As [`ModelImport::placed`].
    pub fn project(&self, post_processor: PostProcessorRef) -> Result<Project, String> {
        let source = self.source.as_ref();
        match &self.read {
            Err(reason) => Err(reason.clone()),
            Ok(ModelRead::Contour(_)) => self.contour_project(post_processor),
            Ok(ModelRead::Mesh(mesh)) => {
                let display = match self.units {
                    Some(units) if units.is_imperial() => Units::Inch,
                    _ => Units::Mm,
                };
                dc_job::project_from::mesh(
                    &mesh.file,
                    &self.mesh_choice(),
                    source,
                    post_processor,
                    display,
                )
                .map_err(|e| e.to_string())
            }
            Ok(ModelRead::Heights(heights)) => {
                let choice = self
                    .heightmap_choice()
                    .ok_or_else(|| JobError::ModelUnits.to_string())?;
                dc_job::project_from::heightmap(
                    &heights.file,
                    &choice,
                    source,
                    post_processor,
                    Units::Mm,
                )
                .map_err(|e| e.to_string())
            }
        }
    }

    /// A mesh's own triangles as the choices stand it, in the file's
    /// numbers, its lowest point at 0: what the preview draws where the
    /// window has a GPU, underside and overhangs with them (capability
    /// 133). `None` for a picture of heights, which is drawn as its
    /// surface, and for a file that is not read or cannot stand this
    /// way.
    ///
    /// It reads every triangle; the sheet asks when
    /// [`ModelImport::preview_key`] changes.
    #[must_use]
    pub fn preview_mesh(&self) -> Option<dc_geometry::TriMesh> {
        if self.is_contour() {
            return self.contour_preview_mesh();
        }
        // A way it cannot stand has no picture either.
        self.stand()?.as_ref().ok()?;
        let mesh = self.mesh()?;
        standing_model(self.stem(), &mesh.data, self.up, self.flipped)
            .local_mesh()
            .ok()?
    }

    /// A number that changes when what [`ModelImport::preview`] draws
    /// does, and on nothing else: the sheet makes its picture again only
    /// then.
    #[must_use]
    pub fn preview_key(&self) -> u64 {
        let mut hash = crate::generation::Fnv::new();
        let mut number = |value: f64| hash.bytes(&value.to_bits().to_le_bytes());
        if self.is_mesh() {
            number(match self.up {
                UpAxis::Z => 0.0,
                UpAxis::Y => 1.0,
                UpAxis::X => 2.0,
            });
            number(f64::from(u8::from(self.flipped)));
            number(self.mesh_units().map_or(0.0, MeshUnits::mm_per_unit));
        } else if let Some(contour) = self.contour() {
            let draft = &contour.draft;
            hash.bytes(format!("{:?}", draft.rows).as_bytes());
            let mut number = |value: f64| hash.bytes(&value.to_bits().to_le_bytes());
            for value in [
                draft.width_mm,
                draft.height_mm,
                draft.margin_mm,
                draft.rest_place.unwrap_or(f64::NAN),
                self.top_mm.unwrap_or(f64::NAN),
                self.depth_mm.unwrap_or(f64::NAN),
            ] {
                number(value);
            }
            number(f64::from(u8::from(draft.inverted)));
            number(f64::from(u8::from(draft.custom)));
            number(match draft.rest_level() {
                dc_project::RestLevel::Bottom => 0.0,
                dc_project::RestLevel::Top => 1.0,
            });
            number(match draft.group_by {
                dc_project::GroupBy::Colour => 0.0,
                dc_project::GroupBy::Layer => 1.0,
                dc_project::GroupBy::Path => 2.0,
                dc_project::GroupBy::File => 3.0,
            });
        } else {
            for value in [self.width_mm, self.height_mm(), self.top_mm, self.depth_mm] {
                number(value.unwrap_or(f64::NAN));
            }
            number(f64::from(u8::from(self.inverted)));
            number(self.gamma);
            number(self.smoothing_px);
        }
        hash.0
    }

    /// The model as the choices stand it, for the sheet's preview: a
    /// mesh from the standing worked out when the file was read; a
    /// heightmap from its small copy, curved and smoothed as the model
    /// will be. `None` when there is nothing to show: the file was not
    /// read, or the mesh cannot stand this way.
    ///
    /// A heightmap's is made on each call (a picture of at most
    /// [`MODEL_PREVIEW_PX`] a side); the sheet asks when
    /// [`ModelImport::preview_key`] changes.
    #[must_use]
    pub fn preview(&self) -> Option<ModelPreview> {
        match self.read.as_ref().ok()? {
            ModelRead::Contour(contour) => {
                let model = self.contour_preview_model()?;
                let view = dc_job::model::top_view(&model, MODEL_PREVIEW_PX).ok()?;
                let relief = Grayscale {
                    width_px: view.shade.width_px,
                    height_px: view.shade.height_px,
                    bytes: view.shade.bytes.iter().map(|b| (*b).max(1)).collect(),
                };
                Some(ModelPreview {
                    view: Arc::new(view),
                    relief: Arc::new(relief),
                    size: [
                        contour.draft.width_mm,
                        contour.draft.height_mm,
                        self.depth_mm.unwrap_or(1.0),
                    ],
                })
            }
            ModelRead::Mesh(_) => {
                let standing = self.stand()?.as_ref().ok()?;
                let factor = self.mesh_units().map_or(1.0, MeshUnits::mm_per_unit);
                Some(ModelPreview {
                    view: Arc::new(standing.view.clone()),
                    relief: Arc::new(standing.view.heights.clone()?),
                    size: standing.size_mm.map(|side| side * factor),
                })
            }
            ModelRead::Heights(heights) => {
                let picture = &heights.file.picture;
                // Before a width is typed the picture is shown a pixel
                // a millimetre: its shape, not its size.
                let width_mm = self.width_mm.unwrap_or(f64::from(picture.width_px));
                let height_mm = self.height_mm().unwrap_or_else(|| {
                    width_mm * f64::from(picture.height_px) / f64::from(picture.width_px.max(1))
                });
                let depth_mm = self.depth_mm.unwrap_or(1.0);
                let white_is_high = !self.inverted;
                let usable = |v: f64| v.is_finite() && v > 0.0;
                if !(usable(width_mm) && usable(height_mm)) {
                    return None;
                }
                let model = Model {
                    id: ModelId::new("preview"),
                    name: self.stem().to_owned(),
                    source: None,
                    shape: ModelShape::Heightmap(HeightmapModel {
                        width_mm,
                        height_mm,
                        white_is_high,
                        gamma: self.gamma,
                        // The small copy's pixels are `step` of the
                        // file's: the same blur on the stock.
                        smoothing_px: self.smoothing_px / f64::from(heights.step.max(1)),
                        value_range: None,
                        picture: Arc::clone(&heights.small),
                    }),
                    seen_from: dc_project::Face::Top,
                };
                let view = dc_job::model::top_view(&model, MODEL_PREVIEW_PX).ok()?;
                let relief = Grayscale {
                    width_px: view.shade.width_px,
                    height_px: view.shade.height_px,
                    bytes: view
                        .shade
                        .bytes
                        .iter()
                        .map(|bright| {
                            let high = if white_is_high {
                                *bright
                            } else {
                                255 - *bright
                            };
                            high.max(1)
                        })
                        .collect(),
                };
                Some(ModelPreview {
                    view: Arc::new(view),
                    relief: Arc::new(relief),
                    size: [width_mm, height_mm, depth_mm],
                })
            }
        }
    }
}

/// The file's mesh `data` as a model standing `up`, flipped or not, for
/// the sheet to look at. The size is read in the file's own numbers:
/// the units scale it and change nothing else.
fn standing_model(name: &str, data: &Arc<MeshData>, up: UpAxis, flipped: bool) -> Model {
    Model {
        id: ModelId::new("preview"),
        name: name.to_owned(),
        source: None,
        shape: ModelShape::Mesh(MeshModel {
            units: MeshUnits::Mm,
            up,
            flipped,
            turn_x_deg: 0.0,
            turn_y_deg: 0.0,
            data: Arc::clone(data),
        }),
        seen_from: dc_project::Face::Top,
    }
}

/// A mesh file with what the sheet shows of it: its triangles, whether
/// its skin has holes, and the whole file standing each of the six ways.
fn mesh_read(name: &str, file: MeshFile) -> MeshRead {
    let triangles = file
        .bodies
        .iter()
        .map(|body| body.mesh_f32.triangles().len())
        .sum();
    let open = file
        .bodies
        .iter()
        .any(|body| dc_job::model::is_open(&body.mesh_f32));
    // The bodies as one mesh, where the file puts each.
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut faces: Vec<[u32; 3]> = Vec::with_capacity(triangles);
    for body in &file.bodies {
        let first = u32::try_from(positions.len()).unwrap_or(u32::MAX);
        positions.extend_from_slice(body.mesh_f32.positions());
        faces.extend(
            body.mesh_f32
                .triangles()
                .iter()
                .map(|triangle| triangle.map(|corner| corner.saturating_add(first))),
        );
    }
    let data = Arc::new(MeshData::from_buffers(&positions, &faces));
    let stands = STANDS
        .iter()
        .map(|(up, flipped)| {
            let model = standing_model(stem(name), &data, *up, *flipped);
            dc_job::model::standing(&model, MODEL_PREVIEW_PX)
                .map_err(|e| e.to_string())
                .and_then(|standing| {
                    // A mesh with no height as it stands is refused when
                    // it is placed: said here, before.
                    if standing.size_mm[2] > 0.0 {
                        Ok(Arc::new(standing))
                    } else {
                        Err(JobError::ModelFlat {
                            name: stem(name).to_owned(),
                        }
                        .to_string())
                    }
                })
        })
        .collect();
    MeshRead {
        file: Arc::new(file),
        triangles,
        open,
        stands,
        data,
    }
}

/// A picture of heights with its small copy for the preview: every
/// `step`-th sample of every `step`-th row.
fn heights_read(file: HeightsFile) -> Result<HeightsRead, String> {
    let picture = &file.picture;
    let (width_px, height_px) = (picture.width_px.max(1), picture.height_px.max(1));
    let step = width_px.max(height_px).div_ceil(MODEL_PREVIEW_PX).max(1);
    let (small_w, small_h) = (width_px.div_ceil(step), height_px.div_ceil(step));
    let mut samples = Vec::with_capacity(small_w as usize * small_h as usize);
    for row in (0..height_px).step_by(step as usize) {
        for column in (0..width_px).step_by(step as usize) {
            let at = row as usize * width_px as usize + column as usize;
            samples.push(picture.samples.get(at).copied().unwrap_or(0));
        }
    }
    let small = Gray16 {
        width_px: small_w,
        height_px: small_h,
        samples,
    };
    let stored = dc_import::model::stored_heights(&small).map_err(|e| e.to_string())?;
    Ok(HeightsRead {
        small: Arc::new(PictureData::new(stored)),
        step,
        file: Arc::new(file),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stem_drops_the_last_extension_only() {
        let sheet = |name: &str| {
            DrawingImport::open(DrawingFormat::Svg, name, Vec::new(), Purpose::New)
                .stem()
                .to_owned()
        };
        assert_eq!(sheet("coaster.svg"), "coaster");
        assert_eq!(sheet("my.plaque.dxf"), "my.plaque");
        assert_eq!(sheet(".svg"), ".svg");
        assert_eq!(sheet("README"), "README");
    }
}
