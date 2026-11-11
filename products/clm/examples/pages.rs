//! Rough timing of the real plugins: text shaped with real fonts, laid out into pages, kept right while
//! typing, and drawn. Informational; not a gate. With a directory as the second argument, the first pages
//! are written there as the bytes the shell would get.
#![allow(
    clippy::disallowed_types,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::too_many_lines,
    reason = "a measurement tool reads the clock and prints"
)]

use std::sync::Arc;
use std::time::Instant;

use ed_api::inline::Fonts;
use ed_api::{Name, Registry, attr_key, kind_id, prop_key};
use ed_base::{ActorId, Au, ElemId};
use ed_layout::{Geometry, Paginator, Policy, Resources, paint};
use ed_model::{Anchor, AttrValue, Document, NodePos, Op, Props, Shape, Side, TextProps};
use ed_product_clm::{document, marks, paragraph, plugins};
use ed_text::Font;

const TEXTS: [&str; 3] = [
    "يتفق الطرفان على أن مدة هذا العقد تبدأ من تاريخ النفاذ وتستمر اثني عشر شهراً ما لم يُنهَ قبل ذلك وفق البند التاسع من هذا العقد.",
    "يلتزم الطرف الثاني (Second Party) بسداد مبلغ 12,500 ريال خلال 30 يوماً من تاريخ الفاتورة invoice date دون تأخير.",
    "The parties agree that the term of this agreement begins on the effective date and continues for twelve months unless ended earlier under clause nine.",
];

fn id(actor: u64, counter: u64) -> ElemId {
    ElemId::new(ActorId::new(actor), counter).unwrap()
}

fn font(file: &str) -> Arc<Font> {
    let path = format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    Font::new(std::fs::read(path).unwrap()).unwrap()
}

struct Writer {
    doc: Document,
    counter: u64,
    last: Option<ElemId>,
}

impl Writer {
    fn paragraph(&mut self, pieces: &[(&str, Props)], attrs: &[(&str, AttrValue)]) {
        let node = id(0, self.counter);
        self.counter += 1;
        let pos = self.last.map_or(NodePos::FirstIn(id(0, 0)), NodePos::After);
        let kind = kind_id(&Name::new(paragraph::NODE));
        self.apply(&Op::InsertNode { id: node, kind, shape: Shape::Inline, pos });
        let mut at = Anchor::Start(node);
        for (text, props) in pieces {
            let id0 = id(0, self.counter);
            let chars = text.chars().count() as u64;
            self.counter += chars;
            let props = TextProps::Set(props.clone());
            self.apply(&Op::InsertText { id0, at, text: Arc::from(*text), props });
            at = Anchor::Elem(id(0, id0.counter() + chars - 1), Side::After);
        }
        for (name, value) in attrs {
            let op = id(0, self.counter);
            self.counter += 1;
            let key = attr_key(&Name::new(name));
            self.apply(&Op::SetAttr { op, node, key, value: Some(value.clone()) });
        }
        self.last = Some(node);
    }

    fn apply(&mut self, op: &Op) {
        self.doc = self.doc.apply(op).unwrap().0;
    }
}

fn look(pairs: &[(&str, AttrValue)]) -> Props {
    let changes: Vec<_> =
        pairs.iter().map(|(name, value)| (prop_key(&Name::new(name), true), Some(value.clone()))).collect();
    Props::default().with(&changes)
}

