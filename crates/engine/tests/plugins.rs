//! The plugin layer against toy plugins whose names change with every case.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "test code"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::{
    Applied, Args, AttrSpec, CommandError, CommitRepair, Content, Name, NodeSpec, Plugin, Problem,
    RegisterError, Registry, Scope, Told, ValueType, attr_key, kind_id,
};
use ed_base::{ActorId, ElemId};
use ed_engine::{Editor, Ran, Replica};
use ed_model::{AllowAll, AttrValue, Body, Document, Fail, NodePos, Op, Policy, Role, Rules, Shape, Txn};
use ed_sync::Sequencer;
use ed_testkit::{
    Counted, Names, TITLE_MAX, Toy, blank, handles, level_key, plugins, text_blocks, visible_chars,
};
use proptest::prelude::*;
use proptest::sample::Index;

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn int(value: usize) -> AttrValue {
    AttrValue::Int(value as i64)
}

fn text(value: &str) -> AttrValue {
    AttrValue::Str(Arc::from(value))
}

fn allow_all() -> Arc<dyn Policy> {
    Arc::new(AllowAll)
}

struct World {
    names: Names,
    registry: Arc<Registry>,
    /// Whether the server repairs commits.
    repairs: bool,
    server: Sequencer,
    editors: Vec<Editor>,
    queues: Vec<Vec<Txn>>,
}

impl World {
    fn new(seed: u64, editors: usize) -> Self {
        Self::with(seed, editors, Vec::new(), &allow_all())
    }

    /// The toy plugins plus `extra`, with every editor under `policy`.
    fn with(seed: u64, editors: usize, extra: Vec<Arc<dyn Plugin>>, policy: &Arc<dyn Policy>) -> Self {
        Self::build(seed, editors, extra, policy, true)
    }

    /// `repair` is whether the server repairs commits with the plugins' normalisers.
    fn build(
        seed: u64,
        editors: usize,
        extra: Vec<Arc<dyn Plugin>>,
        policy: &Arc<dyn Policy>,
        repair: bool,
    ) -> Self {
        let names = Names::new(seed);
        let mut all = plugins(&names);
        all.extend(extra);
        let registry = Arc::new(Registry::build(&all).unwrap());
        let doc = blank(&names, id(1, 1), id(1, 2)).unwrap();
        let mut server = Sequencer::new(doc.clone(), Arc::new(AllowAll));
        if repair {
            server = server.with_repair(ActorId::new(2), 1, Arc::new(CommitRepair(Arc::clone(&registry))));
        }
        let editor = |index: usize| {
            let replica = Replica::new(ActorId::new(10 + index as u64), doc.clone(), 0, Arc::clone(policy));
            Editor::new(Arc::clone(&registry), replica, 1)
        };
        let all = (0..editors).map(editor).collect();
        Self { names, registry, repairs: repair, server, editors: all, queues: vec![Vec::new(); editors] }
    }

    fn caret(&mut self, at: usize, block: usize, offset: usize) {
        let name = self.names.caret.clone();
        self.run(at, &name, &Args::new().with("block", int(block)).with("offset", int(offset))).unwrap();
    }

    fn pick(&mut self, at: usize, from: usize, to: usize) {
        let name = self.names.pick.clone();
        let args = Args::new().with("block", int(0)).with("from", int(from)).with("to", int(to));
        self.run(at, &name, &args).unwrap();
    }

    fn type_text(&mut self, at: usize, typed: &str) -> Result<Ran, CommandError> {
        let name = self.names.type_text.clone();
        self.run(at, &name, &Args::new().with("text", text(typed)))
    }

    fn problems(&self, doc: &Document) -> Vec<Problem> {
        self.registry.schema().problems(doc)
    }

    /// Run a command on one editor and check everything the layer promises about one run.
    fn run(&mut self, at: usize, name: &Name, args: &Args) -> Result<Ran, CommandError> {
        let editor = &mut self.editors[at];
        let before = editor.view().clone();
        let (counter, selection) = (editor.session().counter(), editor.selection());
        let can = editor.can(name, args);
        assert_eq!(editor.view().state_hash(), before.state_hash(), "asking changed the document");
        assert_eq!(editor.session().counter(), counter, "asking used ids");
        let result = editor.run(name, args);
        let same = editor.view().state_hash() == before.state_hash();
        match &result {
            Ok(Ran::Sent(txn)) => {
                assert!(can, "ran although `can` said no");
                assert!(!same, "sent a transaction that changed nothing");
                self.queues[at].push(txn.clone());
            }
            Ok(Ran::Selected) => {
                assert!(can && same);
                assert_ne!(editor.selection(), selection);
            }
            Ok(Ran::NotApplicable) | Err(_) => {
                assert!(!can, "`can` said yes to {result:?}");
                assert!(same, "a refused command changed the document");
                assert_eq!(editor.session().counter(), counter, "a refused command used ids");
                assert_eq!(editor.selection(), selection, "a refused command moved the selection");
            }
        }
        let editor = &self.editors[at];
        let old = self.registry.schema().problems(&before);
        for problem in self.problems(editor.view()) {
            assert!(old.iter().any(|old| problem.excused_by(old)), "the command left {problem:?}");
        }
        self.check(at);
        result
    }

