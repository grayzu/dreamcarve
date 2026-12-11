// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The model sheet (phase 7 functional spec, capabilities 128 to 134;
//! `docs/specs/phase-7/design.md`, "Visual design"; `experience.md`,
//! sections 7 and 8, "Sheets"): the Import drawing sheet's idiom for a
//! model. It names the file, says what it holds on one line (*STL ·
//! 48 212 triangles · 1 body · 3.2 × 2.4 × 0.4, no units*), shows the
//! model as the choices stand it, and asks what the file does not say.
//!
//! For a mesh that is its **Units**, where the file states none: the
//! control is outlined in the error colour, with the reason under it,
//! until one is chosen, since DreamCarve does not guess a size; and
//! which way is **Up**, with a flip. For a picture of heights it is its
//! **Width** and **Height** on the stock, with the link between them
//! that keeps the picture's proportions, its **Top**, its **Depth** and
//! **Invert** (the maintainer's decision of 2026-12-09, which replaced
//! White at and Black at), its **Curve** and its **Smoothing**. What the reader
//! left out, that parts of a mesh are hidden from above, and that its
//! skin has holes, are listed under the choices. The footer's one primary
//! button says what it adds (*Add 1 model*, *Add 3 models*, or *Create
//! project*) and is disabled with the reason as its tooltip until it can.
//!
//! The model is `dc_app::import::ModelImport`, which read the file once,
//! on the import thread, before the sheet opened; nothing here reads or
//! parses. The preview is the model drawn by the Simulate step's
//! renderer in the `sim.model` colour; dragging it turns it. A mesh is
//! drawn as its own triangles, underside and overhangs with them, and a
//! drag turns it over to look from underneath (capability 133;
//! ADR-0003's amendment of 2026-12-06). A picture of heights is a
//! surface and nothing under it, so it is drawn as a stock of its own
//! heights at the Draft quality's cell count, seen from above. Where the
//! window has no GPU (egui's CPU harness) it is the model's picture
//! from above, shaded and tinted by height, as the 2D Viewport draws it.
//! Either is made again only when a choice changes what it shows
//! ([`ModelImport::preview_key`]). The sheet has no Cancel: the header's
//! `x`, Escape and the scrim close it.

use std::path::{Path, PathBuf};

use dc_app::import::{ModelBlocked, ModelField, ModelImport, ModelPreview, Purpose};
use dc_app::problems::Problems;
use dc_app::sim::{Box3, Colouring, OrbitCamera, Shading};
use dc_app::{StrKey, Strings};
use dc_geometry::{Affine3, Point3};
use dc_job::Tier;
use dc_job::sim::{CellSpec, Grid, Heightfield, Quality};
use dc_project::{MeshUnits, Project, Units, UpAxis};
use eframe::egui::{self, Align, Layout, Sense, Stroke, StrokeKind, TextStyle, Ui};
use eframe::egui_wgpu;

use crate::shell::theme::{self, Palette};
use crate::shell::window::Action;
use crate::sim::renderer::{Extent, Look, Placed, Shot, StockRenderer};
use crate::widgets::button::{ButtonSpec, Kind, button, text};
use crate::widgets::icon::Icon;
use crate::widgets::row;
use crate::widgets::segmented::segmented;
use crate::widgets::toggle::toggle;
use crate::widgets::unit_field::{UnitField, field as unit_field, row as field_row};

/// The sheet's width, px: the Import drawing sheet's.
const WIDTH_PX: f32 = 560.0;
/// Its margin, px.
const MARGIN_PX: i8 = 24;
/// The header and the footer button, px.
const HEADER_PX: f32 = 32.0;
const FOOTER_PX: f32 = theme::CONTROL_PX;
/// The preview's height, px.
const PREVIEW_PX: f32 = 200.0;
/// The space left round the picture in the preview, px.
const PREVIEW_MARGIN_PX: f32 = 12.0;
/// The proportion link's column right of the two size fields, px.
const LINK_COLUMN_PX: f32 = 32.0;
/// The longest side of the model in the preview's own space, mm: the
/// preview shows a shape, whatever size its file gives it. A mesh's
/// height counts as a side; a heightmap's does not, as before.
const PREVIEW_SIDE_MM: f64 = 100.0;
/// The least height a surface stands at in the preview, mm. The
/// Simulate step's renderer draws a cell at the stock's bottom as cut
/// through, a hole; a model's lowest point is a surface, so it stands
/// a hair above (a lake's deepest water was a black hole).
const LOWEST_MM: f64 = 0.01;

/// What the preview is drawn from, made when a choice changes it.
#[derive(Default)]
struct Preview {
    /// [`ModelImport::preview_key`] of what is held.
    key: Option<u64>,
    shown: Option<ModelPreview>,
    /// The picture from above, tinted: what is drawn without a GPU.
    picture: Option<egui::TextureHandle>,
    /// Which theme the picture was tinted for.
    dark: bool,
    /// A picture of heights as a stock of its own heights, and its
    /// shading.
    field: Option<(Heightfield, Shading)>,
    /// [`ModelImport::preview_key`] of the mesh whose triangles are on
    /// the GPU.
    solid_key: Option<u64>,
    /// The box of that mesh as it is drawn; `None` when the device
    /// could not take it.
    solid: Option<Box3>,
    /// The Simulate step's renderer, with a stock of its own.
    renderer: Option<StockRenderer>,
    /// Whether the field is on the GPU.
    uploaded: bool,
    camera: Option<OrbitCamera>,
}

/// The sheet's state between frames: the model, where the file is, and
/// the preview.
pub(crate) struct Sheet {
    model: ModelImport,
    path: PathBuf,
    /// What was typed in a field and is not a value, with the field and
    /// why.
    refused: Option<(ModelField, String)>,
    preview: Preview,
}

impl std::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("model::Sheet")
            .field("path", &self.path)
            .field("count", &self.model.count())
            .finish_non_exhaustive()
    }
}

