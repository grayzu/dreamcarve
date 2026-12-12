// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The shortcut table (functional spec, capability 54; slice 19, #548):
//! every keyboard shortcut once, with its menu row and what it does. The
//! menus take their shortcut text from it, the shell's handlers consume
//! keys through it, and the book's Keyboard chapter carries
//! [`chapter_table`], which a test holds to the chapter's text. ⌘ stands
//! for Ctrl on macOS (egui's [`Modifiers::COMMAND`]), and ⌥ for Alt.

use dc_app::{StrKey, Strings};
use eframe::egui::{self, InputState, Key, Modifiers};

/// What a shortcut asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Command {
    /// File ▸ New.
    New,
    /// File ▸ Open….
    Open,
    /// File ▸ Save.
    Save,
    /// File ▸ Save As….
    SaveAs,
    /// File ▸ Import Drawing….
    Import,
    /// File ▸ Export….
    Export,
    /// File ▸ Quit.
    Quit,
    /// Edit ▸ Undo.
    Undo,
    /// Edit ▸ Redo.
    Redo,
    /// Edit ▸ Select All: every visible shape.
    SelectAll,
    /// Edit ▸ Cut: the selected shapes to the clipboard and out of the
    /// project (phase 5, capability 98).
    Cut,
    /// Edit ▸ Copy: the selected shapes to the clipboard.
    Copy,
    /// Edit ▸ Paste: the clipboard's shapes, as shapes of their own.
    Paste,
    /// Edit ▸ Duplicate: linked copies of the selection.
    Duplicate,
    /// Edit ▸ Delete: the selection.
    Delete,
    /// Edit ▸ Hide: the selection.
    Hide,
    /// Edit ▸ Show: the selection.
    Show,
    /// Edit ▸ Lock, or Unlock when every selected shape is locked.
    Lock,
    /// Edit ▸ Rename: the selected shape's name in place (#617).
    Rename,
    /// Arrange ▸ Rotate 90° Clockwise (#617).
    RotateClockwise,
    /// Arrange ▸ Rotate 90° Anticlockwise.
    RotateAnticlockwise,
    /// Arrange ▸ Flip Horizontal.
    FlipHorizontal,
    /// Arrange ▸ Flip Vertical.
    FlipVertical,
    /// Arrange ▸ Group: the selected shapes in a new group (phase 5,
    /// capability 99).
    Group,
    /// Arrange ▸ Ungroup: the groups of the selected shapes dissolved.
    Ungroup,
    /// View ▸ Fit View.
    FitView,
    /// View ▸ Zoom to Selection.
    ZoomToSelection,
    /// View ▸ Go to Design: the first of the six steps.
    GoToDesign,
    /// View ▸ Go to Stock.
    GoToStock,
    /// View ▸ Go to Tools.
    GoToTools,
    /// View ▸ Go to Operations.
    GoToOperations,
    /// View ▸ Go to Simulate (phase 6, capability 126).
    GoToSimulate,
    /// View ▸ Go to Export.
    GoToExport,
    /// View ▸ Play or Pause, on the Simulate step (phase 6, capability
    /// 126).
    SimPlayPause,
    /// View ▸ Previous Operation: the stock as the operation before
    /// leaves it.
    SimPrevious,
    /// View ▸ Next Operation.
    SimNext,
    /// View ▸ Step Back: one cutting move.
    SimStepBack,
    /// View ▸ Step Forward.
    SimStepForward,
    /// Ten cutting moves back.
    SimStepBackTen,
    /// Ten cutting moves forward.
    SimStepForwardTen,
    /// View ▸ Slower: the next playback speed down.
    SimSlower,
    /// View ▸ Faster.
    SimFaster,
    /// View ▸ Home View: the 3D view from the front right, above.
    ViewHome,
    /// View ▸ Top View.
    ViewTop,
    /// View ▸ Front View.
    ViewFront,
    /// View ▸ Right View.
    ViewRight,
    /// View ▸ Bottom View: straight up at the underside of a two-sided
    /// stock (the maintainer's decision of 2026-12-07). 9, beside 7's
    /// Top on the number row, as the numeric keypad's 9 is the opposite
    /// view in the convention 7, 1 and 3 follow.
    ViewBottom,
    /// The Viewport's Tab tool, on or off (#546).
    TabTool,
    /// The Viewport's Select tool (phase 5, capability 81).
    SelectTool,
    /// The Viewport's Edit nodes tool (capability 92).
    EditNodes,
    /// Edit nodes: break the path at the selected node.
    BreakPath,
    /// The Viewport's Measure tool (capability 103).
    Measure,
    /// Shape ▸ Offset… (capability 94).
    Offset,
    /// Shape ▸ Join… (capability 97).
    Join,
    /// Draw ▸ Line.
    DrawLine,
    /// Draw ▸ Arc.
    DrawArc,
    /// Draw ▸ Spline.
    DrawSpline,
    /// Draw ▸ Rectangle.
    DrawRectangle,
    /// Draw ▸ Circle.
    DrawCircle,
    /// Draw ▸ Ellipse.
    DrawEllipse,
    /// Draw ▸ Polygon.
    DrawPolygon,
    /// Draw ▸ Slot.
    DrawSlot,
    /// Draw ▸ Text (phase 5, capability 91).
    DrawText,
    /// View ▸ Snapping ▸ Snap, on or off (capability 82).
    ToggleSnapping,
    /// Nudge the selection 1 mm.
    Nudge,
    /// Nudge the selection 10 mm.
    NudgeCoarse,
    /// Nudge the selection 0.1 mm.
    NudgeFine,
    /// Clear the selection, disarm a pick, or close a menu.
    Escape,
}