fn main() {
    let paragraphs: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(3000);
    let out = std::env::args().nth(2);
    let registry = Registry::build(&plugins()).unwrap();
    let (latin, arabic) = (font("CrimsonText-Regular.ttf"), font("Amiri-Regular.ttf"));
    if let Some(dir) = &out {
        let names = format!(
            "{:032x} CrimsonText-Regular.ttf\n{:032x} Amiri-Regular.ttf\n",
            latin.digest(),
            arabic.digest()
        );
        std::fs::write(format!("{dir}/fonts.txt"), names).unwrap();
    }
    let mut fonts = Fonts::new();
    fonts.add("crimson", false, false, latin);
    fonts.add("amiri", false, false, arabic);
    fonts.fall_back_to("crimson");
    fonts.fall_back_to("amiri");
    let resources = Resources::new().with(Arc::new(fonts));

    let root = id(0, 0);
    let doc = Document::new(root, kind_id(&Name::new(document::NODE)));
    let mut writer = Writer { doc, counter: 1, last: None };
    let plain = Props::default();
    let au = |points: i32| AttrValue::Int(i64::from(Au::points(points).0));
    let yes = AttrValue::Bool(true);
    let title = look(&[(marks::SIZE, au(20)), (marks::BOLD, yes.clone())]);
    let center = AttrValue::Str(Arc::from("center"));
    let after = (paragraph::SPACE_AFTER, au(8));
    writer.paragraph(
        &[("عقد تقديم خدمات — Services Agreement", title)],
        &[(paragraph::ALIGN, center), (paragraph::SPACE_AFTER, au(14))],
    );
    let red = look(&[(marks::COLOR, AttrValue::Int(0xB000_20FF)), (marks::UNDERLINE, yes.clone())]);
    let pieces = [
        ("يلتزم الطرف الثاني ", plain.clone()),
        ("(Second Party)", red),
        (" بسداد مبلغ 12,500 ريال خلال 30 يوماً من تاريخ الفاتورة invoice date دون تأخير.", plain.clone()),
    ];
    writer.paragraph(&pieces, &[after.clone(), (paragraph::FIRST_LINE, au(18))]);
    let struck = look(&[(marks::STRIKE, yes)]);
    let pieces = [
        ("The parties agree ", plain.clone()),
        ("that the term", struck),
        (" of this agreement begins on the effective date and continues for twelve months.", plain.clone()),
    ];
    writer.paragraph(&pieces, &[after.clone(), (paragraph::LINE_PERCENT, AttrValue::Int(130))]);
    for at in 0..paragraphs {
        writer.paragraph(&[(TEXTS[at % 3], plain.clone())], std::slice::from_ref(&after));
    }
    let mut doc = writer.doc;

    // A4 with 72-point margins, lines starting at the right.
    let sheet = Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: Au::points(72),
        bottom: Au::points(72),
        start: Au::points(72),
        end: Au::points(72),
        rtl: true,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), sheet);
    pages.set_resources(resources);
    let started = Instant::now();
    pages.update(&doc);
    pages.run(1);
    let first = started.elapsed();
    pages.run(usize::MAX);
    println!(
        "{paragraphs} paragraphs: first page after {first:?}, all {} pages after {:?}",
        pages.pages().len(),
        started.elapsed()
    );

    let started = Instant::now();
    let lists: Vec<_> = pages.pages().iter().take(50).map(|page| paint(page, &sheet)).collect();
    let painted = started.elapsed();
    let bytes: Vec<_> = lists.iter().map(ed_display::encode).collect();
    println!(
        "drawing a page: {:.1} µs, {} items, {} bytes for the shell",
        painted.as_nanos() as f64 / lists.len() as f64 / 1000.0,
        lists.iter().map(|list| list.items.len()).sum::<usize>() / lists.len(),
        bytes.iter().map(Vec::len).sum::<usize>() / lists.len(),
    );
    if let Some(dir) = &out {
        for (number, bytes) in bytes.iter().take(2).enumerate() {
            std::fs::write(format!("{dir}/page-{number}.bin"), bytes).unwrap();
        }
    }

    // Typing in the middle of the document.
    let middle = text_start(&doc, paragraphs / 2);
    let keys = 300u32;
    let mut at = Anchor::Elem(middle, Side::After);
    let mut times: Vec<u128> = Vec::new();
    let before = pages.stats();
    for key in 0..keys {
        let id0 = id(5, u64::from(key) + 1);
        let op = Op::InsertText { id0, at, text: Arc::from("x"), props: TextProps::Inherit };
        doc = doc.apply(&op).unwrap().0;
        at = Anchor::Elem(id0, Side::After);
        let started = Instant::now();
        pages.update(&doc);
        pages.run(usize::MAX);
        times.push(started.elapsed().as_nanos());
    }
    let after = pages.stats();
    times.sort_unstable();
    println!(
        "a key in the middle, all pages brought up to date: {:.1} µs for the usual key, {:.1} µs on \
         average, {:.1} µs at worst; {:.2} pages laid out per key",
        times[times.len() / 2] as f64 / 1000.0,
        times.iter().sum::<u128>() as f64 / f64::from(keys) / 1000.0,
        times[times.len() - 1] as f64 / 1000.0,
        (after.pages - before.pages) as f64 / f64::from(keys)
    );
}

/// The first character of the text of the paragraph at an index.
fn text_start(doc: &Document, index: usize) -> ElemId {
    let ed_model::Body::Blocks(children) = doc.root().body() else { panic!("the root holds blocks") };
    let node = children.iter().nth(index).unwrap().node();
    let ed_model::Body::Inline(runs) = node.body() else { panic!("a paragraph holds text") };
    let run = runs.iter().next().unwrap();
    ElemId::new(run.actor(), run.start()).unwrap()
}