    fn undo(&mut self, at: usize) {
        let txn = self.editors[at].undo().unwrap();
        self.queues[at].push(txn);
        self.check(at);
    }

    fn check(&self, at: usize) {
        let editor = &self.editors[at];
        editor.view().check().unwrap();
        let counted = editor.state::<Counted>().unwrap();
        assert_eq!(counted.chars, visible_chars(editor.view()), "plugin state missed a change");
        if let Some(selection) = editor.selection() {
            assert!(editor.view().position(&selection.head).is_some(), "selection points at nothing");
        }
    }

    /// Send one editor's queued work and bring it up to date.
    fn sync(&mut self, at: usize) {
        for txn in std::mem::take(&mut self.queues[at]) {
            self.server.submit(&txn).unwrap();
            // Whatever order transactions arrive in, the server's document keeps every rule.
            if self.repairs {
                assert_eq!(self.problems(self.server.state()), vec![], "after {:?}", txn.ops);
            }
        }
        let seq = self.editors[at].session().replica().seq();
        let log = self.server.log_since(seq).unwrap().to_vec();
        self.editors[at].receive(&log).unwrap();
        self.check(at);
    }

    fn settle(&mut self) {
        for at in 0..self.editors.len() {
            self.sync(at);
        }
        for at in 0..self.editors.len() {
            self.sync(at);
            let replica = self.editors[at].session().replica();
            assert_eq!(replica.confirmed().state_hash(), self.server.state().state_hash(), "editor {at}");
            assert_eq!(replica.view().visible_hash(), self.server.state().visible_hash(), "editor {at}");
            assert_eq!(replica.pending_len(), 0);
        }
    }
}

#[derive(Clone, Debug)]
enum Step {
    Caret(Index, Index),
    Pick(Index, Index, Index),
    Type(String),
    Erase,
    Split,
    Drop,
    Retitle,
    Mark,
    Link,
    Wrap,
    Unwrap,
    Table,
    Note,
    Undo,
    Redo,
    Suggest(bool),
    Resolve(Index, bool),
    Sync,
}

fn step() -> impl Strategy<Value = Step> {
    let index = any::<Index>;
    let letters = prop::collection::vec(prop::sample::select(vec!['a', 'b', ' ', 'م', 'ل', '😀', 'é']), 1..5);
    prop_oneof![
        6 => (index(), index()).prop_map(|(block, offset)| Step::Caret(block, offset)),
        4 => (index(), index(), index()).prop_map(|(block, from, to)| Step::Pick(block, from, to)),
        8 => letters.prop_map(|chars| Step::Type(chars.into_iter().collect())),
        4 => Just(Step::Erase),
        4 => Just(Step::Split),
        2 => Just(Step::Drop),
        2 => Just(Step::Retitle),
        2 => Just(Step::Mark),
        1 => Just(Step::Link),
        2 => Just(Step::Wrap),
        1 => Just(Step::Unwrap),
        1 => Just(Step::Table),
        1 => Just(Step::Note),
        3 => Just(Step::Undo),
        2 => Just(Step::Redo),
        1 => any::<bool>().prop_map(Step::Suggest),
        1 => (index(), any::<bool>()).prop_map(|(which, accept)| Step::Resolve(which, accept)),
        4 => Just(Step::Sync),
    ]
}

