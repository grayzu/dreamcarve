// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Contour heightmaps' SVG side (`docs/specs/phase-7/contour-heightmap.md`
//! and its design addendum, "Data model → dc-import"): [`read_regions`],
//! which reads an SVG's filled paths with what the 2D import drops (each
//! path's fill, fill rule and top-level group, capability 182), and the
//! generated layered pond every test draws from ([`pond`]).
//!
//! It is a second walk of the tree [`crate::import_svg`] walks: the same
//! pre-scan, usvg options and root inspection, so a file the 2D import
//! refuses is refused here with the same message (178); the same
//! conversion of a path to millimetres, Y-up (ADR-0001), with arcs kept
//! as bulges; and the same rounding. The 2D import is not changed by it.
//! Its curves are fitted within [`CONTOUR_FIT_TOLERANCE_MM`], half the
//! 2D import's, so a wall stands within 0.01 mm of the drawn line once
//! the arcs are flattened for the regions' unions.

pub mod pond;

use crate::svg::{
    MM_PER_PX, build_profiles, element_is_finite, element_is_within_limit, estimated_vertices,
    inspect_root, page_size_mm, to_mm_path, usvg_options, within_xml_limits,
};
use crate::{ImportError, ImportWarning, MAX_IMPORT_VERTICES, RootUnits, round};
use dc_geometry::{EPS_MM, MAX_COORDINATE_MM, Polyline, Vertex};
use dc_project::{ContourPath, PathFillRule};
use kurbo::Affine;

/// How closely a contour heightmap's curves are fitted, mm: half the 2D
/// import's default, so that with the 0.001 mm the regions' unions
/// flatten arcs to, a wall is within 0.01 mm of the drawing.
pub const CONTOUR_FIT_TOLERANCE_MM: f64 = 0.005;

/// How far apart a filled subpath's ends may be and the subpath still be
/// read as closed, mm (capability 178's join tolerance): the import's
/// flattening tolerance.
pub const CONTOUR_JOIN_TOLERANCE_MM: f64 = 0.01;

/// How far past the page a path may reach before part of it is noted
/// as off it, mm.
const OFF_PAGE_TOLERANCE_MM: f64 = 0.001;

/// What [`read_regions`] read: the page and every filled path in paint
/// order, millimetres, Y-up, origin at the page's bottom-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadRegions {
    /// The page's width, mm.
    pub page_width_mm: f64,
    /// The page's height, mm.
    pub page_height_mm: f64,
    /// The units the root declared, for the facts line.
    pub units: RootUnits,
    /// Every filled path, in document (paint) order.
    pub paths: Vec<ContourPath>,
}

/// Reads the filled paths of the SVG in `bytes` for a contour heightmap
/// (capabilities 171, 172, 178, 182), each marked as from file `file`.
///
/// Per path, in document order: its fill colour (a gradient's first
/// stop, with [`ImportWarning::PaintServerIgnored`]; a pattern's black),
/// its fill rule, its id (or `path-N`), the top-level group it is in
/// (its id, or `layer-N`; its `inkscape:label` as its name) and its
/// closed loops. A shape with no fill, or hidden, is not a region: they
/// are counted in one [`ImportWarning::UnfilledShapes`]. Part of a path
/// off the page is noted ([`ImportWarning::ContourOffPage`]). Text and
/// images are noted as the 2D import notes them.
///
/// # Errors
///
/// What [`crate::import_svg`] refuses, with the same error; and
/// [`ImportError::ContourRegionOpen`] for a filled subpath whose ends
/// are more than [`CONTOUR_JOIN_TOLERANCE_MM`] apart.
pub fn read_regions(
    bytes: &[u8],
    file: u32,
) -> Result<(ReadRegions, Vec<ImportWarning>), ImportError> {
    within_xml_limits(bytes)?;
    let tree = usvg::Tree::from_data(bytes, &usvg_options())?;
    let root = inspect_root(bytes)?;
    let (page_width_mm, page_height_mm) = page_size_mm(&tree)?;
    let labels = labels(bytes)?;
    let mut warnings = Vec::new();
    if root.view_box_width.is_none() && root.units != RootUnits::CssPixels {
        warnings.push(ImportWarning::PhysicalSizeWithoutViewBox { units: root.units });
    }
    if root.text_count > 0 {
        warnings.push(ImportWarning::TextIgnored {
            count: root.text_count,
        });
    }
    if root.image_count > 0 {
        warnings.push(ImportWarning::ImagesIgnored {
            count: root.image_count,
        });
    }
    let mut walker = Walker {
        file,
        px_to_mm: Affine::new([MM_PER_PX, 0.0, 0.0, -MM_PER_PX, 0.0, page_height_mm]),
        page: (page_width_mm, page_height_mm),
        vertex_count: 0,
        path_count: 0,
        unfilled: 0,
        first_unfilled: String::new(),
        paths: Vec::new(),
        warnings,
    };
    // usvg wraps the whole drawing in one group with no id when the
    // `viewBox` scales it; a user's lone group with no id is unwrapped
    // too, which makes no difference to Group by Layer (one layer or
    // none is one region either way).
    let mut top = tree.root();
    while let [usvg::Node::Group(only)] = top.children() {
        if !only.id().is_empty() {
            break;
        }
        top = only;
    }
    let mut layer_count = 0;
    for child in top.children() {
        match child {
            usvg::Node::Group(group) => {
                layer_count += 1;
                let key = if group.id().is_empty() {
                    format!("layer-{layer_count}")
                } else {
                    group.id().to_owned()
                };
                let name = labels
                    .iter()
                    .find(|(id, _)| *id == key)
                    .map_or_else(|| key.clone(), |(_, label)| label.clone());
                walker.walk_group(group, &Layer { key, name })?;
            }
            usvg::Node::Path(path) => walker.read_path(path, &Layer::none())?,
            usvg::Node::Image(_) | usvg::Node::Text(_) => {}
        }
    }
    if walker.unfilled > 0 {
        walker.warnings.push(ImportWarning::UnfilledShapes {
            count: walker.unfilled,
            first: walker.first_unfilled.clone(),
        });
    }
    Ok((
        ReadRegions {
            page_width_mm,
            page_height_mm,
            units: root.units,
            paths: walker.paths,
        },
        walker.warnings,
    ))
}

