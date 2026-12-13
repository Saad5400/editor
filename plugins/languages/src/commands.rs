//! Moving existing blocks preserves anchors, formatting, fields and their document identities.
use std::collections::BTreeMap;
use std::sync::Arc;

use ed_api::model::{
    AttrKey, AttrValue, Axis, Body, Document, LineId, Node, NodeId, NodePos, Op, cell_child_id, cell_id,
};
use ed_api::{Applied, Args, CommandError, Name, RegisterError, Registrar, Told, Tx, attr_key, kind_id};
use ed_plugin_clause::clause_of;
use ed_plugin_paragraph as paragraph;
use ed_plugin_table as table;

use crate::{GAP, LANG, LANGUAGES, PART, languages, rtl};

pub(super) fn register(r: &mut Registrar<'_>) -> Result<(), RegisterError> {
    r.command(&Name::new("split-languages"), split)?;
    r.command(&Name::new("unsplit-languages"), present)?;
    r.command(&Name::new("set-row-show"), present)?;
    r.command(&Name::new("set-languages"), configure)?;
    r.answer(&Name::new("languages"), cells)
}

fn bad(arg: &str) -> CommandError {
    CommandError::BadArg(Arc::from(arg))
}

fn key(name: &str) -> AttrKey {
    attr_key(&Name::new(name))
}

fn word(text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(text))
}

fn children(top: &Node) -> Vec<Arc<Node>> {
    let Body::Blocks(items) = top.body() else { return Vec::new() };
    items.iter().map(ed_api::model::Child::node).filter(|node| node.is_live()).cloned().collect()
}

fn text(node: &Node) -> String {
    let Body::Inline(runs) = node.body() else { return String::new() };
    runs.iter().filter(|run| run.is_live()).map(ed_api::model::TextRun::text).collect()
}

fn columns(args: &Args) -> Result<Vec<&str>, CommandError> {
    let langs: Vec<_> = args.str("languages")?.split_whitespace().collect();
    if !(2..=3).contains(&langs.len())
        || langs.iter().enumerate().any(|(i, lang)| {
            lang.len() > 35
                || !lang.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                || langs.iter().take(i).any(|other| other.eq_ignore_ascii_case(lang))
        })
    {
        return Err(bad("languages"));
    }
    Ok(langs)
}

fn insert_lines(
    tx: &mut Tx<'_>,
    grid: NodeId,
    axis: Axis,
    count: usize,
) -> Result<Vec<LineId>, CommandError> {
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        let id = tx.fresh(1)?;
        tx.push(Op::InsertLine { axis, id, grid, after: ids.last().copied() })?;
        ids.push(id);
    }
    Ok(ids)
}

// Never tear a title away from its clause, even when the selection starts within its body.
fn passages(doc: &Document, args: &Args) -> Vec<Vec<Arc<Node>>> {
    let mut groups: Vec<Vec<Arc<Node>>> = Vec::new();
    for node in children(doc.root()) {
        if let Some(last) = groups.last_mut()
            && clause_of(&node).is_some()
            && last.last().and_then(|n| clause_of(n)) == clause_of(&node)
        {
            last.push(node);
            continue;
        }
        groups.push(vec![node]);
    }
    let position = |name| {
        let id = paragraph::find(doc, args.str(name).ok()?)?;
        groups.iter().position(|row| row.iter().any(|node| node.id() == id))
    };
    if args.get("from").is_some() || args.get("to").is_some() {
        let (Some(a), Some(b)) = (position("from"), position("to")) else { return Vec::new() };
        groups = groups
            .into_iter()
            .enumerate()
            .filter_map(|(index, group)| (a.min(b)..=a.max(b)).contains(&index).then_some(group))
            .collect();
    }
    if groups.iter().flatten().any(|node| !languages(node).is_empty() || ed_api::is_hidden(node)) {
        return Vec::new();
    }
    groups
}

fn source(row: &[Arc<Node>], langs: &[&str], args: &Args) -> usize {
    if let Some(name) = row.first().and_then(|node| args.str(&node.id().to_string()).ok())
        && let Some(index) = langs.iter().position(|lang| *lang == name)
    {
        return index;
    }
    let direction = row.iter().find_map(|node| {
        text(node).chars().find(|c| c.is_alphabetic()).map(|c| matches!(c, '\u{0590}'..='\u{08ff}'))
    });
    langs.iter().position(|lang| direction.is_some() && rtl(lang) == direction).unwrap_or(0)
}

type Passage = Vec<Arc<Node>>;
type ParallelRow = BTreeMap<usize, Passage>;