fn play(world: &mut World, at: usize, step: &Step) {
    let n = world.names.clone();
    let none = Args::new();
    let blocks = text_blocks(world.editors[at].view());
    let place = |block: &Index, offsets: &[&Index]| {
        let index = block.index(blocks.len().max(1));
        let len = blocks.get(index).and_then(|id| world.editors[at].view().text_len(*id)).unwrap_or(0);
        let at: Vec<usize> = offsets.iter().map(|offset| offset.index(len as usize + 1)).collect();
        (index, at)
    };
    match step {
        Step::Caret(block, offset) => {
            let (index, at_offset) = place(block, &[offset]);
            let args = Args::new().with("block", int(index)).with("offset", int(at_offset[0]));
            let _ = world.run(at, &n.caret, &args);
        }
        Step::Pick(block, from, to) => {
            let (index, ends) = place(block, &[from, to]);
            let (from, to) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            let args = Args::new().with("block", int(index)).with("from", int(from)).with("to", int(to));
            let _ = world.run(at, &n.pick, &args);
        }
        Step::Type(typed) => {
            let _ = world.run(at, &n.type_text, &Args::new().with("text", text(typed)));
        }
        Step::Erase => drop(world.run(at, &n.erase, &none)),
        Step::Split => drop(world.run(at, &n.split, &none)),
        Step::Drop => drop(world.run(at, &n.drop_block, &none)),
        Step::Retitle => drop(world.run(at, &n.retitle, &Args::new().with("level", int(2)))),
        Step::Mark => drop(world.run(at, &n.mark, &none)),
        Step::Link => drop(world.run(at, &n.set_link, &Args::new().with("url", text("u")))),
        Step::Wrap => drop(world.run(at, &n.wrap, &none)),
        Step::Unwrap => drop(world.run(at, &n.unwrap, &none)),
        Step::Table => drop(world.run(at, &n.add_table, &none)),
        Step::Note => drop(world.run(at, &n.add_note, &none)),
        Step::Undo => {
            let txn = world.editors[at].undo();
            world.queues[at].extend(txn);
            world.check(at);
        }
        Step::Redo => {
            let txn = world.editors[at].redo();
            world.queues[at].extend(txn);
            world.check(at);
        }
        Step::Suggest(on) => {
            if *on {
                let txn = world.editors[at].start_suggesting(None);
                world.queues[at].extend(txn);
            } else {
                world.editors[at].stop_suggesting();
            }
            world.check(at);
        }
        Step::Resolve(which, accept) => {
            let open: Vec<_> = world.editors[at].view().suggestions().map(|(id, _)| id).collect();
            if !open.is_empty() {
                let txn = world.editors[at].resolve(open[which.index(open.len())], *accept);
                world.queues[at].extend(txn);
            }
            world.check(at);
        }
        Step::Sync => world.sync(at),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    /// One editor: `can` agrees with `run`, a refused command changes nothing, a command never leaves a
    /// node breaking its kind's rules, and plugin state follows every change.
    #[test]
    fn commands_keep_the_rules(seed in any::<u64>(), steps in prop::collection::vec(step(), 1..60)) {
        let mut world = World::new(seed, 1);
        for step in &steps {
            play(&mut world, 0, step);
        }
        world.settle();
    }

    /// Three editors typing at once through the plugin layer end in the same state.
    #[test]
    fn editors_with_plugins_converge(
        seed in any::<u64>(),
        steps in prop::collection::vec((0usize..3, step()), 1..90),
    ) {
        let mut world = World::new(seed, 3);
        for (at, step) in &steps {
            play(&mut world, *at, step);
        }
        world.settle();
    }
}

#[test]
fn a_command_goes_through_normalisers_schema_and_filters() {
    let mut world = World::new(7, 1);
    let n = world.names.clone();
    let (para, head, bold, note) = handles(&n);
    let caret =
        |block: usize, offset: usize| Args::new().with("block", int(block)).with("offset", int(offset));
    let pick = |from: usize, to: usize| {
        Args::new().with("block", int(0)).with("from", int(from)).with("to", int(to))
    };
    let empty = Args::new();

    world.run(0, &n.caret, &caret(0, 0)).unwrap();
    world.run(0, &n.type_text, &Args::new().with("text", text("مرحبا world"))).unwrap();
    let first = text_blocks(world.editors[0].view())[0];
    assert_eq!(world.editors[0].view().text(first).unwrap(), "مرحبا world");

    // Bold, then typing inside the bold text inherits it.
    world.run(0, &n.pick, &pick(0, 5)).unwrap();
    world.run(0, &n.mark, &empty).unwrap();
    world.run(0, &n.caret, &caret(0, 3)).unwrap();
    world.run(0, &n.type_text, &Args::new().with("text", text("X"))).unwrap();
    let view = world.editors[0].view();
    let ids = view.ids_between(first, 3, 4).unwrap();
    let props = view.char_props(ids.iter().next().unwrap());
    assert!(props[0].1.get(bold).is_some());

    // A note is a range of the registered kind.
    world.run(0, &n.pick, &pick(0, 2)).unwrap();
    world.run(0, &n.add_note, &empty).unwrap();
    assert_eq!(world.editors[0].view().ranges_of(note).count(), 1);

    // A link is allowed on a paragraph and refused by the schema on a title.
    world.run(0, &n.set_link, &Args::new().with("url", text("u"))).unwrap();
    world.run(0, &n.retitle, &Args::new().with("level", int(3))).unwrap_err();
    world.run(0, &n.pick, &pick(0, 2)).unwrap();
    world.undo(0);
    world.run(0, &n.retitle, &Args::new().with("level", int(3))).unwrap();
    let titled = world.editors[0].view().node(first).unwrap();
    assert_eq!(titled.kind(), head);
    assert_eq!(titled.attr(level_key(&n)), Some(&AttrValue::Int(3)));
    world.run(0, &n.pick, &pick(0, 2)).unwrap();
    let refused = world.run(0, &n.set_link, &Args::new().with("url", text("u")));
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Prop { .. }))), "{refused:?}");

    // The title plugin's filter refuses a title that grows too long.
    world.run(0, &n.caret, &caret(0, 0)).unwrap();
    let long = "x".repeat(TITLE_MAX as usize);
    let refused = world.run(0, &n.type_text, &Args::new().with("text", text(&long)));
    assert_eq!(
        refused,
        Err(CommandError::Rejected { by: n.title.clone(), reason: Arc::from("title too long") })
    );

    // Deleting the only block: the base plugin's normaliser puts an empty paragraph in its place.
    world.run(0, &n.drop_block, &empty).unwrap();
    let view = world.editors[0].view();
    let blocks = text_blocks(view);
    assert_eq!(blocks.len(), 1);
    assert_ne!(blocks[0], first);
    assert_eq!(view.node(blocks[0]).unwrap().kind(), para);
    assert_eq!(world.editors[0].state::<Counted>().unwrap().chars, 0);

    // One undo brings the title back and takes the filler away.
    world.undo(0);
    assert_eq!(text_blocks(world.editors[0].view()), vec![first]);
    assert_eq!(world.problems(world.editors[0].view()), vec![]);
    world.settle();
}

