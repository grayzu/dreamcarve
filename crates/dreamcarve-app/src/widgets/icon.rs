// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The Lucide icons the shell draws (`docs/specs/phase-4/experience.md`,
//! section 6), by name and code point in the bundled `lucide.ttf`
//! (`assets/icons/lucide/codepoints.json`, lucide-static 1.67.0).

use eframe::egui::{self, FontFamily, FontId, Galley};

use crate::shell::theme;

/// An icon of the set, named as Lucide names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// `folder-open`: Open.
    FolderOpen,
    /// `undo-2`: Undo.
    Undo,
    /// `redo-2`: Redo.
    Redo,
    /// `file-input`: Import a drawing.
    FileInput,
    /// `image-plus`: Import a picture.
    ImagePlus,
    /// `image`: a picture's row in the Design Tree.
    Image,
    /// `maximize`: Fit.
    Maximize,
    /// `download`: Export.
    Download,
    /// `x`: close.
    X,
    /// `circle-x`: an error.
    CircleX,
    /// `triangle-alert`: a warning.
    TriangleAlert,
    /// `chevron-right`: a closed section.
    ChevronRight,
    /// `chevron-down`: an open section, a dropdown.
    ChevronDown,
    /// `crosshair`: pick a point on the Viewport.
    Crosshair,
    /// `info`: an unused tool's hint.
    Info,
    /// `search`: the library's search field.
    Search,
    /// `check`: a row already in the project.
    Check,
    /// `plus`: Add from library.
    Plus,
    /// `book-plus`: Save to library.
    BookPlus,
    /// `arrow-left`: Back.
    ArrowLeft,
    /// `lock`: a locked shape's padlock on the Viewport.
    Lock,
    /// `eye`: a shown row.
    Eye,
    /// `eye-off`: a hidden row.
    EyeOff,
    /// `lock-open`: an unlocked row on hover.
    LockOpen,
    /// `component`: a linked copy (not a chain: the chain is the
    /// proportion link).
    Component,
    /// `link`: W and H keep their proportions.
    Link,
    /// `unlink`: W and H scale on their own.
    Unlink,
    /// `square`: a closed outline's row.
    Square,
    /// `circle`: a circle's row.
    Circle,
    /// `spline`: an open path's row.
    Spline,
    /// `rotate-cw-square`: the Arrange group's Rotate.
    RotateCwSquare,
    /// `bookmark`: a tab row.
    Bookmark,
    /// Flip horizontal (left to right). Lucide's `flip-vertical-2`: Lucide
    /// names a flip by its dashed axis, which here is vertical, so the
    /// glyph pictures a left-to-right mirror as the mock-up draws it.
    FlipHorizontal,
    /// Flip vertical (top to bottom): Lucide's `flip-horizontal-2`, the
    /// mirror about a horizontal dashed line.
    FlipVertical,
    /// `grip-vertical`: a list row's drag handle.
    GripVertical,
    /// `rotate-ccw`: reset a field to the tool's value.
    RotateCcw,
    /// `copy`: Duplicate an operation.
    Copy,
    /// `trash-2`: Delete an operation.
    Trash2,
    /// `cylinder`: an end mill.
    Cylinder,
    /// `circle-dot`: a ball-nose bit.
    CircleDot,
    /// `triangle`: a V-bit (drawn point down).
    Triangle,
    /// `pencil-line`: an engraving bit.
    PencilLine,
    /// `move-down`: a drill.
    MoveDown,
    /// `layers`: the Viewport's Layers button.
    Layers,
    /// `circle-check`: the status bar's *No problems*; the export result's status.
    CircleCheck,
    /// `target`: an operation's targets (the Setup row, the tree's mark,
    /// the target-editing bar).
    Target,
    /// `pencil`: Edit targets.
    Pencil,
    /// `ellipsis`: a row's menu of further actions.
    Ellipsis,
    /// `shapes`: the Design step.
    Shapes,
    /// `box`: the Stock step.
    Box,
    /// `drill`: the Tools step.
    Drill,
    /// `route`: the Operations step.
    Route,
    /// `file-output`: the Export step.
    FileOutput,
    /// `arrow-right`: Continue.
    ArrowRight,
    /// `sun-moon`: Appearance.
    SunMoon,
    /// `circle-question-mark`: Help.
    CircleHelp,
    /// `library-big`: the Tool Library.
    LibraryBig,
    /// `mouse-pointer-2`: the Viewport's Select tool.
    MousePointer,
    /// `zoom-in`: the Viewport's Zoom in.
    ZoomIn,
    /// `zoom-out`: the Viewport's Zoom out.
    ZoomOut,
    /// `slash`: the Line tool.
    Slash,
    /// `radius`: the Arc tool.
    Radius,
    /// `ellipse`: the Ellipse tool.
    Ellipse,
    /// `hexagon`: the Polygon tool.
    Hexagon,
    /// `pill`: the Slot tool.
    Pill,
    /// `cog`: the Gear tool.
    Cog,
    /// `type`: the Text tool.
    Type,
    /// `waypoints`: the Edit nodes tool.
    Waypoints,
    /// `scissors`: the Trim tool.
    Scissors,
    /// `ruler`: the Measure tool.
    Ruler,
    /// `magnet`: snapping.
    Magnet,
    /// `layout-grid`: Array, copies of the selection in a pattern.
    LayoutGrid,
    /// `square-square`: Offset, an outline a set distance from another.
    SquareSquare,
    /// `merge`: Join, open paths made one.
    Merge,
    /// `squares-unite`: Weld.
    SquaresUnite,
    /// `squares-subtract`: Subtract.
    SquaresSubtract,
    /// `squares-intersect`: Intersect.
    SquaresIntersect,
    /// `align-start-vertical`: Align left.
    AlignStartVertical,
    /// `align-center-vertical`: Align centre.
    AlignCenterVertical,
    /// `align-end-vertical`: Align right.
    AlignEndVertical,
    /// `align-start-horizontal`: Align top.
    AlignStartHorizontal,
    /// `align-center-horizontal`: Align middle.
    AlignCenterHorizontal,
    /// `align-end-horizontal`: Align bottom.
    AlignEndHorizontal,
    /// `align-horizontal-space-between`: Distribute horizontally by gaps.
    AlignHorizontalSpaceBetween,
    /// `align-vertical-space-between`: Distribute vertically by gaps.
    AlignVerticalSpaceBetween,
    /// `align-horizontal-distribute-center`: Distribute horizontally by centres.
    AlignHorizontalDistributeCenter,
    /// `align-vertical-distribute-center`: Distribute vertically by centres.
    AlignVerticalDistributeCenter,
    /// `group`: a group's row in the Design Tree.
    Group,
    /// `square-dashed`: construction geometry's row in the Design Tree.
    SquareDashed,
    /// `wrench`: Repair Outline.
    Wrench,
    /// `square-check`: a ticked option's box in a menu.
    SquareCheck,
    /// `sliders-horizontal`: Sketch options.
    SlidersHorizontal,
    /// `rotate-3d`: the Simulate step.
    Rotate3d,
    /// `play`: play the simulation.
    Play,
    /// `pause`: pause it.
    Pause,
    /// `skip-back`: to the end of the operation before.
    SkipBack,
    /// `skip-forward`: to the end of the next operation.
    SkipForward,
}

