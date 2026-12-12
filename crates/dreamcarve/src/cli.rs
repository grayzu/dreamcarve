// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! Argument parsing, exit codes, and the file and clock I/O the commands
//! share (`docs/specs/phase-1/design.md`, "CLI (dreamcarve)"). The staged
//! write and the config directory are `dreamcarve-shell`'s, shared with
//! the app (phase 4, slice 1).
//!
//! Exit codes: 0 success, 1 a validation, import, export, or file error,
//! 2 a usage error (clap's own code for bad arguments, and an unknown
//! post-processor id).

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use dc_gcode::ProgramSplit;
use dc_project::{PostProcessorError, PostProcessorRef, SettingReset};
use dreamcarve_shell::{ShellError, StagedFile};

use crate::output::{self, errln, outln};
use crate::{check, config, export, image, init, model, prep, sides, simulate, tabs, tools};

/// DreamCarve: open source CAD/CAM for CNC hobbyists.
#[derive(Debug, Parser)]
#[command(version = env!("DREAMCARVE_VERSION"), about, arg_required_else_help = true)]
pub struct Cli {
    /// What to do.
    #[command(subcommand)]
    pub command: Command,
}

/// The subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a project (.dcv) from an SVG or DXF drawing, from a PNG or
    /// JPEG picture to Photo V-Carve, or from a model to carve: an STL,
    /// OBJ or 3MF mesh, or a picture of heights.
    Init(InitArgs),
    /// Add a model (an STL, OBJ or 3MF mesh, or a PNG, JPEG or TIFF
    /// picture of heights) to a project, list a project's models,
    /// update them from files that have changed, and
    /// change one.
    Model(ModelArgs),
    /// Add a PNG or JPEG picture to a project, and list a project's
    /// pictures.
    Image(ImageArgs),
    /// Prepare an SVG or DXF for inlay: turn strokes into areas, resolve
    /// fills, drop specks, and write a clean SVG of filled shapes.
    ImagePrep(ImagePrepArgs),
    /// Write G-code for a project.
    Export(ExportArgs),
    /// Report the problems export would find, without writing G-code.
    Check(CheckArgs),
    /// Cut the project's toolpaths into its stock and report what is
    /// left: the deepest cut, where it goes through, what the round bits
    /// could not reach. Writes nothing but the picture --out asks for.
    Simulate(SimulateArgs),
    /// List the available post-processors.
    Posts,
    /// Show the user configuration.
    Config(ConfigArgs),
    /// Manage the tool library and copy its tools into projects.
    Tools(ToolsArgs),
    /// Place, list and remove a project's holding tabs: a Profile's, and
    /// in a two-sided project a model's.
    Tabs(TabsArgs),
    /// Cut a project from one side or two, move an operation to a side,
    /// and add alignment holes.
    Sides(SidesArgs),
}

/// Arguments of `sides`.
#[derive(Debug, clap::Args)]
pub struct SidesArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: SidesCommand,
}

/// The `sides` subcommands (phase 7 two-sided functional spec,
/// capabilities 155, 159 and 160). Each makes the change the window's
/// command makes, by the same function, and saves the project.
#[derive(Debug, Subcommand)]
pub enum SidesCommand {
    /// Cut the stock from one side or from two, and say how it is turned
    /// over between them, and save the project. Back to one side is
    /// refused while anything of the project needs two.
    Set {
        /// The project.
        dcv: PathBuf,
        /// `one` or `two`.
        #[arg(value_enum)]
        sides: SidesCountArg,
        /// With two sides: how the stock is turned over [default: as it
        /// is, or left-to-right].
        #[arg(long, value_enum)]
        flip: Option<FlipArg>,
    },
    /// Move an operation to the top or the bottom side of a two-sided
    /// project, its settings kept, and save the project. A Profile takes
    /// the tabs only it cuts round with it.
    Move {
        /// The project.
        dcv: PathBuf,
        /// The operation's id.
        op: String,
        /// The side it is cut from after.
        #[arg(value_enum)]
        side: SideArg,
    },
    /// Make an operation's twin on the other side of a two-sided project,
    /// at the end of that side's list, every shared setting its own, and
    /// save the project (twins-and-through capability 190). A Through
    /// Profile or Pocket and its twin are both made To the middle.
    Copy {
        /// The project.
        dcv: PathBuf,
        /// The operation's id.
        op: String,
        /// Make a plain copy on the other side, not a twin.
        #[arg(long)]
        unlinked: bool,
    },
    /// Make two operations of one kind on opposite sides twins: `other`
    /// takes `op`'s shared settings and keeps its own (capability 192).
    Link {
        /// The project.
        dcv: PathBuf,
        /// The operation whose settings are taken.
        op: String,
        /// The operation on the other side that takes them.
        other: String,
    },
    /// End an operation's twin link; both keep their settings.
    Unlink {
        /// The project.
        dcv: PathBuf,
        /// The operation's id.
        op: String,
    },
    /// Add pairs of alignment holes, each hole and its mirror image across
    /// the flip line, clear of every model and shape, and one Drill on the
    /// top side through the stock for them, and save the project.
    Holes {
        /// The project.
        dcv: PathBuf,
        /// The holes' diameter, mm: your dowels' or screws' [default: the
        /// Drill's tool's diameter, or 6.35].
        #[arg(long, value_name = "MM", allow_negative_numbers = true)]
        diameter: Option<f64>,
        /// The Drill's tool, a project tool id [default: the project's
        /// first end mill or drill].
        #[arg(long, value_name = "ID")]
        tool: Option<String>,
        /// How far the Drill goes below the stock bottom, mm [default: 0].
        #[arg(long, value_name = "MM", allow_negative_numbers = true)]
        allowance: Option<f64>,
    },
}

