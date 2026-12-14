//! The contracts' editor as a program the application runs once a request (`ed-clm`): how a contract is
//! read from the old editor's JSON, written back to it, laid out, and made into a PDF file or a Word file.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ed_api::Registry;
use ed_api::display::Item;
use ed_api::inline::Fonts;
use ed_api::model::Document;
use ed_base::Au;
use ed_bind_server::{FileKind, Printer};
use ed_layout::{Geometry, Paginator, Policy, Resources};
use ed_text::Font;

pub mod blocks;
pub mod run;
pub mod verbs;

/// The sheet of a document that says nothing about its own: A4 with margins of an inch.
/// The actor a copy of a document is changed as before it is made into a file: nobody's, and
/// nothing it does is kept.
const PRINTER: u64 = 3;

/// A document without the clauses that may be left and were: what the parties agreed to. The
/// document itself is not touched; where a clause cannot be taken out it stays.
pub fn without_left(doc: &Document, registry: &Registry) -> Document {
    let left = left_clauses(doc, registry);
    if left.is_empty() {
        return doc.clone();
    }
    let mut tx = printing(doc, registry);
    take_out(&mut tx, left);
    tx.doc().clone()
}

/// A change made as the printer, who is nobody.
fn printing<'a>(doc: &'a Document, registry: &'a Registry) -> ed_api::Tx<'a> {
    let actor = ed_api::base::ActorId::new(PRINTER);
    ed_api::Tx::new(registry.schema(), &[], actor, doc, 1, None, None).within(registry)
}

/// The clauses that may be left and were, by their names.
fn left_clauses(doc: &Document, registry: &Registry) -> Vec<ed_api::model::AttrValue> {
    use ed_api::model::AttrValue;
    let asked = registry.ask(&ed_api::Name::new(ed_product_clm::clause::CLAUSES), doc, &ed_api::Args::new());
    asked
        .unwrap_or_default()
        .iter()
        .filter(|told| {
            let said = |name: &str| told.said.get(name) == Some(&AttrValue::Bool(true));
            said("optional") && told.said.get("accepted") == Some(&AttrValue::Bool(false))
        })
        .filter_map(|told| told.said.get("id").cloned())
        .collect()
}

fn take_out(tx: &mut ed_api::Tx<'_>, left: Vec<ed_api::model::AttrValue>) {
    for id in left {
        // One that cannot be taken out — nothing else of the document would be left — stays.
        let _ = tx.run(ed_product_clm::clause::REMOVE_CLAUSE, &ed_api::Args::new().with("id", id));
    }
}

/// The document as it read before its open suggestions: each of them left, or why they cannot be.
pub fn unanswered_left(doc: &Document, registry: &Registry) -> Result<Document, String> {
    let mut tx = printing(doc, registry);
    leave_unanswered(&mut tx, registry)?;
    Ok(tx.doc().clone())
}

fn leave_unanswered(tx: &mut ed_api::Tx<'_>, registry: &Registry) -> Result<(), String> {
    tx.run(ed_product_clm::suggest::REJECT, &ed_api::Args::new())
        .map_err(|why| format!("the open suggestions cannot be left: {why:?}"))?;
    registry.normalise(tx).map(|_| ()).map_err(|why| format!("the open suggestions cannot be left: {why:?}"))
}

/// What a field of a copy for outsiders is filled with: its value (`None` empties it) and, when said, the
/// name the application keeps for it (`Some(None)` takes it away).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filled {
    pub value: Option<String>,
    pub reference: Option<Option<String>>,
}

/// The copy of a contract someone outside the workspace is handed ([`outsider_copy`]), with the fields
/// filled with `values` as `ContractVariableInjectionService::inject` fills them — a field the document
/// has none of, or that takes no such value, is passed over — and the clauses that were left taken out.
pub fn cleaned_copy(
    doc: &Document,
    registry: &Registry,
    values: &BTreeMap<String, Filled>,
) -> Result<Document, String> {
    let copy = outsider_copy(doc, registry, |tx| {
        fill_leniently(tx, registry, values);
        let left = left_clauses(tx.doc(), registry);
        take_out(tx, left);
    })?;
    if !left_clauses(&copy, registry).is_empty() {
        return Err("the copy still holds a clause that was left".to_owned());
    }
    Ok(copy)
}

