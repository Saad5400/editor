//! What the application writes into some blocks of a stored document — a review note taken or taken
//! back — as a change of that document, so that nothing else of it is touched: not its comments, its
//! suggestions, its sections or the ids the rest is known by.

use std::sync::Arc;

use ed_api::model::{AttrValue, Document, Node, NodeId, TextProps};
use ed_api::{Name, Registry, Tx, attr_key};

/// The actor the application's own changes are made as: one no page is ever given.
pub const APPLICATION: u64 = 1 << 62;

/// The text of a block made what another block's is: what it held deleted, the other's text put in
/// with the looks and objects each stretch has there.
pub fn replace_text(tx: &mut Tx<'_>, into: NodeId, from: &Node) -> Result<(), String> {
    let failed = |why: ed_api::CommandError| format!("the text of a block cannot be put in: {why:?}");
    let len = tx.doc().text_len(into).ok_or("a block that holds no text")?;
    if len > 0 {
        tx.delete_text(into, 0, len).map_err(failed)?;
    }
    let ed_api::model::Body::Inline(runs) = from.body() else {
        return Err("a block that holds no text".to_owned());
    };
    let mut at = 0_u64;
    for run in runs.iter().filter(|run| run.is_live()) {
        tx.insert_text(into, at, run.text(), TextProps::Set(run.props().clone())).map_err(failed)?;
        at = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(u64::MAX));
    }
    Ok(())
}

/// The block of text the old editor's JSON names `name`: by the name the application gave it, or by
/// its own id for one never named (as `ed-clm-export` writes it).
pub fn named(doc: &Document, name: &str) -> Option<Arc<Node>> {
    let given = attr_key(&Name::new(ed_product_clm::paragraph::REF));
    ed_api::text_blocks(doc).into_iter().find(|node| match node.attr(given) {
        Some(AttrValue::Str(said)) => &**said == name,
        _ => node.id().to_string() == name,
    })
}

/// `doc` with the blocks named in `names` made as `wanted` has them: a block both have takes the other's
/// text; one only `wanted` has is made after the block named before it; one only `doc` has is taken out.
/// The first name must be of a block `doc` has. Nothing else of `doc` changes.
pub fn with_blocks_from(
    doc: &Document,
    registry: &Registry,
    wanted: &Document,
    names: &[String],
) -> Result<Document, String> {
    let actor = ed_api::base::ActorId::new(APPLICATION);
    let mut next = 1_u64;
    let bytes = doc.snapshot();
    Document::from_snapshot_observing(&bytes, |seen, end| {
        if seen == actor {
            next = next.max(end);
        }
    })
    .map_err(|why| format!("the document cannot be read again: {why}"))?;
    let mut tx = Tx::new(registry.schema(), &[], actor, doc, next, None, None).within(registry);
    let failed = |why: ed_api::CommandError| format!("a block cannot be changed: {why:?}");
    let mut before: Option<NodeId> = None;
    for name in names {
        let here = named(tx.doc(), name).map(|node| node.id());
        let there = named(wanted, name);
        let into = match (here, &there, before) {
            (Some(into), Some(_), _) => into,
            (None, Some(_), Some(after)) => {
                let len = tx.doc().text_len(after).ok_or("a block that holds no text")?;
                let made = tx.split(after, len).map_err(failed)?;
                let given = attr_key(&Name::new(ed_product_clm::paragraph::REF));
                tx.set_attr(made, given, Some(AttrValue::Str(Arc::from(name.as_str())))).map_err(failed)?;
                made
            }
            (Some(gone), None, _) => {
                tx.delete_node(gone).map_err(failed)?;
                continue;
            }
            _ => return Err(format!("no block is named {name}")),
        };
        if let Some(there) = there {
            replace_text(&mut tx, into, &there)?;
        }
        before = Some(into);
    }
    registry.normalise(&mut tx).map_err(failed)?;
    let ops = tx.finish().ops;
    doc.apply_txn(actor, &ops, &ed_api::model::AllowAll, 1)
        .map_err(|(why, _)| format!("the change cannot be made: {why:?}"))
}
