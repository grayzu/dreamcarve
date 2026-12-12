// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The app's preferences file, `<config dir>/gui.toml`
//! (`docs/specs/phase-4/design.md`, "Preferences"; functional spec, open
//! question 11): the window and panel layout, the toolpath display
//! settings, the recent files, where each project last exported, the
//! theme, the Tool Library's display units, the sizes the user dragged
//! a sheet or a table's columns to, the snapping and drawing-tool
//! settings, whether the Shape menu keeps tool shapes, and what the
//! Simulate step shows. View state, never project state: nothing here changes a program
//! or reaches the `.dcv`, but for `[machine]`, the controller a new
//! project starts with (phase 4, capability 51a), which reaches only a
//! project not yet made.
//!
//! Read at start and written on change and on exit. A missing file is the
//! defaults. Unlike `config.toml`, a file that does not parse, or has a key
//! this build does not know (an older or newer DreamCarve wrote it), is
//! the defaults plus a one-line note for the Warnings panel, never a
//! refusal to start: a preference is not worth losing the session over.
//! A file that is there and could not be used at all is reported as such
//! (`Loaded::unread`), so the app can say so and leave it alone: it may
//! be one typo away from the user's settings, and writing the defaults
//! over it would lose them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::line_column;
use crate::config_dir::Paths;
use crate::error::ShellError;
use crate::staged::StagedFile;

/// Everything `gui.toml` holds. Every key is optional and defaults when
/// missing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GuiPrefs {
    /// Dark, light, or the system's choice; dark when the key is missing.
    pub theme: Theme,
    /// The window's last size and place, when it has been shown.
    pub window: Option<WindowGeometry>,
    /// The side panels and the Warnings drawer.
    pub panels: Panels,
    /// Whether each collapsible section of a panel is open, by its name.
    pub sections: BTreeMap<String, bool>,
    /// What the Viewport draws of a toolpath.
    pub visibility: Visibility,
    /// How the Viewport colours toolpaths. Written `color`; `colour`,
    /// which builds before the US spelling wrote, is read as well.
    #[serde(rename = "color", alias = "colour")]
    pub colour: ColourMode,
    /// Recently opened projects, most recent first.
    pub recent: Vec<PathBuf>,
    /// Where each project (by its path) last exported, so the next export
    /// starts there.
    pub export_dirs: BTreeMap<String, PathBuf>,
    /// The last-used tab size, which the Tab tool adds tabs with.
    pub tab: TabSize,
    /// The Tool Library's display units, once chosen; the library file
    /// itself is always millimetres.
    pub library_units: Option<LibraryUnits>,
    /// The sizes the user has dragged things to, in logical pixels, by
    /// name: a sheet that resizes (`library.width`) and the Tool Library
    /// table's columns (`library.column.type`).
    pub sizes: BTreeMap<String, f64>,
    /// Snapping while drawing and editing (phase 5, capability 82).
    pub snap: Snap,
    /// What the drawing tools remember (phase 5, capabilities 81 and
    /// 82a).
    pub drawing: Drawing,
    /// What the Text tool sets a text in (phase 5, capability 91).
    pub text: Text,
    /// What the Shape menu's commands remember (phase 5, capability
    /// 95).
    pub shape: ShapeMenu,
    /// What the Simulate step shows and how finely (phase 6, capability
    /// 124).
    pub simulation: Simulation,
    /// The controller and output settings a new project starts with, once
    /// chosen (phase 4, capability 51a), as a project stores its
    /// post-processor reference. Read on its own: one that does not parse
    /// is dropped with a note, and the rest of the file still applies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<dc_project::PostProcessorRef>,
}

/// What the Simulate step remembers between sessions: its quality and
/// what it draws. Nothing of a simulation itself is kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Simulation {
    /// How finely the stock is divided: `draft`, `standard` or `fine`. A
    /// name this build does not know is the default.
    pub quality: String,
    /// What colours a cut cell: `material`, `operation` or `depth`.
    /// Written `color`; `colour` is read as well.
    #[serde(rename = "color", alias = "colour")]
    pub colour: String,
    /// Whether the tool is drawn.
    pub tool: bool,
    /// Whether the cutting moves of the operation shown are drawn.
    pub toolpath: bool,
    /// Whether its rapids are drawn.
    pub rapids: bool,
    /// Whether the bed under the stock is drawn.
    pub bed: bool,
    /// Whether the machine origin's axes are drawn.
    pub origin: bool,
    /// Whether the project's models are drawn in place of the cut stock
    /// (phase 7): off until it is turned on.
    pub model: bool,
    /// Whether uncut material is highlighted and listed: off until it is
    /// turned on.
    pub uncut: bool,
    /// How far above the shapes' depths the stock stands before it is
    /// uncut material, mm.
    pub uncut_mm: f64,
    /// How far below what must stay (a model) the stock is cut before
    /// it is a gouge, mm (phase 7).
    pub gouges_mm: f64,
    /// The playback speed last chosen, as its multiple of the feed: 1,
    /// 5, 25, 100 or 500. Missing until one is chosen: a job then opens
    /// at the speed that plays it in about half a minute.
    pub speed: Option<u32>,
    /// How opaque the stock is drawn, percent: 10 to 100, 100 being a
    /// solid stock (phase 6, capability 117a). A file from before it
    /// reads 100.
    pub stock_opacity_percent: u32,
}