/// `sides set` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SidesCountArg {
    /// Cut from the top only.
    One,
    /// Cut from the top, then from the bottom with the stock turned over.
    Two,
}

/// `--flip` values: how the stock is turned over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FlipArg {
    /// About its center line that runs front to back.
    LeftToRight,
    /// About its center line that runs left to right.
    FrontToBack,
}

impl From<FlipArg> for dc_project::Flip {
    fn from(flip: FlipArg) -> Self {
        match flip {
            FlipArg::LeftToRight => Self::LeftToRight,
            FlipArg::FrontToBack => Self::FrontToBack,
        }
    }
}

/// Arguments of `tabs`.
#[derive(Debug, clap::Args)]
pub struct TabsArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: TabsCommand,
}

/// The `tabs` subcommands. Each one that changes the project first places
/// the tab request of every enabled Profile, as `tabs place` would, and
/// saves the project through `dc_project::save`.
#[derive(Debug, Subcommand)]
pub enum TabsCommand {
    /// Place tabs on the outlines a Profile operation cuts, and save the
    /// project. With neither --count nor --at, places the operation's own
    /// tab request. Adds to the tabs already there unless --replace. In a
    /// two-sided project the tabs are the shapes', each --thickness thick
    /// about the middle of the stock, which both sides leave.
    Place(TabsPlaceArgs),
    /// Add a tab to a model or a drawn shape in a two-sided project, a
    /// bridge of stock both sides leave about the middle (a model's edge
    /// line), and save the project.
    Add(TabsAddArgs),
    /// List the project's tabs, and the operations that cut round each,
    /// then a two-sided project's model tabs.
    List {
        /// The project.
        dcv: PathBuf,
    },
    /// Remove tabs and save the project: every tab (a model's too), those
    /// one Profile operation cuts round, or those named with --tab (a
    /// Profile's or a model's).
    Clear {
        /// The project.
        dcv: PathBuf,
        /// Remove only the tabs this Profile operation cuts round.
        op: Option<String>,
        /// Remove this tab; repeat for several.
        #[arg(long = "tab", value_name = "ID", conflicts_with = "op")]
        tabs: Vec<String>,
    },
}

/// Arguments of `tabs place`.
#[derive(Debug, clap::Args)]
pub struct TabsPlaceArgs {
    /// The project.
    pub dcv: PathBuf,
    /// The Profile operation whose outlines get the tabs.
    pub op: String,
    /// Space this many tabs evenly along each tool path, as phase 2 laid
    /// `count` tabs: fewer on an outline too short for them.
    #[arg(long, conflicts_with = "at", value_parser = clap::value_parser!(u8).range(1..))]
    pub count: Option<u8>,
    /// Put a tab at each of these distances along every outline, in mm
    /// from its first vertex as drawn: `--at 10,55.5`.
    #[arg(long, value_delimiter = ',', value_name = "MM,...")]
    pub at: Option<Vec<f64>>,
    /// Tab width along the outline, mm [default: 8].
    #[arg(long, value_name = "MM")]
    pub width: Option<f64>,
    /// Tab top above the stock bottom, mm [default: 3]. One side only.
    #[arg(long, value_name = "MM")]
    pub height: Option<f64>,
    /// In a two-sided project, the tab's thickness about the middle of
    /// the stock, mm [default: 3, or a third of thinner stock].
    #[arg(long, value_name = "MM")]
    pub thickness: Option<f64>,
    /// Tab cross-section [default: rect].
    #[arg(long, value_enum)]
    pub shape: Option<TabShapeArg>,
    /// Put tabs on holes too, to hold their slugs.
    #[arg(long)]
    pub on_holes: bool,
    /// With --count, leave tabs where the spacing puts them, on corners
    /// too. Without it each tab on a corner slides off it, as a request
    /// with `avoid_corners` does.
    #[arg(long, requires = "count")]
    pub allow_corners: bool,
    /// Remove the tabs the operation cuts round (those `tabs clear <dcv>
    /// <op>` removes) and place the new ones instead, in one save.
    #[arg(long)]
    pub replace: bool,
}

/// Arguments of `tabs add`.
#[derive(Debug, clap::Args)]
pub struct TabsAddArgs {
    /// The project.
    pub dcv: PathBuf,
    /// The model or drawn shape on the stock: its id (`i1`) or its name.
    pub shape: String,
    /// Where on the outline, as the project file stores it: a point in
    /// the shape's own coordinates, mm; the tab stands at the point of
    /// the outline nearest it: `--at 10,0`.
    #[arg(long, value_name = "X,Y", value_parser = parse_at, allow_hyphen_values = true)]
    pub at: (f64, f64),
    /// Which of the shape's outlines, from 0 [default: 0].
    #[arg(long, value_name = "N")]
    pub profile: Option<usize>,
    /// Width along the outline, mm [default: 10 on a model, 8 on a drawn
    /// shape].
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub width: Option<f64>,
    /// Thickness, half above the middle (a model's edge line) and half
    /// below, mm [default: 6 on a model; 3, or a third of thinner stock,
    /// on a drawn shape].
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub thickness: Option<f64>,
    /// A drawn shape's tab cross-section [default: rect].
    #[arg(long = "shape", value_enum)]
    pub tab_shape: Option<TabShapeArg>,
}

/// `--shape` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TabShapeArg {
    /// Square-shouldered.
    Rect,
    /// A triangular bridge.
    Smooth,
}

impl From<TabShapeArg> for dc_project::TabShape {
    fn from(shape: TabShapeArg) -> Self {
        match shape {
            TabShapeArg::Rect => Self::Rect,
            TabShapeArg::Smooth => Self::Smooth,
        }
    }
}

/// Arguments of `image`.
#[derive(Debug, clap::Args)]
pub struct ImageArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: ImageCommand,
}