/// The menu a shortcut's row is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// File.
    File,
    /// Edit.
    Edit,
    /// Arrange (#617).
    Arrange,
    /// Draw (phase 5, capability 81).
    Draw,
    /// Shape (phase 5, capabilities 84 and 93 to 97).
    Shape,
    /// View.
    View,
    /// View ▸ Simulation: the Simulate step's transport and views (phase
    /// 6, capability 126).
    Simulation,
}

impl Menu {
    /// Its title in the menu bar.
    #[must_use]
    pub const fn title(self) -> StrKey {
        match self {
            Self::File => StrKey::AppMenuFile,
            Self::Edit => StrKey::AppMenuEdit,
            Self::Arrange => StrKey::AppMenuArrange,
            Self::Draw => StrKey::AppMenuDraw,
            Self::Shape => StrKey::AppMenuShape,
            Self::View => StrKey::AppMenuView,
            Self::Simulation => StrKey::AppMenuSimulation,
        }
    }

    /// The menu it is a submenu of, when it is one.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Simulation => Some(Self::View),
            Self::File | Self::Edit | Self::Arrange | Self::Draw | Self::Shape | Self::View => None,
        }
    }
}

/// Where a shortcut is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Anywhere outside a sheet, even while a field is being typed in:
    /// the file and history commands.
    Anywhere,
    /// Only while no text field has the keyboard, so typing a letter, an
    /// arrow or Ctrl A in a field stays the field's.
    OutsideFields,
}

/// One shortcut.
#[derive(Debug, Clone, Copy)]
pub struct Shortcut {
    /// What it asks for.
    pub command: Command,
    /// The modifiers held.
    pub modifiers: Modifiers,
    /// The keys, any of which triggers it (Delete or Backspace; the four
    /// arrows).
    pub keys: &'static [Key],
    /// Its menu row: the menu and the row's label.
    pub menu: Option<(Menu, StrKey)>,
    /// What it does, as the Keyboard chapter says it.
    pub does: &'static str,
    /// Where it is read.
    pub scope: Scope,
    /// Whether this build has the command; the chapter notes one that
    /// does not. Every command is in this build since export arrived
    /// (#547).
    pub available: bool,
}

