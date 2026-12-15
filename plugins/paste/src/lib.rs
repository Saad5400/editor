//! Content put in at the caret: blocks of text with their looks, titles, items of lists and
//! tables, as whoever read a clipboard hands them over. The plugins that own those kinds keep
//! their say: what they would refuse from a user they refuse here.

use std::sync::Arc;

use ed_api::model::{AttrValue, NodeId, NodePos, PropKey, Props, TextProps};
use ed_api::{Applied, Args, CommandError, Name, Plugin, RegisterError, Registrar, Tx, attr_key, kind_id};
use ed_plugin_clause as clause;
use ed_plugin_document as document;
use ed_plugin_editing as editing;
use ed_plugin_field as field;
use ed_plugin_heading as heading;
use ed_plugin_image as image;
use ed_plugin_list as list;
use ed_plugin_marks as marks;
use ed_plugin_note as note;
use ed_plugin_paragraph as paragraph;
use ed_plugin_quote as quote;
use ed_plugin_table as table;

pub const ID: &str = "paste";
/// Put content at the caret, in place of what is picked. The content is blocks, said in named
/// values that start with the block's number and a dot: `n` is how many blocks; `0.kind` is `p`
/// for a paragraph, `h` for a title (with `0.level`, 1 to 6) or `table`. A block of text may say
/// `0.list` (a kind of list) with `0.depth`, `0.align` (`center`, `end`, `justify`), `0.dir`
/// (`rtl`, `ltr`), `0.quote` (yes for a quote) and any of a paragraph's settings under its own
/// name (`0.indent-start`, `0.space-after`, `0.line-percent`, `0.tabs`, …); its text is `0.n` stretches, each `0.0.text` with, where wanted, `0.0.bold`,
/// `0.0.italic`, `0.0.underline`, `0.0.strike`, `0.0.code`, `0.0.raise` (`super`, `sub`), `0.0.color`, `0.0.highlight`, `0.0.size`,
/// `0.0.font` and `0.0.link`. `0.0.bold` said to be not so is kept where the block's text is bold of
/// itself — a title's, a clause's title's — and says nothing anywhere else. A stretch that says `0.0.object` is an object carried as itself —
/// a field — written as its plugin wrote it out. A stretch that says `0.0.image` in place of text is a picture had
/// from that address, `0.0.width` by `0.0.height` in 1/64 point, with `0.0.alt` for what it shows
/// in words; one that floats says `0.0.x` and `0.0.y` from its block's corner in 1/64 point, from the
/// sheet's corner with `0.0.page`, under the page's text with `0.0.behind` and the text round it with
/// `0.0.wrap`. A block says `0.ref` for the name it is known by, unless a block has that name. A table says `0.rows` and `0.cols`, and each cell its own blocks
/// the same way under `0.<row>.<col>.`; a cell that lies over more than its own place says
/// `0.<row>.<col>.cols` and `.rows`, and the places it lies over hold nothing; a cell may say the
/// colour behind it (`.fill`) and where what it holds stands (`.stand`: `middle`, `bottom`). A
/// column that says how wide it is says `0.width.<col>` in 1/64 point, a row the least it is tall
/// `0.height.<row>`, and the table how many rows at its head are shown again on each page
/// (`0.header`), the colour of its lines (`0.line-color`), which are drawn (`0.lines`: `none`,
/// `between`) and `0.side` `other` where it starts at the other side than its page. A block of text that says `0.block` was
/// carried as what its plugin wrote of it — a block of a clause — and is made that again.
///
/// With `into` — `head`, `foot`, `first-head`, `first-foot`, `even-head`, `even-foot` — the
/// content is what stands at the head or the foot of pages, of every page, of the first only or
/// of even pages, in place of what stood there; with `section` (the block a section starts at),
/// that section's own.
///
/// With `after` — the name an application gave a block, or the block's own id, or `true` for
/// the document's last block — the content is put in blocks of its own after that block: what
/// an application adds to a document that it did not write there by hand. The caret stays where
/// it was, and no caret is needed. `ref`, if said, is the name the first block brought is known
/// by from then on — a name no block has.
///
/// The first block of text goes into the caret's block, and gives it its kind if that block was
/// empty; every block after it is a block of its own, and what stood after the caret ends the
/// last one. A table goes after the caret's block — unless it is all that is brought and the
/// caret is in a table: then its cells are written into the cells there, from the caret's cell
/// (or the first of the cells picked) on, each in place of what its cell held.
pub const PASTE: &str = "paste";

/// No more blocks than this are put in at once, and no more stretches in one block.
const MOST_BLOCKS: i64 = 5000;
const MOST_RUNS: i64 = 2000;
/// A table inside a table inside a table is as deep as it goes.
const DEEPEST: usize = 3;