/// The `image` subcommands (format 27, #645).
#[derive(Debug, Subcommand)]
pub enum ImageCommand {
    /// Add a picture to a project as a bitmap a Photo V-Carve can carve,
    /// converted to grayscale, and save the project.
    Add(ImageAddArgs),
    /// List the project's pictures and the Photo V-Carves that carve each.
    List {
        /// The project.
        dcv: PathBuf,
    },
}

/// Arguments of `image add`: exactly one of `--width` and `--height`.
#[derive(Debug, clap::Args)]
#[command(group(clap::ArgGroup::new("size").required(true).args(["width", "height"])))]
pub struct ImageAddArgs {
    /// The project to add the picture to.
    pub dcv: PathBuf,
    /// The picture: a PNG (.png) or JPEG (.jpg, .jpeg), by extension.
    pub picture: PathBuf,
    /// The picture's width on the stock, mm; its height follows the
    /// picture's proportions.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub width: Option<f64>,
    /// The picture's height on the stock, mm; its width follows the
    /// picture's proportions.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub height: Option<f64>,
    /// Where the picture's bottom-left corner goes, in mm from the stock's
    /// bottom-left corner: `--at 20,30` [default: 0,0].
    #[arg(long, value_name = "X,Y", value_parser = parse_at, allow_hyphen_values = true)]
    pub at: Option<(f64, f64)>,
    /// The picture's name in the project [default: the file's name
    /// without its extension].
    #[arg(long)]
    pub name: Option<String>,
}

/// `--at x,y`: two numbers, mm.
fn parse_at(text: &str) -> Result<(f64, f64), String> {
    let usage = || format!("`{text}` is not a position: give `x,y` in mm, such as `20,30`");
    let (x, y) = text.split_once(',').ok_or_else(usage)?;
    let number = |v: &str| v.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    Ok((number(x).ok_or_else(usage)?, number(y).ok_or_else(usage)?))
}

