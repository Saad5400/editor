//! The contract editor's set of plugins. The only place the set is named.

use std::sync::Arc;

use std::collections::BTreeMap;

use ed_api::base::{ActorId, ElemId};
use ed_api::model::{AllowAll, Document, NodePos, Op, Policy, Role, Rules, Shape};
use ed_api::{Name, Plugin, kind_id};

pub use ed_plugin_clause as clause;
pub use ed_plugin_comment as comment;
pub use ed_plugin_document as document;
pub use ed_plugin_editing as editing;
pub use ed_plugin_field as field;
pub use ed_plugin_heading as heading;
pub use ed_plugin_image as image;
pub use ed_plugin_list as list;
pub use ed_plugin_marks as marks;
pub use ed_plugin_paragraph as paragraph;
pub use ed_plugin_rule as rule;
pub use ed_plugin_suggest as suggest;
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
        suggest::plugin(),
        comment::plugin(),
        editing::plugin(),
    ]
}

/// A seat in a contract's room: what its holder may do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Seat {
    /// One of those who write the contract, with a role of the core.
    Writer(Role),
    /// A party, by the name the fields know it by: it fills its own fields and does nothing else, as
    /// a party does when signing.
    Party(Arc<str>),
}

impl Seat {
    /// The seat of a name, as the application writes it into a pass: `owner`, `editor`, `suggester`,
    /// `reader`, or `party:` and the party's name.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "owner" => Self::Writer(Role::Owner),
            "editor" => Self::Writer(Role::Editor),
            "suggester" => Self::Writer(Role::Suggester),
            "reader" => Self::Writer(Role::Reader),
            _ => Self::Party(Arc::from(name.strip_prefix("party:").filter(|party| !party.is_empty())?)),
        })
    }

    pub fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        match self {
            Self::Writer(role) => Rules::new(*role, None).allows(actor, op, state),
            Self::Party(party) => field::fills(op, state, party),
        }
    }
}

/// Whether there is a seat of this name.
pub fn seat_known(name: &str) -> bool {
    Seat::named(name).is_some()
}

/// Whether the holder of the seat of this name may apply an operation. A name that is no seat's
/// allows nothing.
pub fn seat_allows(name: &str, actor: ActorId, op: &Op, state: &Document) -> bool {
    Seat::named(name).is_some_and(|seat| seat.allows(actor, op, state))
}

/// Whether the holder of the seat of this name may make a contract out of another and take one away:
/// the owner alone.
pub fn seat_keeps(name: &str) -> bool {
    Seat::named(name) == Some(Seat::Writer(Role::Owner))
}

/// What the holder of the seat of this name may do, for their own editor to refuse the rest at once.
/// No name is the seat of a server without a door, where everyone does everything; a name that is no
/// seat's allows nothing.
pub fn seated(name: &str) -> Arc<dyn Policy> {
    if name.is_empty() {
        return Arc::new(AllowAll);
    }
    Arc::new(Seats::new(Seat::named(name).unwrap_or(Seat::Writer(Role::Reader))))
}

/// Who sits where in a contract: each actor's seat, and the seat of everyone else.
#[derive(Clone, Debug)]
pub struct Seats {
    others: Seat,
    seated: BTreeMap<ActorId, Seat>,
}

impl Seats {
    pub fn new(others: Seat) -> Self {
        Self { others, seated: BTreeMap::new() }
    }

    #[must_use]
    pub fn with(mut self, actor: ActorId, seat: Seat) -> Self {
        self.seated.insert(actor, seat);
        self
    }
}

impl Policy for Seats {
    fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        self.seated.get(&actor).unwrap_or(&self.others).allows(actor, op, state)
    }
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