impl Icon {
    /// Lucide's name.
    #[cfg(test)]
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::FolderOpen => "folder-open",
            Self::Undo => "undo-2",
            Self::Redo => "redo-2",
            Self::FileInput => "file-input",
            Self::ImagePlus => "image-plus",
            Self::Image => "image",
            Self::Maximize => "maximize",
            Self::Download => "download",
            Self::X => "x",
            Self::CircleX => "circle-x",
            Self::TriangleAlert => "triangle-alert",
            Self::ChevronRight => "chevron-right",
            Self::ChevronDown => "chevron-down",
            Self::Crosshair => "crosshair",
            Self::Info => "info",
            Self::Search => "search",
            Self::Check => "check",
            Self::Plus => "plus",
            Self::BookPlus => "book-plus",
            Self::ArrowLeft => "arrow-left",
            Self::Lock => "lock",
            Self::Eye => "eye",
            Self::EyeOff => "eye-off",
            Self::LockOpen => "lock-open",
            Self::Component => "component",
            Self::Link => "link",
            Self::Unlink => "unlink",
            Self::Square => "square",
            Self::Circle => "circle",
            Self::Spline => "spline",
            Self::RotateCwSquare => "rotate-cw-square",
            Self::Bookmark => "bookmark",
            Self::FlipHorizontal => "flip-vertical-2",
            Self::FlipVertical => "flip-horizontal-2",
            Self::GripVertical => "grip-vertical",
            Self::RotateCcw => "rotate-ccw",
            Self::Copy => "copy",
            Self::Trash2 => "trash-2",
            Self::Cylinder => "cylinder",
            Self::CircleDot => "circle-dot",
            Self::Triangle => "triangle",
            Self::PencilLine => "pencil-line",
            Self::MoveDown => "move-down",
            Self::Layers => "layers",
            Self::Target => "target",
            Self::Pencil => "pencil",
            Self::Ellipsis => "ellipsis",
            Self::CircleCheck => "circle-check",
            Self::Shapes => "shapes",
            Self::Box => "box",
            Self::Drill => "drill",
            Self::Route => "route",
            Self::FileOutput => "file-output",
            Self::ArrowRight => "arrow-right",
            Self::SunMoon => "sun-moon",
            Self::CircleHelp => "circle-question-mark",
            Self::LibraryBig => "library-big",
            Self::MousePointer => "mouse-pointer-2",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
            Self::Slash => "slash",
            Self::Radius => "radius",
            Self::Ellipse => "ellipse",
            Self::Hexagon => "hexagon",
            Self::Pill => "pill",
            Self::Cog => "cog",
            Self::Type => "type",
            Self::Waypoints => "waypoints",
            Self::Scissors => "scissors",
            Self::Ruler => "ruler",
            Self::Magnet => "magnet",
            Self::LayoutGrid => "layout-grid",
            Self::SquareSquare => "square-square",
            Self::Merge => "merge",
            Self::SquaresUnite => "squares-unite",
            Self::SquaresSubtract => "squares-subtract",
            Self::SquaresIntersect => "squares-intersect",
            Self::AlignStartVertical => "align-start-vertical",
            Self::AlignCenterVertical => "align-center-vertical",
            Self::AlignEndVertical => "align-end-vertical",
            Self::AlignStartHorizontal => "align-start-horizontal",
            Self::AlignCenterHorizontal => "align-center-horizontal",
            Self::AlignEndHorizontal => "align-end-horizontal",
            Self::AlignHorizontalSpaceBetween => "align-horizontal-space-between",
            Self::AlignVerticalSpaceBetween => "align-vertical-space-between",
            Self::AlignHorizontalDistributeCenter => "align-horizontal-distribute-center",
            Self::AlignVerticalDistributeCenter => "align-vertical-distribute-center",
            Self::Group => "group",
            Self::Wrench => "wrench",
            Self::SquareCheck => "square-check",
            Self::SlidersHorizontal => "sliders-horizontal",
            Self::SquareDashed => "square-dashed",
            Self::Rotate3d => "rotate-3d",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::SkipBack => "skip-back",
            Self::SkipForward => "skip-forward",
        }
    }

    /// The glyph's code point in `lucide.ttf`.
    #[must_use]
    pub const fn codepoint(self) -> char {
        match self {
            Self::FolderOpen => '\u{e247}',
            Self::Undo => '\u{e2a1}',
            Self::Redo => '\u{e2a0}',
            Self::FileInput => '\u{e0c5}',
            Self::ImagePlus => '\u{e1f7}',
            Self::Image => '\u{e0f6}',
            Self::Maximize => '\u{e112}',
            Self::Download => '\u{e0b2}',
            Self::X => '\u{e1b2}',
            Self::CircleX => '\u{e084}',
            Self::TriangleAlert => '\u{e193}',
            Self::ChevronRight => '\u{e06f}',
            Self::ChevronDown => '\u{e06d}',
            Self::Crosshair => '\u{e0ac}',
            Self::Info => '\u{e0f9}',
            Self::Search => '\u{e151}',
            Self::Check => '\u{e06c}',
            Self::Plus => '\u{e13d}',
            Self::BookPlus => '\u{e3f3}',
            Self::ArrowLeft => '\u{e048}',
            Self::Lock => '\u{e10b}',
            Self::Eye => '\u{e0ba}',
            Self::EyeOff => '\u{e0bb}',
            Self::LockOpen => '\u{e10c}',
            Self::Component => '\u{e2ad}',
            Self::Link => '\u{e102}',
            Self::Unlink => '\u{e19c}',
            Self::Square => '\u{e167}',
            Self::Circle => '\u{e076}',
            Self::Spline => '\u{e38b}',
            Self::RotateCwSquare => '\u{e5d1}',
            Self::Bookmark => '\u{e060}',
            Self::FlipHorizontal => '\u{e360}',
            Self::FlipVertical => '\u{e35e}',
            Self::GripVertical => '\u{e0eb}',
            Self::RotateCcw => '\u{e148}',
            Self::Copy => '\u{e09e}',
            Self::Trash2 => '\u{e18e}',
            Self::Cylinder => '\u{e525}',
            Self::CircleDot => '\u{e345}',
            Self::Triangle => '\u{e192}',
            Self::PencilLine => '\u{e4f0}',
            Self::MoveDown => '\u{e48c}',
            Self::Layers => '\u{e529}',
            Self::CircleCheck => '\u{e226}',
            Self::Target => '\u{e180}',
            Self::Pencil => '\u{e1f9}',
            Self::Ellipsis => '\u{e0b6}',
            Self::Shapes => '\u{e4b3}',
            Self::Box => '\u{e061}',
            Self::Drill => '\u{e58d}',
            Self::Route => '\u{e53e}',
            Self::FileOutput => '\u{e0c8}',
            Self::ArrowRight => '\u{e049}',
            Self::SunMoon => '\u{e2b2}',
            Self::CircleHelp => '\u{e082}',
            Self::LibraryBig => '\u{e54e}',
            Self::MousePointer => '\u{e1c3}',
            Self::ZoomIn => '\u{e1b6}',
            Self::ZoomOut => '\u{e1b7}',
            Self::Slash => '\u{e51d}',
            Self::Radius => '\u{e52d}',
            Self::Ellipse => '\u{e6b2}',
            Self::Hexagon => '\u{e0f3}',
            Self::Pill => '\u{e3bd}',
            Self::Cog => '\u{e30b}',
            Self::Type => '\u{e198}',
            Self::Waypoints => '\u{e542}',
            Self::Scissors => '\u{e14e}',
            Self::Ruler => '\u{e14b}',
            Self::Magnet => '\u{e2b5}',
            Self::LayoutGrid => '\u{e0ff}',
            Self::SquareSquare => '\u{e60e}',
            Self::Merge => '\u{e43f}',
            Self::SquaresUnite => '\u{e65a}',
            Self::SquaresSubtract => '\u{e659}',
            Self::SquaresIntersect => '\u{e658}',
            Self::AlignStartVertical => '\u{e271}',
            Self::AlignCenterVertical => '\u{e26d}',
            Self::AlignEndVertical => '\u{e26f}',
            Self::AlignStartHorizontal => '\u{e270}',
            Self::AlignCenterHorizontal => '\u{e26c}',
            Self::AlignEndHorizontal => '\u{e26e}',
            Self::AlignHorizontalSpaceBetween => '\u{e276}',
            Self::AlignVerticalSpaceBetween => '\u{e27b}',
            Self::AlignHorizontalDistributeCenter => '\u{e03c}',
            Self::AlignVerticalDistributeCenter => '\u{e27e}',
            Self::Group => '\u{e464}',
            Self::Wrench => '\u{e1b1}',
            Self::SquareCheck => '\u{e559}',
            Self::SlidersHorizontal => '\u{e29a}',
            Self::SquareDashed => '\u{e1cb}',
            Self::Rotate3d => '\u{e2ea}',
            Self::Play => '\u{e13c}',
            Self::Pause => '\u{e12e}',
            Self::SkipBack => '\u{e15f}',
            Self::SkipForward => '\u{e160}',
        }
    }

    /// Every icon, for checking the code points.
    #[cfg(test)]
    pub const ALL: [Self; 97] = [
        Self::FolderOpen,
        Self::Undo,
        Self::Redo,
        Self::FileInput,
        Self::ImagePlus,
        Self::Image,
        Self::Maximize,
        Self::Download,
        Self::X,
        Self::CircleX,
        Self::TriangleAlert,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::Crosshair,
        Self::Info,
        Self::Search,
        Self::Check,
        Self::Plus,
        Self::BookPlus,
        Self::ArrowLeft,
        Self::Lock,
        Self::Eye,
        Self::EyeOff,
        Self::LockOpen,
        Self::Component,
        Self::Link,
        Self::Unlink,
        Self::Square,
        Self::Circle,
        Self::Spline,
        Self::RotateCwSquare,
        Self::Bookmark,
        Self::FlipHorizontal,
        Self::FlipVertical,
        Self::GripVertical,
        Self::RotateCcw,
        Self::Copy,
        Self::Trash2,
        Self::Cylinder,
        Self::CircleDot,
        Self::Triangle,
        Self::PencilLine,
        Self::MoveDown,
        Self::Layers,
        Self::CircleCheck,
        Self::Target,
        Self::Pencil,
        Self::Ellipsis,
        Self::Shapes,
        Self::Box,
        Self::Drill,
        Self::Route,
        Self::FileOutput,
        Self::ArrowRight,
        Self::SunMoon,
        Self::CircleHelp,
        Self::LibraryBig,
        Self::MousePointer,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Slash,
        Self::Radius,
        Self::Ellipse,
        Self::Hexagon,
        Self::Pill,
        Self::Cog,
        Self::Type,
        Self::Waypoints,
        Self::Scissors,
        Self::Ruler,
        Self::Magnet,
        Self::LayoutGrid,
        Self::SquareSquare,
        Self::Merge,
        Self::SquaresUnite,
        Self::SquaresSubtract,
        Self::SquaresIntersect,
        Self::AlignStartVertical,
        Self::AlignCenterVertical,
        Self::AlignEndVertical,
        Self::AlignStartHorizontal,
        Self::AlignCenterHorizontal,
        Self::AlignEndHorizontal,
        Self::AlignHorizontalSpaceBetween,
        Self::AlignVerticalSpaceBetween,
        Self::AlignHorizontalDistributeCenter,
        Self::AlignVerticalDistributeCenter,
        Self::Group,
        Self::Wrench,
        Self::SquareCheck,
        Self::SlidersHorizontal,
        Self::SquareDashed,
        Self::Rotate3d,
        Self::Play,
        Self::Pause,
        Self::SkipBack,
        Self::SkipForward,
    ];

    /// The glyph laid out at `size_px` in `colour`, ready to paint.
    #[must_use]
    pub fn galley(
        self,
        ui: &egui::Ui,
        size_px: f32,
        colour: egui::Color32,
    ) -> std::sync::Arc<Galley> {
        ui.painter().layout_no_wrap(
            self.codepoint().to_string(),
            FontId::new(size_px, FontFamily::Name(theme::ICONS.into())),
            colour,
        )
    }
}