/// The copy of any document someone outside is handed: open suggestions left as before them, what
/// `agreed` does, no range of any kind — comments are ranges — and nothing of what was deleted or
/// suggested. Whatever cannot be taken out is an error: the document as it was is never handed over.
pub fn outsider_copy(
    doc: &Document,
    registry: &Registry,
    agreed: impl FnOnce(&mut ed_api::Tx<'_>),
) -> Result<Document, String> {
    let mut tx = printing(doc, registry);
    leave_unanswered(&mut tx, registry)?;
    agreed(&mut tx);
    let mut ranges = ed_api::base::IdRangeSet::new();
    for (id, _) in tx.doc().ranges().filter(|(_, range)| range.is_live()) {
        ranges.insert_id(id);
    }
    if !ranges.is_empty() {
        let op = tx.fresh(1).map_err(|why| format!("the copy cannot be made: {why:?}"))?;
        tx.push(ed_api::model::Op::Delete { op, elems: ranges })
            .map_err(|why| format!("a range cannot be taken out: {why:?}"))?;
    }
    // Sealed at a number, what was taken away is purged with what was deleted before.
    let actor = ed_api::base::ActorId::new(PRINTER);
    let sealed = doc
        .apply_txn(actor, &tx.finish().ops, &ed_api::model::AllowAll, 1)
        .map_err(|(why, _)| format!("the copy cannot be made: {why:?}"))?;
    let copy =
        sealed.purge_before(u64::MAX).map_err(|why| format!("what was deleted cannot be purged: {why:?}"))?;
    if copy.ranges().next().is_some() || copy.suggestions().next().is_some() {
        return Err("the copy still holds what is not handed over".to_owned());
    }
    Ok(copy)
}

/// Fill fields by their names for the application, passing over any the document has not or that will
/// not take what is said.
fn fill_leniently(tx: &mut ed_api::Tx<'_>, registry: &Registry, values: &BTreeMap<String, Filled>) {
    use ed_api::model::AttrValue;
    let asked =
        registry.ask(&ed_api::Name::new(ed_product_clm::field::FIELDS), tx.doc(), &ed_api::Args::new());
    let data: BTreeMap<String, Option<String>> = asked
        .unwrap_or_default()
        .iter()
        .filter_map(|told| match (told.said.get("id"), told.said.get("data")) {
            (Some(AttrValue::Str(id)), Some(AttrValue::Str(data))) => {
                Some((id.to_string(), Some(data.to_string())))
            }
            (Some(AttrValue::Str(id)), _) => Some((id.to_string(), None)),
            _ => None,
        })
        .collect();
    let word = |text: &str| AttrValue::Str(Arc::from(text));
    for (id, filled) in values {
        let Some(now) = data.get(id) else { continue };
        let value = filled.value.as_deref().map_or(AttrValue::Null, word);
        let mut args = ed_api::Args::new().with("id", word(id)).with("value", value);
        if let Some(reference) = &filled.reference {
            args = args.with(
                "data",
                referenced(now.as_deref(), reference.as_deref()).map_or(AttrValue::Null, |data| word(&data)),
            );
        }
        let _ = tx.run(ed_product_clm::field::SET_FIELD, &args);
    }
}

/// A field's data (`description`, `settings`, `reference_id`, as the import keeps them) with its
/// `reference_id` said again; `None` when nothing is left.
fn referenced(data: Option<&str>, reference: Option<&str>) -> Option<String> {
    let mut kept = data
        .and_then(|data| serde_json::from_str::<serde_json::Value>(data).ok())
        .and_then(|data| data.as_object().cloned())
        .unwrap_or_default();
    match reference.filter(|reference| !reference.is_empty()) {
        Some(reference) => kept.insert("reference_id".to_owned(), serde_json::Value::from(reference)),
        None => kept.remove("reference_id"),
    };
    (!kept.is_empty()).then(|| serde_json::Value::Object(kept).to_string())
}

/// The document with fields filled as a request for a file says, each by its name for the
/// application. A field there is none of, or one that takes no such value — a date that is no
/// date, a settled field — is said, not passed over: the file would not be what was asked for.
pub fn with_values(
    doc: &Document,
    registry: &Registry,
    values: &BTreeMap<String, String>,
) -> Result<Document, String> {
    let mut tx = printing(doc, registry);
    fill(&mut tx, values)?;
    Ok(tx.doc().clone())
}

fn fill(tx: &mut ed_api::Tx<'_>, values: &BTreeMap<String, String>) -> Result<(), String> {
    use ed_api::model::AttrValue;
    use ed_product_clm::field;
    for (id, value) in values {
        if field::find(tx.doc(), id).is_none() {
            return Err(format!("the field {id} cannot be filled: the document has none of that name"));
        }
        let word = |text: &str| AttrValue::Str(Arc::from(text));
        let args = ed_api::Args::new().with("id", word(id)).with("value", word(value));
        tx.run(field::SET_FIELD, &args).map_err(|why| format!("the field {id} cannot be filled: {why:?}"))?;
    }
    Ok(())
}

fn a4() -> Geometry {
    let inch = Au::points(72);
    Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    }
}

/// The file of a fonts directory that says which family stands in for which.
pub const STAND_INS: &str = "stand-ins.txt";

/// Whether a font file holds many weights in one (a table named `fvar` among its tables).
pub fn of_many_weights(file: &[u8]) -> bool {
    let count = match file.get(4..6) {
        Some(&[high, low]) => usize::from(u16::from_be_bytes([high, low])),
        _ => 0,
    };
    (0..count).any(|table| {
        let at = 12usize.saturating_add(table.saturating_mul(16));
        file.get(at..at.saturating_add(4)) == Some(b"fvar".as_slice())
    })
}

/// What a font file's name says: its family, and whether it is the bold and the italic of it.
/// `amiri.ttf` is the family `amiri`; `amiri-bold.ttf`, `amiri-italic.ttf` and `amiri-bold-italic.ttf`
/// are its other three. The combined suffix `BoldItalic` also names the heavy slanted face. `None` for a file that is no font's by its name.
pub fn named(file: &str) -> Option<(String, bool, bool)> {
    let (stem, kind) = file.rsplit_once('.')?;
    if !["ttf", "otf"].contains(&kind.to_lowercase().as_str()) {
        return None;
    }
    let mut parts = stem.split('-').map(str::to_lowercase);
    let family = parts.next().filter(|family| !family.is_empty())?;
    let (mut bold, mut italic) = (false, false);
    for part in parts {
        match part.as_str() {
            "bold" => bold = true,
            "italic" => italic = true,
            "bolditalic" | "italicbold" => {
                bold = true;
                italic = true;
            }
            "regular" => {}
            _ => return None,
        }
    }
    Some((family, bold, italic))
}