/// Each element's `inkscape:label`, by its id.
fn labels(bytes: &[u8]) -> Result<Vec<(String, String)>, ImportError> {
    const INKSCAPE_NS: &str = "http://www.inkscape.org/namespaces/inkscape";
    let text = std::str::from_utf8(bytes).map_err(|_| usvg::Error::NotAnUtf8Str)?;
    let options = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        ..usvg::roxmltree::ParsingOptions::default()
    };
    let doc = usvg::roxmltree::Document::parse_with_options(text, options)
        .map_err(usvg::Error::ParsingFailed)?;
    Ok(doc
        .descendants()
        .filter_map(|node| {
            let id = node.attribute("id").filter(|id| !id.is_empty())?;
            let label = node.attribute((INKSCAPE_NS, "label"))?;
            Some((id.to_owned(), label.to_owned()))
        })
        .collect())
}

/// The top-level group a path is in.
struct Layer {
    key: String,
    name: String,
}

impl Layer {
    /// No group: a path directly under the root.
    const fn none() -> Self {
        Self {
            key: String::new(),
            name: String::new(),
        }
    }
}

/// Walks usvg's tree in document order, collecting filled paths.
struct Walker {
    file: u32,
    px_to_mm: Affine,
    page: (f64, f64),
    vertex_count: usize,
    path_count: usize,
    unfilled: usize,
    first_unfilled: String,
    paths: Vec<ContourPath>,
    warnings: Vec<ImportWarning>,
}

impl Walker {
    fn walk_group(&mut self, group: &usvg::Group, layer: &Layer) -> Result<(), ImportError> {
        if group.clip_path().is_some() {
            self.warnings.push(ImportWarning::ClipPathIgnored {
                group: group.id().to_owned(),
            });
        }
        if group.mask().is_some() {
            self.warnings.push(ImportWarning::MaskIgnored {
                group: group.id().to_owned(),
            });
        }
        for child in group.children() {
            match child {
                usvg::Node::Group(g) => self.walk_group(g, layer)?,
                usvg::Node::Path(p) => self.read_path(p, layer)?,
                usvg::Node::Image(_) | usvg::Node::Text(_) => {}
            }
        }
        Ok(())
    }