/// Arguments of `model`.
#[derive(Debug, clap::Args)]
pub struct ModelArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: ModelCommand,
}
/// The `model` subcommands (format 33; phase 7 functional spec,
/// capability 153).
#[derive(Debug, Subcommand)]
pub enum ModelCommand {
    /// Add a model to a project, the file's origin at the stock's
    /// bottom-left corner and its top at the stock top, and save the
    /// project. The project keeps its own copy of the model and records
    /// where the file is.
    Add(ModelAddArgs),
    /// List the project's models: name, kind, size, source file, and
    /// whether that file is the `same` as the model was made from,
    /// `changed`, `not found` or `unreadable`.
    List {
        /// The project.
        dcv: PathBuf,
    },
    /// Change a model's size, its depth below the stock top, how it
    /// stands, or what a heightmap's brightness means, and save the
    /// project.
    Set(ModelSetArgs),
    /// Read again every model file that has changed and replace the
    /// models made from it, keeping each model's placement, size
    /// scale, turn and the operations that cut it, and save the
    /// project. A file that has not changed is left alone, and so is a
    /// model whose file is not found.
    Update(ModelUpdateArgs),
    /// Point a model at another file, or at none, and save the project.
    /// The model itself is not changed: `model update` takes the file.
    Relink(ModelRelinkArgs),
}
/// Arguments of `model update`.
#[derive(Debug, clap::Args)]
pub struct ModelUpdateArgs {
    /// The project.
    pub dcv: PathBuf,
    /// Update from this model's file only: its id (`m1`) or its name.
    /// Every model made from that file is updated with it [default:
    /// every model's file].
    pub model: Option<String>,
    /// Add each body a file has gained as a new model, standing as the
    /// file's other models do. Without it a new body is only reported.
    #[arg(long)]
    pub add_new: bool,
    /// Update the named model from this file instead of the one the
    /// project records, which stays recorded. For a model whose
    /// recorded file is on a network path, which is never read unasked.
    #[arg(long, value_name = "FILE", requires = "model")]
    pub from: Option<PathBuf>,
}
/// Arguments of `model relink`.
#[derive(Debug, clap::Args)]
pub struct ModelRelinkArgs {
    /// The project.
    pub dcv: PathBuf,
    /// The model: its id (`m1`) or its name, if no other model has that
    /// name.
    pub model: String,
    /// The file the model is made from, from now on.
    #[arg(conflicts_with = "none")]
    pub file: Option<PathBuf>,
    /// Forget the model's file: the model stays, and is never reported
    /// as changed.
    #[arg(long)]
    pub none: bool,
}
/// `--follow` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SwitchArg {
    /// On.
    On,
    /// Off.
    Off,
}
/// What a mesh needs to be stood on the stock, and a heightmap to be
/// given heights: shared by `model add` and `init`.
#[derive(Debug, Clone, clap::Args)]
pub struct ModelOptions {
    /// Mesh only: which of the file's axes points out of the stock
    /// [default: z].
    #[arg(long, value_enum)]
    pub up: Option<UpArg>,
    /// Mesh only: turn the model upside down.
    #[arg(long)]
    pub flip: bool,
    /// Heightmap only: how far the model's highest point is below the
    /// stock top, mm; negative is above it [default: 0, the stock top].
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub top: Option<f64>,
    /// Heightmap only, and required: how deep the relief is, from its
    /// highest point to its lowest, mm; above 0.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub depth: Option<f64>,
    /// Heightmap only: white is the lowest point, black the highest
    /// [default: white is the highest].
    #[arg(long)]
    pub invert: bool,
    /// Replaced by --top, --depth and --invert: refused with a message
    /// that says so.
    #[arg(long, hide = true, allow_negative_numbers = true)]
    pub white_at: Option<f64>,
    /// Replaced by --top, --depth and --invert, as --white-at.
    #[arg(long, hide = true, allow_negative_numbers = true)]
    pub black_at: Option<f64>,
    /// Heightmap only: the curve between black and white, 0.1 to 10
    /// [default: 1, linear].
    #[arg(long, allow_negative_numbers = true)]
    pub gamma: Option<f64>,
    /// Heightmap only: smooth the picture by this radius in pixels, 0
    /// to 50 [default: 0].
    #[arg(long, value_name = "PX", allow_negative_numbers = true)]
    pub smoothing: Option<f64>,
}
/// Arguments of `model add`.
#[derive(Debug, clap::Args)]
pub struct ModelAddArgs {
    /// The project to add the model to.
    pub dcv: PathBuf,
    /// The model: a mesh (.stl, .obj, .3mf), a picture of heights
    /// (.png, .jpg, .jpeg, .tif, .tiff), or a layered map as SVG, read as
    /// a contour heightmap. Several SVGs make one model, one region a
    /// file, in natural file-name order (L2 before L10).
    #[arg(required = true, num_args = 1.., value_name = "FILE")]
    pub files: Vec<PathBuf>,
    /// Mesh only: what the file's numbers are: mm, cm, m, inch or ft.
    /// Required for an STL or an OBJ, which do not say; a 3MF states
    /// its own.
    #[arg(long, value_enum)]
    pub units: Option<UnitsArg>,
    /// The model's name in the project [default: the file's name without
    /// its extension].
    #[arg(long)]
    pub name: Option<String>,
    /// Heightmap only, and required: the picture's width on the stock,
    /// mm.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub width: Option<f64>,
    /// Heightmap only: the picture's height on the stock, mm [default:
    /// by the picture's proportions].
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub height: Option<f64>,
    /// How the model stands and what its brightness means.
    #[command(flatten)]
    pub options: ModelOptions,
    /// A contour heightmap's regions.
    #[command(flatten)]
    pub contour: ContourOptions,
}
/// What a contour heightmap (an SVG given to `model add`) is read with
/// (contour heightmap addendum, capability 181). `--top`, `--depth`,
/// `--invert` and `--width` are the picture heightmap's.
#[derive(Debug, Clone, Default, clap::Args)]
pub struct ContourOptions {
    /// SVG only: how filled shapes are told apart into height regions
    /// [default: file for several files; else color when there are
    /// several fill colors, else layer when there are several top-level
    /// groups, else path].
    #[arg(long, value_enum)]
    pub group: Option<GroupArg>,
    /// SVG only: the Band margin, how far the outermost layer reaches
    /// beyond the drawing's outer edge, mm, 0 or more [default: 0].
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub margin: Option<f64>,
    /// SVG only: what stands beyond the model's outline [default:
    /// bottom going up, top going down (--invert)].
    #[arg(long, value_enum)]
    pub rest: Option<RestArg>,
    /// SVG only: custom heights, mm below the stock top, one for each
    /// included region bottom first, then the Rest's: `d1,d2,…`.
    #[arg(long, value_name = "MM,…", allow_hyphen_values = true)]
    pub below_top: Option<String>,
    /// SVG only: regions to leave out, by their place in the stacking
    /// order from 1 (bottom): `n,…`.
    #[arg(long, value_name = "N,…")]
    pub leave_out: Option<String>,
    /// SVG only: turn the stacking order over, for files listed top
    /// first.
    #[arg(long)]
    pub reverse: bool,
}
/// `--group` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GroupArg {
    /// One region a fill color.
    #[value(name = "color", alias = "colour")]
    Colour,
    /// One region a top-level group (an Inkscape layer).
    Layer,
    /// One region a shape.
    Path,
    /// One region a file.
    File,
}
impl From<GroupArg> for dc_project::GroupBy {
    fn from(group: GroupArg) -> Self {
        match group {
            GroupArg::Colour => Self::Colour,
            GroupArg::Layer => Self::Layer,
            GroupArg::Path => Self::Path,
            GroupArg::File => Self::File,
        }
    }
}
/// `--rest` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RestArg {
    /// Cleared to the model's bottom, Top + Depth.
    Bottom,
    /// Left at the Top.
    Top,
}
impl From<RestArg> for dc_project::RestLevel {
    fn from(rest: RestArg) -> Self {
        match rest {
            RestArg::Bottom => Self::Bottom,
            RestArg::Top => Self::Top,
        }
    }
}
/// Arguments of `model set`.
#[derive(Debug, clap::Args)]
pub struct ModelSetArgs {
    /// The project.
    pub dcv: PathBuf,
    /// The model: its id (`m1`) or its name, if no other model has that
    /// name.
    pub model: String,
    /// A new name.
    #[arg(long)]
    pub name: Option<String>,
    /// The model's size along its X, mm. The whole model scales with it
    /// unless --unlock.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub size_x: Option<f64>,
    /// The model's size along its Y, mm, as --size-x.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub size_y: Option<f64>,
    /// The model's height, mm. The whole model scales with it unless
    /// --unlock.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub size_z: Option<f64>,
    /// Set a size without the others following: --size-z changes the
    /// height alone, which makes a relief shallower; --size-x or
    /// --size-y scales the plan and leaves the height.
    #[arg(long)]
    pub unlock: bool,
    /// How far the model's highest point is below the stock top, mm.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub top: Option<f64>,
    /// In a two-sided project: move the model up or down, keeping its
    /// height, so that as much stock is left above it as below it.
    #[arg(long = "center", alias = "centre", conflicts_with = "top")]
    pub centre: bool,
    /// Mesh only: what the stored numbers are: mm, cm, m, inch or ft.
    #[arg(long, value_enum)]
    pub units: Option<UnitsArg>,
    /// Mesh only: which of the file's axes points out of the stock.
    #[arg(long, value_enum)]
    pub up: Option<UpArg>,
    /// Mesh only: whether the model is upside down.
    #[arg(long, value_name = "true|false")]
    pub flip: Option<bool>,
    /// Mesh only: the model's turn about X, degrees.
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    pub turn_x: Option<f64>,
    /// Mesh only: the model's turn about Y, degrees.
    #[arg(long, value_name = "DEG", allow_negative_numbers = true)]
    pub turn_y: Option<f64>,
    /// Heightmap only: the footprint's width, mm; without --height the
    /// height follows the picture's proportions.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub width: Option<f64>,
    /// Heightmap only: the footprint's height, mm; without --width the
    /// width follows the picture's proportions.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub height: Option<f64>,
    /// Heightmap only: how deep the relief is, from its highest point to
    /// its lowest, mm; above 0. The top stays where it is.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub depth: Option<f64>,
    /// Heightmap only: whether white is the lowest point. The model
    /// stays where it is.
    #[arg(long, value_name = "true|false")]
    pub invert: Option<bool>,
    /// Replaced by --top, --depth and --invert: refused with a message
    /// that says so.
    #[arg(long, hide = true, allow_negative_numbers = true)]
    pub white_at: Option<f64>,
    /// Replaced by --top, --depth and --invert, as --white-at.
    #[arg(long, hide = true, allow_negative_numbers = true)]
    pub black_at: Option<f64>,
    /// Heightmap only: the curve between black and white, 0.1 to 10; 1
    /// is linear.
    #[arg(long, allow_negative_numbers = true)]
    pub gamma: Option<f64>,
    /// Heightmap only: smooth the picture by this radius in pixels, 0
    /// to 50.
    #[arg(long, value_name = "PX", allow_negative_numbers = true)]
    pub smoothing: Option<f64>,
    /// Update automatically: whether the app takes a change of the
    /// model's file without asking while the project is open. The CLI
    /// never updates by itself: run `model update`.
    #[arg(long, value_enum)]
    pub follow: Option<SwitchArg>,
    /// Contour heightmap only: how filled shapes are told apart into
    /// height regions. Each region keeps its Include and custom height
    /// where its key is still a region; the levels are spaced evenly
    /// again.
    #[arg(long, value_enum)]
    pub group: Option<GroupArg>,
    /// Contour heightmap only: the Band margin, mm, 0 or more.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub margin: Option<f64>,
    /// Contour heightmap only: what stands beyond the model's outline.
    #[arg(long, value_enum)]
    pub rest: Option<RestArg>,
    /// Contour heightmap only: turn the stacking order over.
    #[arg(long)]
    pub reverse: bool,
    /// Contour heightmap only: forget the custom heights and space the
    /// levels evenly.
    #[arg(long)]
    pub space_evenly: bool,
    /// Contour heightmap only: the region --below-top, --include or
    /// --exclude is for, by its place in the stacking order from 1
    /// (bottom), as `model list` numbers it; `rest` for the Rest.
    #[arg(long, value_name = "N|rest")]
    pub region: Option<String>,
    /// Contour heightmap only, with --region: its custom height, mm
    /// below the stock top. Custom heights come on; a height past the Top
    /// or the bottom moves it, and the others keep their heights.
    #[arg(
        long,
        value_name = "MM",
        allow_negative_numbers = true,
        requires = "region"
    )]
    pub below_top: Option<f64>,
    /// Contour heightmap only, with --region: include the region.
    #[arg(long, requires = "region", conflicts_with = "exclude")]
    pub include: bool,
    /// Contour heightmap only, with --region: leave the region out.
    #[arg(long, requires = "region")]
    pub exclude: bool,
}
/// `--up` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum UpArg {
    /// The file's Z is up, as DreamCarve's is.
    Z,
    /// The file's Y is up.
    Y,
    /// The file's X is up.
    X,
}
impl From<UpArg> for dc_project::UpAxis {
    fn from(up: UpArg) -> Self {
        match up {
            UpArg::Z => Self::Z,
            UpArg::Y => Self::Y,
            UpArg::X => Self::X,
        }
    }
}
impl From<UnitsArg> for dc_project::MeshUnits {
    fn from(units: UnitsArg) -> Self {
        match units {
            UnitsArg::Mm => Self::Mm,
            UnitsArg::Cm => Self::Cm,
            UnitsArg::M => Self::M,
            UnitsArg::Inch => Self::Inch,
            UnitsArg::Ft => Self::Ft,
        }
    }
}
/// Arguments of `tools`.
#[derive(Debug, clap::Args)]
pub struct ToolsArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: ToolsCommand,
}