impl Default for Simulation {
    fn default() -> Self {
        Self {
            quality: "standard".to_owned(),
            colour: "material".to_owned(),
            tool: true,
            toolpath: false,
            rapids: false,
            bed: true,
            origin: true,
            model: false,
            uncut: false,
            uncut_mm: 0.3,
            gouges_mm: 0.1,
            speed: None,
            stock_opacity_percent: 100,
        }
    }
}

/// What the Shape menu remembers between sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShapeMenu {
    /// Whether Weld, Subtract and Intersect keep every selected shape
    /// but the first (**Keep Tool Shapes**); off when the key is
    /// missing.
    pub keep_tool_shapes: bool,
    /// Whether copies are linked copies of their sources (**Linked
    /// Copies**, phase 6, capability 127a); on when the key is missing.
    pub linked_copies: bool,
}

impl Default for ShapeMenu {
    fn default() -> Self {
        Self {
            keep_tool_shapes: false,
            linked_copies: true,
        }
    }
}

/// What the Text tool remembers between sessions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Text {
    /// The font's family, as the font names itself. A font that is not
    /// on hand when the app starts gives way to the first that is.
    pub family: String,
    /// The font's style: `Regular`, `Bold`.
    pub style: String,
    /// The height of a capital letter, mm; missing until one is typed,
    /// and then 10 mm, or 0.4 in in an inch project.
    pub height_mm: Option<f64>,
    /// Extra space between letters, as a fraction of the height.
    pub letter_spacing: f64,
    /// The distance between lines, as a fraction of the font's own.
    pub line_spacing: f64,
    /// How several lines are set: `left`, `center` or `right` (`centre`
    /// is read as `center`).
    pub align: String,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            family: "Inter".to_owned(),
            style: "Regular".to_owned(),
            height_mm: None,
            letter_spacing: 0.0,
            line_spacing: 1.0,
            align: "left".to_owned(),
        }
    }
}

/// Snapping: the master switch, the kinds that are on, and how near the
/// pointer a candidate must be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snap {
    /// The master switch.
    pub enabled: bool,
    /// The kinds that are on, by name: `endpoint`, `midpoint`, `center`,
    /// `intersection`, `on_outline`, `perpendicular`, `grid`. A name this
    /// build does not know is left out.
    pub kinds: Vec<String>,
    /// The snap radius, logical pixels.
    pub radius_px: f64,
    /// Whether a point near the horizontal or the vertical through the
    /// last is put on it. Apart from `kinds`, so a file saved before
    /// there was such a snap has it on, as a new one does.
    pub axis: bool,
}

impl Default for Snap {
    /// Every kind but `perpendicular`, at 14 px.
    fn default() -> Self {
        Self {
            enabled: true,
            kinds: [
                "endpoint",
                "midpoint",
                "center",
                "intersection",
                "on_outline",
                "grid",
            ]
            .map(str::to_owned)
            .to_vec(),
            radius_px: 14.0,
            axis: true,
        }
    }
}

/// What the drawing tools remember between sessions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drawing {
    /// The drawing tool the Draw button holds, by name: `line`, `arc`,
    /// `spline`, `rectangle`, `circle`, `ellipse`, `polygon`, `slot`,
    /// `gear`, `text`. A name this build does not know is the default.
    pub tool: String,
    /// The snap grid's spacing when the user has pinned one, mm; missing
    /// for a grid that follows the zoom.
    pub grid_spacing_mm: Option<f64>,
    /// The Rectangle tool's corners: `square`, `rounded` or `chamfered`.
    pub corners: String,
    /// The size of a rounded or chamfered corner, mm; missing until one
    /// is typed, and then 5 mm, or 0.2 in in an inch project.
    pub corner_mm: Option<f64>,
    /// The Polygon tool's sides, 3 to 50.
    pub polygon_sides: u32,
    /// What the Polygon tool's radius reaches: `corners` or `flats`.
    pub polygon_measured: String,
    /// The Gear tool's teeth, 6 to 200.
    pub gear_teeth: u32,
    /// The Gear tool's flanks: `involute` or `straight`.
    pub gear_flanks: String,
    /// The Gear tool's pressure angle, 10 to 35 degrees.
    pub gear_pressure_angle_deg: f64,
    /// The Gear tool's root: `rounded`, `flat` or `sharp`.
    pub gear_root: String,
    /// The Gear tool's crest: `flat` or `rounded`.
    pub gear_crest: String,
    /// The Gear tool's whole depth, mm; missing follows each gear's
    /// module.
    pub gear_whole_depth_mm: Option<f64>,
    /// The Gear tool's root fillet, mm; missing follows each gear's
    /// module.
    pub gear_root_fillet_mm: Option<f64>,
    /// The Gear tool's crest radius, mm; missing follows each gear's
    /// module.
    pub gear_crest_radius_mm: Option<f64>,
    /// The Gear tool's bore diameter, mm; missing for no bore.
    pub gear_bore_mm: Option<f64>,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            tool: "rectangle".to_owned(),
            grid_spacing_mm: None,
            corners: "square".to_owned(),
            corner_mm: None,
            polygon_sides: 6,
            polygon_measured: "corners".to_owned(),
            gear_teeth: 24,
            gear_flanks: "involute".to_owned(),
            gear_pressure_angle_deg: 20.0,
            gear_root: "rounded".to_owned(),
            gear_crest: "flat".to_owned(),
            gear_whole_depth_mm: None,
            gear_root_fillet_mm: None,
            gear_crest_radius_mm: None,
            gear_bore_mm: None,
        }
    }
}