    fn read_path(&mut self, path: &usvg::Path, layer: &Layer) -> Result<(), ImportError> {
        self.path_count += 1;
        let name = if path.id().is_empty() {
            format!("path-{}", self.path_count)
        } else {
            path.id().to_owned()
        };
        let fill = path.fill().filter(|_| path.is_visible());
        let Some(fill) = fill else {
            if self.unfilled == 0 {
                self.first_unfilled.clone_from(&name);
            }
            self.unfilled += 1;
            return Ok(());
        };
        let colour = match fill.paint() {
            usvg::Paint::Color(c) => hex(*c),
            usvg::Paint::LinearGradient(g) => {
                self.warnings
                    .push(ImportWarning::PaintServerIgnored { path: name.clone() });
                g.stops()
                    .first()
                    .map_or_else(|| hex(BLACK), |s| hex(s.color()))
            }
            usvg::Paint::RadialGradient(g) => {
                self.warnings
                    .push(ImportWarning::PaintServerIgnored { path: name.clone() });
                g.stops()
                    .first()
                    .map_or_else(|| hex(BLACK), |s| hex(s.color()))
            }
            usvg::Paint::Pattern(_) => {
                self.warnings
                    .push(ImportWarning::PaintServerIgnored { path: name.clone() });
                hex(BLACK)
            }
        };
        let fill_rule = match fill.rule() {
            usvg::FillRule::NonZero => PathFillRule::Nonzero,
            usvg::FillRule::EvenOdd => PathFillRule::Evenodd,
        };

        let to_mm = self.px_to_mm * crate::svg::affine(path.abs_transform());
        let mm_path = to_mm_path(path.data(), to_mm);
        let bez = &mm_path.bez;
        if !bez.elements().iter().all(element_is_finite) {
            return Err(ImportError::NonFinite { path: name });
        }
        if !bez.elements().iter().all(element_is_within_limit) {
            return Err(ImportError::CoordinateOutOfRange {
                path: name,
                limit_mm: MAX_COORDINATE_MM,
            });
        }
        let estimate = estimated_vertices(bez, CONTOUR_FIT_TOLERANCE_MM);
        if self.vertex_count.saturating_add(estimate) > MAX_IMPORT_VERTICES {
            return Err(ImportError::TooManyVertices {
                limit: MAX_IMPORT_VERTICES,
            });
        }
        let mut loops = Vec::new();
        for (subpath, built) in build_profiles(&mm_path, CONTOUR_FIT_TOLERANCE_MM)
            .into_iter()
            .enumerate()
        {
            let closed = closed(&built, &name)?;
            self.vertex_count = self.vertex_count.saturating_add(closed.vertices().len());
            let rounded = round::round_polyline(&closed)
                .filter(|p| p.signed_area_mm2().abs() > EPS_MM * EPS_MM);
            match rounded {
                Some(polyline) => loops.push(polyline),
                None => self.warnings.push(ImportWarning::ZeroAreaDropped {
                    path: name.clone(),
                    subpath,
                }),
            }
        }
        if self.vertex_count > MAX_IMPORT_VERTICES {
            return Err(ImportError::TooManyVertices {
                limit: MAX_IMPORT_VERTICES,
            });
        }
        if loops.is_empty() {
            self.warnings.push(ImportWarning::EmptyPath { path: name });
            return Ok(());
        }
        let (width, height) = self.page;
        // Within a micrometre: a page in inches is read through `f32`.
        let slack = OFF_PAGE_TOLERANCE_MM;
        let off = loops.iter().filter_map(Polyline::bounds).any(|b| {
            b.min.x < -slack
                || b.min.y < -slack
                || b.max.x > width + slack
                || b.max.y > height + slack
        });
        if off {
            self.warnings
                .push(ImportWarning::ContourOffPage { path: name.clone() });
        }
        self.paths.push(ContourPath {
            file: self.file,
            id: name,
            colour,
            layer: layer.key.clone(),
            layer_name: layer.name.clone(),
            fill_rule,
            loops,
        });
        Ok(())
    }
}

/// SVG's default fill.
const BLACK: usvg::Color = usvg::Color {
    red: 0,
    green: 0,
    blue: 0,
};

/// `colour` as `#rrggbb`.
fn hex(colour: usvg::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.red, colour.green, colour.blue)
}

/// `built` closed: as it is when it is, else by a straight line when its
/// ends are within [`CONTOUR_JOIN_TOLERANCE_MM`].
///
/// # Errors
///
/// [`ImportError::ContourRegionOpen`] when they are further apart.
fn closed(built: &Polyline, name: &str) -> Result<Polyline, ImportError> {
    if built.is_closed() {
        return Ok(built.clone());
    }
    let vertices = built.vertices();
    let (Some(first), Some(last)) = (vertices.first(), vertices.last()) else {
        return Ok(built.clone());
    };
    let gap_mm = first.point().distance_to(last.point());
    if gap_mm > CONTOUR_JOIN_TOLERANCE_MM {
        return Err(ImportError::ContourRegionOpen {
            path: name.to_owned(),
            gap_mm,
        });
    }
    // The last vertex stands on the first; its bulge, which ends there,
    // is the first's to start the closing segment from.
    let mut kept: Vec<Vertex> = vertices.to_vec();
    if kept.len() > 1 && gap_mm <= EPS_MM {
        kept.pop();
    }
    Ok(Polyline::new(kept, true))
}

#[cfg(test)]
mod tests;