/// No modifier.
const NONE: Modifiers = Modifiers::NONE;
/// Ctrl, or ⌘ on macOS.
const COMMAND: Modifiers = Modifiers::COMMAND;
/// Shift.
const SHIFT: Modifiers = Modifiers::SHIFT;
/// Alt, or ⌥ on macOS.
const ALT: Modifiers = Modifiers::ALT;
/// Ctrl and Shift, or ⌘ and ⇧ on macOS.
const COMMAND_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};

/// The four arrows.
pub const ARROWS: &[Key] = &[
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
];

/// A shortcut in `menu` labelled `label`.
const fn menu_row(
    command: Command,
    modifiers: Modifiers,
    keys: &'static [Key],
    menu: Menu,
    label: StrKey,
    does: &'static str,
    scope: Scope,
) -> Shortcut {
    Shortcut {
        command,
        modifiers,
        keys,
        menu: Some((menu, label)),
        does,
        scope,
        available: true,
    }
}

/// A shortcut with no menu row.
const fn key_only(
    command: Command,
    modifiers: Modifiers,
    keys: &'static [Key],
    does: &'static str,
) -> Shortcut {
    Shortcut {
        command,
        modifiers,
        keys,
        menu: None,
        does,
        scope: Scope::OutsideFields,
        available: true,
    }
}