/// What the sheet asks the shell to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Request {
    /// Pick another file (*Choose…*).
    Choose,
    /// *Add 1 model*, or *Create project* for *New from model*.
    Confirm,
    /// Close the sheet, adding nothing.
    Close,
}

impl Sheet {
    /// The sheet over `model`, the file the shell read from `path`.
    pub(crate) fn new(path: &Path, model: ModelImport) -> Self {
        Self {
            model,
            path: path.to_path_buf(),
            refused: None,
            preview: Preview::default(),
        }
    }

    /// The model, for the shell to add from.
    pub(crate) fn model(&self) -> &ModelImport {
        &self.model
    }

    /// Where the preview looks from, once it has drawn the model in 3D.
    pub(crate) const fn camera(&self) -> Option<OrbitCamera> {
        self.preview.camera
    }
}

/// `preview`'s picture from above as egui draws it: each pixel its shade
/// times the tint its height picks between `low` and `high`, and clear
/// where the model has no surface ([`theme::model_pixel`]). A
/// heightmap's is its own gray.
fn tinted(preview: &ModelPreview, low: egui::Color32, high: egui::Color32) -> egui::ColorImage {
    let shade = &preview.view.shade;
    let size = [shade.width_px as usize, shade.height_px as usize];
    let heights = preview.view.heights.as_ref();
    let pixels = shade
        .bytes
        .iter()
        .enumerate()
        .map(|(at, lit)| match heights {
            Some(heights) => {
                theme::model_pixel(low, high, *lit, heights.bytes.get(at).copied().unwrap_or(0))
            }
            None => theme::gray(*lit),
        })
        .collect();
    egui::ColorImage::new(size, pixels)
}

/// `preview` as a stock of its own heights, its longest side
/// [`PREVIEW_SIDE_MM`], on the Draft quality's grid: what the Simulate
/// step's renderer draws. Where it has no surface (a mesh's outside) the
/// cell is at the bottom, which is drawn as nothing; its lowest surface
/// is at [`LOWEST_MM`]. `None` for a model of no size.
fn standing(preview: &ModelPreview) -> Option<Heightfield> {
    let [x, y, z] = preview.size;
    let longest = x.max(y);
    if !(longest.is_finite() && longest > 0.0 && z.is_finite() && z > 0.0) {
        return None;
    }
    let scale = PREVIEW_SIDE_MM / longest;
    let (width_mm, height_mm, top_mm) = (x * scale, y * scale, (z * scale).max(0.01));
    let grid = Grid::of(width_mm, height_mm, CellSpec::Quality(Quality::Draft)).ok()?;
    let relief = &preview.relief;
    let (w, h) = (relief.width_px.max(1), relief.height_px.max(1));
    let mut heights = Vec::with_capacity(grid.len());
    for j in 0..grid.ny() {
        for i in 0..grid.nx() {
            let centre = grid.centre(i, j);
            // The pixel over the cell's middle; the picture's top row is
            // the highest Y. A fraction of the picture, 0 to 1.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a fraction of a picture's side, clamped"
            )]
            let pixel = |part: f64, count: u32| {
                ((part.clamp(0.0, 1.0) * f64::from(count)) as u32).min(count - 1)
            };
            let column = pixel(centre.x / width_mm, w);
            let line = pixel(1.0 - centre.y / height_mm, h);
            let at = line as usize * w as usize + column as usize;
            let height = relief.bytes.get(at).copied().unwrap_or(0);
            heights.push(if height == 0 {
                f64::NAN
            } else {
                (f64::from(height - 1) / 254.0 * top_mm).max(LOWEST_MM)
            });
        }
    }
    Heightfield::standing(grid, top_mm, &heights).ok()
}

/// Makes the preview again when a choice has changed what it shows.
fn refresh(ctx: &egui::Context, sheet: &mut Sheet, palette: &Palette) {
    let key = sheet.model.preview_key();
    let preview = &mut sheet.preview;
    if preview.key != Some(key) {
        preview.key = Some(key);
        preview.shown = sheet.model.preview();
        // A mesh is drawn as its triangles, made where there is a GPU
        // to draw them ([`turning_mesh`]).
        preview.field = preview
            .shown
            .as_ref()
            .filter(|_| !sheet.model.is_mesh() && !sheet.model.is_contour())
            .and_then(standing)
            .map(|field| (Shading::of(&field), field))
            .map(|(shading, field)| (field, shading));
        preview.uploaded = false;
        preview.picture = None;
        // The camera frames the new shape from where it looked.
        if let (Some(camera), Some((field, _))) = (preview.camera.as_mut(), &preview.field) {
            camera.fit(bounds_of(field));
        }
    }
    if preview.picture.is_none() || preview.dark != palette.dark {
        preview.dark = palette.dark;
        preview.picture = preview.shown.as_ref().map(|shown| {
            ctx.load_texture(
                "add_model_preview",
                tinted(shown, palette.model_tint_low, palette.model_tint_high),
                egui::TextureOptions::LINEAR,
            )
        });
    }
}

/// The box of `field`, from its bottom to its top.
fn bounds_of(field: &Heightfield) -> Box3 {
    let grid = field.grid();
    Box3 {
        min: Point3::new(0.0, 0.0, 0.0),
        max: Point3::new(grid.width_mm(), grid.height_mm(), field.top_z_mm()),
    }
}

/// Shows the sheet over `project`; what the user asked for goes to
/// `out`. `render_state` is the window's GPU, when it has one.
pub(crate) fn show(
    ctx: &egui::Context,
    strings: &Strings,
    project: &Project,
    render_state: Option<&egui_wgpu::RenderState>,
    sheet: &mut Sheet,
    out: &mut Vec<Action>,
) {
    let style = ctx.global_style();
    let palette = if style.visuals.dark_mode {
        &theme::DARK
    } else {
        &theme::LIGHT
    };
    refresh(ctx, sheet, palette);
    let screen = ctx.content_rect().size();
    let width = WIDTH_PX.min(screen.x - 48.0);
    let response = egui::Modal::new(egui::Id::unique("add_model"))
        .backdrop_color(palette.scrim)
        .frame(theme::sheet(palette))
        .show(ctx, |ui| {
            ui.set_width(width - 2.0 * f32::from(MARGIN_PX));
            ui.set_max_height(screen.y - 96.0);
            body(ui, strings, project, render_state, sheet, out);
        });
    if response.should_close() {
        out.push(Action::ModelSheet(Request::Close));
    }
}