/// The `tools` subcommands.
#[derive(Debug, Subcommand)]
pub enum ToolsCommand {
    /// List every tool in the library.
    List {
        /// Print the library file's JSON instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// Copy a library tool into a project, under a new project tool id.
    Add {
        /// The project to add the tool to.
        dcv: PathBuf,
        /// The library tool: its id (`lt1`) or its name, if no other tool
        /// has that name.
        tool: String,
    },
    /// Add the tools of a DreamCarve tool library file, or of a Fusion 360
    /// library (`.tools` or `.json`), to the library.
    Import {
        /// The file to read.
        file: PathBuf,
        /// Overwrite a library tool that has the same source as an
        /// imported one, instead of adding the imported one beside it.
        #[arg(long)]
        replace: bool,
    },
    /// Write the library to a file, as DreamCarve tool library JSON.
    Export {
        /// The file to write.
        file: PathBuf,
    },
    /// Remove a tool from the library. Projects keep their copies.
    Remove {
        /// The library tool: its id (`lt1`) or its unique name.
        tool: String,
    },
}

/// Arguments of `config`.
#[derive(Debug, clap::Args)]
pub struct ConfigArgs {
    /// What to do.
    #[command(subcommand)]
    pub command: ConfigCommand,
}

/// The `config` subcommands.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print where the config file and the tool library live, and whether
    /// each exists.
    Path,
}