// A sequence of Arabic passages followed by their English translations is one run per
// language. When a language repeats, a new group of facing rows starts.
fn arrange(passages: Vec<Passage>, langs: &[&str], args: &Args) -> Vec<ParallelRow> {
    let mut named = Vec::with_capacity(passages.len());
    let mut counts = BTreeMap::<usize, usize>::new();
    for blocks in passages {
        let index = source(&blocks, langs, args);
        let count = counts.entry(index).or_default();
        *count = count.saturating_add(1);
        named.push((index, blocks));
    }
    if args.get("pair") != Some(&AttrValue::Bool(true)) {
        return named.into_iter().map(|(index, blocks)| ParallelRow::from([(index, blocks)])).collect();
    }
    if let Some((&majority, &most)) = counts.iter().max_by_key(|(_, n)| **n)
        && named.len().saturating_sub(most).saturating_mul(4) < named.len()
    {
        return named.into_iter().map(|(_, blocks)| ParallelRow::from([(majority, blocks)])).collect();
    }
    let mut rows = Vec::<ParallelRow>::new();
    let mut offsets = BTreeMap::<usize, usize>::new();
    let mut previous = None;
    let mut start = 0;
    for (index, blocks) in named {
        if previous != Some(index) && offsets.contains_key(&index) {
            offsets.clear();
            start = rows.len();
        }
        let offset = offsets.entry(index).or_insert(start);
        if let Some(row) = rows.get_mut(*offset) {
            row.insert(index, blocks);
        } else {
            rows.push(ParallelRow::from([(index, blocks)]));
        }
        *offset = offset.saturating_add(1);
        previous = Some(index);
    }
    rows
}

fn split(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let langs = columns(args)?;
    let rows = passages(tx.doc(), args);
    let Some(last) = rows.last().and_then(|row| row.last()) else { return Ok(Applied::NotApplicable) };
    let grid = tx.insert_node(kind_id(&Name::new(table::NODE)), NodePos::After(last.id()))?;
    tx.set_attr(grid, key(LANGUAGES), Some(word(&langs.join(" "))))?;
    let part = args.str("part").ok().map_or_else(|| grid.to_string(), str::to_owned);
    tx.set_attr(grid, key(PART), Some(word(&part)))?;
    let gap = args.str("gap").unwrap_or("sm");
    if !matches!(gap, "sm" | "lg") {
        return Err(bad("gap"));
    }
    tx.set_attr(grid, key(GAP), Some(word(gap)))?;
    let lines = if args.get("divider") == Some(&AttrValue::Bool(false)) {
        table::NO_LINES
    } else {
        table::LINES_BETWEEN
    };
    tx.set_attr(grid, key(table::LINES), Some(word(lines)))?;
    let rows = arrange(rows, &langs, args);
    let row_ids = insert_lines(tx, grid, Axis::Row, rows.len())?;
    let cols = insert_lines(tx, grid, Axis::Col, langs.len())?;
    for (passages, row) in rows.iter().zip(row_ids.iter().copied()) {
        for (index, (lang, col)) in langs.iter().zip(cols.iter().copied()).enumerate() {
            tx.push(Op::Materialise { grid, row, col })?;
            let cell = cell_id(grid, row, col);
            let first = cell_child_id(grid, row, col);
            tx.set_attr(cell, key(LANG), Some(word(lang)))?;
            if let Some(blocks) = passages.get(&index) {
                let mut after = first;
                for block in blocks {
                    tx.push(Op::Move { node: block.id(), pos: NodePos::After(after) })?;
                    after = block.id();
                }
                tx.delete_node(first)?;
            } else if let Some(right) = rtl(lang) {
                tx.set_attr(first, key(paragraph::DIRECTION), Some(word(if right { "rtl" } else { "ltr" })))?;
            }
        }
    }
    set_look(tx, grid, args, &row_ids, &cols)?;
    Ok(Applied::Yes)
}