fn body(
    ui: &mut Ui,
    strings: &Strings,
    project: &Project,
    render_state: Option<&egui_wgpu::RenderState>,
    sheet: &mut Sheet,
    out: &mut Vec<Action>,
) {
    let blocked = sheet.model.blocked(strings, project);
    header(ui, strings, sheet.model.purpose(), out);
    ui.add_space(8.0);
    file_row(ui, strings, sheet, blocked.as_ref(), out);
    ui.add_space(4.0);
    let facts = sheet.model.facts(strings, project.display_units);
    wrapped(
        ui,
        &facts,
        TextStyle::Body,
        Palette::current(ui).text_secondary,
    );
    ui.add_space(12.0);
    // The preview, the choices and the notes scroll when the window is
    // short; the header and footer stay.
    let footer_h = FOOTER_PX + 16.0;
    let room = (ui.available_height() - footer_h).max(120.0);
    crate::widgets::scroll::show(
        ui,
        egui::ScrollArea::vertical()
            .max_height(room)
            .auto_shrink([false, true]),
        crate::widgets::scroll::Surface::Raised,
        |ui| {
            heading(ui, strings.get(StrKey::AppImportPreview));
            preview(ui, strings, render_state, sheet);
            ui.add_space(12.0);
            if sheet.model.is_mesh() {
                if sheet.model.is_read() {
                    heading(ui, strings.get(StrKey::AppModelStand));
                    stand(ui, strings, sheet, blocked.as_ref(), project.display_units);
                }
            } else if sheet.model.is_contour() {
                if sheet.model.is_read() {
                    heading(ui, strings.get(StrKey::AppModelSizeHeading));
                    contour(ui, strings, project, sheet, blocked.as_ref());
                }
            } else if sheet.model.is_read() {
                heading(ui, strings.get(StrKey::AppModelSizeHeading));
                size(ui, strings, project.display_units, sheet, blocked.as_ref());
            }
            // What stands in the way and is no one field's: a stock with
            // no thickness, a mesh that cannot stand this way.
            if let Some(blocked) = blocked
                .as_ref()
                .filter(|blocked| blocked.field.is_none() && sheet.model.is_read())
            {
                row::line(ui, true, &blocked.reason);
            }
            notes(ui, strings, &sheet.model);
        },
    );
    ui.add_space(16.0);
    footer(ui, strings, &sheet.model, blocked.as_ref(), out);
    // The help of the field being typed in, at the sheet's foot.
    let foot_px = crate::widgets::help::foot_height(
        ui,
        crate::widgets::help::Scope::Sheet,
        ui.available_width() + 2.0 * f32::from(MARGIN_PX),
    );
    crate::widgets::help::settle(ui, crate::widgets::help::Scope::Sheet);
    if foot_px > 0.0 {
        ui.add_space(8.0);
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), foot_px),
            egui::Sense::hover(),
        );
        crate::widgets::help::foot(
            ui,
            crate::widgets::help::Scope::Sheet,
            rect.expand2(egui::vec2(f32::from(MARGIN_PX), 0.0)),
        );
    }
}

/// The 32-px header: the title and `x`.
fn header(ui: &mut Ui, strings: &Strings, purpose: Purpose, out: &mut Vec<Action>) {
    let palette = Palette::current(ui);
    let title = match purpose {
        Purpose::Import => StrKey::AppModelTitle,
        Purpose::New => StrKey::AppModelTitleNew,
    };
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), HEADER_PX),
        Layout::right_to_left(Align::Center),
        |ui| {
            let close = ButtonSpec::new(Kind::Quiet, "")
                .icon(Icon::X, theme::ICON_SMALL_PX)
                .tooltip(strings.get(StrKey::AppImportClose));
            if button(ui, close).clicked() {
                out.push(Action::ModelSheet(Request::Close));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                text(
                    ui,
                    strings.get(title),
                    TextStyle::Name(theme::DISPLAY.into()),
                    palette.text_primary,
                );
            });
        },
    );
}

/// The file's path and *Choose…*. A file that cannot be read has the
/// error glyph after its path, the reader's message its tooltip.
fn file_row(
    ui: &mut Ui,
    strings: &Strings,
    sheet: &Sheet,
    blocked: Option<&ModelBlocked>,
    out: &mut Vec<Action>,
) {
    let unreadable = blocked
        .filter(|blocked| blocked.field == Some(ModelField::File))
        .map(|blocked| Problems::said(strings, Tier::Error, &blocked.reason));
    ui.horizontal(|ui| {
        row::label(
            ui,
            strings.get(StrKey::AppImportFile),
            strings.get(StrKey::AppModelFileHelp),
            None,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let choose = ButtonSpec::new(Kind::Secondary, strings.get(StrKey::AppImportChoose));
            if button(ui, choose).clicked() {
                out.push(Action::ModelSheet(Request::Choose));
            }
            if let Some(problems) = &unreadable {
                let (slot, _) = ui.allocate_exact_size(
                    egui::Vec2::splat(crate::widgets::problem::GLYPH_PX),
                    Sense::hover(),
                );
                let _ = crate::widgets::problem::glyph(
                    ui,
                    egui::Id::unique("add_model.file.problem"),
                    slot.center(),
                    problems,
                );
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                // Cut at its start: the file's name is at its end.
                row::path(ui, &sheet.path.display().to_string());
            });
        });
    });
    // A file that cannot be read says why in words too: there is
    // nothing else on the sheet to look at.
    if let Some(blocked) = blocked.filter(|blocked| blocked.field == Some(ModelField::File)) {
        row::line(ui, true, &blocked.reason);
    }
}