/// Arguments of `init`.
#[derive(Debug, clap::Args)]
pub struct InitArgs {
    /// The drawing to import: an SVG (.svg) or a DXF (.dxf); or a picture
    /// to Photo V-Carve: a PNG (.png) or JPEG (.jpg, .jpeg); or a model to
    /// carve: a mesh (.stl, .obj, .3mf), a TIFF of heights (.tif, .tiff),
    /// or a PNG or JPEG given --depth. By extension.
    pub drawing: PathBuf,
    /// Where to write the project [default: the drawing's name with .dcv].
    #[arg(short, long, value_name = "DCV")]
    pub output: Option<PathBuf>,
    /// Post-processor to use, at its latest version (see `dreamcarve posts`).
    #[arg(long, value_name = "ID", default_value = "grblhal")]
    pub post: String,
    /// Display units of the project; G-code is written in these units
    /// [default: a DXF's own ($INSUNITS: inch for imperial, mm for metric),
    /// else mm]. For a DXF, also the units the drawing is in: required when
    /// the file declares none, overriding it when it does. For an STL or
    /// an OBJ, also the units the mesh is in, and required: neither file
    /// says, and a size is not guessed. A mesh may also be in cm, m or
    /// ft; its project is then shown in mm (cm, m) or inch (ft).
    #[arg(long, value_enum)]
    pub units: Option<UnitsArg>,
    /// DXF only: join open segments whose ends are within this distance,
    /// in mm, and close a chain whose ends meet [default: 0.01].
    #[arg(long, value_name = "MM")]
    pub join_tolerance: Option<f64>,
    /// DXF only: import only this layer; repeat for several layers.
    #[arg(long = "layer", value_name = "NAME")]
    pub layers: Vec<String>,
    /// Picture only, and it or --height is required: the picture's width
    /// on the stock, mm; its height follows the picture's proportions.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub width: Option<f64>,
    /// Picture only, and it or --width is required: the picture's height
    /// on the stock, mm; its width follows the picture's proportions. A
    /// picture of heights takes --width, and --height with it to stretch.
    #[arg(long, value_name = "MM", allow_negative_numbers = true)]
    pub height: Option<f64>,
    /// Model only: how the model stands and what its brightness means.
    #[command(flatten)]
    pub model: ModelOptions,
}

/// Arguments of `image-prep`. It takes no tool, stock, depth, feed or size
/// option, by construction (functional 49b): every threshold is a share of
/// the design's height.
#[derive(Debug, clap::Args)]
pub struct ImagePrepArgs {
    /// The drawing to prepare: an SVG, or a DXF (its closed shapes and
    /// hatches, in the units its $INSUNITS declares). A PNG or JPEG is
    /// refused; trace it in Inkscape (Path > Trace Bitmap) first.
    #[arg(value_name = "SVG|DXF")]
    pub drawing: PathBuf,
    /// Where to write the result [default: the drawing's name with
    /// -inlay added, beside it]. An existing file is never overwritten.
    #[arg(short, long, value_name = "SVG")]
    pub output: Option<PathBuf>,
    /// Make the enclosed spaces between the lines the inlay, not the ink
    /// itself: for line art.
    #[arg(long)]
    pub regions: bool,
    /// Drop pieces, and fill holes, whose widest point is under this
    /// percentage of the design's height, 0 to 5; 0 turns it off
    /// [default: 0.2].
    #[arg(long, value_name = "PCT", allow_negative_numbers = true)]
    pub min_detail: Option<f64>,
    /// Straighten runs of tiny segments within this percentage of the
    /// design's height, 0 to 5; 0 turns it off [default: 0.05].
    #[arg(long, value_name = "PCT", allow_negative_numbers = true)]
    pub smooth: Option<f64>,
}

/// Arguments of `export`.
#[derive(Debug, clap::Args)]
pub struct ExportArgs {
    /// The project to export.
    pub dcv: PathBuf,
    /// Where to write the program [default: the project's name with the
    /// post-processor's extension].
    #[arg(short, long, value_name = "NC")]
    pub output: Option<PathBuf>,
    /// Switch the project to the latest version of this post-processor,
    /// keeping the settings you changed that it can use, and save the
    /// project, before exporting. The project's own id upgrades it to the
    /// latest version.
    #[arg(long, value_name = "ID")]
    pub post: Option<String>,
    /// With --post: take every setting from the new post-processor's
    /// defaults (and your configured ones) instead of keeping yours.
    #[arg(long, requires = "post")]
    pub reset_settings: bool,
    /// Write one program with `T<n> M6` tool changes, whatever the project's
    /// tool_change_mode says. Needs a post-processor with M6 (grblHAL).
    /// Not saved to the project.
    #[arg(long, conflicts_with = "programs_per_tool")]
    pub one_program: bool,
    /// Write one program per tool run, whatever the project's
    /// tool_change_mode says. Not saved to the project.
    #[arg(long)]
    pub programs_per_tool: bool,
    /// Also write a picture of every operation's toolpath over the stock
    /// and the shapes to this .svg file, with the programs.
    #[arg(long, value_name = "SVG")]
    pub preview: Option<PathBuf>,
    /// Write the programs of one board only: `female`, the stock, or
    /// `male`, the Inlays' male board (to re-cut the male after a fit
    /// change). Not saved to the project.
    #[arg(long, value_name = "BOARD")]
    pub board: Option<BoardArg>,
    /// Write the programs of one side of a two-sided project only: `top`,
    /// or `bottom`, the stock turned over. Both sides are still built and
    /// checked. Not saved to the project.
    #[arg(long, value_name = "SIDE")]
    pub side: Option<SideArg>,
    /// Write the stock's programs of one part of a project with an Inlay
    /// on the model's surface only: `before` the glue-up, or `after` it
    /// (the flush-up and what follows). Everything is still built and
    /// checked. Not saved to the project.
    #[arg(long, value_name = "PART")]
    pub glue_up: Option<GlueUpArg>,
    /// The date written in the program header instead of today's (UTC).
    /// For reproducible output in tests.
    #[arg(long, hide = true, value_name = "YYYY-MM-DD")]
    pub date: Option<String>,
}