/// What reads a document as the old editor stored it — its JSON — into one of this editor's.
pub fn reader() -> Arc<ed_bind_server::Reader> {
    reader_in(None)
}

/// As [`reader`], with the fonts the documents are set in ([`fonts`]): what floated over the old
/// pages is put on the page it stood on by where the blocks stand in those fonts.
pub fn reader_in(fonts: Option<Arc<Fonts>>) -> Arc<ed_bind_server::Reader> {
    Arc::new(move |file: &[u8]| {
        let json = core::str::from_utf8(file).map_err(|error| error.to_string())?;
        let read = ed_clm_import::import_in(json, fonts.clone());
        let (document, report) = read.map_err(|why| format!("{why:?}"))?;
        Ok((document, report.left_out))
    })
}

/// What writes a document out as the old editor stored it — its JSON — for what of the
/// application still reads contracts so.
pub fn writer() -> Arc<ed_bind_server::Writer> {
    writer_in(None)
}

/// As [`writer`], with the fonts the documents are set in ([`fonts`]): what floats is said to
/// stand on the page its block stands on in those fonts.
pub fn writer_in(fonts: Option<Arc<Fonts>>) -> Arc<ed_bind_server::Writer> {
    Arc::new(move |doc: &ed_api::model::Document| ed_clm_export::export_in(doc, fonts.as_ref()))
}

/// What tells where the fields of a contract stand on the pages of the file [`printer`] makes
/// of it, laid out in the same fonts: `pages` — each page's `width` and `height` — and
/// `fields` — each field's `id`, its `page` counted from nought, and its box there (`x`, `y`
/// from the page's top left corner, `width`, `height`), all in points. A page of a contract
/// that is a PDF is as large as it was, and what stands on it is told on that size. A cover
/// before the first page is not counted. A page of a section is as large as its section's sheet.
pub fn placer(fonts: Arc<Fonts>) -> Arc<ed_bind_server::Writer> {
    let registry = Registry::build(&ed_product_clm::plugins()).ok();
    Arc::new(move |doc: &Document| {
        let Some(registry) = &registry else { return serde_json::Value::Null };
        let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), a4());
        pages.set_resources(Resources::new().with(Arc::clone(&fonts)));
        pages.update(doc);
        pages.run(usize::MAX);
        let own = own_sheets(doc);
        let points = |length: Au| f64::from(length.0) / 64.0;
        // Each page's size, and for one of a size of its own where its picture lies and how
        // much larger the page is than it is drawn.
        let sized: Vec<_> = (0..pages.pages().len())
            .map(|page| pages.show(page).and_then(|list| own_size(&list, &own)))
            .collect();
        let as_large: Vec<serde_json::Value> = sized
            .iter()
            .enumerate()
            .map(|(page, own)| {
                let sheet = pages.sheet(page);
                let (width, height) = own.map_or((sheet.width, sheet.height), |(.., size)| size);
                serde_json::json!({ "width": points(width), "height": points(height) })
            })
            .collect();
        let mut fields = Vec::new();
        let mut places = pages.places();
        for block in ed_api::text_nodes(doc) {
            let Some(node) = doc.node(block) else { continue };
            let ed_api::model::Body::Inline(runs) = node.body() else { continue };
            let mut at = 0_u64;
            for run in runs.iter().filter(|run| run.is_live()) {
                let offset = at;
                at = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
                let key = ed_api::prop_key(&ed_api::Name::new(ed_product_clm::field::FIELD), false);
                let Some(ed_api::model::AttrValue::Str(id)) = run.props().get(key) else { continue };
                let Some((page, rect)) = places.object(block, offset) else { continue };
                let (from, by) = sized
                    .get(page)
                    .copied()
                    .flatten()
                    .map_or(((Au::ZERO, Au::ZERO), 1.0), |(from, by, _)| ((from.x, from.y), by));
                fields.push(serde_json::json!({
                    "id": &**id,
                    "page": page,
                    "x": points(Au(rect.x.0.saturating_sub(from.0.0))) * by,
                    "y": points(Au(rect.y.0.saturating_sub(from.1.0))) * by,
                    "width": points(rect.width) * by,
                    "height": points(rect.height) * by,
                }));
            }
        }
        serde_json::json!({ "pages": as_large, "fields": fields })
    })
}

/// The fonts of a directory, as the files made of contracts are set in them: families, weights
/// and those that stand in for others, as [`printer`] reads them.
pub fn fonts(dir: &Path) -> Result<Arc<Fonts>, String> {
    gathered(dir).map(|(fonts, ..)| Arc::new(fonts))
}

/// The file of a fonts directory that says at which weights a family held in one file of many
/// weights is read: a line each, `readexpro = 300 600` — its plain text, then its bold.
pub const WEIGHTS: &str = "weights.txt";

/// A font at hand: its digest, its file's bytes, and the weight the file is read at where it holds many.
type Kept = (u128, Vec<u8>, Option<u16>);

/// The fonts of a directory, what is kept of each, and its families in the order of their files' names.
type Gathered = (Fonts, Vec<Kept>, Vec<String>);

/// What `weights.txt` says: for each family, the weight of its plain text and of its bold.
fn weights_said(dir: &Path) -> Result<Vec<(String, u16, u16)>, String> {
    let Ok(lines) = std::fs::read_to_string(dir.join(WEIGHTS)) else {
        return Ok(Vec::new());
    };
    let mut said = Vec::new();
    for line in lines.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let read = line.split_once('=').and_then(|(family, weights)| {
            let mut weights = weights.split_whitespace().map(str::parse::<u16>);
            let (plain, bold) = (weights.next()?.ok()?, weights.next()?.ok()?);
            let sound = weights.next().is_none() && (1..=1000).contains(&plain) && (1..=1000).contains(&bold);
            sound.then(|| (Fonts::key(family), plain, bold))
        });
        said.push(read.ok_or_else(|| format!("{WEIGHTS}: `{line}` is not `family = plain bold`"))?);
    }
    Ok(said)
}