/// A 13-px SemiBold group heading.
fn heading(ui: &mut Ui, title: &str) {
    let palette = Palette::current(ui);
    text(
        ui,
        title,
        TextStyle::Name(theme::TITLE.into()),
        palette.text_primary,
    );
    ui.add_space(4.0);
}

/// The model as the choices stand it: drawn by the Simulate step's
/// renderer where the window has a GPU, turned by a drag; else its
/// picture from above.
fn preview(
    ui: &mut Ui,
    strings: &Strings,
    render_state: Option<&egui_wgpu::RenderState>,
    sheet: &mut Sheet,
) {
    let palette = Palette::current(ui);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), PREVIEW_PX),
        Sense::click_and_drag(),
    );
    let name = strings.get(StrKey::AppImportPreview);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, theme::INNER_CARD_RADIUS_PX, palette.viewport_bg);
    let frame = |painter: &egui::Painter| {
        painter.rect_stroke(
            rect,
            theme::INNER_CARD_RADIUS_PX,
            Stroke::new(1.0, palette.border_default),
            StrokeKind::Inside,
        );
    };
    let Sheet { model, preview, .. } = sheet;
    let drawn = render_state.and_then(|state| {
        if model.is_mesh() || model.is_contour() {
            turning_mesh(ui, rect, &response, state, model, preview)
        } else {
            turning(ui, rect, &response, state, preview)
        }
    });
    if let Some(texture) = drawn {
        painter.image(
            texture,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            theme::IMAGE_TINT,
        );
        frame(&painter);
        let _ = response.on_hover_text(strings.get(StrKey::AppModelPreviewHelp));
        return;
    }
    frame(&painter);
    let (Some(texture), Some(shown)) = (&preview.picture, &preview.shown) else {
        return;
    };
    let room = rect.shrink(PREVIEW_MARGIN_PX);
    #[allow(
        clippy::cast_precision_loss,
        reason = "a picture's side, at most 1024 px"
    )]
    let (w, h) = (
        shown.view.shade.width_px.max(1) as f32,
        shown.view.shade.height_px.max(1) as f32,
    );
    // The picture's pixels are square on the stock but for a heightmap
    // whose proportions were freed: drawn at the size it will have.
    let [x, y, _] = shown.size;
    #[allow(clippy::cast_possible_truncation, reason = "a ratio of two sides")]
    let aspect = if x > 0.0 && y > 0.0 {
        (x / y) as f32
    } else {
        w / h
    };
    let fitted = if room.width() / room.height() > aspect {
        egui::vec2(room.height() * aspect, room.height())
    } else {
        egui::vec2(room.width(), room.width() / aspect)
    };
    painter.image(
        texture.id(),
        egui::Rect::from_center_size(room.center(), fitted),
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        theme::IMAGE_TINT,
    );
}

/// A mesh drawn as its own triangles into `rect`, turned by a drag of
/// `response`, under it too: egui's handle to the picture, or `None`
/// when there is nothing to draw or the device cannot hold it, and the
/// picture from above is shown.
fn turning_mesh(
    ui: &Ui,
    rect: egui::Rect,
    response: &egui::Response,
    state: &egui_wgpu::RenderState,
    model: &ModelImport,
    preview: &mut Preview,
) -> Option<egui::TextureId> {
    let palette = Palette::current(ui);
    let renderer = preview
        .renderer
        .get_or_insert_with(|| StockRenderer::new(state));
    if preview.solid_key != preview.key {
        preview.solid_key = preview.key;
        preview.solid = None;
        renderer.keep_meshes(&[]);
        if let (Some(key), Some(mesh)) = (preview.key, model.preview_mesh()) {
            let bounds = mesh.bounds();
            let longest = (bounds.max.x - bounds.min.x)
                .max(bounds.max.y - bounds.min.y)
                .max(bounds.max.z - bounds.min.z);
            if longest.is_finite() && longest > 0.0 && renderer.set_mesh(key, &mesh).is_ok() {
                let scale = PREVIEW_SIDE_MM / longest;
                let place = Affine3::scale(scale, scale, scale);
                let drawn = Box3 {
                    min: place.apply(bounds.min),
                    max: place.apply(bounds.max),
                };
                renderer.set_models(key, || vec![Placed::of(key, place)]);
                preview.solid = Some(drawn);
                // The camera frames the new shape from where it looked.
                if let Some(camera) = preview.camera.as_mut() {
                    camera.fit(drawn);
                }
            }
        }
    }
    let bounds = preview.solid?;
    let viewport_px = (f64::from(rect.width()), f64::from(rect.height()));
    let camera = preview
        .camera
        .get_or_insert_with(|| OrbitCamera::framing(bounds, viewport_px));
    camera.viewport_px = viewport_px;
    if response.dragged() {
        let delta = response.drag_delta();
        camera.orbit_free(f64::from(delta.x), f64::from(delta.y));
    }
    let look = Look {
        model: Some(palette.sim_model),
        stock_drawn: false,
        ..look(palette)
    };
    // There is no stock: nothing of its size is read.
    let extent = Extent {
        cell_mm: 0.0,
        top_mm: 0.0,
        width_mm: 0.0,
        height_mm: 0.0,
        deepest_mm: 0.0,
        open_mm: None,
    };
    let shot = shot(ui, rect, camera, bounds);
    renderer.draw(state, shot, &look, extent)
}

/// What the preview is drawn with: the model's colour, alone and solid.
fn look(palette: &Palette) -> Look {
    Look {
        background: palette.viewport_bg,
        stock: palette.sim_model,
        bed: None,
        colouring: Colouring::Material,
        runs: Vec::new(),
        ramp: palette.depth_ramp,
        uncut: None,
        gouge: None,
        tool: (palette.sim_tool, palette.sim_tool_shank),
        // The preview is the model alone, solid.
        stock_opacity_percent: 100,
        model: None,
        stock_drawn: true,
    }
}