fn present(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let id: NodeId = args.str("table")?.parse().map_err(|_| bad("table"))?;
    let Some(node) = children(tx.doc().root()).into_iter().find(|node| node.id() == id) else {
        return Ok(Applied::NotApplicable);
    };
    let Body::Grid(grid) = node.body() else { return Ok(Applied::NotApplicable) };
    let langs = languages(&node);
    let (rows, cols) = table::lines(&node);
    if langs.is_empty()
        || cols.len() != langs.len()
        || node.attr(key(table::LOCKED)) == Some(&AttrValue::Bool(true))
    {
        return Ok(Applied::NotApplicable);
    }
    let keep = match args.get("show").or_else(|| args.get("keep")) {
        Some(AttrValue::Str(keep)) if keep.as_ref() == "all" || langs.contains(keep) => Some(keep.as_ref()),
        Some(AttrValue::Null) => None,
        _ => return Err(bad("show")),
    };
    let first = cols.first().ok_or_else(|| bad("table"))?;
    let row_id = args.str("cell").ok().map(str::parse::<NodeId>).transpose().map_err(|_| bad("cell"))?;
    let mut changed = false;
    for row in rows {
        if row_id.is_some_and(|id| !cols.iter().any(|col| cell_id(node.id(), row, *col) == id)) {
            continue;
        }
        let cell = grid.cell(row, *first).ok_or_else(|| bad("table"))?;
        let value = keep.map(word);
        if cell.attr(key(crate::SHOW)) != value.as_ref() {
            tx.set_attr(cell.id(), key(crate::SHOW), value)?;
            changed = true;
        }
    }
    if !changed {
        return Ok(Applied::NotApplicable);
    }
    if let Some((head, _)) = tx.head()
        && let Some(now) = tx.doc().node(id)
    {
        let (rows, cols) = table::lines(&now);
        let hidden = table::omitted(&now, &rows, &cols);
        if let Some(parent) = tx.doc().parent_of(head).filter(|id| hidden.contains(id)) {
            for row in rows {
                if cols.iter().any(|col| cell_id(id, row, *col) == parent) {
                    if let Some(block) = cols
                        .iter()
                        .filter_map(|col| grid.cell(row, *col))
                        .filter(|cell| !hidden.contains(&cell.id()))
                        .flat_map(|cell| ed_api::text_within(cell))
                        .next()
                    {
                        tx.place_caret(block, 0)?;
                    }
                    break;
                }
            }
        }
    }
    Ok(Applied::Yes)
}