// Match the browser's eager families before trying the rest of the directory.
fn order_families(dir: &Path, families: &mut [String]) -> Result<(), String> {
    let lines = match std::fs::read_to_string(dir.join("fallbacks.txt")) {
        Ok(lines) => lines,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("cannot read fallbacks.txt: {error}")),
    };
    let mut order = Vec::new();
    for name in lines.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let key = Fonts::key(name);
        if order.contains(&key) || !families.iter().any(|family| Fonts::key(family) == key) {
            return Err(format!("fallbacks.txt: unknown or repeated family `{name}`"));
        }
        order.push(key);
    }
    families.sort_by_cached_key(|family| {
        order.iter().position(|key| *key == Fonts::key(family)).unwrap_or(order.len())
    });
    Ok(())
}

fn gathered(dir: &Path) -> Result<Gathered, String> {
    let listed = std::fs::read_dir(dir)
        .map_err(|error| format!("cannot read the fonts in {}: {error}", dir.display()))?;
    let mut files: Vec<_> = listed.filter_map(Result::ok).map(|entry| entry.path()).collect();
    files.sort();
    let said = weights_said(dir)?;
    let named_files: Vec<_> = files
        .into_iter()
        .filter_map(|path| Some((path.file_name()?.to_str().and_then(named)?, path)))
        .collect();
    let mut fonts = Fonts::new();
    let mut kept: Vec<Kept> = Vec::new();
    let mut families = Vec::new();
    let mut of_many = Vec::new();
    for ((family, bold, italic), path) in &named_files {
        let bytes =
            std::fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let no_font = || format!("{} is no font", path.display());
        // A file of many weights is the family's plain text at the weight said for it, or the one
        // it starts from; and its bold too, at the weight said or at 700, where the family has no
        // file of its own for that.
        let many = Font::weights(&bytes);
        let asked = said.iter().find(|(name, ..)| name == &Fonts::key(family));
        // The family's own bold file, where it is one of many weights too, is read at the bold said.
        let at =
            asked.map(|(_, plain, heavy)| if *bold { *heavy } else { *plain }).filter(|_| many.is_some());
        let font = Font::at_weight(bytes.clone(), at).ok_or_else(no_font)?;
        if many.is_some() {
            of_many.push(Fonts::key(family));
        }
        kept.push((font.digest(), bytes.clone(), font.weight()));
        fonts.add(family, *bold, *italic, font);
        let own_bold = named_files.iter().any(|((other, heavy, slanted), _)| {
            Fonts::key(other) == Fonts::key(family) && *heavy && slanted == italic
        });
        if many.is_some() && !bold && !own_bold {
            let heavy = asked.map_or(700, |(_, _, bold)| *bold);
            let font = Font::at_weight(bytes.clone(), Some(heavy)).ok_or_else(no_font)?;
            kept.push((font.digest(), bytes, font.weight()));
            fonts.add(family, true, *italic, font);
        }
        if !families.contains(family) {
            families.push(family.clone());
        }
    }
    if families.is_empty() {
        return Err(format!("no fonts in {}", dir.display()));
    }
    // A weight said for a family that is not here, or whose file has one weight, would be lost
    // without a word while the browser set its text at it: it is refused.
    if let Some((family, ..)) = said.iter().find(|(family, ..)| !of_many.contains(family)) {
        return Err(format!("{WEIGHTS}: `{family}` is no family of many weights in this directory"));
    }
    // Families that stand in for others, a line each in `stand-ins.txt`: `Arial = liberationsans`.
    if let Ok(lines) = std::fs::read_to_string(dir.join(STAND_INS)) {
        for line in lines.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let stands = line.split_once('=').is_some_and(|(name, family)| fonts.stand_in(name, family));
            if !stands {
                return Err(format!("{STAND_INS}: `{line}` names no family of this directory to stand in"));
            }
        }
    }
    order_families(dir, &mut families)?;
    for family in &families {
        fonts.fall_back_to(family);
    }
    Ok((fonts, kept, families))
}