/// The picture `camera` takes of `bounds` in `rect`.
fn shot(ui: &Ui, rect: egui::Rect, camera: &OrbitCamera, bounds: Box3) -> Shot {
    let pixels_per_point = ui.ctx().pixels_per_point();
    // Whole pixels, a preview being a few hundred.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a preview's size in pixels, never negative"
    )]
    let size_px = [
        (rect.width() * pixels_per_point).round().max(0.0) as u32,
        (rect.height() * pixels_per_point).round().max(0.0) as u32,
    ];
    let eye = camera.eye();
    // The renderer's edge: the eye is narrowed here.
    #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
    let eye = [eye.x as f32, eye.y as f32, eye.z as f32];
    Shot {
        view_projection: camera.view_projection(bounds).to_columns_f32(),
        eye,
        size_px,
        tool_tip: None,
        tool_from_below: false,
        pixels_per_point,
    }
}

/// A picture of heights drawn by the Simulate step's renderer into
/// `rect`, as a stock of its own heights, turned by a drag of
/// `response`: egui's handle to the picture, or `None` when there is
/// nothing to draw or the device cannot hold it.
fn turning(
    ui: &Ui,
    rect: egui::Rect,
    response: &egui::Response,
    state: &egui_wgpu::RenderState,
    preview: &mut Preview,
) -> Option<egui::TextureId> {
    let palette = Palette::current(ui);
    let (field, shading) = preview.field.as_ref()?;
    let renderer = preview
        .renderer
        .get_or_insert_with(|| StockRenderer::new(state));
    if !preview.uploaded {
        renderer.upload(field, shading, None, None).ok()?;
        preview.uploaded = true;
    }
    let bounds = bounds_of(field);
    let viewport_px = (f64::from(rect.width()), f64::from(rect.height()));
    let camera = preview
        .camera
        .get_or_insert_with(|| OrbitCamera::framing(bounds, viewport_px));
    camera.viewport_px = viewport_px;
    if response.dragged() {
        let delta = response.drag_delta();
        camera.orbit(f64::from(delta.x), f64::from(delta.y));
    }
    let grid = field.grid();
    let look = look(palette);
    // The renderer's edge: lengths are narrowed here.
    #[expect(clippy::cast_possible_truncation, reason = "narrowed for the GPU")]
    let extent = Extent {
        cell_mm: grid.cell_mm() as f32,
        top_mm: field.top_z_mm() as f32,
        width_mm: grid.width_mm() as f32,
        height_mm: grid.height_mm() as f32,
        deepest_mm: 0.0,
        open_mm: None,
    };
    let shot = shot(ui, rect, camera, bounds);
    renderer.draw(state, shot, &look, extent)
}

/// A mesh's choices: its units, which way is up, and the flip.
fn stand(
    ui: &mut Ui,
    strings: &Strings,
    sheet: &mut Sheet,
    blocked: Option<&ModelBlocked>,
    display: Units,
) {
    let palette = Palette::current(ui);
    let model = &mut sheet.model;
    // Units: a 3MF says; an STL and an OBJ do not, and the control is
    // marked until the user does.
    let label = strings.get(StrKey::AppModelUnits);
    let missing = blocked.filter(|blocked| blocked.field == Some(ModelField::Units));
    if let Some(units) = model.file_units() {
        ui.horizontal(|ui| {
            row::label(ui, label, strings.get(StrKey::AppModelUnitsHelp), None);
            let said = strings.fmt(
                StrKey::AppModelUnitsFromFile,
                &[("units", strings.get(units_name(units)))],
            );
            text(ui, &said, TextStyle::Body, palette.text_secondary);
        });
    } else {
        // Five units are a dropdown (`experience.md`: a segmented
        // control is for two to four). None is chosen until the user
        // chooses, and until then it is outlined in the error's colour,
        // with the reason written under it.
        let mut chosen = model.units();
        ui.horizontal(|ui| {
            let row_label = row::label(ui, label, strings.get(StrKey::AppModelUnitsHelp), None);
            let selected = strings.get(chosen.map_or(StrKey::AppModelUnitsChoose, units_name));
            let width = ui.available_width();
            let dropdown = egui::ComboBox::from_id_salt("add_model_units")
                .icon(crate::widgets::icon::combo_chevron)
                .width(width)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for units in MeshUnits::ALL {
                        ui.selectable_value(
                            &mut chosen,
                            Some(units),
                            strings.get(units_name(units)),
                        );
                    }
                })
                .response
                .labelled_by(row_label.id);
            if missing.is_some() {
                ui.painter().rect_stroke(
                    dropdown.rect,
                    theme::CONTROL_RADIUS_PX,
                    Stroke::new(1.0, palette.status_error.stroke),
                    StrokeKind::Inside,
                );
            }
        });
        if chosen != model.units() {
            model.set_units(chosen);
        }
        // The reason, in words, under the control it is about.
        if let Some(missing) = missing {
            row::derived(ui, true, &missing.reason);
        }
    }
    // A size that says the units are likely wrong: a hint, in the
    // warning's words, that stops nothing.
    if let Some(hint) = sheet.model.size_hint(strings, display) {
        row::derived(ui, false, &hint);
    }
    let model = &mut sheet.model;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        row::label(
            ui,
            strings.get(StrKey::AppModelUp),
            strings.get(StrKey::AppModelUpHelp),
            None,
        );
        const AXES: [UpAxis; 3] = [UpAxis::Z, UpAxis::Y, UpAxis::X];
        let options = [
            strings.get(StrKey::AppModelUpZ),
            strings.get(StrKey::AppModelUpY),
            strings.get(StrKey::AppModelUpX),
        ];
        let selected = AXES
            .iter()
            .position(|axis| *axis == model.up())
            .unwrap_or(0);
        let width = ui.available_width();
        if let Some(axis) = segmented(
            ui,
            egui::Id::unique("add_model_up"),
            &options,
            selected,
            width,
        )
        .and_then(|chosen| AXES.get(chosen))
        {
            model.set_up(*axis);
        }
    });
    ui.add_space(4.0);
    let flip = strings.get(StrKey::AppModelFlip);
    let (label, switch) = field_row(ui, flip, strings.get(StrKey::AppModelFlipHelp), |ui| {
        toggle(ui, model.flipped(), flip)
    });
    if switch.labelled_by(label.id).clicked() {
        model.set_flipped(!model.flipped());
    }
}

