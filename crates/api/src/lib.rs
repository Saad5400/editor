//! What a plugin sees: names and handles, schema rules, the registrar, commands and hooks.
//! Names no node type.

mod name;
mod registry;
mod schema;
mod tx;

/// What a plugin needs to lay its nodes out.
pub use ed_layout as layout;
pub use name::{Name, attr_key, kind_id, prop_key, range_kind};
pub use registry::{CommitRepair, Plugin, ROUNDS, RegisterError, Registrar, Registry};
pub use schema::{AttrSpec, Content, NodeSpec, Problem, PropSpec, Schema, Scope, ValueType};
pub use tx::{
    Applied, Args, Built, Change, CommandError, CommandFn, FilterFn, NormaliseFn, Origin, PluginState,
    Selection, StateInit, Touched, Tx,
};