/// What makes a contract into a file. A Word file is the contract's text and tables as Word reads
/// them. A PDF file is its pages, set in the fonts of a directory: each file a font, named as
/// [`named`] reads names. Text in a family the directory has not is set in the first fallback family
/// that has its letters. Pictures written into the document itself are drawn, and those the application
/// sends along with its request; any other picture the document only names the address of is left
/// out, for the server fetches nothing.
pub fn printer(dir: &Path) -> Result<Arc<Printer>, String> {
    let (fonts, by_digest, families) = gathered(dir)?;
    let fonts = Arc::new(fonts);
    // Text that names no family is set in the first one here; a Word file names it for such text.
    let family = families.first().cloned();
    let arabic = fonts.fallback_for('ا').map(str::to_owned);
    Ok(Arc::new(move |doc, registry, wanted| {
        // What the application fills in for this file alone.
        let filled;
        let doc = if wanted.values.is_empty() {
            doc
        } else {
            filled = with_values(doc, registry, &wanted.values)?;
            &filled
        };
        // Suggestions not answered yet are no part of what is agreed: the file reads as before them.
        let before;
        let doc = if wanted.clean || wanted.as_before {
            before = unanswered_left(doc, registry)?;
            &before
        } else {
            doc
        };
        // The file to sign and keep is without the clauses that were left: they are no part of
        // what is agreed.
        let agreed;
        let doc = if wanted.clean {
            agreed = without_left(doc, registry);
            &agreed
        } else {
            doc
        };
        // A picture the application sent along, or one written into the document itself.
        let picture =
            |src: &str| wanted.pictures.get(src).cloned().or_else(|| ed_clm_import::picture_bytes(src));
        // The colours that mark the fields to fill, the usual ones and those fields say for
        // themselves: not in the file that is signed and kept.
        let marks = ed_product_clm::field::colours(doc);
        match wanted.kind {
            FileKind::Text => return Ok(ed_html::plain(&registry.prose(doc, a4()).body).into_bytes()),
            FileKind::Html => return Ok(ed_html::read(&registry.prose(doc, a4()).body).into_bytes()),
            FileKind::Word => {
                let sources = ed_docx::Sources {
                    image: &picture,
                    plain: if wanted.clean { &marks } else { &[] },
                    family: family.as_deref(),
                    review: !wanted.clean,
                    title: wanted.title.as_deref(),
                    author: wanted.author.as_deref(),
                };
                // Word clips margin artwork positioned relative to a narrow table cell.
                // Preserve editable prose even when the native layout cannot be made.
                let prose = match paginate(doc, registry, &fonts) {
                    Ok(pages) => registry.prose_on_pages(doc, &pages),
                    Err(_) => registry.prose(doc, a4()),
                };
                return Ok(ed_docx::export_with_complex_font(&prose, &sources, arabic.as_deref()));
            }
            FileKind::Pdf => {}
        }
        let pages = paginate(doc, registry, &fonts)?;
        let mut lists: Vec<_> = (0..pages.pages().len()).filter_map(|page| pages.show(page)).collect();
        // A page of a contract that is a PDF is what was agreed to: its picture not sent along is
        // said, for a file with an empty page in its place would be signed as if it were whole.
        let unsent = lists.iter().flat_map(|list| &list.items).find_map(|item| match item {
            Item::Image { src, .. } if src.starts_with(ed_clm_import::PDF_PAGE) && picture(src).is_none() => {
                Some(src.to_string())
            }
            _ => None,
        });
        if let Some(src) = unsent {
            return Err(format!("the picture {src} was not sent along"));
        }
        if wanted.clean {
            let waiting = [ed_product_clm::field::EMPTY, ed_product_clm::field::WAITED_FOR];
            let own = waiting_tinted(doc, registry, &pages);
            for (page, list) in lists.iter_mut().enumerate() {
                let held: Vec<_> = own.iter().filter(|(on, _)| *on == page).map(|(_, rect)| *rect).collect();
                cleaned(list, &marks, &waiting, &held);
            }
        }
        let font = |digest: u128| {
            by_digest.iter().find(|(found, ..)| *found == digest).map(|(_, bytes, _)| bytes.clone())
        };
        let weight = |digest: u128| {
            by_digest.iter().find(|(found, ..)| *found == digest).and_then(|(.., weight)| *weight)
        };
        // Each page is as large as its section's sheet (ADR 0068).
        let sheets: Vec<(Au, Au)> = (0..pages.pages().len())
            .map(|page| pages.sheet(page))
            .map(|sheet| (sheet.width, sheet.height))
            .collect();
        let has = |src: &str| picture(src).is_some();
        let covered = papered(&mut lists, wanted, &sheets, &has)?;
        let styled = |digest: u128| {
            let look = fonts.by_digest(digest)?.look()?;
            Some((look.of, look.heavy, look.slanted))
        };
        let sources = ed_pdf::Sources { font: &font, weight: &weight, styled: &styled, image: &picture };
        // Text that leads somewhere can be clicked in the file, and its titles are listed beside
        // its pages.
        let found = registry.landmarks(doc, &pages);
        let (sizes, marks) = sized(&mut lists, doc, wanted, &sheets, found, covered);
        ed_pdf::export_sized(&lists, &sizes, &sources, &marks).map_err(|error| format!("{error:?}"))
    }))
}

/// Lay out a snapshot with the PDF renderer's fonts and geometry, before clean-export
/// decorations, cover sheets and the appendix. Also used for browser parity checks.
pub fn paginate(doc: &Document, registry: &Registry, fonts: &Arc<Fonts>) -> Result<Paginator, String> {
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), a4());
    pages.set_resources(Resources::new().with(Arc::clone(fonts)));
    pages.update(doc);
    if !pages.run(usize::MAX) || pages.gave_up() {
        return Err("the document could not be laid out on pages".to_owned());
    }
    Ok(pages)
}