/// Every shortcut, in the Keyboard chapter's order (capability 54).
pub const SHORTCUTS: &[Shortcut] = &[
    menu_row(
        Command::New,
        COMMAND,
        &[Key::N],
        Menu::File,
        StrKey::AppMenuNew,
        "Start a new project",
        Scope::Anywhere,
    ),
    menu_row(
        Command::Open,
        COMMAND,
        &[Key::O],
        Menu::File,
        StrKey::AppMenuOpen,
        "Open a project",
        Scope::Anywhere,
    ),
    menu_row(
        Command::Save,
        COMMAND,
        &[Key::S],
        Menu::File,
        StrKey::AppMenuSave,
        "Save the project",
        Scope::Anywhere,
    ),
    menu_row(
        Command::SaveAs,
        COMMAND_SHIFT,
        &[Key::S],
        Menu::File,
        StrKey::AppMenuSaveAs,
        "Save the project under a new name",
        Scope::Anywhere,
    ),
    menu_row(
        Command::Import,
        COMMAND,
        &[Key::I],
        Menu::File,
        StrKey::AppMenuImportDrawing,
        "Import an SVG or DXF drawing",
        Scope::Anywhere,
    ),
    // Opens the Export step, where the programs are written (#547).
    Shortcut {
        command: Command::Export,
        modifiers: COMMAND,
        keys: &[Key::E],
        menu: Some((Menu::File, StrKey::AppMenuExport)),
        does: "Open the Export step, to export the G-code programs",
        scope: Scope::Anywhere,
        available: true,
    },
    menu_row(
        Command::Quit,
        COMMAND,
        &[Key::Q],
        Menu::File,
        StrKey::AppMenuQuit,
        "Quit DreamCarve",
        Scope::Anywhere,
    ),
    menu_row(
        Command::Undo,
        COMMAND,
        &[Key::Z],
        Menu::Edit,
        StrKey::AppMenuUndo,
        "Undo the last change",
        Scope::Anywhere,
    ),
    menu_row(
        Command::Redo,
        COMMAND_SHIFT,
        &[Key::Z],
        Menu::Edit,
        StrKey::AppMenuRedo,
        "Redo the change undone",
        Scope::Anywhere,
    ),
    menu_row(
        Command::SelectAll,
        COMMAND,
        &[Key::A],
        Menu::Edit,
        StrKey::AppMenuSelectAll,
        "Select every visible shape, and every visible picture that is not locked",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Cut,
        COMMAND,
        &[Key::X],
        Menu::Edit,
        StrKey::AppMenuCut,
        "Cut the selected shapes to the clipboard",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Copy,
        COMMAND,
        &[Key::C],
        Menu::Edit,
        StrKey::AppMenuCopy,
        "Copy the selected shapes to the clipboard",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Paste,
        COMMAND,
        &[Key::V],
        Menu::Edit,
        StrKey::AppMenuPaste,
        "Paste the copied shapes, under the pointer when it is over the Viewport",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Duplicate,
        COMMAND,
        &[Key::D],
        Menu::Edit,
        StrKey::AppMenuDuplicate,
        "Make linked copies of the selection",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Delete,
        NONE,
        &[Key::Delete, Key::Backspace],
        Menu::Edit,
        StrKey::AppMenuDelete,
        "Delete the selection",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Hide,
        NONE,
        &[Key::H],
        Menu::Edit,
        StrKey::AppMenuHide,
        "Hide the selection",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Show,
        SHIFT,
        &[Key::H],
        Menu::Edit,
        StrKey::AppMenuShow,
        "Show the selection",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Lock,
        NONE,
        &[Key::L],
        Menu::Edit,
        StrKey::AppMenuLock,
        "Lock the selection, or unlock it when every shape in it is locked",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Rename,
        NONE,
        &[Key::F2],
        Menu::Edit,
        StrKey::AppMenuRename,
        "Rename the selected shape in place",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::RotateClockwise,
        NONE,
        &[Key::R],
        Menu::Arrange,
        StrKey::ArrangeMenuRotateClockwise,
        "Rotate the selection 90° clockwise",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::RotateAnticlockwise,
        SHIFT,
        &[Key::R],
        Menu::Arrange,
        StrKey::ArrangeMenuRotateAnticlockwise,
        "Rotate the selection 90° counterclockwise",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::FlipHorizontal,
        COMMAND_SHIFT,
        &[Key::H],
        Menu::Arrange,
        StrKey::ArrangeMenuFlipHorizontal,
        "Flip the selection left to right",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::FlipVertical,
        COMMAND_SHIFT,
        &[Key::V],
        Menu::Arrange,
        StrKey::ArrangeMenuFlipVertical,
        "Flip the selection top to bottom",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Group,
        COMMAND,
        &[Key::G],
        Menu::Arrange,
        StrKey::AppMenuGroup,
        "Group the selected shapes, so that a click selects them all",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Ungroup,
        COMMAND_SHIFT,
        &[Key::G],
        Menu::Arrange,
        StrKey::AppMenuUngroup,
        "Ungroup the selected shapes' groups",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::FitView,
        NONE,
        &[Key::F],
        Menu::View,
        StrKey::AppViewportFitView,
        "Fit the Viewport to the stock and shapes",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ZoomToSelection,
        SHIFT,
        &[Key::F],
        Menu::View,
        StrKey::AppViewportZoomSelection,
        "Fit the Viewport to the selection",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::GoToDesign,
        COMMAND,
        &[Key::Num1],
        Menu::View,
        StrKey::AppMenuGoToDesign,
        "Open the Design step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::GoToStock,
        COMMAND,
        &[Key::Num2],
        Menu::View,
        StrKey::AppMenuGoToStock,
        "Open the Stock step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::GoToTools,
        COMMAND,
        &[Key::Num3],
        Menu::View,
        StrKey::AppMenuGoToTools,
        "Open the Tools step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::GoToOperations,
        COMMAND,
        &[Key::Num4],
        Menu::View,
        StrKey::AppMenuGoToOperations,
        "Open the Operations step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::GoToSimulate,
        COMMAND,
        &[Key::Num5],
        Menu::View,
        StrKey::AppMenuGoToSimulate,
        "Open the Simulate step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::GoToExport,
        COMMAND,
        &[Key::Num6],
        Menu::View,
        StrKey::AppMenuGoToExport,
        "Open the Export step",
        Scope::Anywhere,
    ),
    menu_row(
        Command::SimPlayPause,
        NONE,
        &[Key::Space],
        Menu::Simulation,
        StrKey::AppMenuSimPlay,
        "Play or pause the simulation, on the Simulate step",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::SimPrevious,
        NONE,
        &[Key::OpenBracket],
        Menu::Simulation,
        StrKey::AppMenuSimPrevious,
        "Show the stock as the operation before leaves it, on the Simulate step",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::SimNext,
        NONE,
        &[Key::CloseBracket],
        Menu::Simulation,
        StrKey::AppMenuSimNext,
        "Show the stock as the next operation leaves it, on the Simulate step",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::SimStepBack,
        NONE,
        &[Key::Comma],
        Menu::Simulation,
        StrKey::AppMenuSimStepBack,
        "Step the simulation one cutting move back",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::SimStepForward,
        NONE,
        &[Key::Period],
        Menu::Simulation,
        StrKey::AppMenuSimStepForward,
        "Step the simulation one cutting move forward",
        Scope::OutsideFields,
    ),
    key_only(
        Command::SimStepBackTen,
        SHIFT,
        &[Key::Comma],
        "Step the simulation ten cutting moves back",
    ),
    key_only(
        Command::SimStepForwardTen,
        SHIFT,
        &[Key::Period],
        "Step the simulation ten cutting moves forward",
    ),
    menu_row(
        Command::SimSlower,
        NONE,
        &[Key::Minus],
        Menu::Simulation,
        StrKey::AppMenuSimSlower,
        "Play the simulation at the next speed down",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::SimFaster,
        NONE,
        &[Key::Equals],
        Menu::Simulation,
        StrKey::AppMenuSimFaster,
        "Play the simulation at the next speed up",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ViewHome,
        NONE,
        &[Key::Home],
        Menu::Simulation,
        StrKey::AppMenuViewHome,
        "Look at the simulated stock from the front right, above",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ViewTop,
        NONE,
        &[Key::Num7],
        Menu::Simulation,
        StrKey::AppMenuViewTop,
        "Look at the simulated stock from straight above",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ViewFront,
        NONE,
        &[Key::Num1],
        Menu::Simulation,
        StrKey::AppMenuViewFront,
        "Look at the simulated stock from the operator's side",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ViewRight,
        NONE,
        &[Key::Num3],
        Menu::Simulation,
        StrKey::AppMenuViewRight,
        "Look at the simulated stock from the right",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ViewBottom,
        NONE,
        &[Key::Num9],
        Menu::Simulation,
        StrKey::AppMenuViewBottom,
        "Look up at the underside of a stock cut from both sides",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::TabTool,
        NONE,
        &[Key::T],
        Menu::Shape,
        StrKey::AppMenuTabTool,
        "Turn the Tab tool on or off: a click on a shape's outline adds a tab",
        Scope::OutsideFields,
    ),
    key_only(
        Command::SelectTool,
        NONE,
        &[Key::V],
        "Take up the Select tool, putting down the tool in use",
    ),
    key_only(
        Command::EditNodes,
        NONE,
        &[Key::N],
        "Edit the nodes of the selected path; a double-click on a path does the same",
    ),
    key_only(
        Command::BreakPath,
        NONE,
        &[Key::B],
        "While editing nodes, break the path at the selected node",
    ),
    key_only(
        Command::Measure,
        NONE,
        &[Key::K],
        "Take up the Measure tool: two clicks read the distance between them",
    ),
    menu_row(
        Command::Offset,
        SHIFT,
        &[Key::O],
        Menu::Shape,
        StrKey::AppMenuOffset,
        "Offset the selected shapes by a distance",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::Join,
        COMMAND,
        &[Key::J],
        Menu::Shape,
        StrKey::AppMenuJoin,
        "Join the selected open paths whose ends meet",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawLine,
        NONE,
        &[Key::P],
        Menu::Draw,
        StrKey::DrawNameLine,
        "Draw lines: a path of straight segments, a click a point. While a path is being drawn, the next segment is a line",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawArc,
        NONE,
        &[Key::A],
        Menu::Draw,
        StrKey::DrawNameArc,
        "Draw arcs: its end, then a point it passes through. While a path is being drawn, the next segment is an arc",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawSpline,
        NONE,
        &[Key::S],
        Menu::Draw,
        StrKey::DrawNameSpline,
        "Draw a smooth curve through the points clicked. While a path is being drawn, the next segments are curves",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawRectangle,
        NONE,
        &[Key::M],
        Menu::Draw,
        StrKey::DrawNameRectangle,
        "Draw rectangles",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawCircle,
        NONE,
        &[Key::C],
        Menu::Draw,
        StrKey::DrawNameCircle,
        "Draw circles",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawEllipse,
        NONE,
        &[Key::E],
        Menu::Draw,
        StrKey::DrawNameEllipse,
        "Draw ellipses",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawPolygon,
        NONE,
        &[Key::G],
        Menu::Draw,
        StrKey::DrawNamePolygon,
        "Draw regular polygons",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawSlot,
        NONE,
        &[Key::O],
        Menu::Draw,
        StrKey::DrawNameSlot,
        "Draw slots",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::DrawText,
        SHIFT,
        &[Key::T],
        Menu::Draw,
        StrKey::DrawNameText,
        "Set text in a font",
        Scope::OutsideFields,
    ),
    menu_row(
        Command::ToggleSnapping,
        SHIFT,
        &[Key::S],
        Menu::View,
        StrKey::AppMenuSnap,
        "Turn snapping on or off",
        Scope::OutsideFields,
    ),
    key_only(Command::Nudge, NONE, ARROWS, "Nudge the selection 1 mm"),
    key_only(
        Command::NudgeCoarse,
        SHIFT,
        ARROWS,
        "Nudge the selection 10 mm",
    ),
    key_only(
        Command::NudgeFine,
        ALT,
        ARROWS,
        "Nudge the selection 0.1 mm",
    ),
    key_only(
        Command::Escape,
        NONE,
        &[Key::Escape],
        "Step back out of what a tool has begun, put the tool down, clear the selection, stop picking on the Viewport, or close a menu",
    ),
];

