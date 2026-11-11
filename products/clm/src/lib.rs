//! The contract editor's set of plugins. The only place the set is named.

use std::sync::Arc;

use ed_api::base::{ActorId, ElemId};
use ed_api::model::{Document, NodePos, Op, Shape};
use ed_api::{Name, Plugin, kind_id};

pub use ed_plugin_clause as clause;
pub use ed_plugin_document as document;
pub use ed_plugin_editing as editing;
pub use ed_plugin_field as field;
pub use ed_plugin_heading as heading;
pub use ed_plugin_image as image;
pub use ed_plugin_list as list;
pub use ed_plugin_marks as marks;
pub use ed_plugin_paragraph as paragraph;
pub use ed_plugin_rule as rule;
pub use ed_plugin_table as table;

pub fn plugins() -> Vec<Arc<dyn Plugin>> {
    vec![
        document::plugin(),
        paragraph::plugin(),
        heading::plugin(),
        list::plugin(),
        table::plugin(),
        marks::plugin(),
        image::plugin(),
        field::plugin(),
        clause::plugin(),
        rule::plugin(),
        editing::plugin(),
    ]
}

/// The actor whose ids an empty document is made of. No user is given this number.
pub const FOUNDER: u64 = 1;

/// A document with one empty paragraph. `None` never happens: the ids are small.
pub fn blank() -> Option<Document> {
    let founder = ActorId::new(FOUNDER);
    let (root, first) = (ElemId::new(founder, 1).ok()?, ElemId::new(founder, 2).ok()?);
    let doc = Document::new(root, kind_id(&Name::new(document::NODE)));
    let op = Op::InsertNode {
        id: first,
        kind: kind_id(&Name::new(paragraph::NODE)),
        shape: Shape::Inline,
        pos: NodePos::FirstIn(root),
    };
    Some(doc.apply(&op).ok()?.0)
}