/// The name of `units`.
pub(crate) const fn units_name(units: MeshUnits) -> StrKey {
    match units {
        MeshUnits::Mm => StrKey::AppModelUnitsMm,
        MeshUnits::Cm => StrKey::AppModelUnitsCm,
        MeshUnits::M => StrKey::AppModelUnitsM,
        MeshUnits::Inch => StrKey::AppModelUnitsInch,
        MeshUnits::Ft => StrKey::AppModelUnitsFt,
    }
}

/// One of a heightmap's fields: its label, its help, its value as shown
/// and its unit.
struct Asked<'a> {
    field: ModelField,
    label: StrKey,
    help: StrKey,
    value: String,
    unit: &'a str,
    /// Whether the proportion link stands at its right.
    linked: bool,
}

/// A heightmap's choices: its size on the stock, its Top, Depth and
/// Invert, its
/// curve and its smoothing.
fn size(
    ui: &mut Ui,
    strings: &Strings,
    units: Units,
    sheet: &mut Sheet,
    blocked: Option<&ModelBlocked>,
) {
    let length =
        |mm: Option<f64>| mm.map_or_else(String::new, |mm| dc_app::units::field_text(mm, units));
    let number = |value: f64| {
        let text = format!("{value:.3}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let unit = dc_app::units::suffix(units);
    let model = &sheet.model;
    let rows = [
        Asked {
            field: ModelField::Width,
            label: StrKey::AppModelWidth,
            help: StrKey::AppModelWidthHelp,
            value: length(model.width_mm()),
            unit,
            linked: true,
        },
        Asked {
            field: ModelField::Height,
            label: StrKey::AppModelHeight,
            help: StrKey::AppModelHeightHelp,
            value: length(model.height_mm()),
            unit,
            linked: true,
        },
        Asked {
            field: ModelField::Top,
            label: StrKey::AppModelTop,
            help: StrKey::AppModelTopHelp,
            value: length(model.top_mm()),
            unit,
            linked: false,
        },
        Asked {
            field: ModelField::Depth,
            label: StrKey::AppModelDepth,
            help: StrKey::AppModelDepthHelp,
            value: length(model.depth_mm()),
            unit,
            linked: false,
        },
        Asked {
            field: ModelField::Curve,
            label: StrKey::AppModelCurve,
            help: StrKey::AppModelCurveHelp,
            value: number(model.gamma()),
            unit: "",
            linked: false,
        },
        Asked {
            field: ModelField::Smoothing,
            label: StrKey::AppModelSmoothing,
            help: StrKey::AppModelSmoothingHelp,
            value: number(model.smoothing_px()),
            unit: "px",
            linked: false,
        },
    ];
    let mut middles = [0.0_f32; 2];
    for (at, asked) in rows.iter().enumerate() {
        // What is wrong at this field: the text it refused, or what
        // placing the model refuses of its value.
        let typed_wrong = sheet
            .refused
            .as_ref()
            .filter(|(field, _)| *field == asked.field)
            .map(|(_, reason)| reason.clone());
        let refused =
            blocked.filter(|blocked| !blocked.waiting && blocked.field == Some(asked.field));
        let problems = match (&typed_wrong, refused) {
            (Some(reason), _) => Problems::refused(strings, reason),
            (None, Some(blocked)) => Problems::said(strings, Tier::Error, &blocked.reason),
            _ => Problems::none(),
        };
        let label = strings.get(asked.label);
        let (label_response, output) = field_row(ui, label, strings.get(asked.help), |ui| {
            if asked.linked {
                ui.set_max_width((ui.available_width() - LINK_COLUMN_PX).max(0.0));
            }
            unit_field(
                ui,
                UnitField {
                    problems: Some(&problems),
                    ..UnitField::new(
                        egui::Id::unique(("add_model_field", at)),
                        label,
                        &asked.value,
                        asked.unit,
                    )
                },
            )
        });
        if let Some(middle) = middles.get_mut(at) {
            *middle = label_response.rect.center().y;
        }
        let _ = output.response.labelled_by(label_response.id);
        if let Some(typed) = output.committed {
            commit(sheet, strings, asked.field, &typed, units);
            // What follows from it shows in the next frame: draw it now.
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        // Invert, under the Depth whose ends it turns over.
        if asked.field == ModelField::Depth {
            let invert = strings.get(StrKey::AppModelInvert);
            let inverted = sheet.model.inverted();
            let (label, switch) =
                field_row(ui, invert, strings.get(StrKey::AppModelInvertHelp), |ui| {
                    toggle(ui, inverted, invert)
                });
            if switch.labelled_by(label.id).clicked() {
                sheet.model.set_inverted(!inverted);
            }
            ui.add_space(4.0);
        }
    }
    let [w_y, h_y] = middles;
    proportions(ui, strings, sheet, (w_y, h_y));
    // What to type next, until it is typed: a note, not a problem.
    if let Some(blocked) = blocked.filter(|blocked| blocked.waiting) {
        row::hint(ui, &blocked.reason);
    }
}

/// An SVG's choices (contour heightmap addendum, capability 180): its
/// Width (the Height follows the page), Top and Depth as a picture
/// heightmap's, then the rows Properties shows too.
fn contour(
    ui: &mut Ui,
    strings: &Strings,
    project: &Project,
    sheet: &mut Sheet,
    blocked: Option<&ModelBlocked>,
) {
    use super::contour::{Asked, refuse};
    let units = project.display_units;
    let unit = dc_app::units::suffix(units);
    let length =
        |mm: Option<f64>| mm.map_or_else(String::new, |mm| dc_app::units::field_text(mm, units));
    let model = &sheet.model;
    let rows = [
        (
            ModelField::Width,
            StrKey::AppModelWidth,
            StrKey::AppModelWidthHelp,
            length(model.width_mm()),
        ),
        (
            ModelField::Top,
            StrKey::AppModelTop,
            StrKey::AppModelTopHelp,
            length(model.top_mm()),
        ),
        (
            ModelField::Depth,
            StrKey::AppModelDepth,
            StrKey::ModelContourDepthHelp,
            length(model.depth_mm()),
        ),
    ];
    for (at, (field, label, help, value)) in rows.into_iter().enumerate() {
        let typed_wrong = sheet
            .refused
            .as_ref()
            .filter(|(f, _)| *f == field)
            .map(|(_, reason)| reason.clone());
        let refused = blocked.filter(|b| !b.waiting && b.field == Some(field));
        let problems = match (&typed_wrong, refused) {
            (Some(reason), _) => Problems::refused(strings, reason),
            (None, Some(blocked)) => Problems::said(strings, Tier::Error, &blocked.reason),
            _ => Problems::none(),
        };
        let label = strings.get(label);
        let (label_response, output) = field_row(ui, label, strings.get(help), |ui| {
            unit_field(
                ui,
                UnitField {
                    problems: Some(&problems),
                    ..UnitField::new(
                        egui::Id::unique(("add_model_contour_field", at)),
                        label,
                        &value,
                        unit,
                    )
                },
            )
        });
        let _ = output.response.labelled_by(label_response.id);
        if let Some(typed) = output.committed {
            commit(sheet, strings, field, &typed, units);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        if field == ModelField::Width
            && let Some(height) = sheet.model.height_mm()
        {
            row::hint(
                ui,
                &format!(
                    "{} {} {unit}",
                    strings.get(StrKey::AppModelHeight),
                    dc_app::units::field_text(height, units)
                ),
            );
        }
    }
    let Some(shown) = sheet.model.contour_shown(strings, units, project) else {
        return;
    };
    let salt = "add_model";
    for asked in super::contour::show(ui, strings, salt, &shown, unit) {
        let result = match &asked {
            Asked::Invert => {
                let inverted = sheet.model.inverted();
                sheet.model.set_inverted(!inverted);
                Ok(())
            }
            Asked::Change(change) => sheet.model.change_contour(change),
            Asked::Margin(typed) => dc_app::models::contour::margin(typed, units)
                .map_err(|e| e.to_string())
                .and_then(|change| sheet.model.change_contour(&change)),
            Asked::BelowTop(key, typed) => {
                dc_app::models::contour::below_top(key.as_deref(), typed, units)
                    .map_err(|e| e.to_string())
                    .and_then(|change| sheet.model.change_contour(&change))
            }
        };
        refuse(ui.ctx(), salt, &asked, result.err());
        ui.ctx().request_repaint();
    }
    if let Some(blocked) = blocked.filter(|blocked| blocked.waiting) {
        row::hint(ui, &blocked.reason);
    }
}

/// The link between Width and Height (`experience.md`, section 7,
/// "Proportion link"): a bracket from one row's middle to the other's
/// with a quiet toggle on it. Closed, the height follows the picture's
/// proportions; opened, each is typed on its own.
fn proportions(ui: &mut Ui, strings: &Strings, sheet: &mut Sheet, (w_y, h_y): (f32, f32)) {
    const TOGGLE_PX: f32 = 28.0;
    const TICK_PX: f32 = 6.0;
    let palette = Palette::current(ui);
    let tip = strings.get(StrKey::AppModelProportions);
    let free = sheet.model.proportions_free();
    let x = ui.max_rect().right() - LINK_COLUMN_PX / 2.0;
    let stroke = Stroke::new(1.0, palette.border_strong);
    let painter = ui.painter();
    for y in [w_y, h_y] {
        painter.line_segment([egui::pos2(x - TICK_PX, y), egui::pos2(x, y)], stroke);
    }
    painter.vline(x, w_y..=h_y, stroke);
    let toggle = egui::Rect::from_center_size(
        egui::pos2(x, f32::midpoint(w_y, h_y)),
        egui::vec2(TOGGLE_PX, TOGGLE_PX),
    );
    painter.rect_filled(
        toggle.shrink(2.0),
        theme::CONTROL_RADIUS_PX,
        ui.visuals().panel_fill,
    );
    // The glyph is painted here, over the quiet button, which gives the
    // hover, the hit area and the name.
    let spec = ButtonSpec::new(Kind::Quiet, "")
        .width(TOGGLE_PX)
        .height(TOGGLE_PX)
        .named(tip)
        .tooltip(tip)
        .pressed(!free);
    let mut over = ui.new_child(egui::UiBuilder::new().max_rect(toggle));
    let clicked = button(&mut over, spec).clicked();
    let (icon, colour) = if free {
        (Icon::Unlink, palette.text_secondary)
    } else {
        (Icon::Link, palette.text_primary)
    };
    let glyph = icon.galley(ui, theme::ICON_SMALL_PX, colour);
    ui.painter()
        .galley(toggle.center() - glyph.size() / 2.0, glyph, colour);
    if clicked {
        sheet.model.set_proportions_free(!free);
    }
}

/// What was typed in `field`: a value sets it; an emptied field forgets
/// a size or a depth; anything else is refused, and marks the field.
fn commit(sheet: &mut Sheet, strings: &Strings, field: ModelField, typed: &str, units: Units) {
    let model = &mut sheet.model;
    let empty = typed.trim().is_empty();
    let length = || dc_app::units::parse_length_mm(typed, units).map_err(|e| e.to_string());
    let number = || {
        typed
            .trim()
            .trim_end_matches("px")
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| strings.get(StrKey::ModelNotANumber).to_owned())
    };
    let result: Result<(), String> = match field {
        ModelField::Width if empty => {
            model.set_width_mm(None);
            Ok(())
        }
        ModelField::Height if empty => {
            model.set_height_mm(None);
            Ok(())
        }
        ModelField::Top if empty => {
            model.set_top_mm(None);
            Ok(())
        }
        ModelField::Depth if empty => {
            model.set_depth_mm(None);
            Ok(())
        }
        ModelField::Width => length().map(|mm| model.set_width_mm(Some(mm))),
        ModelField::Height => length().map(|mm| model.set_height_mm(Some(mm))),
        ModelField::Top => length().map(|mm| model.set_top_mm(Some(mm))),
        ModelField::Depth => length().map(|mm| model.set_depth_mm(Some(mm))),
        ModelField::Curve => number().map(|value| model.set_gamma(value)),
        ModelField::Smoothing => number().map(|value| model.set_smoothing_px(value)),
        ModelField::File | ModelField::Units => Ok(()),
    };
    sheet.refused = result.err().map(|reason| (field, reason));
}

/// What the sheet says of the file: overhangs, holes in the skin, and
/// what the reader left out.
fn notes(ui: &mut Ui, strings: &Strings, model: &ModelImport) {
    let notes = model.notes(strings);
    if notes.is_empty() {
        return;
    }
    let palette = Palette::current(ui);
    ui.add_space(8.0);
    wrapped(
        ui,
        strings.get(StrKey::AppImportNotesHeading),
        TextStyle::Small,
        palette.text_secondary,
    );
    for note in &notes {
        let (icon, colours) = crate::widgets::problem::look(palette, note.tier);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let glyph = icon.galley(ui, theme::ICON_SMALL_PX, colours.stroke);
            let (rect, _) = ui.allocate_exact_size(glyph.size(), Sense::hover());
            ui.painter().galley(rect.min, glyph, colours.stroke);
            wrapped(ui, &note.text, TextStyle::Small, colours.text);
        });
    }
}

/// The footer: the one primary action, a pill that says what it adds,
/// disabled with the reason until it can.
fn footer(
    ui: &mut Ui,
    strings: &Strings,
    model: &ModelImport,
    blocked: Option<&ModelBlocked>,
    out: &mut Vec<Action>,
) {
    let label = match model.purpose() {
        // *Add 1 model* while the file is not read: what it would add.
        Purpose::Import => strings.fmt(
            StrKey::AppModelAdd,
            &[("count", &model.count().max(1).to_string())],
        ),
        Purpose::New => strings.get(StrKey::AppImportCreate).to_owned(),
    };
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), FOOTER_PX),
        Layout::right_to_left(Align::Center),
        |ui| {
            let mut spec = ButtonSpec::new(Kind::Primary, &label)
                .height(FOOTER_PX)
                .enabled(blocked.is_none());
            if let Some(blocked) = blocked {
                spec = spec.tooltip(&blocked.reason);
            }
            if button(ui, spec).clicked() {
                out.push(Action::ModelSheet(Request::Confirm));
            }
        },
    );
}

