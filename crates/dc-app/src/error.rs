// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

//! The crate's error type: why a command could not be applied, a file could
//! not be opened or saved, or a typed value is not a length. The shell
//! shows the message in the status bar (functional spec, capability 58: "a
//! locked instance ... refuses every transform, and the status bar says
//! why").

use dc_geometry::GeometryError;
use dc_job::JobError;
use dc_project::{
    BitmapId, GroupId, InstanceId, LoadError, OperationId, PostProcessorError, SaveError, TabId,
    ToolId,
};

/// Why the app refused what it was asked.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    /// A transform named a locked instance (functional spec, capability
    /// 58). `names` are the locked instances', in selection order.
    #[error("{}", locked_text("shape", names))]
    Locked {
        /// The locked instances' names.
        names: Vec<String>,
    },
    /// A move or a resize named a locked picture (functional spec,
    /// capabilities 56 and 58). `names` are the locked bitmaps', in
    /// selection order.
    #[error("{}", locked_text("picture", names))]
    PictureLocked {
        /// The locked bitmaps' names.
        names: Vec<String>,
    },
    /// A stretch named a shape that scales evenly or not at all
    /// (capability 84).
    #[error("“{name}” scales evenly only: {reason}")]
    StretchRefused {
        /// The instance's name.
        name: String,
        /// Why it cannot be stretched.
        reason: &'static str,
    },
    /// A size was typed for a shape whose placement is not an even scale,
    /// so its sizes say nothing about it as it is placed.
    #[error("“{name}” is stretched: convert it to a path to edit its sizes")]
    Stretched {
        /// The instance's name.
        name: String,
    },
    /// **Make Unique** was asked of shapes none of which shares its
    /// definition (functional spec, capability 98).
    #[error("nothing selected is a linked copy")]
    NotLinked,
    /// A text's font is not on this computer, so the text cannot be
    /// laid out again (capability 91): its outline is kept.
    #[error("font “{name}” is not on this computer: choose another font, or add it")]
    FontMissing {
        /// The font, as a list names it.
        name: String,
    },
    /// A text that cannot be laid out, or a font file that cannot be
    /// read.
    #[error(transparent)]
    Text(#[from] dc_text::TextError),
    /// An array that is no array (functional spec, capability 98).
    #[error(transparent)]
    Array(#[from] crate::array::ArrayError),
    /// A shape was given no outline.
    #[error("a shape needs an outline")]
    EmptyOutline,
    /// A command that acts on a selection was given none.
    #[error("nothing is selected")]
    NothingSelected,
    /// A command was given nothing to change.
    #[error("nothing to change")]
    NothingToDo,
    /// A project was to go back to one side while something of it has a
    /// meaning only with two (two-sided functional spec, capability
    /// 155): nothing is deleted silently.
    #[error("{0}")]
    KeepsTwoSides(KeepsTwoSides),
    /// An operation was to move to a side of a project that has one.
    #[error("the project has one side: set Sides to Two on the Stock step first")]
    OneSided,
    /// The project has no instance with this id.
    #[error("the project has no shape `{id}`")]
    UnknownInstance {
        /// The id that was named.
        id: InstanceId,
    },
    /// An instance names a definition the project does not have.
    #[error("shape `{instance}` has no definition `{definition}`")]
    UnknownDefinition {
        /// The instance.
        instance: InstanceId,
        /// The definition it names.
        definition: dc_project::DefinitionId,
    },
    /// The project has no operation with this id.
    #[error("the project has no operation `{id}`")]
    UnknownOperation {
        /// The id that was named.
        id: OperationId,
    },
    /// The project has no tool with this id.
    #[error("the project has no tool `{id}`")]
    UnknownTool {
        /// The id that was named.
        id: ToolId,
    },
    /// The project has no tab with this id.
    #[error("the project has no tab `{id}`")]
    UnknownTab {
        /// The id that was named.
        id: TabId,
    },
    /// The project has no bitmap with this id.
    #[error("the project has no picture `{id}`")]
    UnknownBitmap {
        /// The id that was named.
        id: BitmapId,
    },
    /// The project has no group with this id.
    #[error("the project has no group `{0}`")]
    UnknownGroup(GroupId),
    /// Something was added under an id the project already uses.
    #[error("the project already has {kind} `{id}`")]
    DuplicateId {
        /// What was added: "a tool", "an operation", "a tab".
        kind: &'static str,
        /// The id.
        id: String,
    },
    /// A tool an operation uses cannot be removed (functional spec,
    /// capability 63).
    #[error("tool “{tool}” is used by {}", operations_text(operations))]
    ToolInUse {
        /// The tool's name.
        tool: String,
        /// The operations that use it, in project order.
        operations: Vec<String>,
    },
    /// A position in the operation list that does not exist.
    #[error("position {index} is past the end of the {len} operations")]
    IndexOutOfRange {
        /// The position asked for.
        index: usize,
        /// How many operations there are.
        len: usize,
    },
    /// A number that cannot be stored: not finite, or out of the field's
    /// range (a negative margin). `dc_project::load` rejects such values
    /// at its boundary, so the app rejects them at its own.
    #[error("`{field}` cannot be {value}")]
    InvalidValue {
        /// The field, as the file names it.
        field: &'static str,
        /// The value.
        value: f64,
    },
    /// A transform that cannot place a shape: zero scale, or not finite.
    #[error("the transform collapses the shape and cannot be applied")]
    SingularTransform,
    /// A typed value is not a length or a feed rate (functional spec,
    /// capability 53). `reason` is `dc_project::units_input`'s message,
    /// which says what would be accepted.
    #[error("{reason}")]
    NotAQuantity {
        /// What was typed.
        text: String,
        /// Why it was refused.
        reason: String,
    },
    /// An operation's field cannot hold the value an editor row built:
    /// the record has no such path, or the file's reader refuses the
    /// result (capability 66).
    #[error("`{field}` cannot be set: {reason}")]
    FieldRefused {
        /// The key path.
        field: String,
        /// The reader's reason.
        reason: String,
    },
    /// The import sheet's *Import* is disabled: `reason` is what the sheet
    /// shows (the importer's refusal, or nothing to import).
    #[error("{reason}")]
    NotImportable {
        /// Why the drawing cannot be imported with these options.
        reason: String,
    },
    /// A change was asked while an operation's targets are being edited
    /// (functional spec, capability 67: "nothing else can be selected or
    /// moved"): *Done* or *Cancel* comes first.
    #[error("finish editing the targets first: Done or Cancel")]
    EditingTargets,
    /// A model was asked to be what only a drawn shape can be (phase 7
    /// functional spec, capability 154): its nodes edited, its outline
    /// offset, joined, filleted or used in a boolean. The message is
    /// validation's own for a model in a shape's command
    /// ([`dc_project::Problem::ModelInShapeCommand`]).
    #[error("{0}")]
    ModelShape(Box<dc_project::Problem>),
    /// A model's tab cannot stand where it was asked (two-sided
    /// functional spec, capability 163; slice 34).
    #[error("{0}")]
    ModelTab(ModelTabRefusal),
    /// A Profile's tabs and a model's tabs were given one width together:
    /// they are edited apart, since they have different settings.
    #[error(
        "a Profile's tabs and a model's tabs are sized apart: select tabs of one kind to change their width"
    )]
    MixedTabs,
    /// *Fit stock to shapes* with no visible shape to fit round.
    #[error("there are no visible shapes to fit the stock to")]
    NoShapes,
    /// Placing a shape failed in `dc-geometry`.
    #[error(transparent)]
    Geometry(#[from] GeometryError),
    /// A `dc-job` step refused: placing tabs, usually.
    #[error(transparent)]
    Job(#[from] JobError),
    /// A post-processor id names no bundled definition.
    #[error(transparent)]
    PostProcessor(#[from] PostProcessorError),
    /// The bytes being opened are not a project.
    #[error(transparent)]
    Load(#[from] LoadError),
    /// The project could not be serialized.
    #[error(transparent)]
    Save(#[from] SaveError),
    /// The tool library refused a change: an invalid value, a taken name
    /// or an unknown tool (capability 64a).
    #[error(transparent)]
    Library(#[from] dc_library::LibraryError),
}

/// What keeps a project two-sided (capability 155): the first of these
/// it has, in the order validation names them
/// (`bottom_side_in_one_sided`).
#[derive(Debug, Clone, PartialEq)]
pub enum KeepsTwoSides {
    /// An operation is on the bottom side.
    BottomOperation {
        /// Its name.
        name: String,
    },
    /// A surface operation's *Past the edge line* is not 0.
    PastEdge {
        /// Its name.
        name: String,
    },
    /// A Profile's tab is on the bottom side.
    BottomTab,
    /// A model has a tab.
    ModelTab,
}

impl std::fmt::Display for KeepsTwoSides {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BottomOperation { name } => write!(
                f,
                "“{name}” is on the bottom side: move it to the top side, or delete it"
            ),
            Self::PastEdge { name } => write!(
                f,
                "“{name}” has Past the edge line set, which only two sides read: set it to 0"
            ),
            Self::BottomTab => f.write_str("a tab is on the bottom side: delete it"),
            Self::ModelTab => {
                f.write_str("a model has tabs, which only two sides leave: delete them")
            }
        }
    }
}

impl CommandError {
    /// The refusal as the control it concerns says it, marked with it
    /// (phase 7 review, `h7`): a [`CommandError::FieldRefused`]'s reason
    /// alone, since the row's label already names the field, and its key
    /// path (`boundary.shapes.keep_out`) is the file's word, not the
    /// window's; every other refusal as [`std::fmt::Display`] says it.
    #[must_use]
    pub fn at_field(&self) -> String {
        match self {
            Self::FieldRefused { reason, .. } => reason.clone(),
            other => other.to_string(),
        }
    }
}

/// `shape “A” is locked` or `shapes “A” and “B” are locked`, for a `what`
/// of `shape`; a picture's the same.
fn locked_text(what: &str, names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("“{n}”")).collect();
    match quoted.as_slice() {
        [] => "the selection is locked".to_owned(),
        [one] => format!("{what} {one} is locked"),
        _ => format!("{what}s {} are locked", join_and(&quoted)),
    }
}

/// `“A”` or `“A” and “B”` or `“A”, “B” and “C”`.
fn operations_text(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("“{n}”")).collect();
    join_and(&quoted)
}

fn join_and(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_message_names_the_shapes() {
        let one = CommandError::Locked {
            names: vec!["Oval".into()],
        };
        assert_eq!(one.to_string(), "shape “Oval” is locked");
        let two = CommandError::Locked {
            names: vec!["Oval".into(), "Star".into()],
        };
        assert_eq!(two.to_string(), "shapes “Oval” and “Star” are locked");
        let pictures = CommandError::PictureLocked {
            names: vec!["portrait".into(), "frame".into()],
        };
        assert_eq!(
            pictures.to_string(),
            "pictures “portrait” and “frame” are locked"
        );
    }

    /// A field's refusal is said at the field (phase 7 review, `h7`):
    /// the reason alone, since the row already names the field; the
    /// file's key path stays in the CLI's words.
    #[test]
    fn a_refusal_said_at_its_field_does_not_name_the_field() {
        let refused = CommandError::FieldRefused {
            field: "boundary.shapes.keep_out".into(),
            reason: "“scratch” has an open path".into(),
        };
        assert_eq!(refused.at_field(), "“scratch” has an open path");
        assert!(refused.to_string().contains("boundary.shapes.keep_out"));
        let other = CommandError::EditingTargets;
        assert_eq!(other.at_field(), other.to_string());
    }

    #[test]
    fn tool_in_use_message_lists_the_operations() {
        let error = CommandError::ToolInUse {
            tool: "1/4 end mill".into(),
            operations: vec!["Panel".into(), "Square recess".into(), "Cut out".into()],
        };
        assert_eq!(
            error.to_string(),
            "tool “1/4 end mill” is used by “Panel”, “Square recess” and “Cut out”"
        );
    }
}

/// Why a model's tab cannot stand where it was asked (two-sided
/// functional spec, capability 163): [`CommandError::ModelTab`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelTabRefusal {
    /// The project is cut from one side, where a model has no tabs of its
    /// own: a Profile's tabs hold it.
    OneSided,
    /// The instance places a drawn shape, not a model.
    NotAModel {
        /// The instance's name.
        name: String,
    },
    /// The instance's definition has no such outline.
    NoOutline {
        /// The instance's name.
        name: String,
        /// The outline asked for.
        profile: usize,
    },
    /// The outline is the edge of a hole in the model.
    OnHole {
        /// The instance's name.
        name: String,
    },
}

impl std::fmt::Display for ModelTabRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OneSided => f.write_str(
                "a model's tab is for a project cut from two sides: set Sides to Two on the Stock step, or give the Profile that cuts the part out tabs",
            ),
            Self::NotAModel { name } => write!(
                f,
                "“{name}” is a drawn shape, not a model: its tabs are a Profile's"
            ),
            Self::NoOutline { name, profile } => {
                write!(f, "“{name}” has no outline {profile}")
            }
            Self::OnHole { name } => write!(
                f,
                "that is the edge of a hole in “{name}”: a model's tab stands on its outer edge, where the cut round it is"
            ),
        }
    }
}