#[test]
fn a_table_and_a_box_hold_what_their_rules_say() {
    let mut world = World::new(11, 1);
    let n = world.names.clone();
    let none = Args::new();
    let caret = |block: usize| Args::new().with("block", int(block)).with("offset", int(0));
    world.run(0, &n.caret, &caret(0)).unwrap();
    world.run(0, &n.add_table, &none).unwrap();
    assert_eq!(text_blocks(world.editors[0].view()).len(), 5);
    // Wrap a paragraph inside a cell, then take it out again: the box goes with its last child.
    world.run(0, &n.caret, &caret(2)).unwrap();
    world.run(0, &n.wrap, &none).unwrap();
    let boxed = text_blocks(world.editors[0].view())[2];
    let holder = world.editors[0].view().parent_of(boxed).unwrap();
    assert_eq!(world.editors[0].view().node(holder).unwrap().kind(), kind_id(&n.quote));
    world.run(0, &n.unwrap, &none).unwrap();
    assert!(!world.editors[0].view().node(holder).unwrap().is_live());
    assert_eq!(world.problems(world.editors[0].view()), vec![]);
    // A cell emptied by a deletion is filled again.
    world.run(0, &n.drop_block, &none).unwrap();
    assert_eq!(text_blocks(world.editors[0].view()).len(), 5);
    assert_eq!(world.problems(world.editors[0].view()), vec![]);
    world.settle();
}

fn toy(id: &str, requires: &[&str], after: &[&str]) -> Arc<dyn Plugin> {
    let names = |list: &[&str]| list.iter().map(|name| Name::new(name)).collect::<Vec<_>>();
    let (requires, after) = (names(requires), names(after));
    Toy::plugin(
        &Name::new(id),
        &requires.iter().collect::<Vec<_>>(),
        &after.iter().collect::<Vec<_>>(),
        |_| Ok(()),
    )
}

fn node(name: &Name, content: Content) -> NodeSpec {
    NodeSpec { name: name.clone(), content, groups: vec![] }
}

#[test]
fn a_bad_plugin_set_is_refused_with_the_reason() {
    let build = |plugins: Vec<Arc<dyn Plugin>>| Registry::build(&plugins).map(|_| ()).unwrap_err();
    let name = Name::new;

    assert_eq!(
        build(vec![toy("a", &[], &[]), toy("a", &[], &[])]),
        RegisterError::DuplicatePlugin(name("a"))
    );
    assert_eq!(
        build(vec![toy("a", &["b"], &[])]),
        RegisterError::MissingDependency { plugin: name("a"), needs: name("b") }
    );
    assert_eq!(
        build(vec![toy("a", &["b"], &[]), toy("b", &[], &["a"]), toy("c", &[], &[])]),
        RegisterError::Cycle(vec![name("a"), name("b")])
    );
    // `after` alone does not require the other plugin.
    Registry::build(&[toy("a", &[], &["missing"])]).unwrap();
    Registry::build(&[]).unwrap();

    let one = |id: &str, spec: NodeSpec| {
        Toy::plugin(&name(id), &[], &[], move |r| r.node(spec.clone()).map(|_| ()))
    };
    assert_eq!(
        build(vec![one("a", node(&name("n"), Content::Leaf)), one("b", node(&name("n"), Content::Text))]),
        RegisterError::DuplicateName { what: "node", name: name("n"), first: name("a"), second: name("b") }
    );
    let children = Content::Blocks { children: vec![name("nobody")], min: 0 };
    assert_eq!(
        build(vec![one("a", node(&name("n"), children))]),
        RegisterError::Unresolved { plugin: name("a"), name: name("nobody") }
    );
    let grid = Content::Grid { cell: name("n"), child: name("n") };
    assert_eq!(
        build(vec![one("a", node(&name("g"), grid)), one("b", node(&name("n"), Content::Text))]),
        RegisterError::BadGrid { plugin: name("a"), node: name("g") }
    );
    let root = |id: &str| Toy::plugin(&name(id), &[], &[], |r| r.root(&Name::new("n")));
    assert_eq!(
        build(vec![one("a", node(&name("n"), Content::Text)), root("b"), root("c")]),
        RegisterError::SecondRoot { first: name("b"), second: name("c") }
    );
    assert_eq!(build(vec![root("b")]), RegisterError::Unresolved { plugin: name("b"), name: name("n") });
    let command = |id: &str| {
        Toy::plugin(&name(id), &[], &[], |r| r.command(&Name::new("go"), |_, _| Ok(Applied::NotApplicable)))
    };
    assert_eq!(
        build(vec![command("a"), command("b")]),
        RegisterError::DuplicateName {
            what: "command",
            name: name("go"),
            first: name("a"),
            second: name("b")
        }
    );
}

