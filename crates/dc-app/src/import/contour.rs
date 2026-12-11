// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The model sheet for an SVG (contour heightmap addendum, capability
//! 180): its filled regions read once, as one file or one file a region,
//! into a draft model that every choice changes through
//! `dc_job::model::change_contour`, the function Properties and
//! `model set` change an added model with. Top, Depth and Invert are the
//! picture heightmap's fields; Group by, Band margin, Rest, the regions
//! list and custom heights are the draft's.

use std::sync::Arc;

use dc_import::ImportWarning;
use dc_import::contour::read_regions;
use dc_import::model::ModelFormat;
use dc_job::model::{
    ContourChoice, ContourEdit, ContourFile, RegionTable, SourceFile, Span, change_contour,
    contour_model, invert_contour, natural_order, place_contour_model, region_table,
};
use dc_project::{
    ContourModel, GroupBy, Model, ModelId, ModelShape, PostProcessorRef, Problem, Project,
    RestLevel, Units,
};

use super::{ModelImport, ModelRead, Purpose};
use crate::strings::{StrKey, Strings};

/// The Depth a contour heightmap starts with, mm (capability 174).
pub const CONTOUR_DEPTH_MM: f64 = 6.0;

/// One or several SVGs read for the sheet.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ContourRead {
    /// The files, in natural name order.
    pub(super) files: Arc<Vec<ContourFile>>,
    /// What the reader noted of them, each after its file's name.
    pub(super) notes: Vec<(String, ImportWarning)>,
    /// The model as the choices stand it.
    pub(super) draft: ContourModel,
}

/// One file given to the sheet: its name, its bytes, and what the
/// project will record of where it is.
pub type ContourInput = (String, Vec<u8>, Option<SourceFile>);

/// `inputs` read in natural name order (capability 173), or the first
/// refusal, named after its file.
pub(super) fn read(mut inputs: Vec<ContourInput>) -> Result<ContourRead, String> {
    let names: Vec<String> = inputs.iter().map(|(name, _, _)| name.clone()).collect();
    let order = natural_order(&names);
    let mut taken: Vec<Option<ContourInput>> = inputs.drain(..).map(Some).collect();
    let mut files = Vec::with_capacity(taken.len());
    let mut notes = Vec::new();
    for (index, at) in order.into_iter().enumerate() {
        let Some((name, bytes, source)) = taken.get_mut(at).and_then(Option::take) else {
            continue;
        };
        let file = u32::try_from(index).unwrap_or(u32::MAX);
        let (read, warnings) = read_regions(&bytes, file).map_err(|e| {
            if names.len() > 1 {
                format!("{name}: {e}")
            } else {
                e.to_string()
            }
        })?;
        notes.extend(warnings.into_iter().map(|w| (name.clone(), w)));
        files.push(ContourFile { name, read, source });
    }
    let draft = contour_model(&files, &default_choice()).map_err(|e| e.to_string())?;
    Ok(ContourRead {
        files: Arc::new(files),
        notes,
        draft,
    })
}

/// The choice a sheet starts from: Group by as capability 172 says, the
/// page's own size, going up, no band.
fn default_choice() -> ContourChoice {
    ContourChoice {
        name: String::new(),
        group_by: None,
        top_mm: 0.0,
        depth_mm: CONTOUR_DEPTH_MM,
        inverted: false,
        margin_mm: 0.0,
        rest: None,
        width_mm: None,
    }
}

impl ModelImport {
    /// The sheet over SVG `files`, one file or one a region (capability
    /// 173), read at once in natural name order as `dreamcarve model
    /// add` reads them. The first file names the model.
    #[must_use]
    pub fn open_contour(files: Vec<ContourInput>, purpose: Purpose) -> Self {
        let mut names: Vec<String> = files.iter().map(|(name, _, _)| name.clone()).collect();
        let first = natural_order(&names).first().copied().unwrap_or(0);
        let name = if names.is_empty() {
            String::new()
        } else {
            names.swap_remove(first)
        };
        let source = files.get(first).and_then(|(_, _, source)| source.clone());
        let read = read(files).map(ModelRead::Contour);
        let mut sheet = Self::open(ModelFormat::Svg, &name, &[], source, purpose);
        sheet.read = read;
        sheet
    }

    pub(super) fn contour(&self) -> Option<&ContourRead> {
        match &self.read {
            Ok(ModelRead::Contour(contour)) => Some(contour),
            _ => None,
        }
    }