/// The Tool Library's display units (phase 4, capability 64).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LibraryUnits {
    /// Millimetres.
    Mm,
    /// Inches.
    In,
}

/// A placed tab's width, height and shape, as the Tab tool adds it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TabSize {
    /// Length along the outline, mm.
    pub width_mm: f64,
    /// Top above the stock bottom, mm.
    pub height_mm: f64,
    /// Cross-section.
    pub shape: TabShape,
}

impl Default for TabSize {
    /// `init`'s and `tabs place`'s: 8 × 3 mm, square-shouldered.
    fn default() -> Self {
        Self {
            width_mm: 8.0,
            height_mm: 3.0,
            shape: TabShape::Rect,
        }
    }
}

/// A tab's cross-section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabShape {
    /// Square-shouldered.
    #[default]
    Rect,
    /// A smooth ramp up and down.
    Smooth,
}

/// The app's appearance. Dark while `gui.toml` has no `theme` key (the
/// redesign, `docs/specs/phase-4/redesign.md`, principle 5: dark first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the operating system.
    System,
    /// The light palette.
    Light,
    /// The dark palette, the default.
    #[default]
    Dark,
}

/// The window's size and place on screen, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowGeometry {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
    /// Whether the window was maximized; then the size is the restored one.
    pub maximized: bool,
}

impl Default for WindowGeometry {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 800.0,
            maximized: false,
        }
    }
}

/// The side panels' widths and whether each is open, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panels {
    /// The left panel's width.
    pub left_width: f64,
    /// Whether the left panel is open.
    pub left_open: bool,
    /// The right panel's width.
    pub right_width: f64,
    /// Whether the right panel is open.
    pub right_open: bool,
    /// Whether the Warnings drawer is open.
    pub warnings_open: bool,
}

impl Default for Panels {
    fn default() -> Self {
        Self {
            left_width: 312.0,
            left_open: true,
            right_width: 328.0,
            right_open: true,
            warnings_open: false,
        }
    }
}

/// What the Viewport draws of a toolpath. Everything but the arrows, the
/// extents and *Only the selected operation* is on by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visibility {
    /// Cutting moves.
    pub cuts: bool,
    /// Rapid moves.
    pub rapids: bool,
    /// Plunges.
    pub plunges: bool,
    /// Direction arrows along the cuts.
    pub arrows: bool,
    /// Where each descent starts.
    pub start_points: bool,
    /// The stretches over tabs.
    pub tab_marks: bool,
    /// The grid.
    pub grid: bool,
    /// Each program's extents box.
    pub extents: bool,
    /// Only the selected operation's toolpath.
    pub only_selected: bool,
}

impl Default for Visibility {
    fn default() -> Self {
        Self {
            cuts: true,
            rapids: true,
            plunges: true,
            arrows: false,
            start_points: true,
            tab_marks: true,
            grid: true,
            extents: false,
            only_selected: false,
        }
    }
}

/// How the Viewport colours toolpaths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColourMode {
    /// One colour per operation, the preview's palette.
    #[default]
    ByOperation,
    /// By cutting depth.
    ByDepth,
}

/// What [`load`] read: the preferences, and the notes about what it could
/// not read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loaded {
    /// The preferences, defaults where the file had none or had something
    /// unreadable.
    pub prefs: GuiPrefs,
    /// One line per problem with the file, for the Warnings panel: a key
    /// this build does not know, or a file that did not parse.
    pub notes: Vec<String>,
    /// Why the file is there and none of it is in use: it could not be
    /// read, or it did not parse (a syntax error, a value of the wrong
    /// kind), as `path:line:column: message`, the note of it. `prefs` are
    /// then the defaults, and the caller must not write them over the
    /// file until the user changes a preference. `None` for a missing
    /// file and for one that was read, unknown keys or not.
    pub unread: Option<String>,
}

impl Loaded {
    /// The defaults for a file that could not be used, for the reason
    /// `why`.
    fn unread(why: String) -> Self {
        Self {
            prefs: GuiPrefs::default(),
            notes: vec![why.clone()],
            unread: Some(why),
        }
    }
}