/// `text` wrapped to the width.
fn wrapped(ui: &mut Ui, text: &str, style: TextStyle, colour: egui::Color32) {
    ui.add(
        egui::Label::new(egui::RichText::new(text).text_style(style).color(colour))
            .wrap()
            .selectable(false),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_job::model::TopView;
    use dc_project::Grayscale;
    use std::sync::Arc;

    fn gray(width_px: u32, height_px: u32, bytes: &[u8]) -> Grayscale {
        Grayscale {
            width_px,
            height_px,
            bytes: bytes.to_vec(),
        }
    }

    fn mesh_preview() -> ModelPreview {
        let heights = gray(2, 2, &[0, 1, 128, 255]);
        ModelPreview {
            view: Arc::new(TopView {
                plan: dc_geometry::Rect {
                    min: dc_geometry::Point::new(0.0, 0.0),
                    max: dc_geometry::Point::new(10.0, 10.0),
                },
                shade: gray(2, 2, &[255, 255, 255, 128]),
                heights: Some(heights.clone()),
            }),
            relief: Arc::new(heights),
            size: [10.0, 10.0, 5.0],
        }
    }

    /// The preview's stock is the model's heights: nothing where it has
    /// no surface, its lowest just above the bottom, its highest at the
    /// top, the picture's top row at the highest Y.
    #[test]
    fn the_previews_stock_stands_at_the_models_heights() {
        let field = standing(&mesh_preview()).expect("a stock");
        let grid = *field.grid();
        assert!((grid.width_mm() - 100.0).abs() < 1e-9);
        assert!((field.top_z_mm() - 50.0).abs() < 1e-9);
        let at = |x: f64, y: f64| {
            let (i, j) = grid.cell_at(dc_geometry::Point::new(x, y)).unwrap();
            field.z_mm(i, j).unwrap()
        };
        assert!(at(25.0, 75.0).abs() < 1e-9, "no surface, top left");
        assert!(
            (at(75.0, 75.0) - LOWEST_MM).abs() < 1e-9,
            "the lowest, top right, is a floor"
        );
        assert!((at(25.0, 25.0) - 25.0).abs() < 0.2, "half way, bottom left");
        assert!((at(75.0, 25.0) - 50.0).abs() < 1e-9, "the highest");
    }

    /// A heightmap has a surface everywhere in its rectangle, so its
    /// preview has no hole: the renderer draws a cell at the stock's
    /// bottom as cut through, and the lake's deepest water was drawn as
    /// a black hole beside its island (the book's `lake-01-sheet`).
    #[test]
    fn a_heightmaps_preview_has_no_hole() {
        let relief = gray(3, 2, &[1, 1, 2, 128, 254, 255]);
        let preview = ModelPreview {
            view: Arc::new(TopView {
                plan: dc_geometry::Rect {
                    min: dc_geometry::Point::new(0.0, 0.0),
                    max: dc_geometry::Point::new(30.0, 20.0),
                },
                shade: relief.clone(),
                heights: None,
            }),
            relief: Arc::new(relief),
            size: [30.0, 20.0, 6.0],
        };
        let field = standing(&preview).expect("a stock");
        let grid = *field.grid();
        for j in 0..grid.ny() {
            for i in 0..grid.nx() {
                let z_mm = field.z_mm(i, j).unwrap();
                assert!(z_mm >= LOWEST_MM, "cell ({i}, {j}) at {z_mm} mm is a hole");
            }
        }
    }
}
