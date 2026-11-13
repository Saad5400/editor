//! Rules: a line drawn across the page between two blocks. A rule is an empty paragraph that says it is
//! one, so a caret can stand on it and it is split off, joined and erased as an empty paragraph is. Text
//! written into it makes it a paragraph again.

use std::sync::Arc;

use ed_api::display::Color;
use ed_api::model::{AttrKey, AttrValue, Node, NodeId, NodePos};
use ed_api::{
    Applied, AttrSpec, CommandError, Name, Plugin, RegisterError, Registrar, Scope, Touched, Tx, ValueType,
    attr_key, kind_id, text_nodes,
};
use ed_plugin_paragraph as paragraph;

pub const ID: &str = "rule";
/// On an empty paragraph: a line is drawn across it.
pub const RULE: &str = "rule";
/// A rule after the caret's block, and the caret in a new paragraph after the rule. An empty paragraph
/// becomes the rule itself.
pub const INSERT_RULE: &str = "insert-rule";

pub const COLOR: Color = Color(0x8080_80FF);

#[derive(Clone, Copy, Debug, Default)]
pub struct Rule;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Rule)
}

fn key() -> AttrKey {
    attr_key(&Name::new(RULE))
}

pub fn is_rule(node: &Node) -> bool {
    node.attr(key()) == Some(&AttrValue::Bool(true))
}

fn insert(tx: &mut Tx<'_>) -> Result<Applied, CommandError> {
    let Some(here) = tx.head().and_then(|(node, _)| tx.doc().node(node)) else {
        return Ok(Applied::NotApplicable);
    };
    let plain = kind_id(&Name::new(paragraph::NODE));
    let empty = here.kind() == plain && tx.doc().text_len(here.id()) == Some(0);
    let rule = if empty { here.id() } else { tx.insert_node(plain, NodePos::After(here.id()))? };
    tx.set_attr(rule, key(), Some(AttrValue::Bool(true)))?;
    let after = tx.insert_node(plain, NodePos::After(rule))?;
    tx.place_caret(after, 0)?;
    Ok(Applied::Yes)
}

/// A rule that was written into is a paragraph again.
fn mend(tx: &mut Tx<'_>) -> Result<(), CommandError> {
    let nodes: Vec<NodeId> = match tx.touched() {
        Touched::All => text_nodes(tx.doc()),
        Touched::Nodes(nodes) => nodes.iter().copied().collect(),
    };
    for node in nodes {
        let written = tx.doc().text_len(node).is_some_and(|length| length > 0);
        if written && tx.doc().node(node).is_some_and(|found| found.is_live() && is_rule(&found)) {
            tx.set_attr(node, key(), None)?;
        }
    }
    Ok(())
}

impl Plugin for Rule {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        vec![Name::new(paragraph::ID)]
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        let on = Scope::Only(vec![Name::new(paragraph::NODE)]);
        r.attr(AttrSpec { name: Name::new(RULE), value: ValueType::Bool, on })?;
        // The block split off a rule is no rule.
        r.stays_at_split(&Name::new(RULE));
        r.block_style(|node, style| {
            if is_rule(node) {
                style.ruled = Some(COLOR);
            }
        });
        r.command(&Name::new(INSERT_RULE), |tx, _| insert(tx))?;
        // A third dash typed in a paragraph that holds two dashes and nothing else makes it a
        // rule. Three stars, or three low lines, make one when a space is typed after them: a
        // line of low lines to sign on, and words between stars, start with three as well.
        r.before(&Name::new("insert-text"), |tx, args| {
            let typed = match args.get("text") {
                Some(AttrValue::Str(text)) if matches!(&**text, "-" | " ") => Arc::clone(text),
                _ => return Ok(Applied::NotApplicable),
            };
            let Some((node, from, to)) = tx.span().filter(|_| args.get("replace").is_none()) else {
                return Ok(Applied::NotApplicable);
            };
            let plain = kind_id(&Name::new(paragraph::NODE));
            let fits = tx.doc().node(node).is_some_and(|found| found.kind() == plain && !is_rule(&found));
            let text = tx.doc().text(node).unwrap_or_default();
            let asked = if &*typed == "-" {
                (from, to) == (2, 2) && text == "--"
            } else {
                (from, to) == (3, 3) && matches!(text.as_str(), "***" | "___")
            };
            if !fits || !asked {
                return Ok(Applied::NotApplicable);
            }
            tx.delete_text(node, 0, from)?;
            tx.place_caret(node, 0)?;
            insert(tx)
        });
        // The key that ends a paragraph, pressed after three stars or three low lines that are
        // all the paragraph holds, does as the space does.
        r.before(&Name::new("split-block"), |tx, _| {
            let Some((node, from, to)) = tx.span() else {
                return Ok(Applied::NotApplicable);
            };
            let plain = kind_id(&Name::new(paragraph::NODE));
            let fits = tx.doc().node(node).is_some_and(|found| found.kind() == plain && !is_rule(&found));
            let text = tx.doc().text(node).unwrap_or_default();
            if !fits || (from, to) != (3, 3) || !matches!(text.as_str(), "***" | "___") {
                return Ok(Applied::NotApplicable);
            }
            tx.delete_text(node, 0, 3)?;
            tx.place_caret(node, 0)?;
            insert(tx)
        });
        r.normaliser(0, mend);
        Ok(())
    }
}