/// Reads `gui.toml` of `paths`. A missing file is the defaults with no
/// note; a file that cannot be read or parsed is the defaults with a note
/// saying why.
#[must_use]
pub fn load(paths: &Paths) -> Loaded {
    let path = &paths.gui_prefs_file;
    match crate::read_capped_text(path, crate::MAX_FILE_BYTES) {
        Ok(text) => parse(&text, path),
        Err(crate::ShellError::Read { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            Loaded::default()
        }
        // A read error's message is `cannot read <path>: <why>`, the note
        // as it always was; a file past the size limit says so the same
        // way.
        Err(e) => Loaded::unread(e.to_string()),
    }
}

/// The post-processor reference a `[machine]` table holds. It is read
/// through JSON: TOML has no `null`, so an unset setting
/// (`max_tool_number`) is written as no key, and read as `null`. A table
/// kept before the reference gained format 32's settings has none of
/// them, and reads with `first_tool` `"set_current"`, as every program
/// then started, and `tool_numbers` `"in_cut_order"`, what a new project
/// gets now. Anything else is as it was, so a table that does not read
/// still fails, naming what is wrong.
fn read_machine(machine: toml::Value) -> Result<dc_project::PostProcessorRef, String> {
    let mut json = serde_json::to_value(&machine).map_err(|e| e.to_string())?;
    if let Some(table) = json.as_object_mut() {
        for (key, value) in [
            ("first_tool", serde_json::Value::from("set_current")),
            ("tool_numbers", serde_json::Value::from("in_cut_order")),
            ("max_tool_number", serde_json::Value::Null),
        ] {
            table.entry(key).or_insert(value);
        }
    }
    serde_json::from_value(json).map_err(|e| e.to_string())
}

/// Parses `text`, the contents of `gui.toml` at `path`. A key this build
/// does not know is left out with a note naming it, at its line and
/// column; a value of the wrong kind, or a syntax error, is the defaults
/// with a note.
#[must_use]
pub fn parse(text: &str, path: &Path) -> Loaded {
    let mut notes = Vec::new();
    let mut table: toml::Table = match toml::from_str(text) {
        Ok(table) => table,
        Err(e) => return Loaded::unread(describe_error(text, path, &e)),
    };
    for key in unknown_keys(&table) {
        let at = key_position(text, &key)
            .map_or_else(String::new, |(line, column)| format!(":{line}:{column}"));
        notes.push(format!(
            "{}{at}: unknown key `{key}` ignored; a different DreamCarve wrote it",
            path.display()
        ));
    }
    // The machine is a project's post-processor reference, whose keys
    // are all required: one that does not read is dropped alone. One
    // kept before format 32 has that format's settings filled in
    // ([`read_machine`]).
    let machine = table.remove("machine").and_then(|value| {
        read_machine(value)
            .map_err(|e| {
                notes.push(format!("{}: `[machine]` ignored: {e}", path.display()));
            })
            .ok()
    });
    let (prefs, unread) = match table.try_into::<GuiPrefs>() {
        Ok(prefs) => (GuiPrefs { machine, ..prefs }, None),
        Err(e) => {
            let why = describe_error(text, path, &e);
            notes.push(why.clone());
            (GuiPrefs::default(), Some(why))
        }
    };
    Loaded {
        prefs,
        notes,
        unread,
    }
}

/// A TOML error as `path:line:column: message`, as `config.toml`'s are
/// reported (#76).
fn describe_error(text: &str, path: &Path, e: &toml::de::Error) -> String {
    match e.span() {
        Some(span) => {
            let (line, column) = line_column(text, span.start);
            format!("{}:{line}:{column}: {}", path.display(), e.message())
        }
        None => format!("{}: {}", path.display(), e.message()),
    }
}

/// The keys of `table` this build does not know, as dotted paths
/// (`panels.left_width_px`), in file order. The free maps (`sections`,
/// `export_dirs`, `sizes`) take any key.
fn unknown_keys(table: &toml::Table) -> Vec<String> {
    const TOP: &[&str] = &[
        "theme",
        "window",
        "panels",
        "sections",
        "visibility",
        "color",
        "colour",
        "recent",
        "export_dirs",
        "tab",
        "library_units",
        "sizes",
        "snap",
        "drawing",
        "text",
        "shape",
        "simulation",
        "machine",
    ];
    const WINDOW: &[&str] = &["x", "y", "width", "height", "maximized"];
    const PANELS: &[&str] = &[
        "left_width",
        "left_open",
        "right_width",
        "right_open",
        "warnings_open",
    ];
    const VISIBILITY: &[&str] = &[
        "cuts",
        "rapids",
        "plunges",
        "arrows",
        "start_points",
        "tab_marks",
        "grid",
        "extents",
        "only_selected",
    ];
    const TAB: &[&str] = &["width_mm", "height_mm", "shape"];
    const SNAP: &[&str] = &["enabled", "kinds", "radius_px", "axis"];
    const DRAWING: &[&str] = &[
        "tool",
        "grid_spacing_mm",
        "corners",
        "corner_mm",
        "polygon_sides",
        "polygon_measured",
        "gear_teeth",
        "gear_flanks",
        "gear_pressure_angle_deg",
        "gear_root",
        "gear_crest",
        "gear_whole_depth_mm",
        "gear_root_fillet_mm",
        "gear_crest_radius_mm",
        "gear_bore_mm",
    ];
    const TEXT: &[&str] = &[
        "family",
        "style",
        "height_mm",
        "letter_spacing",
        "line_spacing",
        "align",
    ];
    const SHAPE: &[&str] = &["keep_tool_shapes", "linked_copies"];
    const SIMULATION: &[&str] = &[
        "quality",
        "color",
        "colour",
        "tool",
        "toolpath",
        "rapids",
        "bed",
        "origin",
        "model",
        "uncut",
        "uncut_mm",
        "gouges_mm",
        "speed",
        "stock_opacity_percent",
    ];
    let mut unknown = Vec::new();
    for (key, value) in table {
        if !TOP.contains(&key.as_str()) {
            unknown.push(key.clone());
            continue;
        }
        let known = match key.as_str() {
            "window" => WINDOW,
            "panels" => PANELS,
            "visibility" => VISIBILITY,
            "tab" => TAB,
            "snap" => SNAP,
            "drawing" => DRAWING,
            "text" => TEXT,
            "shape" => SHAPE,
            "simulation" => SIMULATION,
            _ => continue,
        };
        if let toml::Value::Table(inner) = value {
            for inner_key in inner.keys() {
                if !known.contains(&inner_key.as_str()) {
                    unknown.push(format!("{key}.{inner_key}"));
                }
            }
        }
    }
    unknown
}

/// The 1-based line and column of the last segment of dotted key `key` in
/// `text`, where a line starts with it; `None` when it is written some
/// other way (inline, or quoted).
fn key_position(text: &str, key: &str) -> Option<(usize, usize)> {
    let last = key.rsplit('.').next()?;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed
            .strip_prefix(last)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
        {
            return Some(line_column(text, offset + (line.len() - trimmed.len())));
        }
        offset += line.len();
    }
    None
}