fn cells(doc: &Document, _: &Args) -> Vec<Told> {
    let mut found = Vec::new();
    for node in children(doc.root()) {
        let langs = languages(&node);
        if langs.is_empty() {
            continue;
        }
        let Body::Grid(grid) = node.body() else { continue };
        let (rows, cols) = table::lines(&node);
        let widths = width_setting(grid, &rows, &cols);
        for (index, row) in rows.into_iter().enumerate() {
            for (col, lang) in cols.iter().zip(&langs) {
                let Some(cell) = grid.cell(row, *col) else { continue };
                let blocks = ed_api::text_within(cell);
                let words = blocks
                    .iter()
                    .filter_map(|id| doc.node(*id))
                    .map(|block| text(&block))
                    .collect::<Vec<_>>();
                let mut said = Args::new()
                    .with("table", word(&node.id().to_string()))
                    .with("cell", word(&cell.id().to_string()))
                    .with("widths", word(widths))
                    .with("hidden", AttrValue::Bool(ed_api::is_hidden(cell)))
                    .with("lang", word(lang))
                    .with("row", AttrValue::Int(i64::try_from(index).unwrap_or(i64::MAX)))
                    .with(
                        "blocks",
                        word(&blocks.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")),
                    )
                    .with("text", word(&words.join("\n")));
                for (on, attr, name) in [
                    (&node, PART, "part"),
                    (&node, GAP, "gap"),
                    (&node, table::LINES, "lines"),
                    (cell, crate::SHOW, "show"),
                    (cell, crate::FROM, "from"),
                    (cell, crate::SOURCE_DIGEST, "sourceDigest"),
                    (cell, crate::OWN_DIGEST, "ownDigest"),
                ] {
                    if let Some(value) = on.attr(key(attr)) {
                        said = said.with(name, value.clone());
                    }
                }
                found.push(Told { object: false, said, at: None, of: Some(cell.id()) });
            }
        }
    }
    found
}

fn set_look(
    tx: &mut Tx<'_>,
    id: NodeId,
    args: &Args,
    rows: &[LineId],
    cols: &[LineId],
) -> Result<(), CommandError> {
    if args.get("gap").is_some() {
        let gap = args.str("gap")?;
        if !matches!(gap, "sm" | "lg") {
            return Err(bad("gap"));
        }
        tx.set_attr(id, key(GAP), Some(word(gap)))?;
    }
    if let Some(AttrValue::Bool(divider)) = args.get("divider") {
        tx.set_attr(
            id,
            key(table::LINES),
            Some(word(if *divider { table::LINES_BETWEEN } else { table::NO_LINES })),
        )?;
    }
    if let Some(value) = args.get("widths") {
        let AttrValue::Str(widths) = value else { return Err(bad("widths")) };
        let narrow = match widths.as_ref() {
            "even" => None,
            "narrow-start" if cols.len() == 2 => Some(0),
            "narrow-end" if cols.len() == 2 => Some(1),
            _ => return Err(bad("widths")),
        };
        // Over-wide pairs are scaled together by the table's layout, irrespective of page size.
        for (index, col) in cols.iter().enumerate() {
            for (at, row) in rows.iter().enumerate() {
                let cell = cell_id(id, *row, *col);
                let wanted = narrow
                    .filter(|_| at == 0)
                    .map(|side| AttrValue::Int(if index == side { 64_000 } else { 128_000 }));
                if tx.doc().node(cell).is_some_and(|node| node.attr(key(table::WIDTH)) != wanted.as_ref()) {
                    tx.set_attr(cell, key(table::WIDTH), wanted)?;
                }
            }
        }
    }
    Ok(())
}

fn move_contents(tx: &mut Tx<'_>, old: &Node, cell: NodeId, first: NodeId) -> Result<(), CommandError> {
    let blocks = children(old);
    if blocks.is_empty() {
        return Err(bad("cell"));
    }
    // Removed columns can be restored by undo. Even their inactive cells must remain well formed.
    tx.insert_node(kind_id(&Name::new(paragraph::NODE)), NodePos::FirstIn(old.id()))?;
    let mut after = first;
    for block in blocks {
        tx.push(Op::Move { node: block.id(), pos: NodePos::After(after) })?;
        after = block.id();
    }
    tx.delete_node(first)?;
    for name in [crate::FROM, crate::SOURCE_DIGEST, crate::OWN_DIGEST] {
        if let Some(said) = old.attr(key(name)) {
            tx.set_attr(cell, key(name), Some(said.clone()))?;
        }
    }
    Ok(())
}

fn configure(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let id: NodeId = args.str("table")?.parse().map_err(|_| bad("table"))?;
    let Some(node) = children(tx.doc().root()).into_iter().find(|node| node.id() == id) else {
        return Ok(Applied::NotApplicable);
    };
    let Body::Grid(grid) = node.body() else { return Ok(Applied::NotApplicable) };
    let old = languages(&node);
    let (rows, cols) = table::lines(&node);
    if old.is_empty()
        || cols.len() != old.len()
        || grid.regions().any(|(_, region)| region.is_live())
        || node.attr(key(table::LOCKED)) == Some(&AttrValue::Bool(true))
    {
        return Ok(Applied::NotApplicable);
    }
    let new = columns(args)?;
    if old.iter().map(AsRef::as_ref).eq(new.iter().copied()) {
        set_look(tx, id, args, &rows, &cols)?;
        if args.get("show").is_some() {
            present(tx, args)?;
        }
        return Ok(Applied::Yes);
    }
    let fresh = insert_lines(tx, id, Axis::Col, new.len())?;
    for row in &rows {
        let show =
            cols.first().and_then(|col| grid.cell(*row, *col)).and_then(|cell| cell.attr(key(crate::SHOW)));
        for (i, (col, lang)) in fresh.iter().zip(&new).enumerate() {
            tx.push(Op::Materialise { grid: id, row: *row, col: *col })?;
            let cell = cell_id(id, *row, *col);
            let first = cell_child_id(id, *row, *col);
            tx.set_attr(cell, key(LANG), Some(word(lang)))?;
            if i == 0
                && let Some(AttrValue::Str(value)) = args.get("show").or(show)
                && (value.as_ref() == "all" || new.contains(&value.as_ref()))
            {
                tx.set_attr(cell, key(crate::SHOW), Some(word(value)))?;
            }
            if let Some(index) = old.iter().position(|name| name.as_ref() == *lang) {
                let source =
                    cols.get(index).and_then(|from| grid.cell(*row, *from)).ok_or_else(|| bad("table"))?;
                move_contents(tx, source, cell, first)?;
            } else if let Some(right) = rtl(lang) {
                tx.set_attr(first, key(paragraph::DIRECTION), Some(word(if right { "rtl" } else { "ltr" })))?;
            }
        }
    }
    let mut elems = ed_api::base::IdRangeSet::new();
    for col in cols {
        elems.insert_id(col);
    }
    let op = tx.fresh(1)?;
    tx.push(Op::Delete { op, elems })?;
    tx.set_attr(id, key(LANGUAGES), Some(word(&new.join(" "))))?;
    set_look(tx, id, args, &rows, &fresh)?;
    Ok(Applied::Yes)
}

fn width_setting(grid: &ed_api::model::GridBody, rows: &[LineId], cols: &[LineId]) -> &'static str {
    let [left, right] = cols else { return "even" };
    let width = |col| {
        rows.iter()
            .find_map(|row| match grid.cell(*row, col)?.attr(key(table::WIDTH)) {
                Some(AttrValue::Int(value)) => Some(*value),
                _ => None,
            })
            .unwrap_or(0)
    };
    match (width(*left), width(*right)) {
        (a, b) if a > 0 && a.saturating_mul(3) < b.saturating_mul(2) => "narrow-start",
        (a, b) if b > 0 && b.saturating_mul(3) < a.saturating_mul(2) => "narrow-end",
        _ => "even",
    }
}
