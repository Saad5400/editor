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
pub use ed_plugin_languages as languages;
pub use ed_plugin_list as list;
pub use ed_plugin_marks as marks;
pub use ed_plugin_note as note;
pub use ed_plugin_paragraph as paragraph;
pub use ed_plugin_paste as paste;
pub use ed_plugin_quote as quote;
pub use ed_plugin_rule as rule;
pub use ed_plugin_suggest as suggest;
pub use ed_plugin_table as table;

/// The plugin of the keys that push a block in and out: the tab key at the start of a paragraph or
/// a title, or with several blocks picked, moves them a step in from where their lines start, and
/// with shift a step out. It has its say after lists and tables have had theirs: an item of a list
/// goes a level deeper, a cell gives the caret to the next, and a tab inside a line is a tab.
pub mod indent {
    use std::sync::Arc;

    use ed_api::base::Au;
    use ed_api::model::AttrValue;
    use ed_api::{Applied, CommandError, Name, Plugin, RegisterError, Registrar, Tx, attr_key, kind_id};

    use super::{editing, heading, list, paragraph, table};

    pub const ID: &str = "indent";
    /// How far one press moves a block, and how many steps a block goes in at most.
    pub const STEP: Au = Au::points(24);
    pub const DEEPEST: i64 = 7;

    fn shift(tx: &mut Tx<'_>, by: i64) -> Result<Applied, CommandError> {
        let Some((node, at)) = tx.head() else {
            return Ok(Applied::NotApplicable);
        };
        let spans = tx.spans();
        // In from the start of a block only, or with more than one block picked; out from anywhere.
        let several = spans.len() > 1;
        if by > 0 && !several && (at != 0 || spans.iter().any(|(_, from, to)| to > from)) {
            return Ok(Applied::NotApplicable);
        }
        let (plain, title) = (kind_id(&Name::new(paragraph::NODE)), kind_id(&Name::new(heading::NODE)));
        let key = attr_key(&Name::new(paragraph::INDENT_START));
        let step = i64::from(STEP.0);
        let blocks = if several { tx.blocks() } else { vec![node] };
        let mut moved = false;
        for block in blocks {
            let Some(found) = tx.doc().node(block).filter(|found| [plain, title].contains(&found.kind()))
            else {
                continue;
            };
            let now = match found.attr(key) {
                Some(AttrValue::Int(now)) => (*now).max(0),
                _ => 0,
            };
            // A block set in by hand between two steps goes to the next step, in or out.
            let steps = if by > 0 {
                now.div_euclid(step)
            } else {
                now.saturating_add(step).saturating_sub(1).div_euclid(step)
            };
            let next = steps.saturating_add(by).clamp(0, DEEPEST).saturating_mul(step);
            if next != now {
                tx.set_attr(block, key, Some(next).filter(|next| *next > 0).map(AttrValue::Int))?;
                moved = true;
            }
        }
        // At a block's start the key is this plugin's also where the block can go no further in:
        // no tab is written there.
        Ok(if moved || by > 0 { Applied::Yes } else { Applied::NotApplicable })
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct Indent;

    pub fn plugin() -> Arc<dyn Plugin> {
        Arc::new(Indent)
    }

    impl Plugin for Indent {
        fn id(&self) -> Name {
            Name::new(ID)
        }

        fn requires(&self) -> Vec<Name> {
            [editing::ID, heading::ID, list::ID, paragraph::ID, table::ID].map(Name::new).to_vec()
        }

        fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
            r.before(&Name::new(editing::TAB), |tx, _| shift(tx, 1));
            r.before(&Name::new(editing::BACK_TAB), |tx, _| shift(tx, -1));
            Ok(())
        }
    }
}

/// The looks of a field's words — what a contract's writer sets for a field in its own panel,
/// with nothing picked: `set-field-looks` with the field's `id` and any of the looks `set-looks`
/// takes; a look said as nothing, or as no, is taken away, one not said stays.
pub mod field_looks {
    use std::sync::Arc;

    use ed_api::model::AttrValue;
    use ed_api::{Applied, Args, CommandError, Name, Plugin, RegisterError, Registrar, Tx};

    use crate::{field, marks};

    pub const ID: &str = "field-looks";
    pub const SET_FIELD_LOOKS: &str = "set-field-looks";