/// How large each page of the file is, and what is told of the file beside its pages — its
/// name, the places that lead somewhere, its titles — with the pages that were of a size of
/// their own drawn as large as they were.
fn sized(
    lists: &mut [ed_api::display::List],
    doc: &Document,
    wanted: &ed_bind_server::Wanted,
    sheets: &[(Au, Au)],
    found: ed_api::Landmarks,
    covered: usize,
) -> (Vec<(Au, Au)>, ed_pdf::Marks) {
    let first = sheets.first().copied().unwrap_or((Au::points(595), Au::points(842)));
    // A page of a file that was of another size than the sheet is as large as it was again:
    // what stands on it is drawn from its picture's corner, as much larger as the picture is
    // — and the places that lead somewhere on it, and its titles, go with it. The picture
    // behind every page is as large as the page.
    let own = own_sheets(doc);
    let mut sizes: Vec<(Au, Au)> = (0..lists.len())
        .map(|list| list.checked_sub(covered).and_then(|page| sheets.get(page)).copied().unwrap_or(first))
        .collect();
    let mut moves = vec![None; lists.len()];
    for ((list, size), moved) in lists.iter_mut().zip(&mut sizes).zip(&mut moves) {
        if let Some((from, by, as_large)) = own_size(list, &own) {
            resized(list, from, by);
            (*size, *moved) = (as_large, Some((from, by)));
            // The picture behind the page is the first thing drawn on it: the same picture
            // set among the words stays where it stands.
            if let Some(Item::Image { src, rect }) = list.items.first_mut()
                && wanted.backdrop.as_deref() == Some(&**src)
            {
                *rect =
                    ed_api::display::Rect { x: Au::ZERO, y: Au::ZERO, width: as_large.0, height: as_large.1 };
            }
        }
    }
    #[allow(clippy::cast_possible_truncation, reason = "lengths on a page of at most 4000 points")]
    let along = |page: usize, length: Au, less: Au| match moves.get(page).copied().flatten() {
        Some((_, by)) => Au((f64::from(length.0.saturating_sub(less.0)) * by).round() as i32),
        None => length,
    };
    let corner = |page: usize| {
        moves.get(page).copied().flatten().map_or((Au::ZERO, Au::ZERO), |(from, _)| (from.x, from.y))
    };
    let marks = ed_pdf::Marks {
        // The file is called what the application says, or what the document's first title says.
        title: wanted.title.clone().or_else(|| found.titles.first().map(|(_, text, ..)| text.clone())),
        author: wanted.author.clone(),
        links: found
            .links
            .into_iter()
            .map(|(page, rect, address)| {
                let page = page.saturating_add(covered);
                let (left, top) = corner(page);
                let rect = ed_api::display::Rect {
                    x: along(page, rect.x, left),
                    y: along(page, rect.y, top),
                    width: along(page, rect.width, Au::ZERO),
                    height: along(page, rect.height, Au::ZERO),
                };
                ed_pdf::Link { page, rect, address: address.to_string() }
            })
            .collect(),
        titles: found
            .titles
            .into_iter()
            .map(|(level, text, page, y)| {
                let page = page.saturating_add(covered);
                ed_pdf::Title { level, text, page, y: along(page, y, corner(page).1) }
            })
            .collect(),
    };
    (sizes, marks)
}

/// Where the fields stand that wait to be filled and have a colour of their own: each one's
/// page and its box there. Their colour does not say that they wait — a filled field of the
/// same party has it too — so their place does.
fn waiting_tinted(
    doc: &Document,
    registry: &Registry,
    pages: &Paginator,
) -> Vec<(usize, ed_api::display::Rect)> {
    use ed_api::model::AttrValue;
    let asked = ed_api::Name::new(ed_product_clm::field::FIELDS);
    let fields = registry.ask(&asked, doc, &ed_api::Args::new()).unwrap_or_default();
    let mut places = pages.places();
    let waits = |field: &&ed_api::Told| {
        field.said.get("tint").is_some() && field.said.get("filled") == Some(&AttrValue::Bool(false))
    };
    let mut found = Vec::new();
    for field in fields.iter().filter(waits) {
        found.extend(field.at.and_then(|(node, offset)| places.object(node, offset)));
    }
    found
}

/// Whether two boxes share any of the page.
fn overlap(one: &ed_api::display::Rect, other: &ed_api::display::Rect) -> bool {
    let apart = |from: Au, length: Au, other_from: Au, other_length: Au| {
        from.0.saturating_add(length.0) <= other_from.0
            || other_from.0.saturating_add(other_length.0) <= from.0
    };
    !apart(one.x, one.width, other.x, other.width) && !apart(one.y, one.height, other.y, other.height)
}

/// A page as the file that is signed and kept shows it: without the colours that mark fields,
/// and without the name a field nobody filled shows in its place — there the page is empty,
/// for whoever fills it. A box waits where its colour is one of `waiting`, or where it stands
/// on one of the places `held` — those of waiting fields with a colour of their own. The texts
/// of the page still say which run each is of.
fn cleaned(
    list: &mut ed_api::display::List,
    marks: &[ed_api::display::Color],
    waiting: &[ed_api::display::Color],
    held: &[ed_api::display::Rect],
) {
    let boxes: Vec<ed_api::display::Rect> = list
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Fill { rect, color } if waiting.contains(color) => Some(*rect),
            Item::Fill { rect, color }
                if marks.contains(color) && held.iter().any(|place| overlap(place, rect)) =>
            {
                Some(*rect)
            }
            _ => None,
        })
        .collect();
    let within = |x: Au, y: Au| {
        boxes.iter().any(|rect| {
            // Words that start where the box ends stand beside it, not in it.
            (rect.x.0..rect.x.0.saturating_add(rect.width.0)).contains(&x.0)
                && (rect.y.0..rect.y.0.saturating_add(rect.height.0)).contains(&y.0)
        })
    };
    let mut kept = Vec::new();
    let mut moved = BTreeMap::new();
    for (at, item) in std::mem::take(&mut list.items).into_iter().enumerate() {
        let gone = match &item {
            Item::Fill { color, .. } => marks.contains(color),
            // By where its letters stand: a run's own start may lie elsewhere on its line.
            Item::Glyphs { x, y, glyphs, .. } => {
                !glyphs.is_empty()
                    && glyphs.iter().all(|glyph| {
                        within(Au(x.0.saturating_add(glyph.x.0)), Au(y.0.saturating_add(glyph.y.0)))
                    })
            }
            Item::Image { .. } => false,
        };
        if !gone {
            moved.insert(at, kept.len());
            kept.push(item);
        }
    }
    list.items = kept;
    let texts = std::mem::take(&mut list.texts);
    list.texts = texts
        .into_iter()
        .filter_map(|mut text| {
            text.item = *moved.get(&text.item)?;
            Some(text)
        })
        .collect();
}