/// A mark Lucide has no glyph for, drawn as Lucide draws its own: on a
/// 24-unit grid, in strokes 2 units wide with round ends. The corner
/// tools' marks are a plain corner, its sharp point rounded or cut off
/// (the maintainer's sketch, 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawn {
    /// A corner rounded by an arc: *Fillet*.
    FilletCorner,
    /// A corner cut off straight: *Chamfer*.
    ChamferCorner,
}

impl Drawn {
    /// Paints the mark into the square of side `size_px` centred on
    /// `centre`, in `colour`.
    pub fn paint(
        self,
        painter: &egui::Painter,
        centre: egui::Pos2,
        size_px: f32,
        colour: egui::Color32,
    ) {
        let unit = size_px / 24.0;
        let at = |x: f32, y: f32| centre + egui::vec2((x - 12.0) * unit, (y - 12.0) * unit);
        // Along the top from the right, round or across the corner, and
        // down the left side (the screen's y runs down).
        let mut points = vec![at(20.0, 5.0)];
        match self {
            Self::FilletCorner => {
                // A quarter circle of radius 7 about (12, 12).
                const STEPS: u8 = 12;
                for step in 0..=STEPS {
                    let turned = f32::from(step) / f32::from(STEPS) * std::f32::consts::FRAC_PI_2;
                    let angle = -std::f32::consts::FRAC_PI_2 - turned;
                    points.push(at(12.0 + 7.0 * angle.cos(), 12.0 + 7.0 * angle.sin()));
                }
            }
            Self::ChamferCorner => {
                points.push(at(12.0, 5.0));
                points.push(at(5.0, 12.0));
            }
        }
        points.push(at(5.0, 20.0));
        let stroke = egui::Stroke::new(2.0 * unit, colour);
        for end in [points.first(), points.last()].into_iter().flatten() {
            painter.circle_filled(*end, unit, colour);
        }
        painter.add(egui::Shape::line(points, stroke));
    }
}