/// The drawing tool `command` arms, for the Draw menu's commands.
#[must_use]
pub const fn drawing_of(command: Command) -> Option<dc_app::Drawing> {
    use dc_app::Drawing;
    Some(match command {
        Command::DrawLine => Drawing::Line,
        Command::DrawArc => Drawing::Arc,
        Command::DrawSpline => Drawing::Spline,
        Command::DrawRectangle => Drawing::Rectangle,
        Command::DrawCircle => Drawing::Circle,
        Command::DrawEllipse => Drawing::Ellipse,
        Command::DrawPolygon => Drawing::Polygon,
        Command::DrawSlot => Drawing::Slot,
        Command::DrawText => Drawing::Text,
        _ => return None,
    })
}

/// The command that arms `drawing`, when it has a key: the Gear tool is
/// in the menu and the popover only.
#[must_use]
pub const fn command_of(drawing: dc_app::Drawing) -> Option<Command> {
    use dc_app::Drawing;
    Some(match drawing {
        Drawing::Line => Command::DrawLine,
        Drawing::Arc => Command::DrawArc,
        Drawing::Spline => Command::DrawSpline,
        Drawing::Rectangle => Command::DrawRectangle,
        Drawing::Circle => Command::DrawCircle,
        Drawing::Ellipse => Command::DrawEllipse,
        Drawing::Polygon => Command::DrawPolygon,
        Drawing::Slot => Command::DrawSlot,
        Drawing::Text => Command::DrawText,
        Drawing::Gear => return None,
    })
}