/// How large each page of the file a document is the pages of was, in points, by the page's
/// number: what the document says of them (`page-sheets`).
fn own_sheets(doc: &Document) -> Vec<Option<(f64, f64)>> {
    let key = ed_api::attr_key(&ed_api::Name::new(ed_product_clm::document::PAGE_SHEETS));
    let Some(ed_api::model::AttrValue::Str(said)) = doc.root().attr(key) else {
        return Vec::new();
    };
    let size = |page: &str| {
        let (wide, tall) = page.split_once('x')?;
        let side = |side: &str| side.parse::<f64>().ok().filter(|points| (72.0..=4000.0).contains(points));
        side(wide).zip(side(tall))
    };
    said.split(';').take(5000).map(size).collect()
}

/// The page of a file that a list of things drawn is, if it is one that was of a size of its
/// own: where its picture lies on the sheet, how much larger the page was than the picture is
/// drawn, and the page's own size.
fn own_size(
    list: &ed_api::display::List,
    own: &[Option<(f64, f64)>],
) -> Option<(ed_api::display::Rect, f64, (Au, Au))> {
    let (number, rect) = list.items.iter().find_map(|item| match item {
        Item::Image { src, rect } => {
            let number: usize = src.strip_prefix(ed_clm_import::PDF_PAGE)?.parse().ok()?;
            Some((number, *rect))
        }
        _ => None,
    })?;
    let (wide, tall) = own.get(number.checked_sub(1)?).copied().flatten()?;
    let by = wide * 64.0 / f64::from(rect.width.0.max(1));
    #[allow(clippy::cast_possible_truncation, reason = "a page's sides, checked to be at most 4000 points")]
    let units = |points: f64| Au((points * 64.0).round() as i32);
    Some((rect, by, (units(wide), units(tall))))
}

/// Draw a list from another corner and larger or smaller: every place and size in it.
fn resized(list: &mut ed_api::display::List, from: ed_api::display::Rect, by: f64) {
    #[allow(clippy::cast_possible_truncation, reason = "lengths on a page of at most 4000 points")]
    let long = |length: Au| Au((f64::from(length.0) * by).round() as i32);
    let across = |x: Au| long(Au(x.0.saturating_sub(from.x.0)));
    let down = |y: Au| long(Au(y.0.saturating_sub(from.y.0)));
    let moved = |rect: ed_api::display::Rect| ed_api::display::Rect {
        x: across(rect.x),
        y: down(rect.y),
        width: long(rect.width),
        height: long(rect.height),
    };
    for item in &mut list.items {
        match item {
            Item::Glyphs { size, x, y, glyphs, .. } => {
                (*size, *x, *y) = (long(*size), across(*x), down(*y));
                for glyph in glyphs {
                    (glyph.x, glyph.y) = (long(glyph.x), long(glyph.y));
                }
            }
            Item::Fill { rect, .. } | Item::Image { rect, .. } => *rect = moved(*rect),
        }
    }
}

