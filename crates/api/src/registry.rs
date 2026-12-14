//! Plugins register what they add; the registry is the checked, ordered result.

use core::fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ed_base::ActorId;
use ed_inline::{BlockStyle, Styles, TextBlock, TextStyle};
use ed_layout::{Layouts, Model};
use ed_model::{AttrKey, Document, KindId, Op, PropKey, RangeKind, Repair, Shape};

use crate::name::{Name, attr_key, kind_id, prop_key, range_kind};
use crate::schema::{AttrSpec, Content, NodeRule, NodeSpec, PropSpec, Schema, Scope, ValueRule, ValueType};
use crate::tx::{AnswerFn, CommandFn, FilterFn, NormaliseFn, StateInit};

pub trait Plugin: Send + Sync {
    /// Stable, namespaced id. Everything the plugin registers is tagged with it.
    fn id(&self) -> Name;

    /// Plugins that must be present. Their registrations come first.
    fn requires(&self) -> Vec<Name> {
        Vec::new()
    }

    /// Plugins whose registrations come first when they are present.
    fn after(&self) -> Vec<Name> {
        Vec::new()
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError>;
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RegisterError {
    DuplicatePlugin(Name),
    MissingDependency {
        plugin: Name,
        needs: Name,
    },
    /// These plugins wait on each other.
    Cycle(Vec<Name>),
    /// Two registrations of one kind of thing under the same name.
    DuplicateName {
        what: &'static str,
        name: Name,
        first: Name,
        second: Name,
    },
    /// Two different names with the same handle. Rename the newer one.
    HandleCollision {
        what: &'static str,
        first: Name,
        second: Name,
    },
    /// A content rule or scope names a node or group nobody registered.
    Unresolved {
        plugin: Name,
        name: Name,
    },
    /// A grid's cell kind must hold nodes and admit its child kind, which must hold text.
    BadGrid {
        plugin: Name,
        node: Name,
    },
    SecondRoot {
        first: Name,
        second: Name,
    },
}

struct Hook<F: ?Sized> {
    owner: Name,
    stage: i32,
    run: Arc<F>,
}

#[derive(Default)]
struct Build {
    nodes: BTreeMap<KindId, (Name, NodeSpec)>,
    attrs: BTreeMap<AttrKey, (Name, AttrSpec)>,
    props: BTreeMap<u32, (Name, PropSpec)>,
    ranges: BTreeMap<RangeKind, (Name, Name)>,
    root: Option<(Name, Name)>,
    followers: Vec<(Name, Name, Name)>,
    unsplit: Vec<Name>,
    untold: Vec<Name>,
    /// Each with the plugin that brought it and the command it is tried before.
    firsts: Vec<(Name, Name, Arc<CommandFn>)>,
    commands: BTreeMap<Name, (Name, Arc<CommandFn>)>,
    answers: BTreeMap<Name, (Name, Arc<AnswerFn>)>,
    filters: Vec<Hook<FilterFn>>,
    normalisers: Vec<Hook<NormaliseFn>>,
    states: Vec<(Name, Arc<StateInit>)>,
    layouts: BTreeMap<KindId, (Name, Name, Laid)>,
    labellers: Vec<Arc<ed_layout::LabelFn>>,
    through: Vec<Arc<ed_layout::ThroughFn>>,
    sheets: Vec<Arc<ed_layout::SheetFn>>,
    sections: Vec<Arc<ed_layout::SectionsFn>>,
    columns: Vec<Arc<ed_layout::ColumnsFn>>,
    loose: Vec<Arc<ed_layout::LooseFn>>,
    furniture: Vec<Arc<ed_layout::FurnishFn>>,
    rooms: Vec<Arc<ed_layout::RoomFn>>,
    stands: Vec<Arc<ed_layout::StandFn>>,
    asides: Vec<Arc<ed_layout::AsideFn>>,
    styles: Styles,
    said: crate::prose::Said,
}

/// How a kind of node is laid out, as its plugin said it.
enum Laid {
    Model(Model),
    /// In lines of text, starting from this look.
    Text(Box<(TextStyle, BlockStyle)>),
}

/// Handed to one plugin while it registers.
pub struct Registrar<'a> {
    plugin: Name,
    build: &'a mut Build,
}

impl fmt::Debug for Registrar<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registrar").field("plugin", &self.plugin).finish_non_exhaustive()
    }
}