/// The shortcut of `command` (every command has one row).
#[must_use]
pub fn of(command: Command) -> Option<&'static Shortcut> {
    SHORTCUTS.iter().find(|s| s.command == command)
}

/// The binding a menu row shows for `command`: its modifiers and first
/// key.
#[must_use]
pub fn binding(command: Command) -> Option<(Modifiers, Key)> {
    let shortcut = of(command)?;
    shortcut.keys.first().map(|key| (shortcut.modifiers, *key))
}

/// How many times `command`'s keys were pressed this frame, consuming
/// them (a held arrow repeats). The modifiers must match exactly, unlike
/// egui's `consume_key`, so H and Shift H, or an arrow and Shift arrow,
/// never take each other's presses.
pub fn consume(input: &mut InputState, command: Command) -> usize {
    of(command).map_or(0, |shortcut| {
        shortcut
            .keys
            .iter()
            .map(|key| consume_key(input, command, *key))
            .sum()
    })
}

/// [`consume`] for one of `command`'s keys: an arrow, for a nudge's
/// direction.
pub fn consume_key(input: &mut InputState, command: Command, key: Key) -> usize {
    let Some(shortcut) = of(command).filter(|s| s.keys.contains(&key)) else {
        return 0;
    };
    let mut count = 0;
    input.events.retain(|event| {
        let hit = matches!(
            event,
            egui::Event::Key { key: pressed_key, modifiers, pressed: true, .. }
                if *pressed_key == key && modifiers.matches_exact(shortcut.modifiers)
        );
        count += usize::from(hit);
        !hit
    });
    count
}