impl ExportArgs {
    /// How the programs are split, as the flags say; clap refuses both.
    pub fn split(&self) -> ProgramSplit {
        if self.one_program {
            ProgramSplit::OneProgram
        } else if self.programs_per_tool {
            ProgramSplit::ProgramPerTool
        } else {
            ProgramSplit::ProjectDefault
        }
    }
}

/// Arguments of `check`.
#[derive(Debug, clap::Args)]
pub struct CheckArgs {
    /// The project to check.
    pub dcv: PathBuf,
    /// Write a picture of every operation's toolpath over the stock and
    /// the shapes to this .svg file, when every operation generates.
    #[arg(long, value_name = "SVG")]
    pub preview: Option<PathBuf>,
}

/// Arguments of `simulate` (phase 6, capability 125).
#[derive(Debug, clap::Args)]
pub struct SimulateArgs {
    /// The project to simulate.
    pub dcv: PathBuf,
    /// Write the finished stock to this .png file as a 16-bit grayscale
    /// heightmap, one pixel a cell: white is the board's top, black its
    /// bottom. Written over nothing but an earlier heightmap. A
    /// two-sided project gets a picture a side, named after the side:
    /// part.png writes part-top.png and part-bottom.png, each the stock
    /// as the machine sees it with that side up.
    #[arg(long, value_name = "PNG")]
    pub out: Option<PathBuf>,
    /// In a two-sided project: report, and write the picture of, one
    /// side only: `top`, or `bottom`, the stock turned over.
    #[arg(long, value_name = "SIDE")]
    pub side: Option<SideArg>,
    /// How finely the board is divided: 512, 1024 or 2048 cells along
    /// its longer side [default: standard].
    #[arg(long, value_name = "QUALITY", conflicts_with = "cell")]
    pub quality: Option<QualityArg>,
    /// The cell size in millimeters, instead of a quality: at least 0.02.
    #[arg(long, value_name = "MM")]
    pub cell: Option<f64>,
    /// The board to simulate: `female`, the stock, or `male`, the Inlays'
    /// male board [default: female].
    #[arg(long, value_name = "BOARD")]
    pub board: Option<BoardArg>,
    /// Stop after this operation: the stock as it is once the operation
    /// of this id has cut. The check for uncut material is then left out.
    #[arg(long, value_name = "OPERATION")]
    pub until: Option<String>,
    /// How far above what the shapes ask for the stock must stand to be
    /// listed as uncut material, in millimeters, from 0.05 to 5
    /// [default: 0.3].
    #[arg(long, value_name = "MM")]
    pub uncut_over: Option<f64>,
    /// How far below what must stay (a model, a shape a surface
    /// operation keeps out of) the stock must be cut to be listed as a
    /// gouge, in millimeters, from 0.02 to 2 [default: 0.1].
    #[arg(long, value_name = "MM")]
    pub gouge_over: Option<f64>,
}

/// `--quality` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum QualityArg {
    /// 512 cells along the longer side.
    Draft,
    /// 1024 cells.
    Standard,
    /// 2048 cells.
    Fine,
}

/// `--board` values (#498).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum BoardArg {
    /// The stock: every operation but an Inlay's male.
    Female,
    /// The Inlays' male board.
    Male,
}

impl From<BoardArg> for dc_project::Board {
    fn from(board: BoardArg) -> Self {
        match board {
            BoardArg::Female => Self::Female,
            BoardArg::Male => Self::Male,
        }
    }
}

/// `--glue-up` values: the stock's programs before or after the glue-up
/// of an Inlay on the model's surface (carved-inlay addendum, 213).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GlueUpArg {
    /// The stock's programs up to and including the Inlay's female.
    Before,
    /// The stock's programs after the plug is glued in.
    After,
}

/// `--side` values: a side of a two-sided project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SideArg {
    /// The side that is up when the stock is first set up.
    Top,
    /// The side that is up once the stock is turned over.
    Bottom,
}

impl From<SideArg> for dc_project::Face {
    fn from(side: SideArg) -> Self {
        match side {
            SideArg::Top => Self::Top,
            SideArg::Bottom => Self::Bottom,
        }
    }
}

/// `--units` values. A project, a drawing and a picture are in
/// millimetres or inches; a mesh's numbers may also be centimetres,
/// metres or feet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum UnitsArg {
    /// Millimeters.
    Mm,
    /// Centimeters: a mesh (.stl, .obj) only.
    Cm,
    /// Meters: a mesh (.stl, .obj) only.
    M,
    /// Inches.
    Inch,
    /// Feet: a mesh (.stl, .obj) only.
    Ft,
}

impl UnitsArg {
    /// The units as a project's, a drawing's or a picture's, which are
    /// millimetres or inches.
    ///
    /// # Errors
    ///
    /// A usage error for centimetres, metres and feet, which only a
    /// mesh's numbers may be in.
    pub fn of_project(self) -> Result<dc_project::Units, Failure> {
        match self {
            Self::Mm => Ok(dc_project::Units::Mm),
            Self::Inch => Ok(dc_project::Units::Inch),
            Self::Cm | Self::M | Self::Ft => Err(Failure::usage(format!(
                "--units {self} is for a mesh (.stl, .obj) only: a drawing, a picture and a \
                 project are in mm or inch"
            ))),
        }
    }
}