/// `existing` is the owner and name already at this handle, if any.
fn clash(
    what: &'static str,
    existing: Option<(&Name, &Name)>,
    plugin: &Name,
    name: &Name,
) -> Result<(), RegisterError> {
    match existing {
        None => Ok(()),
        Some((owner, taken)) if taken == name => Err(RegisterError::DuplicateName {
            what,
            name: name.clone(),
            first: owner.clone(),
            second: plugin.clone(),
        }),
        Some((_, taken)) => {
            Err(RegisterError::HandleCollision { what, first: taken.clone(), second: name.clone() })
        }
    }
}

/// The owner of what no plugin brings.
pub const CORE: &str = "core";

impl Registrar<'_> {
    pub fn plugin(&self) -> &Name {
        &self.plugin
    }

    pub fn node(&mut self, spec: NodeSpec) -> Result<KindId, RegisterError> {
        let kind = kind_id(&spec.name);
        let existing = self.build.nodes.get(&kind).map(|(owner, spec)| (owner, &spec.name));
        clash("node", existing, &self.plugin, &spec.name)?;
        self.build.nodes.insert(kind, (self.plugin.clone(), spec));
        Ok(kind)
    }

    /// A new block made by splitting off the empty end of a block of kind `name` is of kind `next`: the
    /// paragraph after a title.
    pub fn followed_by(&mut self, name: &Name, next: &Name) {
        self.build.followers.push((self.plugin.clone(), name.clone(), next.clone()));
    }

    /// An attribute that belongs to the first half only when a block is split in two.
    pub fn stays_at_split(&mut self, attr: &Name) {
        self.build.unsplit.push(attr.clone());
    }

    /// An attribute that is no difference between two blocks that read the same, when two
    /// documents with no shared history are read against each other: the name a block is
    /// called by, the room a block keeps from the one before it.
    pub fn no_difference(&mut self, attr: &Name) {
        self.build.untold.push(attr.clone());
    }

    /// A first chance at another plugin's command, by its name: `run` is tried before the command and
    /// the command runs only if `run` had nothing to do. It must change nothing when it has nothing to
    /// do. Several run in the order they were given; one for a command nobody brings is never run.
    pub fn before<F>(&mut self, command: &Name, run: F)
    where
        F: Fn(&mut crate::Tx<'_>, &crate::Args) -> Result<crate::Applied, crate::CommandError>
            + Send
            + Sync
            + 'static,
    {
        self.build.firsts.push((self.plugin.clone(), command.clone(), Arc::new(run)));
    }

    /// Declare the kind of the document's root node. One plugin does this.
    pub fn root(&mut self, name: &Name) -> Result<(), RegisterError> {
        if let Some((first, _)) = &self.build.root {
            return Err(RegisterError::SecondRoot { first: first.clone(), second: self.plugin.clone() });
        }
        self.build.root = Some((self.plugin.clone(), name.clone()));
        Ok(())
    }

    pub fn attr(&mut self, spec: AttrSpec) -> Result<AttrKey, RegisterError> {
        let key = attr_key(&spec.name);
        let existing = self.build.attrs.get(&key).map(|(owner, spec)| (owner, &spec.name));
        clash("attribute", existing, &self.plugin, &spec.name)?;
        self.build.attrs.insert(key, (self.plugin.clone(), spec));
        Ok(key)
    }

    pub fn prop(&mut self, spec: PropSpec) -> Result<PropKey, RegisterError> {
        let key = prop_key(&spec.name, spec.inherits);
        let slot = prop_key(&spec.name, true).raw();
        let existing = self.build.props.get(&slot).map(|(owner, spec)| (owner, &spec.name));
        clash("text property", existing, &self.plugin, &spec.name)?;
        self.build.props.insert(slot, (self.plugin.clone(), spec));
        Ok(key)
    }

    /// A kind of anchored range: comment, lock, bookmark.
    pub fn range(&mut self, name: &Name) -> Result<RangeKind, RegisterError> {
        let kind = range_kind(name);
        let existing = self.build.ranges.get(&kind).map(|(owner, name)| (owner, name));
        clash("range", existing, &self.plugin, name)?;
        self.build.ranges.insert(kind, (self.plugin.clone(), name.clone()));
        Ok(kind)
    }

    pub fn command<F>(&mut self, name: &Name, run: F) -> Result<(), RegisterError>
    where
        F: Fn(&mut crate::Tx<'_>, &crate::Args) -> Result<crate::Applied, crate::CommandError>
            + Send
            + Sync
            + 'static,
    {
        if let Some((first, _)) = self.build.commands.get(name) {
            return Err(RegisterError::DuplicateName {
                what: "command",
                name: name.clone(),
                first: first.clone(),
                second: self.plugin.clone(),
            });
        }
        self.build.commands.insert(name.clone(), (self.plugin.clone(), Arc::new(run)));
        Ok(())
    }

    /// A question the application may ask about a document, which changes nothing.
    pub fn answer<F>(&mut self, name: &Name, answer: F) -> Result<(), RegisterError>
    where
        F: Fn(&Document, &crate::Args) -> Vec<crate::Told> + Send + Sync + 'static,
    {
        if let Some((first, _)) = self.build.answers.get(name) {
            return Err(RegisterError::DuplicateName {
                what: "question",
                name: name.clone(),
                first: first.clone(),
                second: self.plugin.clone(),
            });
        }
        self.build.answers.insert(name.clone(), (self.plugin.clone(), Arc::new(answer)));
        Ok(())
    }

    /// May refuse a local transaction after normalising. Lower stages run first.
    pub fn filter<F>(&mut self, stage: i32, run: F)
    where
        F: Fn(&crate::Tx<'_>) -> Result<(), Arc<str>> + Send + Sync + 'static,
    {
        self.build.filters.push(Hook { owner: self.plugin.clone(), stage, run: Arc::new(run) });
    }

    /// May add operations to a local transaction. Runs again until a whole round adds nothing.
    pub fn normaliser<F>(&mut self, stage: i32, run: F)
    where
        F: Fn(&mut crate::Tx<'_>) -> Result<(), crate::CommandError> + Send + Sync + 'static,
    {
        self.build.normalisers.push(Hook { owner: self.plugin.clone(), stage, run: Arc::new(run) });
    }

    /// How a kind of node is laid out. Any plugin may say so, once per kind; the node must be registered
    /// by the time every plugin has run.
    pub fn layout(&mut self, name: &Name, model: Model) -> Result<(), RegisterError> {
        self.laid(name, Laid::Model(model))
    }

    /// A kind of node that holds text is laid out in lines. `text` and `block` are the look it starts
    /// from; what plugins say with [`Registrar::text_style`] and its siblings changes it.
    pub fn text_layout(
        &mut self,
        name: &Name,
        text: TextStyle,
        block: BlockStyle,
    ) -> Result<(), RegisterError> {
        self.laid(name, Laid::Text(Box::new((text, block))))
    }

    /// A kind of node is a table, for whoever reads the document as prose: the function says its
    /// columns, rows and cells, and asks what it is handed for the prose inside each cell.
    pub fn grid<F>(&mut self, name: &Name, grid: F)
    where
        F: Fn(
                &ed_model::Node,
                ed_base::Au,
                &mut dyn FnMut(&Arc<ed_model::Node>, ed_base::Au) -> Vec<ed_inline::Piece>,
            ) -> Option<ed_inline::Grid>
            + Send
            + Sync
            + 'static,
    {
        self.build.said.grids.insert(kind_id(name), Arc::new(grid));
    }

    /// A node is a title of some level, counted from one, for whoever reads the document as prose
    /// or makes an outline of it.
    pub fn title<F>(&mut self, title: F)
    where
        F: Fn(&ed_model::Node) -> Option<u8> + Send + Sync + 'static,
    {
        self.build.said.titles.push(Arc::new(title));
    }

    /// What a block is, written out for a clipboard (`carried::write`), so that whoever puts
    /// copied content in can make it what it was.
    pub fn carries<F>(&mut self, carries: F)
    where
        F: Fn(&ed_model::Node) -> Option<String> + Send + Sync + 'static,
    {
        self.build.said.carries.push(Arc::new(carries));
    }

    /// What a block says of how it is set, written out for a page of this editor to read back
    /// where the block is put in again: `name=value` with `;` between.
    pub fn sets<F>(&mut self, sets: F)
    where
        F: Fn(&ed_model::Node) -> Option<String> + Send + Sync + 'static,
    {
        self.build.said.sets.push(Arc::new(sets));
    }

    /// Which of the children of one node are items of a list, and how each counts, for whoever
    /// reads the document as prose into a file that has lists of its own.
    pub fn lists<F>(&mut self, lists: F)
    where
        F: Fn(&[Arc<ed_model::Node>]) -> Vec<Option<ed_inline::Listed>> + Send + Sync + 'static,
    {
        self.build.said.lists.push(Arc::new(lists));
    }

    /// What is picked between two blocks of text, where it is not everything from one to the other:
    /// the cells of a table from one corner to another. Commands, the erase key, what is copied and
    /// what the pages show as picked all follow it.
    pub fn picks<F>(&mut self, picks: F)
    where
        F: Fn(&ed_model::Document, ed_model::NodeId, ed_model::NodeId) -> Option<crate::Picked>
            + Send
            + Sync
            + 'static,
    {
        self.build.said.picks.push(Arc::new(picks));
    }

    /// What one user's view may fold away by a name, and what of it then stays shown: a clause
    /// folded to its title. A fold is that view's alone: it is no part of the document, and the
    /// function only says which blocks the name means in the document as it stands (ADR 0064).
    pub fn folds<F>(&mut self, folds: F)
    where
        F: Fn(&ed_model::Document, &str) -> Option<crate::Fold> + Send + Sync + 'static,
    {
        self.build.said.folds.push(Arc::new(folds));
    }

    /// Stretches of text a plugin wants a colour laid behind on everyone's pages — what a comment is
    /// about, what a suggestion wrote and would take out — read from the document whenever it changes. No part of the document.
    pub fn lays_over<F>(&mut self, over: F)
    where
        F: Fn(&ed_model::Document) -> Vec<crate::Laid> + Send + Sync + 'static,
    {
        self.build.said.overs.push(Arc::new(over));
    }

    /// The notes written about stretches of text — comments — for whoever reads the document as
    /// prose: each from one place to another, who wrote it, its words.
    pub fn notes<F>(&mut self, notes: F)
    where
        F: Fn(&ed_model::Document) -> Vec<(ed_model::Anchor, ed_model::Anchor, Arc<str>, Arc<str>)>
            + Send
            + Sync
            + 'static,
    {
        self.build.said.notes.push(Arc::new(notes));
    }

    /// Where text with some properties leads, for whoever reads the document as prose.
    pub fn leads<F>(&mut self, link: F)
    where
        F: Fn(&ed_model::Props) -> Option<Arc<str>> + Send + Sync + 'static,
    {
        self.build.said.links.push(Arc::new(link));
    }

    /// Where a section's pages show their numbers, for whoever reads the document as prose
    /// (ADR 0068).
    pub fn section_numbers<F>(&mut self, numbers: F)
    where
        F: Fn(
                &ed_model::Document,
                Option<ed_model::NodeId>,
                &ed_layout::Geometry,
            ) -> Option<ed_inline::SectionNumbers>
            + Send
            + Sync
            + 'static,
    {
        self.build.said.numbers.push(Arc::new(numbers));
    }

    /// What stands at the head and the foot of every page, for whoever reads the document as prose.
    pub fn page_ends<F>(&mut self, ends: F)
    where
        F: Fn(&ed_model::Document, &ed_layout::Geometry) -> Vec<crate::Ended> + Send + Sync + 'static,
    {
        self.build.said.ends.push(Arc::new(ends));
    }

    /// Whether even pages have ends of their own, for whoever reads the document as prose.
    pub fn even_pages<F>(&mut self, even: F)
    where
        F: Fn(&ed_model::Document) -> bool + Send + Sync + 'static,
    {
        self.build.said.evens.push(Arc::new(even));
    }

    /// What the children of a node are labelled with, where that depends on the children before: the
    /// number of a list item. The function is handed the shown children of one node in order and answers
    /// with a label or none for each. It reads nodes, never pages.
    pub fn labels<F>(&mut self, label: F)
    where
        F: Fn(&[Arc<ed_model::Node>]) -> Vec<Option<Arc<str>>> + Send + Sync + 'static,
    {
        self.build.labellers.push(Arc::new(label));
    }

    /// Which tables are labelled through: what their cells hold is labelled as part of what holds
    /// the table, each cell of a row counting on from the same place and the row as far as its
    /// cell that went furthest (a contract's passages side by side in their languages).
    pub fn label_through<F>(&mut self, through: F)
    where
        F: Fn(&ed_model::Node) -> bool + Send + Sync + 'static,
    {
        self.build.through.push(Arc::new(through));
    }

    /// Something drawn on every page besides the document's content: the function is handed the page
    /// and adds to its list.
    pub fn furniture<F>(&mut self, furnish: F)
    where
        F: Fn(&ed_layout::Sheet<'_>, &mut ed_display::List) + Send + Sync + 'static,
    {
        self.build.furniture.push(Arc::new(furnish));
    }

    /// How much room what a plugin draws on every page needs at the top of the sheet and at its bottom:
    /// the text of every page starts below the first and ends above the second.
    pub fn room<F>(&mut self, room: F)
    where
        F: Fn(&ed_layout::Sheet<'_>) -> (ed_base::Au, ed_base::Au) + Send + Sync + 'static,
    {
        self.build.rooms.push(Arc::new(room));
    }

    /// Parts of the document that stand on every sheet outside the flow, laid out and placed: unlike
    /// furniture, which is only drawn, their text is clicked, written in and picked.
    pub fn stands<F>(&mut self, stand: F)
    where
        F: Fn(&ed_layout::Sheet<'_>) -> Vec<ed_layout::Stood> + Send + Sync + 'static,
    {
        self.build.stands.push(Arc::new(stand));
    }

    /// Blocks of the document that are set at the foot of the page a place in the text is on, and
    /// not where they are in the flow: the words of a note under the page its number is on. The
    /// function answers them in reading order, each with the place it belongs to.
    pub fn asides<F>(&mut self, aside: F)
    where
        F: Fn(&Document) -> Vec<ed_layout::Aside> + Send + Sync + 'static,
    {
        self.build.asides.push(Arc::new(aside));
    }

    /// What sheet a document asks for. The function is handed the document and the sheet it would be
    /// laid out on otherwise, and answers with the sheet to use; whatever is stored, the answer must be a
    /// sheet with room on it.
    pub fn sheet<F>(&mut self, sheet: F)
    where
        F: Fn(&ed_model::Document, ed_layout::Geometry) -> ed_layout::Geometry + Send + Sync + 'static,
    {
        self.build.sheets.push(Arc::new(sheet));
    }

    /// Where a document's sections start and what sheet and first page number each asks for: the
    /// function is handed the document and its own sheet (ADR 0068).
    pub fn sections<F>(&mut self, sections: F)
    where
        F: Fn(&ed_model::Document, ed_layout::Geometry) -> Vec<ed_layout::Section> + Send + Sync + 'static,
    {
        self.build.sections.push(Arc::new(sections));
    }

    /// A say in how many columns the text of a document's pages is set in, and the room between
    /// two of them. `None` leaves it to others; where nobody says, there is one column.
    pub fn columns<F>(&mut self, columns: F)
    where
        F: Fn(&ed_model::Document) -> Option<(usize, ed_base::Au)> + Send + Sync + 'static,
    {
        self.build.columns.push(Arc::new(columns));
    }

    /// A say in whether a document's pages end loosely — a line may stand alone at a page's
    /// foot or head: how pages ended where the document was written before.
    pub fn loose_ends<F>(&mut self, loose: F)
    where
        F: Fn(&ed_model::Document) -> bool + Send + Sync + 'static,
    {
        self.build.loose.push(Arc::new(loose));
    }

    /// What properties of text do to its look. Runs for every stretch of text with one set of properties.
    pub fn text_style<F>(&mut self, change: F)
    where
        F: Fn(&ed_model::Props, &mut TextStyle) + Send + Sync + 'static,
    {
        self.build.styles.text.push(Arc::new(change));
    }

    /// What a node's attributes do to the way its text is set as a block.
    pub fn block_style<F>(&mut self, change: F)
    where
        F: Fn(&ed_model::Node, &mut BlockStyle) + Send + Sync + 'static,
    {
        self.build.styles.block.push(Arc::new(change));
    }

    /// What a node's attributes do to the look its text starts from.
    pub fn node_text_style<F>(&mut self, change: F)
    where
        F: Fn(&ed_model::Node, &mut TextStyle) + Send + Sync + 'static,
    {
        self.build.styles.node_text.push(Arc::new(change));
    }

    fn laid(&mut self, name: &Name, laid: Laid) -> Result<(), RegisterError> {
        let kind = kind_id(name);
        if let Some((first, ..)) = self.build.layouts.get(&kind) {
            return Err(RegisterError::DuplicateName {
                what: "layout",
                name: name.clone(),
                first: first.clone(),
                second: self.plugin.clone(),
            });
        }
        self.build.layouts.insert(kind, (self.plugin.clone(), name.clone(), laid));
        Ok(())
    }

    pub fn state<F>(&mut self, init: F)
    where
        F: Fn(&ed_model::Document) -> Arc<dyn crate::PluginState> + Send + Sync + 'static,
    {
        self.build.states.push((self.plugin.clone(), Arc::new(init)));
    }
}

/// Dependencies first; among plugins that are ready, the one listed first.
fn order(plugins: &[Arc<dyn Plugin>]) -> Result<Vec<usize>, RegisterError> {
    let mut index: BTreeMap<Name, usize> = BTreeMap::new();
    for (at, plugin) in plugins.iter().enumerate() {
        if index.insert(plugin.id(), at).is_some() {
            return Err(RegisterError::DuplicatePlugin(plugin.id()));
        }
    }
    let mut waits: Vec<BTreeSet<usize>> = Vec::new();
    for plugin in plugins {
        let mut on = BTreeSet::new();
        for needs in plugin.requires() {
            let found = index
                .get(&needs)
                .ok_or(RegisterError::MissingDependency { plugin: plugin.id(), needs: needs.clone() })?;
            on.insert(*found);
        }
        on.extend(plugin.after().iter().filter_map(|name| index.get(name)));
        waits.push(on);
    }
    let mut placed: Vec<usize> = Vec::new();
    let mut done: BTreeSet<usize> = BTreeSet::new();
    while placed.len() < plugins.len() {
        let ready = waits.iter().enumerate().find(|(at, on)| !done.contains(at) && on.is_subset(&done));
        let Some((at, _)) = ready else {
            let stuck = plugins.iter().enumerate().filter(|(at, _)| !done.contains(at));
            return Err(RegisterError::Cycle(stuck.map(|(_, plugin)| plugin.id()).collect()));
        };
        done.insert(at);
        placed.push(at);
    }
    Ok(placed)
}

impl Build {
    /// The kinds a name stands for: the node of that name and every node in the group of that name.
    fn kinds(&self, plugin: &Name, name: &Name) -> Result<BTreeSet<KindId>, RegisterError> {
        let named = |(kind, (_, spec)): (&KindId, &(Name, NodeSpec))| {
            (spec.name == *name || spec.groups.contains(name)).then_some(*kind)
        };
        let found: BTreeSet<KindId> = self.nodes.iter().filter_map(named).collect();
        if found.is_empty() {
            return Err(RegisterError::Unresolved { plugin: plugin.clone(), name: name.clone() });
        }
        Ok(found)
    }

    fn scope(&self, plugin: &Name, scope: &Scope) -> Result<Option<BTreeSet<KindId>>, RegisterError> {
        let Scope::Only(names) = scope else {
            return Ok(None);
        };
        let mut kinds = BTreeSet::new();
        for name in names {
            kinds.extend(self.kinds(plugin, name)?);
        }
        Ok(Some(kinds))
    }

    fn node_rule(&self, owner: &Name, spec: &NodeSpec) -> Result<NodeRule, RegisterError> {
        let mut rule = NodeRule {
            name: spec.name.clone(),
            owner: owner.clone(),
            shape: Shape::Leaf,
            children: BTreeSet::new(),
            min: 0,
        };
        match &spec.content {
            Content::Leaf => {}
            Content::Text => rule.shape = Shape::Inline,
            Content::Blocks { children, min } => {
                rule.shape = Shape::Blocks;
                rule.min = *min;
                for name in children {
                    rule.children.extend(self.kinds(owner, name)?);
                }
            }
            Content::Grid { cell, child } => {
                let (cell, child) = (kind_id(cell), kind_id(child));
                let holds = |kind, content: fn(&Content) -> bool| {
                    self.nodes.get(&kind).is_some_and(|(_, spec)| content(&spec.content))
                };
                let admits = self.nodes.get(&cell).is_some_and(|(owner, spec)| match &spec.content {
                    Content::Blocks { children, .. } => children
                        .iter()
                        .any(|name| self.kinds(owner, name).is_ok_and(|kinds| kinds.contains(&child))),
                    _ => false,
                });
                if !admits || !holds(child, |content| *content == Content::Text) {
                    return Err(RegisterError::BadGrid { plugin: owner.clone(), node: spec.name.clone() });
                }
                rule.shape = Shape::Grid { cell, child };
            }
        }
        Ok(rule)
    }

    fn schema(&self) -> Result<Schema, RegisterError> {
        let mut schema = Schema { ranges: self.ranges.clone(), ..Schema::default() };
        for (kind, (owner, spec)) in &self.nodes {
            schema.nodes.insert(*kind, self.node_rule(owner, spec)?);
        }
        if let Some((owner, name)) = &self.root {
            let kind = kind_id(name);
            if !self.nodes.contains_key(&kind) {
                return Err(RegisterError::Unresolved { plugin: owner.clone(), name: name.clone() });
            }
            schema.root = Some(kind);
        }
        schema.unsplit = self.unsplit.iter().map(crate::name::attr_key).collect();
        schema.untold = self.untold.iter().map(crate::name::attr_key).collect();
        for (owner, name, next) in &self.followers {
            for name in [name, next] {
                if !self.nodes.contains_key(&kind_id(name)) {
                    return Err(RegisterError::Unresolved { plugin: owner.clone(), name: name.clone() });
                }
            }
            schema.followers.entry(kind_id(name)).or_insert_with(|| kind_id(next));
        }
        for (key, (owner, spec)) in &self.attrs {
            let on = self.scope(owner, &spec.on)?;
            let rule = ValueRule { name: spec.name.clone(), owner: owner.clone(), value: spec.value, on };
            schema.attrs.insert(*key, rule);
        }
        for (owner, spec) in self.props.values() {
            let on = self.scope(owner, &spec.on)?;
            let rule = ValueRule { name: spec.name.clone(), owner: owner.clone(), value: spec.value, on };
            schema.props.insert(prop_key(&spec.name, spec.inherits), rule);
        }
        Ok(schema)
    }
}

/// Everything a set of plugins registered, checked and in a fixed order.
pub struct Registry {
    schema: Schema,
    plugins: Vec<Name>,
    commands: BTreeMap<Name, (Name, Arc<CommandFn>)>,
    answers: BTreeMap<Name, (Name, Arc<AnswerFn>)>,
    filters: Vec<Hook<FilterFn>>,
    normalisers: Vec<Hook<NormaliseFn>>,
    states: Vec<(Name, Arc<StateInit>)>,
    layouts: Arc<Layouts>,
    styles: Arc<Styles>,
    said: crate::prose::Said,
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry").field("plugins", &self.plugins).finish_non_exhaustive()
    }
}

impl Registry {
    /// Register every plugin, dependencies first, and check the result as a whole.
    pub fn build(plugins: &[Arc<dyn Plugin>]) -> Result<Self, RegisterError> {
        let mut build = Build::default();
        // What every set of plugins has: a node may say it is not shown.
        let hidden =
            AttrSpec { name: Name::new(crate::HIDDEN), value: ValueType::Bool, on: Scope::Everywhere };
        build.attrs.insert(attr_key(&hidden.name), (Name::new(CORE), hidden));
        let mut names = Vec::new();
        for at in order(plugins)? {
            let Some(plugin) = plugins.get(at) else { continue };
            names.push(plugin.id());
            plugin.register(&mut Registrar { plugin: plugin.id(), build: &mut build })?;
        }
        let schema = build.schema()?;
        let styles = Arc::new(core::mem::take(&mut build.styles));
        let mut layouts = Layouts::new();
        layouts.hide_by(attr_key(&Name::new(crate::HIDDEN)));
        for (kind, (owner, name, laid)) in &build.layouts {
            if !schema.knows(*kind) {
                return Err(RegisterError::Unresolved { plugin: owner.clone(), name: name.clone() });
            }
            let model = match laid {
                Laid::Model(model) => model.clone(),
                Laid::Text(looks) => {
                    let (text, block) = &**looks;
                    build.said.texts.insert(*kind, (text.clone(), *block));
                    let styles = Arc::clone(&styles);
                    Model::Block(Arc::new(TextBlock { styles, text: text.clone(), block: *block }))
                }
            };
            layouts.insert(*kind, model);
        }
        for labeller in build.labellers.drain(..) {
            layouts.label(labeller);
        }
        for through in build.through.drain(..) {
            layouts.label_through(through);
        }
        for sheet in build.sheets.drain(..) {
            layouts.sheet(sheet);
        }
        for sections in build.sections.drain(..) {
            layouts.section(sections);
        }
        for columns in build.columns.drain(..) {
            layouts.column(columns);
        }
        for loose in build.loose.drain(..) {
            layouts.loose(loose);
        }
        for furnish in build.furniture.drain(..) {
            layouts.furnish(furnish);
        }
        for stand in build.stands.drain(..) {
            layouts.stand(stand);
        }
        for aside in build.asides.drain(..) {
            layouts.aside(aside);
        }
        for room in build.rooms.drain(..) {
            layouts.room(room);
        }
        for (name, (_, command)) in &mut build.commands {
            let firsts: Vec<(Name, Arc<CommandFn>)> = build
                .firsts
                .iter()
                .filter(|(_, of, _)| of == name)
                .map(|(owner, _, run)| (owner.clone(), Arc::clone(run)))
                .collect();
            if firsts.is_empty() {
                continue;
            }
            let base = Arc::clone(command);
            *command = Arc::new(move |tx: &mut crate::Tx<'_>, args: &crate::Args| {
                // A plugin that is kept quiet here has no first chance at anything.
                for (owner, first) in &firsts {
                    if !tx.hushes(owner) && first(tx, args)? == crate::Applied::Yes {
                        return Ok(crate::Applied::Yes);
                    }
                }
                base(tx, args)
            });
        }
        // Stable sorts: within a stage, plugin order and then registration order decide.
        build.filters.sort_by_key(|hook| hook.stage);
        build.normalisers.sort_by_key(|hook| hook.stage);
        Ok(Self {
            schema,
            plugins: names,
            commands: build.commands,
            answers: build.answers,
            filters: build.filters,
            normalisers: build.normalisers,
            states: build.states,
            layouts: Arc::new(layouts),
            styles,
            said: build.said,
        })
    }

    /// The look the text of a block starts from, before what its stretches say: what its kind and
    /// its own settings give it. Nothing for a node that is no block of text.
    pub fn starts_as(&self, node: &ed_model::Node) -> Option<ed_inline::TextStyle> {
        let (text, _) = self.said().texts.get(&node.kind())?;
        Some(self.styles().node_text(node, text))
    }

    pub(crate) fn said(&self) -> &crate::prose::Said {
        &self.said
    }

    /// The layout of every kind of node whose plugin brought one.
    pub fn layouts(&self) -> &Arc<Layouts> {
        &self.layouts
    }

    /// What the plugins said about how text looks.
    pub fn styles(&self) -> &Arc<Styles> {
        &self.styles
    }

    pub fn schema(&self) -> &Schema {
        &self.schema
    }

    /// Plugin ids in the order they registered.
    pub fn plugins(&self) -> &[Name] {
        &self.plugins
    }

    pub fn command(&self, name: &Name) -> Option<&CommandFn> {
        self.commands.get(name).map(|(_, run)| &**run)
    }

    /// The plugin that brings a command.
    pub fn owner_of(&self, command: &Name) -> Option<&Name> {
        self.commands.get(command).map(|(owner, _)| owner)
    }

    pub fn commands(&self) -> impl Iterator<Item = (&Name, &Name)> + '_ {
        self.commands.iter().map(|(name, (owner, _))| (name, owner))
    }

    /// What the plugin that answers this question says about the document; `None` for a question
    /// nobody answers.
    pub fn ask(&self, name: &Name, doc: &Document, args: &crate::Args) -> Option<Vec<crate::Told>> {
        self.ask_with_labels(name, doc, args, None)
    }

    /// As [`Self::ask`], using the labels of the current revision if a
    /// paginator has already numbered it. Plugin answers retain precedence.
    pub fn ask_with_labels(
        &self,
        name: &Name,
        doc: &Document,
        args: &crate::Args,
        labels: Option<&ed_layout::Labels>,
    ) -> Option<Vec<crate::Told>> {
        if let Some((_, answer)) = self.answers.get(name) {
            return Some(answer(doc, args));
        }
        // The outline is nobody's and everybody's: whatever any plugin calls a title is in it.
        (*name == Name::new(crate::TITLES)).then(|| self.titles(doc, labels))
    }

    /// Every question, with the plugin that answers it.
    pub fn questions(&self) -> impl Iterator<Item = (&Name, &Name)> + '_ {
        self.answers.iter().map(|(name, (owner, _))| (name, owner))
    }

    /// Filters in running order, each with the plugin that owns it.
    pub fn filters(&self) -> impl Iterator<Item = (&Name, &FilterFn)> + '_ {
        self.filters.iter().map(|hook| (&hook.owner, &*hook.run))
    }

    pub fn normalisers(&self) -> impl Iterator<Item = (&Name, &NormaliseFn)> + '_ {
        self.normalisers.iter().map(|hook| (&hook.owner, &*hook.run))
    }

    pub fn states(&self) -> impl Iterator<Item = (&Name, &StateInit)> + '_ {
        self.states.iter().map(|(owner, init)| (owner, &**init))
    }
}

/// How many rounds normalisers get before a transaction is refused, or a repair dropped, as never settling.
pub const ROUNDS: usize = 8;

impl Registry {
    /// Run every normaliser over `tx` until a whole round adds nothing. False if they never settle.
    pub fn normalise(&self, tx: &mut crate::Tx<'_>) -> Result<bool, crate::CommandError> {
        for _ in 0..ROUNDS {
            let before = tx.ops().len();
            for (_, normalise) in self.normalisers() {
                normalise(tx)?;
            }
            if tx.ops().len() == before {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The plugins' normalisers run by the server on each commit.
#[derive(Clone, Debug)]
pub struct CommitRepair(pub Arc<Registry>);

impl Repair for CommitRepair {
    fn repair(
        &self,
        actor: ActorId,
        before: &Document,
        after: &Document,
        ops: &[Op],
        counter: &mut u64,
    ) -> Vec<Op> {
        let mut tx = crate::Tx::at_commit(self.0.schema(), actor, before, after, ops, *counter);
        if !matches!(self.0.normalise(&mut tx), Ok(true)) {
            return Vec::new();
        }
        let built = tx.finish();
        *counter = built.counter;
        built.ops
    }
}