/// What a button or a list row shows: a glyph of the font, or a mark
/// drawn as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A Lucide glyph.
    Glyph(Icon),
    /// A mark drawn in strokes.
    Drawn(Drawn),
}

impl From<Icon> for Mark {
    fn from(icon: Icon) -> Self {
        Self::Glyph(icon)
    }
}

impl Mark {
    /// Paints the mark at `size_px` centred on `centre`, in `colour`.
    pub fn paint(self, ui: &egui::Ui, centre: egui::Pos2, size_px: f32, colour: egui::Color32) {
        match self {
            Self::Glyph(icon) => {
                let glyph = icon.galley(ui, size_px, colour);
                ui.painter()
                    .galley(centre - glyph.size() / 2.0, glyph, colour);
            }
            Self::Drawn(drawn) => drawn.paint(ui.painter(), centre, size_px, colour),
        }
    }
}

/// A dropdown's chevron (`experience.md`, section 7, "Dropdown"): Lucide
/// `chevron-down` at 16 px in the control's text colour, painted into the
/// icon slot `ComboBox::icon` gives, in place of egui's filled triangle
/// (#549).
pub(crate) fn combo_chevron(
    ui: &egui::Ui,
    rect: egui::Rect,
    visuals: &egui::style::WidgetVisuals,
    _open: bool,
) {
    let colour = visuals.fg_stroke.color;
    let galley = Icon::ChevronDown.galley(ui, theme::ICON_SMALL_PX, colour);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, colour);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each icon's code point is the one the bundled font's map gives its
    /// name, so a font update that renumbers the set fails here.
    #[test]
    fn codepoints_match_the_bundled_map() {
        let map = include_str!("../../assets/icons/lucide/codepoints.json");
        for icon in Icon::ALL {
            let entry = format!("\"{}\": {},", icon.name(), u32::from(icon.codepoint()));
            let last = format!("\"{}\": {}\n", icon.name(), u32::from(icon.codepoint()));
            assert!(
                map.contains(&entry) || map.contains(&last),
                "{} is not {:#x} in codepoints.json",
                icon.name(),
                u32::from(icon.codepoint())
            );
        }
    }
}