/// Set the picture the application asks for behind every page, and the one it asks for as a page
/// of its own before the first: each as large as the sheet. Says how many pages came before the
/// document's first. A picture that `has` does not know is refused, not left out.
fn papered(
    lists: &mut Vec<ed_api::display::List>,
    wanted: &ed_bind_server::Wanted,
    sheets: &[(Au, Au)],
    has: &dyn Fn(&str) -> bool,
) -> Result<usize, String> {
    let first = sheets.first().copied().unwrap_or((Au::points(595), Au::points(842)));
    let whole_on = |src: &str, (width, height): (Au, Au)| -> Result<Item, String> {
        if !has(src) {
            return Err(format!("the picture {src} was not sent along"));
        }
        let rect = ed_api::display::Rect { x: Au::ZERO, y: Au::ZERO, width, height };
        Ok(Item::Image { src: Arc::from(src), rect })
    };
    let whole = |src: &str| whole_on(src, first);
    if let Some(src) = &wanted.backdrop {
        for (page, list) in lists.iter_mut().enumerate() {
            let behind = whole_on(src, sheets.get(page).copied().unwrap_or(first))?;
            list.items.insert(0, behind);
            // The texts of a page say which item each belongs to: all have moved one on.
            for text in &mut list.texts {
                text.item = text.item.saturating_add(1);
            }
        }
    }
    if let Some(src) = &wanted.cover {
        lists.insert(
            0,
            ed_api::display::List { items: vec![whole(src)?], ..ed_api::display::List::default() },
        );
    }
    for src in &wanted.appendix {
        lists.push(ed_api::display::List { items: vec![whole(src)?], ..ed_api::display::List::default() });
    }
    Ok(usize::from(wanted.cover.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed_api::display::{List, Rect};

    /// A page of its own size takes the picture behind it, the places that lead somewhere and
    /// its titles with it; the same picture set among the words stays a picture among them.
    #[test]
    fn what_stands_on_a_page_of_its_own_size_goes_with_it() {
        let json = r#"{"type":"doc","attrs":{"pdfSheets":[{"width":595,"height":842},{"width":842,"height":595}]},
            "content":[{"type":"pdfPage","attrs":{"number":1}},{"type":"pdfPage","attrs":{"number":2}}]}"#;
        let (doc, _) = ed_clm_import::import(json).unwrap();
        let points = |points: i32| Au(points * 64);
        let sheet = (points(595), points(842));
        let rect = |x: i32, y: i32, width: i32, height: i32| Rect {
            x: points(x),
            y: points(y),
            width: points(width),
            height: points(height),
        };
        let image = |src: &str, rect: Rect| Item::Image { src: Arc::from(src), rect };
        let whole = rect(0, 0, 595, 842);
        // The second page lay on its side: its picture is fitted across the sheet, half as large.
        let fitted = rect(0, 200, 421, 298);
        let page = |number: usize, at: Rect, more: Vec<Item>| {
            let mut items =
                vec![image("/paper.png", whole), image(&format!("{}{number}", ed_clm_import::PDF_PAGE), at)];
            items.extend(more);
            List { items, ..List::default() }
        };
        let mut lists = vec![
            page(1, whole, Vec::new()),
            page(2, fitted, vec![image("/paper.png", rect(100, 250, 50, 20))]),
        ];
        let wanted = ed_bind_server::Wanted {
            backdrop: Some("/paper.png".to_owned()),
            ..ed_bind_server::Wanted::default()
        };
        let found = ed_api::Landmarks {
            links: vec![(1, rect(100, 250, 50, 20), Arc::from("https://example.com"))],
            titles: vec![(1, "A title".to_owned(), 1, points(300))],
        };
        let (sizes, marks) = sized(&mut lists, &doc, &wanted, &[sheet], found, 0);
        assert_eq!(sizes, [sheet, (points(842), points(595))]);
        let rects: Vec<Rect> = lists[1]
            .items
            .iter()
            .filter_map(|item| if let Item::Image { rect, .. } = item { Some(*rect) } else { None })
            .collect();
        let near = |one: Rect, other: Rect| {
            let close = |one: Au, other: Au| (one.0 - other.0).abs() <= 64;
            close(one.x, other.x)
                && close(one.y, other.y)
                && close(one.width, other.width)
                && close(one.height, other.height)
        };
        assert!(
            near(rects[0], rect(0, 0, 842, 595)),
            "the picture behind is as large as the page: {rects:?}"
        );
        assert!(near(rects[1], rect(0, 0, 842, 596)), "the page's picture fills it: {rects:?}");
        assert!(near(rects[2], rect(200, 100, 100, 40)), "the same picture among the words: {rects:?}");
        assert!(near(marks.links[0].rect, rect(200, 100, 100, 40)), "{:?}", marks.links[0].rect);
        assert!((marks.titles[0].y.0 - points(200).0).abs() <= 64, "{:?}", marks.titles[0].y);
    }

    /// The file to sign shows no colour of a field and no name where a field waits to be
    /// filled; the words of a field that was filled stay, and each text is still its run's.
    #[test]
    fn a_page_to_sign_is_empty_where_a_field_waits() {
        use ed_api::display::{Color, RunText};
        use ed_product_clm::field::{EMPTY, FILLED, WAITED_FOR};
        let at = |x: i32, y: i32, width: i32, height: i32| Rect {
            x: Au(x),
            y: Au(y),
            width: Au(width),
            height: Au(height),
        };
        // A run of two letters that starts `x` across; its line starts at the page's edge.
        let words = |x: i32, y: i32| Item::Glyphs {
            font: 1,
            size: Au(640),
            color: Color(0x0000_00FF),
            x: Au(0),
            y: Au(y),
            glyphs: [x, x + 50].map(|x| ed_api::display::GlyphAt { id: 7, x: Au(x), y: Au(0) }).to_vec(),
        };
        let text = |item: usize, text: &str| RunText { item, text: Arc::from(text), ranges: Vec::new() };
        let mut list = List {
            items: vec![
                words(0, 100),
                Item::Fill { rect: at(1000, 0, 500, 200), color: EMPTY },
                words(1100, 100),
                Item::Fill { rect: at(2000, 0, 500, 200), color: FILLED },
                words(2100, 100),
                Item::Fill { rect: at(3000, 0, 500, 200), color: WAITED_FOR },
                words(3100, 100),
                words(4000, 100),
            ],
            targets: vec![],
            texts: vec![
                text(0, "before"),
                text(2, "a name"),
                text(4, "a value"),
                text(6, "sign"),
                text(7, "after"),
            ],
        };
        // Two fields with one colour of their own, the first of which waits: where it stands says so.
        let own = Color(0x1234_56FF);
        let more = list.items.len();
        list.items.extend([
            Item::Fill { rect: at(5000, 0, 500, 200), color: own },
            words(5100, 100),
            Item::Fill { rect: at(6000, 0, 500, 200), color: own },
            words(6100, 100),
        ]);
        list.texts.extend([text(more + 1, "its name"), text(more + 3, "its value")]);
        let held = [at(5010, 10, 480, 180)];
        cleaned(&mut list, &[EMPTY, FILLED, WAITED_FOR, own], &[EMPTY, WAITED_FOR], &held);
        let stand: Vec<i32> = list
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Glyphs { glyphs, .. } => glyphs.first().map(|glyph| glyph.x.0),
                _ => None,
            })
            .collect();
        assert_eq!((list.items.len(), stand), (4, vec![0, 2100, 4000, 6100]));
        let told: Vec<(usize, &str)> = list.texts.iter().map(|text| (text.item, &*text.text)).collect();
        assert_eq!(told, [(0, "before"), (1, "a value"), (2, "after"), (3, "its value")]);
    }
}