/// What is printed on a key that egui names in words: a menu row and the
/// book show `[`, not `OpenBracket`.
#[must_use]
pub const fn key_symbol(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Minus => "-",
        Key::Equals => "=",
        _ => return None,
    })
}

/// A key's name in the book, for Windows and Linux, then for macOS.
fn key_names(key: Key) -> (&'static str, &'static str) {
    match key {
        Key::Delete => ("Delete", "⌦"),
        Key::Backspace => ("Backspace", "⌫"),
        Key::Escape => ("Esc", "Esc"),
        other => match key_symbol(other) {
            Some(symbol) => (symbol, symbol),
            None => (other.name(), other.name()),
        },
    }
}

/// A shortcut's keys as the book writes them for Windows and Linux
/// (`Ctrl+Shift+S`, `Delete or Backspace`, `Shift+arrow keys`), and for
/// macOS (`⇧⌘S`, `⌦ or ⌫`, `⇧ arrow keys`).
#[must_use]
pub fn keys_text(shortcut: &Shortcut) -> (String, String) {
    let m = shortcut.modifiers;
    let mut pc: Vec<&str> = Vec::new();
    let mut mac = String::new();
    for (held, name, glyph) in [
        (m.command, "Ctrl", ""),
        (m.alt, "Alt", "⌥"),
        (m.shift, "Shift", "⇧"),
    ] {
        if held {
            pc.push(name);
            mac.push_str(glyph);
        }
    }
    if m.command {
        mac.push('⌘');
    }
    if shortcut.keys == ARROWS {
        return if pc.is_empty() {
            ("Arrow keys".to_owned(), "Arrow keys".to_owned())
        } else {
            (
                format!("{}+arrow keys", pc.join("+")),
                format!("{mac} arrow keys"),
            )
        };
    }
    let (pcs, macs): (Vec<String>, Vec<String>) = shortcut
        .keys
        .iter()
        .map(|key| {
            let (pc_key, mac_key) = key_names(*key);
            let mut chord = pc.clone();
            chord.push(pc_key);
            (chord.join("+"), format!("{mac}{mac_key}"))
        })
        .unzip();
    (pcs.join(" or "), macs.join(" or "))
}