    /// Whether the sheet holds an SVG's regions: a contour heightmap.
    #[must_use]
    pub fn is_contour(&self) -> bool {
        self.format == ModelFormat::Svg
    }

    /// The draft's Top and Depth, when both are typed.
    fn span(&self) -> Option<Span> {
        Some(Span {
            top_mm: self.top_mm?,
            depth_mm: self.depth_mm?,
        })
    }

    /// How the regions are told apart.
    #[must_use]
    pub fn contour_group_by(&self) -> Option<GroupBy> {
        self.contour().map(|c| c.draft.group_by)
    }

    /// The Band margin, mm.
    #[must_use]
    pub fn contour_margin_mm(&self) -> Option<f64> {
        self.contour().map(|c| c.draft.margin_mm)
    }

    /// The Rest, as set or as it follows Invert.
    #[must_use]
    pub fn contour_rest(&self) -> Option<RestLevel> {
        self.contour().map(|c| c.draft.rest_level())
    }

    /// The regions list, and the Rest's row, at the Top and Depth typed
    /// (Depth 1 mm while none is).
    #[must_use]
    pub fn contour_table(&self) -> Option<RegionTable> {
        let contour = self.contour()?;
        let span = Span {
            top_mm: self.top_mm.unwrap_or(0.0),
            depth_mm: self.depth_mm.filter(|d| *d > 0.0).unwrap_or(1.0),
        };
        region_table(&contour.draft, span).ok()
    }

    /// `change` made to the draft, as Properties makes it to a model
    /// added: a custom height past an end moves Top or Depth.
    ///
    /// # Errors
    ///
    /// The refusal, as the field shows it.
    pub fn change_contour(&mut self, change: &ContourEdit) -> Result<(), String> {
        let mut span = self.span().unwrap_or(Span {
            top_mm: self.top_mm.unwrap_or(0.0),
            depth_mm: CONTOUR_DEPTH_MM,
        });
        let Ok(ModelRead::Contour(contour)) = &mut self.read else {
            return Ok(());
        };
        let mut draft = contour.draft.clone();
        change_contour(&mut draft, &mut span, change).map_err(|e| e.to_string())?;
        dc_job::model::footprint_outline(&draft).map_err(|e| e.to_string())?;
        contour.draft = draft;
        if matches!(change, ContourEdit::BelowTop { .. }) {
            self.top_mm = Some(span.top_mm);
            self.depth_mm = Some(span.depth_mm);
        }
        Ok(())
    }

    /// Turns the draft's Invert over with the sheet's.
    pub(super) fn invert_contour(&mut self) {
        if let Ok(ModelRead::Contour(contour)) = &mut self.read {
            invert_contour(&mut contour.draft);
        }
    }

    /// The draft's width as placed, mm: `width_mm` typed, its height by
    /// the page's proportions.
    pub(super) fn size_contour(&mut self, width_mm: Option<f64>) {
        if let Ok(ModelRead::Contour(contour)) = &mut self.read {
            let draft = &mut contour.draft;
            let (page_w, page_h) = (
                draft.drawing.page_width_mm(),
                draft.drawing.page_height_mm(),
            );
            let width_mm = width_mm
                .filter(|w| w.is_finite() && *w > 0.0)
                .unwrap_or(page_w);
            draft.width_mm = dc_project::round_length_mm(width_mm);
            draft.height_mm = dc_project::round_length_mm(width_mm * page_h / page_w);
        }
    }

    /// The draft as a model, for the preview.
    pub(super) fn contour_preview_model(&self) -> Option<Model> {
        let contour = self.contour()?;
        Some(Model {
            id: ModelId::new("preview"),
            name: self.stem().to_owned(),
            source: None,
            shape: ModelShape::Contour(contour.draft.clone()),
            seen_from: dc_project::Face::Top,
        })
    }

    /// The facts line of an SVG (capability 180): its page, regions,
    /// loops and vertices, and that a page with no physical size was
    /// read at 96 per inch.
    pub(super) fn contour_facts(&self, strings: &Strings, display: Units) -> Option<String> {
        let contour = self.contour()?;
        let draft = &contour.draft;
        let (loops, vertices) = draft.drawing.counts();
        let size = |mm: f64| crate::units::summary_text(mm, display);
        let mut line = strings.fmt(
            StrKey::AppModelFactsContour,
            &[
                ("files", &contour.files.len().to_string()),
                ("width", &size(draft.width_mm)),
                ("height", &size(draft.height_mm)),
                ("unit", crate::units::suffix(display)),
                ("regions", &draft.groups().len().to_string()),
                ("loops", &loops.to_string()),
                ("vertices", &vertices.to_string()),
            ],
        );
        if contour
            .files
            .iter()
            .any(|f| f.read.units == dc_import::RootUnits::CssPixels)
        {
            line.push_str(strings.get(StrKey::AppModelFactsContourPx));
        }
        Some(line)
    }