#[test]
fn a_plugin_answers_questions_about_a_document_and_two_cannot_answer_one() {
    let name = Name::new;
    let answers = |id: &str, question: &'static str| {
        let said = id.to_owned();
        Toy::plugin(&name(id), &[], &[], move |r| {
            let said = said.clone();
            r.answer(&Name::new(question), move |doc, args| {
                let told = Args::new().with("by", AttrValue::Str(Arc::from(&*said)));
                let root = i64::try_from(doc.root().id().counter()).unwrap();
                vec![
                    told.with("root", AttrValue::Int(root)).into(),
                    Told { object: false, said: args.clone(), at: Some((doc.root().id(), 3)), of: None },
                ]
            })
        })
    };
    let registry = Registry::build(&[answers("a", "who"), answers("b", "what")]).unwrap();
    let doc = Document::new(ElemId::new(ActorId::new(1), 7).unwrap(), kind_id(&name("root")));
    let asked = Args::new().with("more", AttrValue::Bool(true));
    let by = |id: &str| Args::new().with("by", AttrValue::Str(Arc::from(id))).with("root", AttrValue::Int(7));
    let placed = |said: Args| Told { object: false, said, at: Some((doc.root().id(), 3)), of: None };
    assert_eq!(registry.ask(&name("who"), &doc, &asked), Some(vec![by("a").into(), placed(asked.clone())]));
    assert_eq!(
        registry.ask(&name("what"), &doc, &Args::new()),
        Some(vec![by("b").into(), placed(Args::new())])
    );
    assert_eq!(registry.ask(&name("why"), &doc, &asked), None);
    let asked: Vec<_> =
        registry.questions().map(|(question, owner)| (question.clone(), owner.clone())).collect();
    assert_eq!(asked, [(name("what"), name("b")), (name("who"), name("a"))]);
    assert_eq!(asked_names(&Args::new().with("b", AttrValue::Null).with("a", AttrValue::Int(2))), ["a", "b"]);
    let refused = Registry::build(&[answers("a", "who"), answers("b", "who")]).map(|_| ()).unwrap_err();
    let twice = RegisterError::DuplicateName {
        what: "question",
        name: name("who"),
        first: name("a"),
        second: name("b"),
    };
    assert_eq!(refused, twice);
}

fn asked_names(args: &Args) -> Vec<String> {
    args.iter().map(|(name, _)| name.to_owned()).collect()
}

#[test]
fn two_names_with_one_handle_are_refused() {
    let mut seen: BTreeMap<u32, Name> = BTreeMap::new();
    let mut pair = None;
    for number in 0..2_000_000u32 {
        let name = Name::new(&format!("n{number}"));
        if let Some(first) = seen.insert(kind_id(&name).0, name.clone()) {
            pair = Some((first, name));
            break;
        }
    }
    let (first, second) = pair.expect("no collision among two million names");
    let one = |id: &str, name: &Name| {
        let spec = node(name, Content::Leaf);
        Toy::plugin(&Name::new(id), &[], &[], move |r| r.node(spec.clone()).map(|_| ()))
    };
    let built = Registry::build(&[one("a", &first), one("b", &second)]).map(|_| ());
    assert_eq!(built, Err(RegisterError::HandleCollision { what: "node", first, second }));
}

#[test]
fn any_plugin_can_be_left_out() {
    let names = Names::new(3);
    let all = plugins(&names);
    for leave in 0..all.len() {
        let rest: Vec<_> =
            all.iter().enumerate().filter(|(at, _)| *at != leave).map(|(_, p)| Arc::clone(p)).collect();
        let gone = all[leave].id();
        let needed = rest.iter().find(|plugin| plugin.requires().contains(&gone));
        match (Registry::build(&rest), needed) {
            (Ok(registry), None) => assert_eq!(registry.plugins().len(), all.len() - 1),
            (Err(RegisterError::MissingDependency { needs, .. }), Some(_)) => assert_eq!(needs, gone),
            (other, needed) => panic!("left out {gone}: {other:?}, needed by {:?}", needed.map(|p| p.id())),
        }
    }
}

#[test]
fn plugins_and_hooks_run_in_a_fixed_order() {
    let names = Names::new(5);
    let listed = plugins(&names);
    let registry = Registry::build(&listed).unwrap();
    let order = registry.plugins();
    let place = |name: &Name| order.iter().position(|found| found == name).unwrap();
    for plugin in &listed {
        for needs in plugin.requires().iter().chain(plugin.after().iter()) {
            assert!(place(needs) < place(&plugin.id()), "{needs} must register before {}", plugin.id());
        }
    }
    // Listing order decides between plugins that do not depend on each other.
    assert!(place(&names.marks) < place(&names.title));

    // Stages first, then plugin order, then registration order.
    let hook = |id: &str, stages: &'static [i32], after: &[&str]| {
        let after: Vec<Name> = after.iter().map(|name| Name::new(name)).collect();
        Toy::plugin(&Name::new(id), &[], &after.iter().collect::<Vec<_>>(), move |r| {
            for stage in stages {
                let label = *stage;
                r.filter(label, move |_| Err(Arc::from(label.to_string())));
            }
            Ok(())
        })
    };
    let registry =
        Registry::build(&[hook("late", &[5, -1], &["early"]), hook("early", &[5, 0, 5], &[])]).unwrap();
    let owners: Vec<&str> = registry.filters().map(|(owner, _)| owner.as_str()).collect();
    assert_eq!(owners, ["late", "early", "early", "early", "late"]);
}