impl fmt::Display for UnitsArg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
            Self::Inch => "inch",
            Self::Ft => "ft",
        })
    }
}

/// The units a project made round a model in `units` is shown in:
/// inches for a mesh in inches or feet, millimetres for the rest.
impl From<UnitsArg> for dc_project::Units {
    fn from(units: UnitsArg) -> Self {
        match units {
            UnitsArg::Mm | UnitsArg::Cm | UnitsArg::M => Self::Mm,
            UnitsArg::Inch | UnitsArg::Ft => Self::Inch,
        }
    }
}

/// Why a command failed: the exit code and what to print on stderr.
#[derive(Debug)]
pub struct Failure {
    /// The process exit code: 1 or 2.
    pub code: u8,
    /// The message, without the `error: ` prefix.
    pub message: String,
}

impl Failure {
    /// A validation, import, export, or file error (exit 1).
    pub fn error(message: impl fmt::Display) -> Self {
        Self {
            code: 1,
            message: message.to_string(),
        }
    }

    /// A usage error (exit 2).
    pub fn usage(message: impl fmt::Display) -> Self {
        Self {
            code: 2,
            message: message.to_string(),
        }
    }
}

impl From<ShellError> for Failure {
    /// A file or config error of the shared shell: exit 1, its message.
    fn from(error: ShellError) -> Self {
        Self::error(error)
    }
}

/// Parses `args` and runs the command.
pub fn run(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(err) => {
            // Help and version print to stdout and exit 0; anything else is
            // a usage error, exit 2.
            let _ = err.print();
            return ExitCode::from(u8::try_from(err.exit_code()).unwrap_or(2));
        }
    };
    let result = match cli.command {
        Command::Init(args) => init::run(&args),
        Command::Image(args) => image::run(&args.command),
        Command::Model(args) => model::run(&args.command),
        Command::ImagePrep(args) => prep::run(&args),
        Command::Export(args) => export::run(&args),
        Command::Check(args) => check::run(&args),
        Command::Simulate(args) => simulate::run(&args),
        Command::Posts => posts(),
        Command::Config(args) => config::run(&args.command),
        Command::Tools(args) => tools::run(&args.command),
        Command::Tabs(args) => tabs::run(&args.command),
        Command::Sides(args) => sides::run(&args.command),
    };
    // The command's own exit code stands even when stdout was a pipe its
    // reader closed (#216, `output`).
    match result.and_then(|code| output::flush().map(|()| code)) {
        Ok(code) => code,
        Err(failure) => {
            errln!("error: {}", failure.message);
            ExitCode::from(failure.code)
        }
    }
}

/// `dreamcarve posts`: one line per bundled post-processor, id first, from
/// its latest version.
fn posts() -> Result<ExitCode, Failure> {
    let posts = dc_project::latest_definitions().map_err(Failure::error)?;
    let width = posts.iter().map(|d| d.id.len()).max().unwrap_or(0);
    for definition in posts {
        outln!(
            "{:width$}  {}",
            definition.id,
            definition.post_processor().name
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

/// A reference to the latest bundled version of post-processor `id`, with
/// its default settings (#106); an unknown id is a usage error that lists
/// the known ones.
pub fn lookup_post(id: &str) -> Result<PostProcessorRef, Failure> {
    match PostProcessorRef::latest(id) {
        Ok(reference) => Ok(reference),
        Err(err @ PostProcessorError::UnknownId { .. }) => Err(Failure::usage(err.to_string())),
        Err(err) => Err(Failure::error(err)),
    }
}

/// [`PostProcessorRef`] `old` switched to the latest version of `id`,
/// keeping the user's settings (#277, [`dc_project::switch_post`]), with
/// the settings it reset; an unknown id is a usage error, as for
/// [`lookup_post`].
pub fn switch_post(
    old: &PostProcessorRef,
    id: &str,
) -> Result<(PostProcessorRef, Vec<SettingReset>), Failure> {
    match dc_project::switch_post(old, id) {
        Ok(switched) => Ok(switched),
        Err(err @ PostProcessorError::UnknownId { .. }) => Err(Failure::usage(err.to_string())),
        Err(err) => Err(Failure::error(err)),
    }
}

/// Reads `path`, naming it in the error. A file past
/// [`dreamcarve_shell::MAX_FILE_BYTES`] is refused unread (review 1.6).
pub fn read_file(path: &Path) -> Result<Vec<u8>, Failure> {
    Ok(dreamcarve_shell::read_capped(
        path,
        dreamcarve_shell::MAX_FILE_BYTES,
    )?)
}

/// Why a command that only ever creates its output will not write
/// `output`: something is there.
pub fn output_exists(output: &Path) -> Failure {
    Failure::error(format!(
        "{} already exists; remove it or choose another file with -o",
        output.display()
    ))
}

/// Writes `contents` as the new file `output`, for the commands that
/// promise never to overwrite one (`init`, `image-prep`). The write is
/// staged and put in place with [`StagedFile::commit_new`], which refuses
/// a file that is there, however late it appeared (review 1.9): a check
/// before the work is a courtesy, not the guarantee.
pub fn write_new(output: &Path, contents: &[u8]) -> Result<(), Failure> {
    match StagedFile::write(output, contents)?.commit_new() {
        Ok(()) => Ok(()),
        Err(ShellError::AlreadyExists { path }) => Err(output_exists(&path)),
        Err(e) => Err(e.into()),
    }
}

/// Today's date in UTC as `YYYY-MM-DD`, for the program header.
pub fn today_utc() -> String {
    dreamcarve_shell::clock::today_utc()
}