    fn set(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
        let Some(AttrValue::Str(id)) = args.get("id") else {
            return Err(CommandError::BadArg(Arc::from("id")));
        };
        let mut looks = Vec::new();
        for name in marks::LOOKS {
            let value = match args.get(name) {
                None => continue,
                Some(AttrValue::Null | AttrValue::Bool(false)) => None,
                Some(value) if marks::admits(name, value) => Some(value.clone()),
                Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
            };
            looks.push((ed_api::prop_key(&Name::new(name), true), value));
        }
        let Some((node, from, to)) = field::find(tx.doc(), id).filter(|_| !looks.is_empty()) else {
            return Ok(Applied::NotApplicable);
        };
        tx.set_props(node, from, to, looks)?;
        Ok(Applied::Yes)
    }

    #[derive(Clone, Copy, Debug, Default)]
    pub struct FieldLooks;

    pub fn plugin() -> Arc<dyn Plugin> {
        Arc::new(FieldLooks)
    }

    impl Plugin for FieldLooks {
        fn id(&self) -> Name {
            Name::new(ID)
        }

        fn requires(&self) -> Vec<Name> {
            [field::ID, marks::ID].map(Name::new).to_vec()
        }

        fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
            r.command(&Name::new(SET_FIELD_LOOKS), set)
        }
    }
}

/// The lines of a table that says no colour of its own: the old page's light grey.
pub const TABLE_LINES: ed_api::display::Color = ed_api::display::Color(0xE5E7_EBFF);

pub fn plugins() -> Vec<Arc<dyn Plugin>> {
    vec![
        document::plugin(),
        paragraph::plugin(),
        heading::plugin(),
        list::plugin(),
        table::plugin_lined(TABLE_LINES),
        languages::plugin(),
        marks::plugin(),
        image::plugin(),
        field::plugin(),
        clause::plugin(),
        rule::plugin(),
        quote::plugin(),
        note::plugin(),
        suggest::plugin(),
        comment::plugin(),
        editing::plugin(),
        paste::plugin(),
        indent::plugin(),
        field_looks::plugin(),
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
    /// One who reads the contract and writes comments about it: their own comments and answers,
    /// which they may change and take away, and nothing else.
    Commenter,
}

/// Whether an operation is about comments of the actor's own and nothing else: writing one, changing
/// its words, taking it away.
fn comments(actor: ActorId, op: &Op, state: &Document) -> bool {
    let kind = ed_api::range_kind(&Name::new(comment::RANGE));
    let own = |id: ElemId| id.actor() == actor && state.range(id).is_some_and(|range| range.kind == kind);
    match op {
        Op::PutRange { id, kind: made, .. } => *made == kind && id.actor() == actor,
        Op::SetRangeData { id, .. } => own(*id),
        // Taken away: every id named is a comment of their own, a few at a time.
        Op::Delete { elems, .. } => {
            let named: Vec<_> = elems.iter().collect();
            let few = named.iter().map(|range| range.end.saturating_sub(range.start)).sum::<u64>() <= 64;
            few && !named.is_empty()
                && named.iter().all(|range| {
                    (range.start..range.end).all(|counter| ElemId::new(range.actor, counter).is_ok_and(own))
                })
        }
        _ => false,
    }
}

impl Seat {
    /// The seat of a name, as the application writes it into a pass: `owner`, `editor`, `suggester`,
    /// `commenter`, `reader`, or `party:` and the party's name.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "owner" => Self::Writer(Role::Owner),
            "editor" => Self::Writer(Role::Editor),
            "suggester" => Self::Writer(Role::Suggester),
            "reader" => Self::Writer(Role::Reader),
            "commenter" => Self::Commenter,
            _ => Self::Party(Arc::from(name.strip_prefix("party:").filter(|party| !party.is_empty())?)),
        })
    }

    pub fn allows(&self, actor: ActorId, op: &Op, state: &Document) -> bool {
        match self {
            Self::Writer(role) => Rules::new(*role, None).allows(actor, op, state),
            Self::Party(party) => field::fills(op, state, party),
            Self::Commenter => comments(actor, op, state),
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
    blank_by(FOUNDER)
}

/// As [`blank`], its paragraph written by whoever is said: two documents started apart, each
/// by a writer of its own, name their first blocks apart.
pub fn blank_by(founder: u64) -> Option<Document> {
    let founder = ActorId::new(founder);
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