#[test]
fn a_kind_from_a_missing_plugin_is_left_alone() {
    // Build a document with every toy plugin, then open it with the box plugin left out.
    let mut world = World::new(13, 1);
    let n = world.names.clone();
    let none = Args::new();
    world.run(0, &n.caret, &Args::new().with("block", int(0)).with("offset", int(0))).unwrap();
    world.run(0, &n.type_text, &Args::new().with("text", text("kept"))).unwrap();
    world.run(0, &n.wrap, &none).unwrap();
    world.settle();
    let doc = world.server.state().clone();

    let fewer: Vec<_> = plugins(&n).into_iter().filter(|plugin| plugin.id() != n.boxes).collect();
    let registry = Arc::new(Registry::build(&fewer).unwrap());
    assert!(!registry.schema().knows(kind_id(&n.quote)));
    assert_eq!(registry.schema().problems(&doc), vec![], "an unknown kind is not a problem");
    let replica = Replica::new(ActorId::new(20), doc.clone(), world.server.seq(), Arc::new(AllowAll));
    let mut editor = Editor::new(registry, replica, 1);
    // Typing inside the unknown box works; the box and its handle are untouched.
    editor.run(&n.caret, &Args::new().with("block", int(0)).with("offset", int(4))).unwrap();
    let Ran::Sent(txn) = editor.run(&n.type_text, &Args::new().with("text", text("!"))).unwrap() else {
        panic!("typing did nothing");
    };
    world.server.submit(&txn).unwrap();
    let block = text_blocks(world.server.state())[0];
    assert_eq!(world.server.state().text(block).unwrap(), "kept!");
    let holder = world.server.state().parent_of(block).unwrap();
    let found = world.server.state().node(holder).unwrap();
    assert_eq!(found.kind(), kind_id(&n.quote));
    assert!(matches!(found.body(), Body::Blocks(_)));
    assert!(editor.run(&n.wrap, &none).is_err(), "the command of a missing plugin is unknown");
}

#[test]
fn in_suggestion_mode_commands_suggest() {
    let mut world = World::new(17, 1);
    let n = world.names.clone();
    let none = Args::new();
    world.caret(0, 0, 0);
    world.type_text(0, "hello").unwrap();
    world.settle();
    let original = world.editors[0].view().visible_hash();

    let opened = world.editors[0].start_suggesting(None).unwrap();
    world.queues[0].push(opened);
    let suggestion = world.editors[0].suggesting().unwrap();
    world.caret(0, 0, 2);
    world.type_text(0, "XY").unwrap();
    world.run(0, &n.split, &none).unwrap();
    world.pick(0, 0, 2);
    world.run(0, &n.mark, &none).unwrap();
    world.run(0, &n.erase, &none).unwrap();
    world.run(0, &n.drop_block, &none).unwrap();
    assert_ne!(world.editors[0].view().visible_hash(), original);
    let record = world.editors[0].view().suggestion(suggestion).unwrap().clone();
    assert!(!record.done.is_empty() && !record.proposed.is_empty(), "nothing went into the suggestion");

    let rejected = world.editors[0].resolve(suggestion, false).unwrap();
    world.queues[0].push(rejected);
    assert_eq!(world.editors[0].view().visible_hash(), original, "rejecting did not undo the commands");
    assert_eq!(world.editors[0].suggesting(), None, "a closed suggestion takes no more edits");
    // With the suggestion closed, typing edits directly again.
    world.caret(0, 0, 5);
    world.type_text(0, "!").unwrap();
    let block = text_blocks(world.editors[0].view())[0];
    assert_eq!(world.editors[0].view().text(block).unwrap(), "hello!");
    world.settle();
}

#[test]
fn a_problem_left_by_someone_else_does_not_block_typing() {
    // A server that repairs nothing, so that the problem stays.
    let mut world = World::build(19, 2, Vec::new(), &allow_all(), false);
    let n = world.names.clone();
    world.caret(0, 0, 0);
    world.type_text(0, "abcd").unwrap();
    world.settle();
    // One user links text in a paragraph while another turns the paragraph into a title.
    world.pick(0, 0, 2);
    world.run(0, &n.set_link, &Args::new().with("url", text("u"))).unwrap();
    world.caret(1, 0, 0);
    world.run(1, &n.retitle, &Args::new().with("level", int(1))).unwrap();
    world.settle();
    let left = world.problems(world.editors[0].view());
    assert!(matches!(left[..], [Problem::Prop { .. }]), "{left:?}");
    // Both can still type in that title; the old problem is not theirs.
    for at in 0..2 {
        world.caret(at, 0, 4);
        assert!(matches!(world.type_text(at, "z"), Ok(Ran::Sent(_))));
    }
    // Removing part of the problem is welcome.
    world.pick(0, 0, 1);
    world.run(0, &n.erase, &Args::new()).unwrap();
    // A new problem is still refused: a second link on the title.
    world.pick(0, 2, 4);
    let refused = world.run(0, &n.set_link, &Args::new().with("url", text("v")));
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Prop { .. }))), "{refused:?}");
    world.settle();
}

