//! A table written out as the old editor kept one: rows of cells, a cell that lies over several
//! places written once with how far it reaches, and nothing for the places it lies over.

use std::collections::BTreeMap;

use ed_api::model::{AttrValue, Body, Child, GridBody, LineId, Node};
use ed_product_clm::{languages, marks, table};
use serde_json::{Map, Value, json};

use crate::{Place, Walk, colour, count, exact, flow, pixels, prop_named, said};

/// Whether every word under a node is bold: so the old editor showed a cell of titles.
fn all_bold(node: &Node) -> bool {
    match node.body() {
        Body::Inline(runs) => runs.iter().filter(|run| run.is_live()).all(|run| {
            let bold = run.props().get(prop_named(marks::BOLD, true)) == Some(&AttrValue::Bool(true));
            bold || run.text().chars().all(|c| c == '\u{FFFC}' || c == '\n')
        }),
        Body::Blocks(children) => {
            children.iter().map(Child::node).filter(|child| child.is_live()).all(|child| all_bold(child))
        }
        Body::Grid(_) | Body::Leaf => true,
    }
}

/// How far each cell that lies over others reaches, by the place it starts at, and the places
/// that lie under one: both by row and column counted among the lines that are there.
type Merged = (BTreeMap<(usize, usize), (usize, usize)>, Vec<(usize, usize)>);

fn merged(grid: &GridBody, rows: &[LineId], cols: &[LineId]) -> Merged {
    // Every line between a region's corners is in it, whichever of its lines are still there.
    let places = |ids: &[LineId], all: Vec<LineId>, from: LineId, to: LineId| -> Vec<usize> {
        let at = |id: LineId| all.iter().position(|line| *line == id);
        let (Some(a), Some(b)) = (at(from), at(to)) else {
            return Vec::new();
        };
        let within = all.iter().skip(a.min(b)).take(a.abs_diff(b).saturating_add(1));
        within.filter_map(|line| ids.iter().position(|id| id == line)).collect()
    };
    let (mut reach, mut under) = (BTreeMap::new(), Vec::new());
    for (_, region) in grid.regions().filter(|(_, region)| region.is_live()) {
        let down = places(rows, grid.rows().map(ed_api::model::Line::id).collect(), region.r1, region.r2);
        let over = places(cols, grid.cols().map(ed_api::model::Line::id).collect(), region.c1, region.c2);
        let (Some(row), Some(col)) = (down.first(), over.first()) else {
            continue;
        };
        reach.insert((*row, *col), (down.len(), over.len()));
        for place in down.iter().flat_map(|row| over.iter().map(move |col| (*row, *col))) {
            if place != (*row, *col) {
                under.push(place);
            }
        }
    }
    (reach, under)
}