/// The Keyboard chapter's table, as the book carries it between its
/// `shortcuts` markers: one row per shortcut, in [`SHORTCUTS`]' order,
/// with its keys on Windows and Linux and on macOS, what it does, and its
/// menu row.
#[must_use]
pub fn chapter_table() -> String {
    let strings = Strings::english();
    let mut table =
        String::from("| Windows and Linux | macOS | Does | Menu |\n| --- | --- | --- | --- |\n");
    for shortcut in SHORTCUTS {
        let (pc, mac) = keys_text(shortcut);
        let menu = shortcut.menu.map_or_else(
            || "—".to_owned(),
            |(menu, label)| {
                let within = menu.parent().map_or_else(String::new, |parent| {
                    format!("{} ▸ ", strings.get(parent.title()))
                });
                format!(
                    "{within}{} ▸ {}",
                    strings.get(menu.title()),
                    strings.get(label)
                )
            },
        );
        let does = if shortcut.available {
            shortcut.does.to_owned()
        } else {
            format!("{} (not in this build)", shortcut.does)
        };
        table.push_str(&format!("| {pc} | {mac} | {does} | {menu} |\n"));
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marker lines the chapter's generated table sits between.
    const BEGIN: &str =
        "<!-- shortcuts:begin (generated from crates/dreamcarve-app/src/keyboard.rs) -->";
    const END: &str = "<!-- shortcuts:end -->";

    /// Capability 54: the book's Keyboard chapter lists every shortcut,
    /// and its table is [`chapter_table`] exactly, so the menus, the
    /// handlers and the chapter read one table. On a mismatch the message
    /// carries the table to paste.
    #[test]
    fn chapter_table_matches_the_shortcut_table() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/book/src/user-guide/keyboard.md");
        // A Windows checkout may carry CRLF line endings.
        let chapter = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        let table = chapter
            .split_once(BEGIN)
            .and_then(|(_, rest)| rest.split_once(END))
            .map(|(table, _)| table.trim().to_owned());
        let expected = chapter_table();
        assert_eq!(
            table.as_deref(),
            Some(expected.trim()),
            "{} carries the shortcut table between its markers:\n{BEGIN}\n{expected}\n{END}",
            path.display()
        );
        for shortcut in SHORTCUTS {
            assert!(
                expected.contains(shortcut.does),
                "the chapter says what {:?} does",
                shortcut.command
            );
        }
    }

    #[test]
    fn every_command_has_one_row() {
        for shortcut in SHORTCUTS {
            let rows = SHORTCUTS
                .iter()
                .filter(|s| s.command == shortcut.command)
                .count();
            assert_eq!(rows, 1, "{:?} has one row", shortcut.command);
            assert!(
                !shortcut.keys.is_empty(),
                "{:?} has a key",
                shortcut.command
            );
        }
    }

    /// The Bottom view's key (the maintainer's decision of 2026-12-07):
    /// 9 with no modifier, as 7, 1 and 3 are; and 9 is no other
    /// shortcut's key with any modifier, so it is never read as a step
    /// (Ctrl with a digit) or a tool.
    #[test]
    fn the_bottom_view_has_nine_and_nothing_else_does() {
        assert_eq!(binding(Command::ViewBottom), Some((NONE, Key::Num9)));
        for shortcut in SHORTCUTS {
            assert!(
                shortcut.command == Command::ViewBottom || !shortcut.keys.contains(&Key::Num9),
                "{:?} has 9 too",
                shortcut.command
            );
        }
        let views = [
            Command::ViewHome,
            Command::ViewTop,
            Command::ViewFront,
            Command::ViewRight,
            Command::ViewBottom,
        ];
        for view in views {
            let shortcut = of(view).unwrap_or_else(|| panic!("{view:?} has a row"));
            assert_eq!(shortcut.modifiers, NONE, "{view:?}");
            assert_eq!(
                shortcut.menu.map(|(menu, _)| menu),
                Some(Menu::Simulation),
                "{view:?} is listed with the other views"
            );
        }
    }

    #[test]
    fn no_two_shortcuts_share_keys() {
        for (n, a) in SHORTCUTS.iter().enumerate() {
            for b in SHORTCUTS.iter().skip(n + 1) {
                let shared = a.keys.iter().any(|k| b.keys.contains(k));
                assert!(
                    !(shared && a.modifiers == b.modifiers),
                    "{:?} and {:?} share a key",
                    a.command,
                    b.command
                );
            }
        }
    }
}