#[test]
fn a_dropped_block_stays_gone_when_someone_splits_it() {
    let mut world = World::new(23, 2);
    let n = world.names.clone();
    world.caret(0, 0, 0);
    world.type_text(0, "abcdef").unwrap();
    world.settle();
    world.caret(0, 0, 3);
    world.run(0, &n.drop_block, &Args::new()).unwrap();
    world.caret(1, 0, 3);
    world.run(1, &n.split, &Args::new()).unwrap();
    world.settle();
    assert_eq!(visible_chars(world.server.state()), 0, "the split brought deleted text back");
}

#[test]
fn a_reader_can_do_nothing() {
    let policy: Arc<dyn Policy> = Arc::new(Rules::new(Role::Reader, None));
    let mut world = World::with(29, 1, Vec::new(), &policy);
    world.caret(0, 0, 0);
    let refused = world.type_text(0, "a");
    assert_eq!(refused, Err(CommandError::Fail(Fail::Denied)));
    assert_eq!(world.queues[0], vec![]);
}

/// A plugin whose commands try what the rules forbid.
fn rule_breaker(names: &Names) -> Arc<dyn Plugin> {
    let n = names.clone();
    Toy::plugin(&Name::new("breaker"), &[&names.title, &names.boxes], &[], move |r| {
        let (root, para, level) = (kind_id(&n.root), kind_id(&n.para), level_key(&n));
        let spin =
            r.attr(AttrSpec { name: Name::new("spin"), value: ValueType::Int, on: Scope::Everywhere })?;
        r.command(&Name::new("misplace"), move |tx, _| {
            let id = tx.fresh(1)?;
            let pos = NodePos::FirstIn(tx.doc().root().id());
            tx.push(Op::InsertNode { id, kind: root, shape: Shape::Blocks, pos })?;
            tx.insert_node(para, NodePos::FirstIn(id))?;
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new("mislabel"), move |tx, args| {
            let block = text_blocks(tx.doc())[0];
            tx.set_attr(block, level, args.get("value").cloned())?;
            Ok(Applied::Yes)
        })?;
        // Holds titles only.
        let children = vec![n.head.clone()];
        let content = Content::Blocks { children, min: 0 };
        let strict = r.node(NodeSpec { name: Name::new("strict"), content, groups: vec![n.flow.clone()] })?;
        r.command(&Name::new("tighten"), move |tx, _| {
            let block = text_blocks(tx.doc())[0];
            let holder = tx.doc().parent_of(block).ok_or(Fail::Invalid)?;
            tx.set_kind(holder, strict)?;
            Ok(Applied::Yes)
        })?;
        r.command(&Name::new("spin"), move |tx, _| {
            let root = tx.doc().root().id();
            tx.set_attr(root, spin, Some(AttrValue::Int(0)))?;
            Ok(Applied::Yes)
        })?;
        // Rewrites its own attribute on every round, so the transaction never settles.
        r.normaliser(0, move |tx| {
            let root = tx.doc().root().id();
            if tx.doc().root().attr(spin).is_some() {
                tx.set_attr(root, spin, Some(AttrValue::Int(tx.ops().len() as i64)))?;
            }
            Ok(())
        });
        Ok(())
    })
}

#[test]
fn the_rules_stop_a_command_that_breaks_them() {
    let names = Names::new(31);
    let mut world = World::with(31, 1, vec![rule_breaker(&names)], &allow_all());
    let n = world.names.clone();
    let run = |world: &mut World, name: &str, args: Args| world.run(0, &Name::new(name), &args);
    let value = |value: AttrValue| Args::new().with("value", value);

    let refused = run(&mut world, "misplace", Args::new());
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Child { .. }))), "{refused:?}");
    // The level attribute belongs on titles only, and holds a number.
    let refused = run(&mut world, "mislabel", value(int(1)));
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Attr { .. }))), "{refused:?}");
    world.caret(0, 0, 0);
    world.run(0, &n.retitle, &Args::new().with("level", int(1))).unwrap();
    let refused = run(&mut world, "mislabel", value(text("one")));
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Attr { .. }))), "{refused:?}");
    run(&mut world, "mislabel", value(int(4))).unwrap();
    // A box may become a kind that holds titles only while it holds a title, not while it holds a paragraph.
    world.run(0, &n.wrap, &Args::new()).unwrap();
    run(&mut world, "tighten", Args::new()).unwrap();
    world.undo(0);
    world.run(0, &n.retitle, &Args::new()).unwrap();
    let refused = run(&mut world, "tighten", Args::new());
    assert!(matches!(refused, Err(CommandError::Schema(Problem::Child { .. }))), "{refused:?}");
    assert_eq!(run(&mut world, "spin", Args::new()), Err(CommandError::Unsettled));
    assert_eq!(run(&mut world, "nothing", Args::new()), Err(CommandError::Unknown(Name::new("nothing"))));
    assert!(world.editors[0].view().root().attr(attr_key(&Name::new("spin"))).is_none());
    world.settle();
}

