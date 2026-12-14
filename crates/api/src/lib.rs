//! What a plugin sees: names and handles, schema rules, the registrar, commands and hooks.
//! Names no node type.

pub mod carried;
mod name;
mod prose;
mod registry;
mod schema;
mod tx;

/// Ids and lengths.
pub use ed_base as base;
/// What a plugin's nodes may draw.
pub use ed_display as display;
/// What a plugin needs to say how its text looks.
pub use ed_inline as inline;
/// What a plugin needs to lay its nodes out.
pub use ed_layout as layout;
/// The document a plugin reads and changes.
pub use ed_model as model;
pub use name::{Name, attr_key, kind_id, prop_key, range_kind};
pub use prose::{
    CarriesFn, EndPages, Ended, EndsFn, Fold, FoldsFn, GridFn, Laid, Landmarks, LinkFn, ListsFn, NotesFn,
    OverFn, Picked, PicksFn, Stands, TITLES, TitleFn, starts_at_right,
};
pub use registry::{CORE, CommitRepair, Plugin, ROUNDS, RegisterError, Registrar, Registry};
pub use schema::{AttrSpec, Content, NodeSpec, Problem, PropSpec, Schema, Scope, ValueType};
pub use tx::{
    AnswerFn, Applied, Args, Built, Change, CommandError, CommandFn, FilterFn, HIDDEN, NormaliseFn, Origin,
    PluginState, Selection, StateInit, Told, Touched, Tx, is_hidden, picked_spans, text_blocks,
    text_blocks_and, text_nodes, text_nodes_and, text_nodes_around, text_within,
};