/// Writes `prefs` as `gui.toml` of `paths`, creating the config directory
/// if needed, through a staged write so a crash leaves the old file.
///
/// # Errors
///
/// [`ShellError::Create`] when the directory cannot be made, and the
/// staged write's errors.
pub fn save(paths: &Paths, prefs: &GuiPrefs) -> Result<(), ShellError> {
    let text = to_toml(prefs);
    std::fs::create_dir_all(&paths.dir).map_err(|source| ShellError::Create {
        path: paths.dir.clone(),
        source,
    })?;
    StagedFile::write(&paths.gui_prefs_file, text.as_bytes())?.commit()
}

/// `prefs` as the file's text.
#[must_use]
pub fn to_toml(prefs: &GuiPrefs) -> String {
    // A record of plain values and maps of plain values cannot fail to
    // serialize; an empty string would mean it somehow did, and `parse`
    // reads that back as the defaults.
    toml::to_string_pretty(prefs).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh, empty directory for test `name`.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dc-gui-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Design "Preferences": a missing `gui.toml` is the defaults, with
    /// nothing to report.
    #[test]
    fn missing_file_is_defaults() {
        let dir = scratch("missing");
        let paths = Paths::in_dir(dir.join("nowhere"));
        let loaded = load(&paths);
        assert_eq!(loaded.prefs, GuiPrefs::default());
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs.theme, Theme::Dark);
        assert!(loaded.prefs.visibility.cuts && !loaded.prefs.visibility.arrows);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every field survives a save and a load, through the file.
    #[test]
    fn round_trip() {
        let dir = scratch("round-trip");
        let paths = Paths::in_dir(dir.join("config"));
        let prefs = GuiPrefs {
            theme: Theme::Dark,
            window: Some(WindowGeometry {
                x: 10.0,
                y: 20.0,
                width: 1440.0,
                height: 900.0,
                maximized: true,
            }),
            panels: Panels {
                left_width: 300.0,
                left_open: false,
                right_width: 360.0,
                right_open: true,
                warnings_open: true,
            },
            sections: [("project.stock".to_owned(), false)].into_iter().collect(),
            visibility: Visibility {
                arrows: true,
                grid: false,
                ..Visibility::default()
            },
            colour: ColourMode::ByDepth,
            recent: vec![PathBuf::from("/jobs/coaster.dcv")],
            export_dirs: [("/jobs/coaster.dcv".to_owned(), PathBuf::from("/jobs/out"))]
                .into_iter()
                .collect(),
            tab: TabSize {
                width_mm: 10.0,
                height_mm: 2.5,
                shape: TabShape::Smooth,
            },
            library_units: Some(LibraryUnits::In),
            sizes: [("library.width".to_owned(), 1240.0)].into_iter().collect(),
            snap: Snap {
                enabled: false,
                kinds: vec!["endpoint".to_owned(), "perpendicular".to_owned()],
                radius_px: 20.0,
                axis: false,
            },
            drawing: Drawing {
                tool: "slot".to_owned(),
                grid_spacing_mm: Some(6.35),
                corners: "rounded".to_owned(),
                corner_mm: Some(3.0),
                polygon_sides: 8,
                polygon_measured: "flats".to_owned(),
                gear_teeth: 30,
                gear_flanks: "straight".to_owned(),
                gear_pressure_angle_deg: 25.0,
                gear_root: "sharp".to_owned(),
                gear_crest: "rounded".to_owned(),
                gear_whole_depth_mm: Some(2.8),
                gear_root_fillet_mm: None,
                gear_crest_radius_mm: Some(0.1),
                gear_bore_mm: Some(6.0),
            },
            text: Text {
                family: "Source Serif 4".to_owned(),
                style: "Bold".to_owned(),
                height_mm: Some(12.5),
                letter_spacing: 0.1,
                line_spacing: 1.2,
                align: "center".to_owned(),
            },
            shape: ShapeMenu {
                keep_tool_shapes: true,
                linked_copies: false,
            },
            simulation: Simulation {
                quality: "fine".to_owned(),
                colour: "depth".to_owned(),
                tool: false,
                toolpath: true,
                rapids: true,
                bed: false,
                origin: false,
                model: true,
                uncut: true,
                uncut_mm: 0.5,
                gouges_mm: 0.25,
                speed: Some(100),
                stock_opacity_percent: 40,
            },
            machine: Some({
                let mut post = dc_project::PostProcessorRef::latest("grbl").unwrap();
                post.spindle_control = dc_project::SpindleControl::Manual;
                post.file_extension = "gcode".to_owned();
                post
            }),
        };
        save(&paths, &prefs).unwrap();
        let loaded = load(&paths);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs, prefs);
        // And the text itself reads back to the same record.
        assert_eq!(parse(&to_toml(&prefs), &paths.gui_prefs_file).prefs, prefs);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Capability 51a: a `[machine]` that does not read (a key missing, a
    /// value of the wrong kind) is dropped with a note naming it, and the
    /// rest of the file still applies; a file without one has no machine.
    #[test]
    fn a_machine_that_does_not_read_is_dropped_alone() {
        let path = Path::new("/somewhere/gui.toml");
        let loaded = parse(
            "theme = \"light\"\n\n[machine]\nid = \"grbl\"\nspindle_control = \"sideways\"\n",
            path,
        );
        assert_eq!(loaded.prefs.theme, Theme::Light);
        assert_eq!(loaded.prefs.machine, None);
        assert!(loaded.unread.is_none(), "{:?}", loaded.unread);
        assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
        assert!(
            loaded.notes[0].starts_with("/somewhere/gui.toml: `[machine]` ignored"),
            "{:?}",
            loaded.notes
        );
        let loaded = parse("theme = \"light\"\n", path);
        assert_eq!(loaded.prefs.machine, None);
        assert!(!to_toml(&loaded.prefs).contains("machine"));
    }

    /// A `[machine]` kept before the post-processor reference had format
    /// 32's settings reads with `first_tool` `"set_current"`, the start
    /// its programs had then, `tool_numbers` `"in_cut_order"`, what a new
    /// project gets, and no tool-number limit, with no note; written
    /// back, it holds the first two (TOML has no `null`, so an unset
    /// limit is no key). Every setting a machine may hold round-trips: a
    /// tool change for the first tool, each tool's own number, a limit.
    #[test]
    fn a_machine_kept_before_format_32_reads_with_its_defaults() {
        let path = Path::new("/somewhere/gui.toml");
        let mut post = dc_project::PostProcessorRef::latest("grblhal").unwrap();
        post.tool_change_mode = dc_project::ToolChangeMode::M6;
        let prefs = GuiPrefs {
            machine: Some(post.clone()),
            ..GuiPrefs::default()
        };
        let text = to_toml(&prefs);
        assert!(text.contains("first_tool = \"set_current\""), "{text}");
        assert!(text.contains("tool_numbers = \"in_cut_order\""), "{text}");
        assert!(!text.contains("max_tool_number"), "{text}");
        assert_eq!(parse(&text, path).prefs.machine.as_ref(), Some(&post));
        let old = text
            .replace("first_tool = \"set_current\"\n", "")
            .replace("tool_numbers = \"in_cut_order\"\n", "");
        assert!(
            !old.contains("first_tool") && !old.contains("tool_numbers"),
            "{old}"
        );
        let loaded = parse(&old, path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs.machine.as_ref(), Some(&post));
        assert!(to_toml(&loaded.prefs).contains("first_tool = \"set_current\""));

        post.first_tool = dc_project::FirstToolMode::ToolChange;
        post.tool_numbers = dc_project::ToolNumbering::AsNumbered;
        post.max_tool_number = Some(8);
        let prefs = GuiPrefs {
            machine: Some(post.clone()),
            ..GuiPrefs::default()
        };
        let text = to_toml(&prefs);
        assert!(text.contains("first_tool = \"tool_change\""), "{text}");
        assert!(text.contains("tool_numbers = \"as_numbered\""), "{text}");
        assert!(text.contains("max_tool_number = 8"), "{text}");
        let loaded = parse(&text, path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs.machine, Some(post));
    }

    /// Phase 6, capability 127a: a file from before Linked Copies has no
    /// `linked_copies` and reads as on; Keep Tool Shapes stays off. Off is
    /// written and read back.
    #[test]
    fn linked_copies_default_on_when_missing() {
        let path = Path::new("/somewhere/gui.toml");
        let loaded = parse("[shape]\nkeep_tool_shapes = true\n", path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert!(loaded.prefs.shape.linked_copies);
        assert!(loaded.prefs.shape.keep_tool_shapes);
        assert!(parse("", path).prefs.shape.linked_copies);
        let off = GuiPrefs {
            shape: ShapeMenu {
                keep_tool_shapes: false,
                linked_copies: false,
            },
            ..GuiPrefs::default()
        };
        let text = to_toml(&off);
        assert!(text.contains("linked_copies = false"), "{text}");
        assert!(!parse(&text, path).prefs.shape.linked_copies);
    }

    /// Phase 6 (capability 124): a file from before the Simulate step has
    /// no `[simulation]` and reads as its defaults: Standard, the
    /// material's colour, the toolpath and rapids off, uncut material
    /// off with its threshold at 0.3 mm, no speed chosen, and a solid
    /// stock (capability 117a: a `[simulation]` written before Stock
    /// opacity has no `stock_opacity_percent`, and reads 100). An
    /// unknown key inside the table is noted like any other.
    #[test]
    fn simulation_defaults_when_missing() {
        let path = Path::new("/somewhere/gui.toml");
        let loaded = parse("theme = \"light\"\n", path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        let simulation = &loaded.prefs.simulation;
        assert_eq!(simulation.quality, "standard");
        assert_eq!(simulation.colour, "material");
        assert!(simulation.tool && simulation.bed && simulation.origin);
        assert!(!simulation.toolpath && !simulation.rapids && !simulation.uncut);
        assert!(!simulation.model, "the Model layer is off until chosen");
        assert!((simulation.uncut_mm - 0.3).abs() < 1e-9);
        assert!((simulation.gouges_mm - 0.1).abs() < 1e-9);
        assert_eq!(simulation.speed, None);
        assert_eq!(simulation.stock_opacity_percent, 100);
        let text = to_toml(&GuiPrefs::default());
        assert!(text.contains("[simulation]"), "{text}");
        assert!(!text.contains("speed"), "{text}");
        assert!(text.contains("stock_opacity_percent = 100"), "{text}");
        let loaded = parse(
            "[simulation]\nquality = \"draft\"\nspeed = 25\ngrain = true\n",
            path,
        );
        assert_eq!(loaded.prefs.simulation.quality, "draft");
        assert_eq!(loaded.prefs.simulation.speed, Some(25));
        assert_eq!(loaded.prefs.simulation.stock_opacity_percent, 100);
        assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
        assert!(
            loaded.notes[0].contains("unknown key `simulation.grain`"),
            "{:?}",
            loaded.notes
        );
        let loaded = parse("[simulation]\nstock_opacity_percent = 35\n", path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs.simulation.stock_opacity_percent, 35);
    }

    /// Phase 5: a file from before the drawing tools has no `[snap]` and
    /// no `[drawing]`, and reads as the defaults for both: every kind but
    /// perpendicular at 14 px, the Rectangle tool, a grid that follows
    /// the zoom. An unpinned grid is written as no key at all, and an
    /// unknown key inside either table is noted like any other.
    #[test]
    fn snap_and_drawing_default_when_missing() {
        let path = Path::new("/somewhere/gui.toml");
        let loaded = parse("theme = \"light\"\n", path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert!(loaded.prefs.snap.enabled);
        assert_eq!(loaded.prefs.snap.kinds.len(), 6);
        assert!(
            !loaded
                .prefs
                .snap
                .kinds
                .contains(&"perpendicular".to_owned())
        );
        assert!((loaded.prefs.snap.radius_px - 14.0).abs() < 1e-9);
        assert_eq!(loaded.prefs.drawing.tool, "rectangle");
        assert_eq!(loaded.prefs.drawing.grid_spacing_mm, None);
        let text = to_toml(&GuiPrefs::default());
        assert!(text.contains("[snap]"), "{text}");
        assert!(!text.contains("grid_spacing_mm"), "{text}");
        let loaded = parse(
            "[snap]\nenabled = false\nradius = 3\n\n[drawing]\ntool = \"gear\"\nsides = 6\n",
            path,
        );
        assert!(!loaded.prefs.snap.enabled);
        assert_eq!(loaded.prefs.drawing.tool, "gear");
        assert_eq!(loaded.notes.len(), 2, "{:?}", loaded.notes);
        for key in ["unknown key `snap.radius`", "unknown key `drawing.sides`"] {
            assert!(
                loaded.notes.iter().any(|note| note.contains(key)),
                "{key}: {:?}",
                loaded.notes
            );
        }
    }

    /// Design "Preferences": a key this build does not know (another
    /// DreamCarve's) is a note naming it and its line, not an error; the
    /// rest of the file still applies. So is a file that does not parse.
    #[test]
    fn unknown_field_is_a_note_not_an_error() {
        let path = Path::new("/somewhere/gui.toml");
        let loaded = parse(
            "theme = \"light\"\nfuture_key = 1\n\n[panels]\nleft_width = 250.0\nleft_width_px = 3\n",
            path,
        );
        assert_eq!(loaded.prefs.theme, Theme::Light);
        assert!((loaded.prefs.panels.left_width - 250.0).abs() < 1e-9);
        assert_eq!(loaded.notes.len(), 2, "{:?}", loaded.notes);
        assert_eq!(loaded.unread, None, "the file was read: its values apply");
        assert!(
            loaded.notes[0].starts_with("/somewhere/gui.toml:2:1: unknown key `future_key`"),
            "{}",
            loaded.notes[0]
        );
        assert!(
            loaded.notes[1]
                .starts_with("/somewhere/gui.toml:6:1: unknown key `panels.left_width_px`"),
            "{}",
            loaded.notes[1]
        );
        // A syntax error: the defaults, and a note at the line.
        let loaded = parse("theme = light\n", path);
        assert_eq!(loaded.prefs, GuiPrefs::default());
        assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
        assert!(
            loaded.notes[0].starts_with("/somewhere/gui.toml:1:"),
            "{}",
            loaded.notes[0]
        );
        assert_eq!(
            loaded.unread.as_ref(),
            loaded.notes.first(),
            "it did not parse: the caller is told, with the file and the line"
        );
        // A value of the wrong kind: the defaults, with the reason.
        let loaded = parse("theme = \"sepia\"\n", path);
        assert_eq!(loaded.prefs, GuiPrefs::default());
        assert_eq!(loaded.notes.len(), 1, "{:?}", loaded.notes);
        assert!(loaded.notes[0].contains("sepia"), "{}", loaded.notes[0]);
        assert_eq!(loaded.unread.as_ref(), loaded.notes.first());
    }

    /// Slice D9: `load` tells a file that is there and could not be used
    /// (`unread`, so the app keeps its hands off it) from one that is
    /// missing, which is the defaults with nothing to say, and from one
    /// that was read.
    #[test]
    fn a_file_that_could_not_be_used_is_reported_as_unread() {
        let dir = scratch("unread");
        let paths = Paths::in_dir(dir.join("config"));
        assert_eq!(load(&paths).unread, None, "missing");
        std::fs::create_dir_all(&paths.dir).unwrap();
        std::fs::write(&paths.gui_prefs_file, "theme = \"light\"\n").unwrap();
        let read = load(&paths);
        assert_eq!((read.unread, read.prefs.theme), (None, Theme::Light));
        std::fs::write(&paths.gui_prefs_file, "theme = \"light\"\n[panels\n").unwrap();
        let damaged = load(&paths);
        assert_eq!(damaged.prefs, GuiPrefs::default());
        let why = damaged.unread.expect("a damaged file is unread");
        assert!(
            why.starts_with(&format!("{}:2:", paths.gui_prefs_file.display())),
            "it names the file and the line: {why}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// US spelling (2026-12-12): a file an earlier build wrote, with
    /// `colour` at the top and in `[simulation]`, `centre` as the text's
    /// alignment and as a snap kind, reads with no note, and is written
    /// back with `color` and `center`.
    #[test]
    fn a_file_with_the_british_spelling_reads_and_is_written_in_us_spelling() {
        let path = Path::new("/somewhere/gui.toml");
        let old = "colour = \"by_depth\"\n\n[snap]\nkinds = [\"centre\", \"grid\"]\n\n\
                   [text]\nalign = \"centre\"\n\n[simulation]\ncolour = \"depth\"\n";
        let loaded = parse(old, path);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert_eq!(loaded.prefs.colour, ColourMode::ByDepth);
        assert_eq!(loaded.prefs.simulation.colour, "depth");
        let text = to_toml(&loaded.prefs);
        assert!(text.contains("color = \"by_depth\""), "{text}");
        assert!(text.contains("color = \"depth\""), "{text}");
        assert!(!text.contains("colour"), "{text}");
        let new = parse(&text, path);
        assert!(new.notes.is_empty(), "{:?}", new.notes);
        assert_eq!(new.prefs, loaded.prefs);
        // The defaults name the US spelling.
        let defaults = to_toml(&GuiPrefs::default());
        assert!(defaults.contains("\"center\""), "{defaults}");
        assert!(
            !defaults.contains("centre") && !defaults.contains("colour"),
            "{defaults}"
        );
    }
}