#[test]
fn the_server_repairs_what_two_users_break_together() {
    let mut world = World::new(37, 2);
    let n = world.names.clone();
    let none = Args::new();
    world.caret(0, 0, 0);
    world.type_text(0, "one").unwrap();
    world.run(0, &n.split, &none).unwrap();
    world.type_text(0, "two").unwrap();
    world.settle();
    // Each user deletes a different one of the two paragraphs. Each still sees one, so neither editor
    // adds anything; together they empty the document.
    world.caret(0, 0, 0);
    world.run(0, &n.drop_block, &none).unwrap();
    world.caret(1, 1, 0);
    world.run(1, &n.drop_block, &none).unwrap();
    assert_eq!(world.queues[0][0].ops.len(), 1);
    assert_eq!(world.queues[1][0].ops.len(), 1);
    world.settle();
    let blocks = text_blocks(world.server.state());
    assert_eq!(blocks.len(), 1, "the server did not fill the empty document");
    assert_eq!(blocks[0].actor(), ActorId::new(2), "the filler carries the server's id");
    assert_eq!(visible_chars(world.server.state()), 0);
    // The user whose commit was repaired got the repair back with their own echo and can type in it.
    for at in 0..2 {
        world.caret(at, 0, 0);
        world.type_text(at, "x").unwrap();
    }
    world.settle();
    assert_eq!(world.server.state().text(blocks[0]).unwrap().len(), 2);

    // A link and a retitle at once: the server takes the link off the new title.
    world.pick(0, 0, 2);
    world.run(0, &n.set_link, &Args::new().with("url", text("u"))).unwrap();
    world.caret(1, 0, 0);
    world.run(1, &n.retitle, &Args::new().with("level", int(1))).unwrap();
    world.settle();
    assert_eq!(world.server.state().node(blocks[0]).unwrap().kind(), kind_id(&n.head));
}

#[test]
fn typing_follows_the_caret_and_stays_before_a_concurrent_break() {
    let none = Args::new();
    let mut results = Vec::new();
    for typist_first in [true, false] {
        let mut world = World::new(41, 2);
        let n = world.names.clone();
        world.caret(0, 0, 0);
        world.type_text(0, "ab").unwrap();
        world.type_text(0, "cd").unwrap();
        let first = text_blocks(world.editors[0].view())[0];
        assert_eq!(
            world.editors[0].view().text(first).unwrap(),
            "abcd",
            "the caret did not follow the typing"
        );
        world.settle();
        // One user types at offset 2 while the other breaks the paragraph there.
        world.caret(0, 0, 2);
        world.type_text(0, "X").unwrap();
        world.caret(1, 0, 2);
        world.run(1, &n.split, &none).unwrap();
        // After a break the caret is in the new paragraph.
        world.type_text(1, "Y").unwrap();
        for at in if typist_first { [0, 1] } else { [1, 0] } {
            world.sync(at);
        }
        world.settle();
        let state = world.server.state();
        let texts: Vec<String> = text_blocks(state).into_iter().map(|id| state.text(id).unwrap()).collect();
        results.push(texts);
    }
    assert_eq!(results[0], ["abX", "Ycd"]);
    assert_eq!(results[0], results[1], "the result depends on who arrived first");
}

#[test]
fn an_object_inside_a_line_is_one_character_with_a_property() {
    let mut world = World::new(43, 1);
    let n = world.names.clone();
    let atom = ed_api::prop_key(&n.atom, false);
    world.caret(0, 0, 0);
    world.type_text(0, "ab").unwrap();
    world.caret(0, 0, 1);
    world.run(0, &n.add_atom, &Args::new().with("what", text("signature"))).unwrap();
    world.type_text(0, "c").unwrap();
    let block = text_blocks(world.editors[0].view())[0];
    let props_at = |world: &World, offset: u64| {
        let view = world.editors[0].view();
        let ids = view.ids_between(block, offset, offset + 1).unwrap();
        view.char_props(ids.iter().next().unwrap())[0].1.clone()
    };
    assert_eq!(world.editors[0].view().text(block).unwrap(), "a\u{FFFC}cb");
    assert_eq!(props_at(&world, 1).get(atom), Some(&text("signature")));
    assert_eq!(props_at(&world, 2).get(atom), None, "text typed after the object took its property");
    // It is deleted, and comes back with what it is, like any character.
    world.caret(0, 0, 2);
    world.run(0, &n.erase, &Args::new()).unwrap();
    assert_eq!(world.editors[0].view().text(block).unwrap(), "acb");
    world.undo(0);
    assert_eq!(props_at(&world, 1).get(atom), Some(&text("signature")));
    world.settle();
}