    /// The reader's notes, each after its file's name when there are
    /// several.
    pub(super) fn contour_notes(&self) -> Vec<(String, ImportWarning)> {
        self.contour().map(|c| c.notes.clone()).unwrap_or_default()
    }

    /// What validation says of the draft placed for `project`: the
    /// contour heightmap's own Problems, S31 among them (capability 178),
    /// for the sheet to show at its rows before anything is added.
    #[must_use]
    pub fn contour_problems(&self, project: &Project) -> Vec<Problem> {
        let Some(contour) = self.contour() else {
            return Vec::new();
        };
        let Some(span) = self.span() else {
            return Vec::new();
        };
        let mut bare = project.clone();
        bare.operations.clear();
        bare.instances.clear();
        bare.definitions.clear();
        bare.models.clear();
        bare.tabs.clear();
        bare.groups.clear();
        if self.purpose == Purpose::New {
            bare.stock.thickness_mm = Some(span.top_mm + span.depth_mm);
        }
        let Ok(placed) = place_contour_model(&bare, self.stem(), None, contour.draft.clone(), span)
        else {
            return Vec::new();
        };
        let Ok(bare) = dc_job::model::add(&bare, &placed) else {
            return Vec::new();
        };
        dc_project::validate(&bare)
            .into_iter()
            .filter(|p| p.code().starts_with("contour_"))
            .collect()
    }

    /// The contour heightmap placed for `project`.
    pub(super) fn placed_contour(
        &self,
        project: &Project,
    ) -> Result<dc_job::model::Placed, String> {
        let contour = self.contour().ok_or_else(String::new)?;
        let span = self
            .span()
            .ok_or_else(|| dc_job::JobError::ModelUnits.to_string())?;
        place_contour_model(
            project,
            self.stem(),
            self.source.as_ref(),
            contour.draft.clone(),
            span,
        )
        .map_err(|e| e.to_string())
    }

    /// The project *New from model…* makes round the contour heightmap.
    pub(super) fn contour_project(
        &self,
        post_processor: PostProcessorRef,
    ) -> Result<Project, String> {
        let contour = self.contour().ok_or_else(String::new)?;
        let span = self
            .span()
            .ok_or_else(|| dc_job::JobError::ModelUnits.to_string())?;
        dc_job::project_from::contour(
            self.stem(),
            contour.draft.clone(),
            span,
            self.source.as_ref(),
            post_processor,
            Units::Mm,
        )
        .map_err(|e| e.to_string())
    }

    /// The draft's solid with its Depth, for the 3D preview (capability
    /// 180): drawn from its regions, as Simulate draws it.
    pub(super) fn contour_preview_mesh(&self) -> Option<dc_geometry::TriMesh> {
        let model = self.contour_preview_model()?;
        let solid = model.local_terraces().ok()??.solid(0.0)?;
        let depth = self.depth_mm.filter(|d| *d > 0.0).unwrap_or(1.0);
        solid
            .map(&dc_geometry::Affine3::scale(1.0, 1.0, depth))
            .ok()
    }
}

impl ModelImport {
    /// What the sheet's contour rows show (the same as Properties'), with
    /// validation's Problems of the draft placed for `project` at their
    /// rows; `None` for another kind of file, or one not read.
    #[must_use]
    pub fn contour_shown(
        &self,
        strings: &Strings,
        display: Units,
        project: &Project,
    ) -> Option<crate::models::contour::ContourShown> {
        let contour = self.contour()?;
        let span = Span {
            top_mm: self.top_mm.unwrap_or(0.0),
            depth_mm: self.depth_mm.filter(|d| *d > 0.0).unwrap_or(1.0),
        };
        let said: Vec<crate::models::contour::Said> = self
            .contour_problems(project)
            .iter()
            .map(crate::models::contour::Said::of)
            .collect();
        crate::models::contour::shown(strings, &contour.draft, span, display, &said)
    }
}