struct Run {
    text: Arc<str>,
    looks: Vec<(PropKey, Option<AttrValue>)>,
    /// The text says it is not bold: kept only in a block whose text is bold of itself, a
    /// title's, where saying nothing would mean being bold.
    plain: bool,
    /// In place of text: an object put in by the command of the plugin whose it is, told this.
    object: Option<(&'static str, Args)>,
}

/// The commands that put an object in again as itself, by the name it was carried under: only
/// these are run for what a clipboard says, whatever it says.
const BRINGERS: [&str; 2] = [field::INSERT_FIELD, note::INSERT_NOTE];

/// What blocks are carried as on a clipboard, by name: only these are read, whatever it says.
const BLOCKS: [&str; 1] = [clause::CARRIED];

/// What an object or a block carried on a clipboard says, read back (`ed_api::carried`): the one
/// of the known names it was carried under, and what it is told. Nothing for what does not read
/// so, or goes by a name that is not known here.
fn carried(said: &str, known: &[&'static str]) -> Option<(&'static str, Args)> {
    let (name, told) = ed_api::carried::read(said)?;
    let known = known.iter().find(|known| **known == name).copied()?;
    Some((known, told))
}

struct Words {
    /// A title's level; none for a paragraph.
    level: Option<i64>,
    list: Option<(Arc<str>, i64)>,
    /// Its number is closed by a bracket.
    bracket: bool,
    align: Option<Arc<str>>,
    dir: Option<Arc<str>>,
    /// It is a quote.
    quote: bool,
    /// What it says of how it is set, as the paragraph's own settings are named.
    set: Vec<(&'static str, AttrValue)>,
    /// What the block was carried as, for the plugin whose it is to make it that again.
    carried: Option<Args>,
    /// The name it is known by, where no block has that name yet.
    name: Option<Arc<str>>,
    runs: Vec<Run>,
}

/// A cell of a table brought: how many columns and rows it lies over, and its blocks.
struct Cell {
    cols: usize,
    rows: usize,
    blocks: Vec<Block>,
    /// The colour behind it and where what it holds stands in its room, where it says.
    fill: Option<AttrValue>,
    stand: Option<AttrValue>,
}

/// What a table brought says of itself beside its cells: how wide each column says it is, the
/// least each row is tall, and how many rows at its head are shown again on every page.
struct Shape {
    widths: Vec<Option<i64>>,
    heights: Vec<Option<i64>>,
    header: Option<i64>,
    whole: bool,
    /// The colour of its lines, and which of them are drawn, as `set-table-lines` says them.
    line: Option<AttrValue>,
    lines: Option<AttrValue>,
    /// Whether its first column stands at the other side than its page starts at.
    other: bool,
}

enum Block {
    Words(Words),
    /// Rows of cells, and what the table says of itself.
    Table(Vec<Vec<Cell>>, Shape),
}

fn bad(name: &str) -> CommandError {
    CommandError::BadArg(Arc::from(name))
}

/// There is no caret to write at: the content cannot go in.
fn nowhere() -> CommandError {
    bad("n")
}

/// A whole number said under a name, within its bounds; `otherwise` where nothing is said.
fn number(args: &Args, name: &str, bounds: (i64, i64), otherwise: Option<i64>) -> Result<i64, CommandError> {
    match (args.get(name), otherwise) {
        (Some(AttrValue::Int(said)), _) if (bounds.0..=bounds.1).contains(said) => Ok(*said),
        (None | Some(AttrValue::Null), Some(otherwise)) => Ok(otherwise),
        _ => Err(bad(name)),
    }
}

/// One of a few words said under a name, or nothing.
/// The colour of a table's lines and which of them are drawn, as a table brought says them.
fn lines_of(args: &Args, under: &str) -> Result<(Option<AttrValue>, Option<AttrValue>), CommandError> {
    let name = format!("{under}line-color");
    let line = match args.get(&name) {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => Some(AttrValue::Int(*color)),
        Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
    };
    let lines =
        one_of(args, &format!("{under}lines"), &[table::NO_LINES, table::LINES_BETWEEN])?.map(AttrValue::Str);
    Ok((line, lines))
}

fn one_of(args: &Args, name: &str, known: &[&str]) -> Result<Option<Arc<str>>, CommandError> {
    match args.get(name) {
        None | Some(AttrValue::Null) => Ok(None),
        Some(AttrValue::Str(said)) if known.contains(&&**said) => Ok(Some(Arc::clone(said))),
        Some(_) => Err(bad(name)),
    }
}

/// Text a user could have typed: no control characters but the tab and the line break.
fn typable(text: &str) -> bool {
    text.chars().all(|c| !c.is_control() || c == '\t' || c == '\n')
}

fn run(args: &Args, under: &str) -> Result<Run, CommandError> {
    // A picture: one character that says where the picture is had from and how large it stands.
    let pictured = format!("{under}image");
    if let Some(src) = args.get(&pictured) {
        let said = |name: &str| args.get(&format!("{under}{name}"));
        let (Some(width), Some(height)) = (said("width"), said("height")) else {
            return Err(bad(&pictured));
        };
        let mut looks = image::brought(src, width, height, said("alt")).ok_or_else(|| bad(&pictured))?;
        let flags = [said("page"), said("behind"), said("wrap"), said("clear")];
        looks.extend(image::floating(said("x"), said("y"), flags).ok_or_else(|| bad(&pictured))?);
        return Ok(Run { text: Arc::from(image::OBJECT.to_string()), looks, plain: false, object: None });
    }
    // An object carried as itself: the command of its plugin puts it in.
    let carries = format!("{under}object");
    if let Some(said) = args.get(&carries) {
        let object = match said {
            AttrValue::Str(said) => carried(said, &BRINGERS).ok_or_else(|| bad(&carries))?,
            _ => return Err(bad(&carries)),
        };
        return Ok(Run { text: Arc::from(""), looks: Vec::new(), plain: false, object: Some(object) });
    }
    let name = format!("{under}text");
    let text = match args.get(&name) {
        Some(AttrValue::Str(text)) if !text.is_empty() && typable(text) => Arc::clone(text),
        _ => return Err(bad(&name)),
    };
    let mut looks = Vec::new();
    let all = [
        marks::BOLD,
        marks::ITALIC,
        marks::UNDERLINE,
        marks::STRIKE,
        marks::CODE,
        marks::RAISE,
        marks::COLOR,
        marks::HIGHLIGHT,
        marks::SIZE,
        marks::FONT,
        marks::LINK,
    ];
    let mut plain = false;
    for look in all {
        let name = format!("{under}{look}");
        match args.get(&name) {
            None | Some(AttrValue::Null) => {}
            // Text said to be not bold, as HTML says it of text in a title. Said to be upright
            // it says nothing: no block's text is slanted of itself.
            Some(AttrValue::Bool(false)) if look == marks::BOLD => plain = true,
            Some(AttrValue::Bool(false)) if look == marks::ITALIC => {}
            Some(value) if marks::admits(look, value) => looks.push((marks::key(look), Some(value.clone()))),
            Some(_) => return Err(bad(&name)),
        }
    }
    Ok(Run { text, looks, plain, object: None })
}

// How wide its columns, or tall its rows, say they are, where they say.
fn sizes(args: &Args, under: &str, count: i64, range: (i64, i64)) -> Result<Vec<Option<i64>>, CommandError> {
    (0..count)
        .map(|at| Ok(Some(number(args, &format!("{under}{at}"), range, Some(0))?).filter(|said| *said > 0)))
        .collect()
}

/// What a block that starts a section says: it starts one where it is put, as a block of the
/// document.
fn sections_said(
    args: &Args,
    under: &str,
    set: &mut Vec<(&'static str, AttrValue)>,
) -> Result<(), CommandError> {
    for name in document::settings().chain([document::SECTION]) {
        let said = format!("{under}{name}");
        match args.get(&said) {
            None | Some(AttrValue::Null) => {}
            Some(value) if document::admits(name, value) => set.push((name, value.clone())),
            Some(_) => return Err(CommandError::BadArg(Arc::from(said))),
        }
    }
    Ok(())
}

fn blocks(args: &Args, under: &str, depth: usize) -> Result<Vec<Block>, CommandError> {
    let count = number(args, &format!("{under}n"), (0, MOST_BLOCKS), None)?;
    let mut found = Vec::new();
    for at in 0..count {
        let under = format!("{under}{at}.");
        let kind = one_of(args, &format!("{under}kind"), &["p", "h", "table"])?;
        if kind.as_deref() == Some("table") {
            if depth >= DEEPEST {
                return Err(bad(&format!("{under}kind")));
            }
            let rows = number(args, &format!("{under}rows"), (1, table::MOST.0), None)?;
            let cols = number(args, &format!("{under}cols"), (1, table::MOST.1), None)?;
            let mut all = Vec::new();
            for row in 0..rows {
                let mut cells = Vec::new();
                for col in 0..cols {
                    let under = format!("{under}{row}.{col}.");
                    // A cell lies over its own place, or over more of them, never past the table's edge.
                    let over = |name: &str, most: i64, at: i64| -> Result<usize, CommandError> {
                        let said =
                            number(args, &format!("{under}{name}"), (1, most.saturating_sub(at)), Some(1))?;
                        Ok(usize::try_from(said).unwrap_or(1))
                    };
                    let (wide, tall) = (over("cols", cols, col)?, over("rows", rows, row)?);
                    let blocks = blocks(args, &under, depth.saturating_add(1))?;
                    let fill = match args.get(&format!("{under}fill")) {
                        None | Some(AttrValue::Null) => None,
                        Some(AttrValue::Int(color)) if u32::try_from(*color).is_ok() => {
                            Some(AttrValue::Int(*color))
                        }
                        Some(_) => return Err(bad(&format!("{under}fill"))),
                    };
                    let stand = one_of(args, &format!("{under}stand"), &[table::MIDDLE, table::BOTTOM])?;
                    let stand = stand.map(AttrValue::Str);
                    cells.push(Cell { cols: wide, rows: tall, blocks, fill, stand });
                }
                all.push(cells);
            }
            let widths = sizes(args, &format!("{under}width."), cols, table::WIDTHS)?;
            let heights = sizes(args, &format!("{under}height."), rows, table::HEIGHTS)?;
            let header = number(args, &format!("{under}header"), (1, table::MOST_HEADER.min(rows)), Some(0))?;
            let header = Some(header).filter(|header| *header > 0);
            let name = format!("{under}whole");
            let whole = match args.get(&name) {
                None => false,
                Some(AttrValue::Bool(whole)) => *whole,
                Some(_) => return Err(CommandError::BadArg(Arc::from(name))),
            };
            let (line, lines) = lines_of(args, &under)?;
            let other = one_of(args, &format!("{under}side"), &[table::OTHER])?.is_some();
            found.push(Block::Table(all, Shape { widths, heights, header, whole, line, lines, other }));
            continue;
        }
        let level = match kind.as_deref() {
            Some("h") => Some(number(args, &format!("{under}level"), (1, heading::LEVELS), None)?),
            _ => None,
        };
        let as_block = format!("{under}block");
        let carried = match args.get(&as_block) {
            None | Some(AttrValue::Null) => None,
            Some(AttrValue::Str(said)) => Some(carried(said, &BLOCKS).ok_or_else(|| bad(&as_block))?.1),
            Some(_) => return Err(bad(&as_block)),
        };
        // What starts a clause is a title by the clause's word, not a title of the document's levels.
        let starts = carried.as_ref().is_some_and(|told| told.get("title") == Some(&AttrValue::Bool(true)));
        let level = level.filter(|_| !starts);
        let kinds = list::KINDS;
        let listed = one_of(args, &format!("{under}list"), &kinds)?;
        let list = match listed {
            Some(kind) => Some((kind, number(args, &format!("{under}depth"), (0, list::DEEPEST), Some(0))?)),
            None => None,
        };
        let align = one_of(args, &format!("{under}align"), &["center", "end", "justify"])?;
        let dir = one_of(args, &format!("{under}dir"), &["rtl", "ltr"])?;
        // What the block says of how it is set: its indents, the room around it, its lines, its tabs.
        let mut set = Vec::new();
        for name in paragraph::SETTINGS {
            let said = format!("{under}{name}");
            match args.get(&said) {
                None | Some(AttrValue::Null) => {}
                Some(value) if paragraph::admits(name, value) => set.push((name, value.clone())),
                Some(_) => return Err(bad(&said)),
            }
        }
        sections_said(args, &under, &mut set)?;
        let quote = match args.get(&format!("{under}quote")) {
            None | Some(AttrValue::Null) => false,
            Some(AttrValue::Bool(quote)) => *quote,
            Some(_) => return Err(bad(&format!("{under}quote"))),
        };
        let bracket = matches!(args.get(&format!("{under}bracket")), Some(AttrValue::Bool(true)));
        let name = match args.get(&format!("{under}ref")) {
            None | Some(AttrValue::Null) => None,
            Some(AttrValue::Str(name)) if paragraph::nameable(name) => Some(Arc::clone(name)),
            Some(_) => return Err(bad(&format!("{under}ref"))),
        };
        let count = number(args, &format!("{under}n"), (0, MOST_RUNS), Some(0))?;
        let mut runs = Vec::new();
        for at in 0..count {
            runs.push(run(args, &format!("{under}{at}."))?);
        }
        found.push(Block::Words(Words { level, list, bracket, align, dir, quote, set, carried, name, runs }));
    }
    Ok(found)
}

fn units(text: &str) -> u64 {
    u64::try_from(text.encode_utf16().count()).unwrap_or(u64::MAX)
}

/// Give a block the kind and the settings of a block that was brought: a title of its level or a
/// paragraph, an item of its list or none, where its lines stand. A block that is neither a
/// paragraph nor a title — the title of a clause — stays the kind it is.
fn dress(tx: &mut Tx<'_>, node: NodeId, words: &Words) -> Result<(), CommandError> {
    let (plain, title) = (kind_id(&Name::new(paragraph::NODE)), kind_id(&Name::new(heading::NODE)));
    let kind = tx.doc().node(node).map(|found| found.kind());
    let key = |name: &str| attr_key(&Name::new(name));
    if kind == Some(plain) || kind == Some(title) {
        tx.set_kind(node, if words.level.is_some() { title } else { plain })?;
        tx.set_attr(node, key(heading::LEVEL), words.level.map(AttrValue::Int))?;
        if words.level.is_none() {
            tx.set_attr(node, key(heading::NUMBERED), None)?;
        }
    }
    let word = |said: &Option<Arc<str>>| said.as_ref().map(|said| AttrValue::Str(Arc::clone(said)));
    let (listed, depth) = match &words.list {
        Some((kind, depth)) => {
            (Some(AttrValue::Str(Arc::clone(kind))), Some(*depth).filter(|depth| *depth > 0))
        }
        None => (None, None),
    };
    tx.set_attr(node, key(list::LIST), listed)?;
    tx.set_attr(node, key(list::LEVEL), depth.map(AttrValue::Int))?;
    tx.set_attr(node, key(list::START), None)?;
    let bracket = words.list.is_some() && words.bracket;
    tx.set_attr(node, key(list::BRACKET), bracket.then_some(AttrValue::Bool(true)))?;
    tx.set_attr(node, key(paragraph::ALIGN), word(&words.align))?;
    tx.set_attr(node, key(paragraph::DIRECTION), word(&words.dir))?;
    tx.set_attr(node, key(quote::QUOTE), words.quote.then_some(AttrValue::Bool(true)))?;
    for name in paragraph::SETTINGS {
        let said = words.set.iter().find(|(set, _)| *set == name).map(|(_, value)| value.clone());
        tx.set_attr(node, key(name), said)?;
    }
    // Section settings only on a block of the document itself: one put in a cell starts none.
    // What a block already says of its section stays where the words put in it say nothing.
    let top = tx.doc().parent_of(node) == Some(tx.doc().root().id());
    for name in document::settings().chain([document::SECTION]) {
        let said = words.set.iter().find(|(set, _)| *set == name).map(|(_, value)| value.clone());
        if let Some(said) = said.filter(|_| top) {
            tx.set_attr(node, key(name), Some(said))?;
        }
    }
    Ok(())
}

/// Give a table just made what it says of itself: its columns as wide as they say, each said in
/// the column's first cell; its rows as tall as they say; its rows at the head. `cells` are the
/// table's cells row by row, none lying over another yet, `across` how many a row has.
fn widen(tx: &mut Tx<'_>, cells: &[NodeId], across: usize, shape: &Shape) -> Result<(), CommandError> {
    for (said, cell) in shape.widths.iter().zip(cells) {
        if let Some(said) = said {
            tx.place_caret(*cell, 0)?;
            tx.run(table::SET_COLUMN_WIDTH, &Args::new().with("width", AttrValue::Int(*said)))?;
        }
    }
    for (said, cell) in shape.heights.iter().zip(cells.iter().step_by(across.max(1))) {
        if let Some(said) = said {
            tx.place_caret(*cell, 0)?;
            tx.run(table::SET_ROW_HEIGHT, &Args::new().with("height", AttrValue::Int(*said)))?;
        }
    }
    if let (Some(rows), Some(cell)) = (shape.header, cells.first()) {
        tx.place_caret(*cell, 0)?;
        tx.run(table::SET_TABLE_HEADER, &Args::new().with("rows", AttrValue::Int(rows)))?;
    }
    if let (true, Some(cell)) = (shape.whole, cells.first()) {
        tx.place_caret(*cell, 0)?;
        tx.run(table::SET_ROWS_WHOLE, &Args::new().with("value", AttrValue::Bool(true)))?;
    }
    if let (true, Some(cell)) = (shape.line.is_some() || shape.lines.is_some(), cells.first()) {
        tx.place_caret(*cell, 0)?;
        let mut said = Args::new();
        if let Some(color) = &shape.line {
            said = said.with("color", color.clone());
        }
        if let Some(lines) = &shape.lines {
            said = said.with("value", lines.clone());
        }
        tx.run(table::SET_TABLE_LINES, &said)?;
    }
    if let (true, Some(cell)) = (shape.other, cells.first()) {
        tx.place_caret(*cell, 0)?;
        tx.run(table::SET_TABLE_SIDE, &Args::new().with("value", AttrValue::Str(Arc::from(table::OTHER))))?;
    }
    Ok(())
}

/// Where the caret goes on after a table that was brought, whose first cell's block is `first`:
/// into what stood after the caret (`tail`), or the block that follows the table (`after`). A
/// note's paragraph is no place to go on in, and where
/// nothing follows there is nowhere: then a paragraph is made after the table for what comes next.
fn onward(
    tx: &mut Tx<'_>,
    first: NodeId,
    tail: Option<NodeId>,
    after: Option<NodeId>,
) -> Result<Option<NodeId>, CommandError> {
    let follows = after.filter(|next| tx.doc().node(*next).is_some_and(|node| note::of(&node).is_none()));
    if let Some(next) = tail.or(follows) {
        return Ok(Some(next));
    }
    let Some(table) = tx.doc().parent_of(first).and_then(|cell| tx.doc().parent_of(cell)) else {
        return Ok(None);
    };
    Ok(Some(tx.insert_node(kind_id(&Name::new(paragraph::NODE)), NodePos::After(table))?))
}

/// The blocks that took the kind of what was brought, in their order, each with what it was
/// carried as.
type Brought = Vec<(NodeId, Option<Args>)>;

/// The name an object is put in under, and what its command is told: a name of its own, which
/// no other object of the document has — the next number of the one who brings it — or, for a
/// field that was cut out or whose block is written anew, the name it had; one copied beside
/// itself is another field.
fn named(tx: &mut Tx<'_>, command: &str, told: &Args) -> Result<(Args, Arc<str>), CommandError> {
    let fresh = tx.fresh(1)?;
    let made = format!("o{}-{}", fresh.actor().get(), fresh.counter());
    let (told, had) = told.clone().without(field::WAS);
    let name = match had {
        Some(AttrValue::Str(had))
            if command == field::INSERT_FIELD && field::find(tx.doc(), &had).is_none() =>
        {
            had
        }
        _ => Arc::from(made),
    };
    Ok((told, name))
}

/// Write the stretches of a block that was brought into `target` from `at` on, and say where
/// they end. `carried` is what the block was carried as, where it took the kind of what was
/// brought: a clause's title is made of it only once everything is written.
fn write(
    tx: &mut Tx<'_>,
    target: NodeId,
    mut at: u64,
    runs: &[Run],
    carried: Option<&Args>,
) -> Result<u64, CommandError> {
    // The look the block's text starts from: its kind's, or a clause's title's.
    let becomes = carried.and_then(|told| clause::brought_look(&*tx.doc().node(target)?, told));
    let bold_of_itself = becomes.or_else(|| tx.starts_as(target)).is_some_and(|start| start.bold);
    for run in runs {
        if let Some((command, told)) = &run.object {
            // A name of its own, which no other object of the document has: the next
            // number of the one who brings it.
            let (told, name) = named(tx, command, told)?;
            tx.place_caret(target, at)?;
            tx.run(command, &told.with("id", AttrValue::Str(name)))?;
            at = at.saturating_add(1);
            continue;
        }
        let mut looks = Props::default().with(&run.looks);
        // Text that says it is not bold says so where the block's text is bold of itself;
        // anywhere else it is plain by saying nothing.
        if run.plain && bold_of_itself {
            looks = looks.with(&[(marks::key(marks::BOLD), Some(AttrValue::Bool(false)))]);
        }
        tx.insert_text(target, at, &run.text, TextProps::Set(looks))?;
        at = at.saturating_add(units(&run.text));
    }
    Ok(at)
}

/// Put blocks in at the caret, one after another; the caret is left after the last. `brought`
/// takes the blocks that became what was brought.
fn put(tx: &mut Tx<'_>, all: &[Block], brought: &mut Brought) -> Result<(), CommandError> {
    // Whether the caret's block is the one to write into: at the start, and after a table.
    let mut here = true;
    // After a table that nothing of the caret's block stood after, the caret is at the start of a
    // block that was there before: what is brought next is no part of it.
    let mut strange = false;
    for block in all {
        let Some((node, at)) = tx.head() else {
            return Err(nowhere());
        };
        match block {
            Block::Words(words) => {
                if strange && tx.doc().text_len(node).unwrap_or(0) > 0 {
                    tx.split(node, 0)?;
                }
                strange = false;
                let (target, at) = if here {
                    // An empty block takes the kind of what is brought; one with text keeps its own.
                    if tx.doc().text_len(node) == Some(0) {
                        dress(tx, node, words)?;
                        brought.push((node, words.carried.clone()));
                    }
                    (node, at)
                } else {
                    // What stood after the caret goes on into the new block, after what is brought.
                    let new = tx.split(node, at)?;
                    // A block's name stays with the block it names.
                    tx.set_attr(new, attr_key(&Name::new(paragraph::REF)), None)?;
                    dress(tx, new, words)?;
                    brought.push((new, words.carried.clone()));
                    (new, 0)
                };
                // What it was carried as, where the block took the kind of what is brought.
                let carried =
                    brought.last().filter(|(node, _)| *node == target).and_then(|(_, told)| told.clone());
                let at = write(tx, target, at, &words.runs, carried.as_ref())?;
                let reference = attr_key(&Name::new(paragraph::REF));
                if let Some(name) = &words.name
                    && paragraph::find(tx.doc(), name).is_none()
                    && tx.doc().node(target).is_some_and(|node| node.attr(reference).is_none())
                {
                    tx.set_attr(target, reference, Some(AttrValue::Str(Arc::clone(name))))?;
                }
                tx.place_caret(target, at)?;
                here = false;
            }
            Block::Table(rows, shape) => {
                // What stood after the caret goes after the table.
                let tail =
                    if at < tx.doc().text_len(node).unwrap_or(0) { Some(tx.split(node, at)?) } else { None };
                tx.place_caret(node, at)?;
                let width = rows.first().map_or(0, Vec::len);
                let size = |count: usize| AttrValue::Int(i64::try_from(count).unwrap_or(i64::MAX));
                let made = Args::new().with("rows", size(rows.len())).with("cols", size(width));
                if tx.run(table::INSERT_TABLE, &made)? != Applied::Yes {
                    return Err(bad("kind"));
                }
                // The new cells, in reading order: each holds one empty block, the caret is in the first.
                let first = tx.head().map(|(cell, _)| cell).ok_or_else(nowhere)?;
                let order = ed_api::text_nodes(tx.doc());
                let from = order.iter().position(|found| *found == first).ok_or_else(nowhere)?;
                let count = rows.len().saturating_mul(width);
                let cells: Vec<NodeId> = order.iter().skip(from).take(count).copied().collect();
                let after = order.get(from.saturating_add(count)).copied();
                widen(tx, &cells, width, shape)?;
                // Cells that lie over more than their own place are made so first, while all are
                // empty: from the cell's own place to the last it lies over.
                for (at, cell) in rows.iter().flatten().enumerate() {
                    if cell.cols == 1 && cell.rows == 1 {
                        continue;
                    }
                    let down = cell.rows.saturating_sub(1).saturating_mul(width);
                    let last = at.saturating_add(down).saturating_add(cell.cols.saturating_sub(1));
                    let (Some(first), Some(last)) = (cells.get(at), cells.get(last)) else { continue };
                    let doc = tx.doc();
                    let ends = doc.anchor_at(*first, 0, ed_api::model::Side::Before).zip(doc.anchor_at(
                        *last,
                        0,
                        ed_api::model::Side::Before,
                    ));
                    if let Some((anchor, head)) = ends {
                        tx.select(Some(ed_api::Selection { anchor, head }));
                        // Two that would lie over one place: the second stays a cell of its own.
                        let _ = tx.run(table::MERGE_CELLS, &Args::new());
                    }
                }
                let shown = ed_api::text_nodes(tx.doc());
                for (cell, inside) in cells.iter().zip(rows.iter().flatten()) {
                    // A place another cell lies over holds nothing, and nothing is written there.
                    if !shown.contains(cell) {
                        continue;
                    }
                    tx.place_caret(*cell, 0)?;
                    if let Some(fill) = &inside.fill {
                        tx.run(table::SET_CELL_FILL, &Args::new().with("value", fill.clone()))?;
                    }
                    if let Some(stand) = &inside.stand {
                        tx.run(table::SET_CELL_ALIGN, &Args::new().with("value", stand.clone()))?;
                    }
                    put(tx, &inside.blocks, &mut Brought::new())?;
                }
                let Some(next) = onward(tx, first, tail, after)? else {
                    return Ok(());
                };
                tx.place_caret(next, 0)?;
                here = true;
                strange = tail.is_none();
            }
        }
    }
    Ok(())
}

/// Write the cells of a table brought into the cells of the table the caret is in, from the
/// caret's cell — or the first of the cells picked — on: each takes the place of what its cell
/// held. Cells that would stand past the table's edge are left out, and a place a cell lies over
/// takes nothing.
fn into_cells(tx: &mut Tx<'_>, from: NodeId, rows: &[Vec<Cell>]) -> Result<Applied, CommandError> {
    let mut written = false;
    for (down, cells) in rows.iter().enumerate() {
        for (across, cell) in cells.iter().enumerate() {
            let Some(texts) = table::cell_beside(tx.doc(), from, down, across) else { continue };
            let (Some(first), Some(last)) = (texts.first().copied(), texts.last().copied()) else { continue };
            // What the cell held goes: all of it is picked and erased, and one empty block is left.
            let end = tx.doc().text_len(last).unwrap_or(0);
            if texts.len() > 1 || end > 0 {
                let doc = tx.doc();
                let ends = doc.anchor_at(first, 0, ed_api::model::Side::Before).zip(doc.anchor_at(
                    last,
                    end,
                    ed_api::model::Side::After,
                ));
                let Some((anchor, head)) = ends else { continue };
                tx.select(Some(ed_api::Selection { anchor, head }));
                tx.run(editing::DELETE_BACKWARD, &Args::new())?;
            }
            tx.place_caret(first, 0)?;
            put(tx, &cell.blocks, &mut Brought::new())?;
            written = true;
        }
    }
    Ok(if written { Applied::Yes } else { Applied::NotApplicable })
}

/// Put another wording in the place of a clause's, with its looks: the clause named by `id`, or
/// the caret's. The new body is content said as `paste` takes it — blocks with their kinds, text
/// with its looks, fields carried as themselves, tables; `title`, if said, is the new words of the
/// title and `variant` which wording of the library's clause this is, as `set-clause-wording`
/// takes them. The title's settings stay; what the clause held goes; one step back brings it.
pub const PUT_CLAUSE_WORDING: &str = "put-clause-wording";

fn put_wording(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let all = blocks(args, "", 0)?;
    // The clause's own command changes its title and leaves its body one empty block.
    let mut told = Args::new().with("text", AttrValue::Str(Arc::from("")));
    for name in ["id", "title", "variant"] {
        if let Some(said) = args.get(name) {
            told = told.with(name, said.clone());
        }
    }
    if tx.run(clause::SET_CLAUSE_WORDING, &told)? != Applied::Yes {
        return Ok(Applied::NotApplicable);
    }
    // The caret is in the title now; the body is the clause's other block.
    let title = tx.head().map(|(node, _)| node).ok_or_else(nowhere)?;
    let id = tx.doc().node(title).and_then(|node| clause::clause_of(&node).cloned()).ok_or_else(nowhere)?;
    let body = clause::members(tx.doc(), &id).into_iter().find(|node| node.id() != title);
    let body = body.map(|node| node.id()).ok_or_else(nowhere)?;
    tx.place_caret(body, 0)?;
    // Everything written from here to what stood after the body is the clause's: also the
    // blocks that follow a table of the wording, which are written where a block of no clause
    // stood. How many blocks stood after the body does not change.
    let after = beside(tx.doc(), body).map_or(0, |(all, at)| all.len().saturating_sub(at).saturating_sub(1));
    put(tx, &all, &mut Brought::new())?;
    if let Some((all, at)) = beside(tx.doc(), title) {
        let name = attr_key(&Name::new(clause::CLAUSE));
        let written = all.iter().take(all.len().saturating_sub(after)).skip(at.saturating_add(1));
        for node in written.filter(|node| clause::clause_of(node).is_none()) {
            tx.set_attr(node.id(), name, Some(AttrValue::Str(Arc::clone(&id))))?;
        }
    }
    // A wording that starts with a table stands after the block the body was emptied to: that
    // block holds nothing and goes.
    if matches!(all.first(), Some(Block::Table(..))) && tx.doc().text_len(body) == Some(0) {
        tx.delete_node(body)?;
    }
    // Struck out too, where the clause was left.
    clause::strike_body(tx, &id)?;
    tx.place_caret(title, 0)?;
    Ok(Applied::Yes)
}

/// The blocks that stand side by side with a block, itself among them, and its place there.
fn beside(doc: &ed_api::model::Document, block: NodeId) -> Option<(Vec<Arc<ed_api::model::Node>>, usize)> {
    let (holder, _) = doc.index_in_parent(block)?;
    let holder = doc.node(holder)?;
    let ed_api::model::Body::Blocks(children) = holder.body() else {
        return None;
    };
    let live = children.iter().map(ed_api::model::Child::node).filter(|node| node.is_live());
    let all: Vec<Arc<ed_api::model::Node>> = live.cloned().collect();
    let at = all.iter().position(|node| node.id() == block)?;
    Some((all, at))
}

/// The block that content said to come `after` one comes after: none where nothing is said.
/// The words of notes stand at the document's end and are no place for content: the last block
/// is the last before them, and none of them can be named.
fn stood_after(tx: &Tx<'_>, args: &Args) -> Result<Option<NodeId>, CommandError> {
    let of_a_note = |node: &ed_api::model::Node| node.attr(attr_key(&Name::new(note::OF))).is_some();
    match args.get("after") {
        None | Some(AttrValue::Null | AttrValue::Bool(false)) => Ok(None),
        Some(AttrValue::Bool(true)) => {
            let ed_api::model::Body::Blocks(children) = tx.doc().root().body() else {
                return Err(bad("after"));
            };
            let shown = children.iter().map(ed_api::model::Child::node);
            let last = shown.filter(|node| node.is_live() && !of_a_note(node)).last();
            last.map(|node| Some(node.id())).ok_or_else(|| bad("after"))
        }
        Some(AttrValue::Str(name)) => {
            let found = paragraph::find(tx.doc(), name)
                .filter(|id| tx.doc().node(*id).is_some_and(|node| !of_a_note(&node)));
            found.map(Some).ok_or_else(|| bad("after"))
        }
        Some(_) => Err(bad("after")),
    }
}

/// Content put in blocks of its own after a block, with the caret left where it was.
fn put_after(tx: &mut Tx<'_>, args: &Args, all: &[Block], after: NodeId) -> Result<Applied, CommandError> {
    let name = match args.get("ref") {
        None | Some(AttrValue::Null) => None,
        Some(AttrValue::Str(name))
            if paragraph::nameable(name) && paragraph::find(tx.doc(), name).is_none() =>
        {
            Some(Arc::clone(name))
        }
        Some(_) => return Err(bad("ref")),
    };
    let before = tx.selection();
    // Two blocks made for it: the one the caret writes into, and one after it for what follows
    // a table — so that nothing brought is written into a block that was there, taking its name.
    let plain = kind_id(&Name::new(paragraph::NODE));
    let first = tx.insert_node(plain, NodePos::After(after))?;
    let spare = tx.insert_node(plain, NodePos::After(first))?;
    tx.place_caret(first, 0)?;
    let mut brought = Brought::new();
    put(tx, all, &mut brought)?;
    clause::bring(tx, &brought)?;
    // A table brought first stands after the block made for the caret: that block held nothing
    // and goes, and no block of text is the first to name.
    if matches!(all.first(), Some(Block::Table(..))) && tx.doc().text_len(first) == Some(0) {
        tx.delete_node(first)?;
    } else if let Some(name) = name {
        tx.set_attr(first, attr_key(&Name::new(paragraph::REF)), Some(AttrValue::Str(name)))?;
    }
    // The spare block goes where nothing was written into it.
    let unused = tx.doc().node(spare).is_some_and(|node| node.is_live() && node.kind() == plain);
    if unused && tx.doc().text_len(spare) == Some(0) && !brought.iter().any(|(node, _)| *node == spare) {
        tx.delete_node(spare)?;
    }
    tx.select(before);
    Ok(Applied::Yes)
}

fn paste(tx: &mut Tx<'_>, args: &Args) -> Result<Applied, CommandError> {
    let all = blocks(args, "", 0)?;
    if let Some(after) = stood_after(tx, args)?.filter(|_| !all.is_empty()) {
        return put_after(tx, args, &all, after);
    }
    if all.is_empty() || tx.head().is_none() {
        return Ok(Applied::NotApplicable);
    }
    // Content for the head or the foot of pages takes the place of what stood there, and the
    // caret stays where it was.
    let ends = ["head", "foot", "first-head", "first-foot", "even-head", "even-foot"];
    if let Some(into) = one_of(args, "into", &ends)? {
        let head = into.ends_with("head");
        let (first, even) = (into.starts_with("first"), into.starts_with("even"));
        let kind = match (first, even) {
            (true, _) => document::Which::First,
            (_, true) => document::Which::Even,
            _ => document::Which::Every,
        };
        // A section's own, where one is named.
        let mut which = Args::new().with("first", AttrValue::Bool(first)).with("even", AttrValue::Bool(even));
        let section = match args.get("section") {
            None | Some(AttrValue::Null) => None,
            Some(AttrValue::Str(id)) => {
                which = which.with("section", AttrValue::Str(Arc::clone(id)));
                Some(id.parse().map_err(|_| CommandError::BadArg(Arc::from("section")))?)
            }
            Some(_) => return Err(CommandError::BadArg(Arc::from("section"))),
        };
        let stood = |doc: &ed_api::model::Document| document::own_story(doc, head, kind, section);
        let before = tx.selection();
        if stood(tx.doc()).is_some() {
            tx.run(if head { document::REMOVE_PAGE_HEAD } else { document::REMOVE_PAGE_FOOT }, &which)?;
        }
        tx.run(if head { document::ADD_PAGE_HEAD } else { document::ADD_PAGE_FOOT }, &which)?;
        let block = stood(tx.doc()).and_then(|story| match story.body() {
            ed_api::model::Body::Blocks(children) => children.iter().next().map(|child| child.node().id()),
            _ => None,
        });
        tx.place_caret(block.ok_or_else(nowhere)?, 0)?;
        put(tx, &all, &mut Brought::new())?;
        tx.select(before);
        return Ok(Applied::Yes);
    }
    // A table and nothing else, brought to a table: its cells go into the cells there.
    let at = tx.spans().first().map(|(node, ..)| *node);
    if let ([Block::Table(rows, _)], Some(at)) = (all.as_slice(), at)
        && table::cell_beside(tx.doc(), at, 0, 0).is_some()
    {
        return into_cells(tx, at, rows);
    }
    // What is picked goes first, as when text is typed over it.
    let picked = tx.spans().iter().any(|(_, from, to)| to > from);
    if picked {
        tx.run(editing::DELETE_BACKWARD, &Args::new())?;
    }
    let mut brought = Brought::new();
    put(tx, &all, &mut brought)?;
    // Blocks carried as a clause's are a clause again.
    clause::bring(tx, &brought)?;
    Ok(Applied::Yes)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Paste;

pub fn plugin() -> Arc<dyn Plugin> {
    Arc::new(Paste)
}

impl Plugin for Paste {
    fn id(&self) -> Name {
        Name::new(ID)
    }

    fn requires(&self) -> Vec<Name> {
        [
            clause::ID,
            document::ID,
            editing::ID,
            field::ID,
            heading::ID,
            image::ID,
            list::ID,
            marks::ID,
            paragraph::ID,
            quote::ID,
            table::ID,
        ]
        .map(Name::new)
        .to_vec()
    }

    fn register(&self, r: &mut Registrar<'_>) -> Result<(), RegisterError> {
        r.command(&Name::new(PASTE), paste)?;
        r.command(&Name::new(PUT_CLAUSE_WORDING), put_wording)?;
        Ok(())
    }
}