impl Walk<'_> {
    /// A table: its rows, each with the cells that start in it.
    pub(crate) fn table(&mut self, node: &Node, grid: &GridBody) -> Value {
        let live = |lines: &mut dyn Iterator<Item = &ed_api::model::Line>| -> Vec<LineId> {
            lines.filter(|line| line.is_live()).map(ed_api::model::Line::id).collect()
        };
        let (rows, cols) = (live(&mut grid.rows()), live(&mut grid.cols()));
        let (reach, under) = merged(grid, &rows, &cols);
        let about =
            |row: &LineId, col: &LineId, name: &str| grid.cell(*row, *col).and_then(|cell| count(cell, name));
        // The first cell of a column that says how wide it is speaks for its column.
        let widths: Vec<Option<i64>> =
            cols.iter().map(|col| rows.iter().find_map(|row| about(row, col, table::WIDTH))).collect();
        let bare = said(node, table::LINES) == Some(table::NO_LINES);
        let mut written = Vec::new();
        for (at, row) in rows.iter().enumerate() {
            let mut cells = Vec::new();
            for (along, col) in cols.iter().enumerate() {
                let Some(cell) = grid.cell(*row, *col).filter(|_| !under.contains(&(at, along))) else {
                    continue;
                };
                let (down, over) = reach.get(&(at, along)).copied().unwrap_or((1, 1));
                let own: Vec<Value> = widths
                    .iter()
                    .skip(along)
                    .take(over)
                    .map(|width| width.map_or(Value::Null, pixels))
                    .collect();
                let colwidth = if own.iter().all(Value::is_null) { Value::Null } else { Value::Array(own) };
                let mut attrs = cell_says(cell, bare);
                attrs.insert("colspan".to_owned(), json!(over));
                attrs.insert("rowspan".to_owned(), json!(down));
                attrs.insert("colwidth".to_owned(), colwidth);
                let mut content = flow::grouped(self.blocks(cell, Place::Cell));
                if content.is_empty() {
                    content.push(json!({ "type": "paragraph" }));
                }
                let titles = count(cell, table::FILL) == Some(table::TITLES_FILL) && all_bold(cell);
                let kind = if titles { "tableHeader" } else { "tableCell" };
                cells.push(json!({ "type": kind, "attrs": attrs, "content": content }));
            }
            let mut row_json = Map::new();
            row_json.insert("type".to_owned(), json!("tableRow"));
            // A row is no shorter than its first cell says.
            if let Some(height) = cols.iter().find_map(|col| about(row, col, table::HEIGHT)) {
                let height = format!("{}px", exact(height) / 48.0);
                row_json.insert("attrs".to_owned(), json!({ "height": height }));
            }
            row_json.insert("content".to_owned(), Value::Array(cells));
            written.push(Value::Object(row_json));
        }
        json!({ "type": "table", "attrs": self.table_says(node), "content": written })
    }

    /// A table of languages as the old editor kept one: a row of cells of one language each for
    /// every row; none for an ordinary table.
    pub(crate) fn language_rows(&mut self, node: &Node, grid: &GridBody) -> Option<Vec<Value>> {
        let langs = languages::languages(node);
        if langs.is_empty() {
            return None;
        }
        let live = |lines: &mut dyn Iterator<Item = &ed_api::model::Line>| -> Vec<LineId> {
            lines.filter(|line| line.is_live()).map(ed_api::model::Line::id).collect()
        };
        let (rows, cols) = (live(&mut grid.rows()), live(&mut grid.cols()));
        let shares: Vec<i64> = cols
            .iter()
            .map(|col| {
                rows.iter().find_map(|row| grid.cell(*row, *col).and_then(|cell| count(cell, table::WIDTH)))
            })
            .map(|width| width.unwrap_or(0))
            .collect();
        let widths = match shares.as_slice() {
            [start, end] if *start > 0 && *end > 0 && start.saturating_mul(3) < end.saturating_mul(2) => {
                "narrow-start"
            }
            [start, end] if *start > 0 && *end > 0 && end.saturating_mul(3) < start.saturating_mul(2) => {
                "narrow-end"
            }
            _ => "even",
        };
        let divider = said(node, table::LINES) != Some(table::NO_LINES);
        let mut written = Vec::new();
        for row in &rows {
            let mut cells = Vec::new();
            let mut show = None;
            for (along, col) in cols.iter().enumerate() {
                let Some(cell) = grid.cell(*row, *col) else { continue };
                if along == 0 {
                    show = said(cell, languages::SHOW);
                }
                let lang = said(cell, languages::LANG).map_or_else(
                    || langs.get(along).map_or_else(String::new, ToString::to_string),
                    ToOwned::to_owned,
                );
                let mut attrs = Map::new();
                attrs.insert("lang".to_owned(), json!(lang));
                for (name, old) in [
                    (languages::FROM, "translatedFrom"),
                    (languages::SOURCE_DIGEST, "sourceDigest"),
                    (languages::OWN_DIGEST, "ownDigest"),
                ] {
                    attrs.insert(old.to_owned(), json!(said(cell, name)));
                }
                let mut content = flow::grouped(self.blocks(cell, Place::Cell));
                if content.is_empty() {
                    content.push(json!({ "type": "paragraph" }));
                }
                cells.push(json!({ "type": "parallelCell", "attrs": attrs, "content": content }));
            }
            let attrs = json!({
                "divider": divider,
                "widths": widths,
                "gap": said(node, languages::GAP).unwrap_or("sm"),
                "fill": "manual",
                "show": show,
                "section": said(node, languages::PART),
            });
            written.push(json!({ "type": "parallelRow", "attrs": attrs, "content": cells }));
        }
        Some(written)
    }

    /// What a table says of itself as a whole: the side its first column is at, the colour of
    /// its lines, whether its columns keep their widths.
    fn table_says(&self, node: &Node) -> Map<String, Value> {
        let mut attrs = Map::new();
        let other = said(node, table::SIDE) == Some(table::OTHER);
        attrs.insert("dir".to_owned(), json!(if self.rtl == other { "ltr" } else { "rtl" }));
        if let Some(line) = count(node, table::LINE_COLOR) {
            attrs.insert("borderColor".to_owned(), json!(colour(line)));
        }
        if crate::flag(node, table::LOCKED) == Some(true) {
            attrs.insert("locked".to_owned(), json!(true));
        }
        attrs
    }
}

/// What a cell says about itself besides what it holds: the colour behind it, where its
/// content stands in its room, and that it has no lines where its table has none.
fn cell_says(cell: &Node, bare: bool) -> Map<String, Value> {
    let mut attrs = Map::new();
    let fill = count(cell, table::FILL).filter(|fill| *fill != table::TITLES_FILL || !all_bold(cell));
    attrs.insert("backgroundColor".to_owned(), json!(fill.map(colour)));
    let stands = said(cell, table::ALIGN).filter(|at| [table::MIDDLE, table::BOTTOM].contains(at));
    attrs.insert("verticalAlign".to_owned(), json!(stands));
    if bare {
        for side in ["borderTop", "borderBottom", "borderLeft", "borderRight"] {
            attrs.insert(side.to_owned(), json!("none"));
        }
    }
    attrs
}
