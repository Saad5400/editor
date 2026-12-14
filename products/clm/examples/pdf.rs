//! Make a small contract into a PDF file: `cargo run -p ed-product-clm --example pdf -- out.pdf`.
//! What the file holds is checked by `cargo xtask pdf-test`. With a name that ends in `.docx` the same
//! contract is written as a Word file, checked by `cargo xtask docx-test`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a tool run by hand and by the PDF check")]

use std::sync::Arc;

use ed_api::inline::Fonts;
use ed_api::{Args, Name, Registry};
use ed_base::{ActorId, Au};
use ed_engine::{Editor, Replica, View};
use ed_layout::{Geometry, Paginator, Policy, Resources};
use ed_model::{AllowAll, AttrValue};
use ed_pdf::Sources;
use ed_product_clm::{
    blank, document, editing, heading, image, list, marks, note, paragraph, plugins, table,
};
use ed_text::Font;

fn file(path: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn word(text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(text))
}

/// What the file keeps besides what its pages draw: its links and its titles.
fn marks(found: ed_api::Landmarks) -> ed_pdf::Marks {
    let link = |(page, rect, address): (usize, ed_display::Rect, Arc<str>)| ed_pdf::Link {
        page,
        rect,
        address: address.to_string(),
    };
    ed_pdf::Marks {
        // The file is called what the document's first title says.
        title: found.titles.first().map(|(_, text, ..)| text.clone()),
        author: None,
        links: found.links.into_iter().map(link).collect(),
        titles: found
            .titles
            .into_iter()
            .map(|(level, text, page, y)| ed_pdf::Title { level, text, page, y })
            .collect(),
    }
}

#[allow(clippy::too_many_lines, reason = "one contract, written from its first word to its last")]
fn main() {
    // Without a file name the file is made and measured, not written.
    let out = std::env::args().nth(1).filter(|name| !name.starts_with("--"));
    let registry = Arc::new(Registry::build(&plugins()).unwrap());
    let replica = Replica::new(ActorId::new(7), blank().unwrap(), 0, Arc::new(AllowAll));
    let inch = Au::points(72);
    let a4 = Geometry {
        width: Au::points(595),
        height: Au::points(842),
        top: inch,
        bottom: inch,
        start: inch,
        end: inch,
        rtl: false,
    };
    let mut pages = Paginator::new(Arc::clone(registry.layouts()), Policy::default(), a4);
    let files =
        [("crimson", file("fonts/CrimsonText-Regular.ttf")), ("amiri", file("fonts/Amiri-Regular.ttf"))];
    let mut fonts = Fonts::new();
    let mut by_digest = Vec::new();
    for (family, bytes) in &files {
        let font = Font::new(bytes.clone()).unwrap();
        by_digest.push((font.digest(), bytes.clone()));
        fonts.add(family, false, false, font);
        fonts.fall_back_to(family);
    }
    let fonts = Arc::new(fonts);
    pages.set_resources(Resources::new().with(Arc::clone(&fonts)));
    let mut view = View::new(Editor::new(Arc::clone(&registry), replica, 1), pages);
    view.press(ed_engine::Motion::DocStart, false);
    let mut run = |name: &str, args: Args| {
        view.run(&Name::new(name), &args).unwrap();
    };
    let typed = |text: &str| Args::new().with("text", word(text));
    let none = Args::new;
    run(document::SET_PAGE, Args::new().with(document::PAGE_DIRECTION, word("rtl")));
    run(
        document::SET_FOOTER,
        Args::new().with("text", word("صفحة {page} من {pages}")).with("align", word("center")),
    );
    run(note::SET_NOTES_PLACE, Args::new().with("value", word(note::FOOT)));
    run(heading::SET_HEADING, Args::new().with("level", AttrValue::Int(1)));
    run(paragraph::SET_ALIGN, Args::new().with("value", word("center")));
    run(editing::INSERT_TEXT, typed("عقد تقديم خدمات"));
    run(editing::SPLIT_BLOCK, none());
    run(paragraph::SET_ALIGN, Args::new().with("value", word("justify")));
    let clause = "يلتزم الطرف الثاني (Second Party) بسداد مبلغ 12,500 ريال خلال 30 يوماً من تاريخ الفاتورة دون تأخير، \
                  ويتفق الطرفان على أن مدة هذا العقد اثنا عشر شهراً تبدأ من تاريخ النفاذ.";
    for _ in 0..3 {
        run(editing::INSERT_TEXT, typed(clause));
        run(editing::SPLIT_BLOCK, none());
    }
    run(list::TOGGLE_LIST, Args::new().with("kind", word(list::LEGAL)));
    run(editing::INSERT_TEXT, typed("البند الأول"));
    run(editing::SPLIT_BLOCK, none());
    run(editing::TAB, none());
    run(editing::INSERT_TEXT, typed("فرع من البند الأول"));
    run(editing::SPLIT_BLOCK, none());
    run(editing::SPLIT_BLOCK, none());
    run(editing::SPLIT_BLOCK, none());
    run(paragraph::SET_DIRECTION, Args::new().with("value", word("ltr")));
    // A list of numbers with letters under its second item: lists a Word file counts itself.
    let kind = |kind: &str| Args::new().with("kind", word(kind));
    run(list::TOGGLE_LIST, kind(list::DECIMAL));
    run(editing::INSERT_TEXT, typed("counted one"));
    run(editing::SPLIT_BLOCK, none());
    run(editing::INSERT_TEXT, typed("counted two"));
    run(editing::SPLIT_BLOCK, none());
    run(list::INDENT_LIST, none());
    run(list::TOGGLE_LIST, kind(list::ALPHA));
    run(editing::INSERT_TEXT, typed("lettered"));
    run(editing::SPLIT_BLOCK, none());
    run(list::TOGGLE_LIST, kind(list::ALPHA));
    // A link, blue and underlined, then a word in a colour of its own.
    run(marks::SET_LINK, Args::new().with("value", word("https://example.com/terms")));
    run(editing::INSERT_TEXT, typed("Signed in Riyadh"));
    run(marks::SET_LINK, none());
    run(editing::INSERT_TEXT, typed(" "));
    run(marks::SET_COLOR, Args::new().with("value", AttrValue::Int(0x00A0_30FF)));
    run(editing::INSERT_TEXT, typed("approved"));
    run(marks::SET_COLOR, none());
    run(editing::INSERT_TEXT, typed(" "));
    let side = |points: i32| AttrValue::Int(i64::from(Au::points(points).0));
    let picture = Args::new().with("src", word("/fixtures/images/red.png")).with("width", side(60));
    run(image::INSERT_IMAGE, picture.with("height", side(30)));
    run(table::INSERT_TABLE, Args::new().with("rows", AttrValue::Int(2)).with("cols", AttrValue::Int(2)));
    for cell in ["الطرف الأول", "الطرف الثاني", "First Party", "Second Party"] {
        run(editing::INSERT_TEXT, typed(cell));
        run(editing::TAB, none());
    }
    for _ in 0..40 {
        view.press(ed_engine::Motion::DocEnd, false);
        view.run(&Name::new(editing::INSERT_TEXT), &typed(clause)).unwrap();
        view.run(&Name::new(editing::SPLIT_BLOCK), &none()).unwrap();
    }
    // A note at the foot of the first page, at the start of the first clause: Word's own footnote.
    view.press(ed_engine::Motion::DocStart, false);
    view.press(ed_engine::Motion::BlockDown, false);
    view.run(&Name::new(note::INSERT_NOTE), &Args::new().with("text", word("Approved by both parties.")))
        .unwrap();
    // A picture floating at the start of a clause on a later page, its text only above and under it.
    view.press(ed_engine::Motion::DocEnd, false);
    for _ in 0..25 {
        view.press(ed_engine::Motion::BlockUp, false);
    }
    let floating = Args::new().with("src", word("/fixtures/images/red.png")).with("width", side(160));
    view.run(&Name::new(image::INSERT_IMAGE), &floating.with("height", side(50))).unwrap();
    let second = || Args::new().with("index", AttrValue::Int(1));
    let corner = second().with("x", AttrValue::Int(0)).with("y", AttrValue::Int(0));
    view.run(&Name::new(image::SET_IMAGE_PLACE), &corner).unwrap();
    let clear = second().with("value", AttrValue::Bool(true)).with("clear", AttrValue::Bool(true));
    view.run(&Name::new(image::SET_IMAGE_WRAP), &clear).unwrap();
    view.layout(usize::MAX);
    let count = view.pages().pages().len();
    let lists: Vec<_> = (0..count).filter_map(|page| view.pages().show(page)).collect();
    let font =
        |digest: u128| by_digest.iter().find(|(found, _)| *found == digest).map(|(_, bytes)| bytes.clone());
    let picture = |src: &str| src.strip_prefix("/fixtures/").map(file);
    if let Some(out) = out.as_ref().filter(|out| {
        std::path::Path::new(out).extension().is_some_and(|kind| kind.eq_ignore_ascii_case("docx"))
    }) {
        let prose = registry.prose(view.editor().view(), a4);
        let word = ed_docx::export(
            &prose,
            &ed_docx::Sources {
                image: &picture,
                plain: &[],
                family: None,
                review: true,
                title: None,
                author: None,
            },
        );
        std::fs::write(out, &word).unwrap();
        println!("a Word file, {} bytes", word.len());
        return;
    }
    let sizes: Vec<_> =
        (0..lists.len()).map(|page| view.pages().sheet(page)).map(|s| (s.width, s.height)).collect();
    let marks = marks(registry.landmarks(view.editor().view(), view.pages()));
    // Bold and italic text of these families is drawn from their one file.
    let styled = |digest: u128| {
        let look = fonts.by_digest(digest)?.look()?;
        Some((look.of, look.heavy, look.slanted))
    };
    let sources = Sources { font: &font, weight: &|_| None, styled: &styled, image: &picture };
    let bytes = ed_pdf::export_sized(&lists, &sizes, &sources, &marks).unwrap();
    if let Some(out) = &out {
        std::fs::write(out, &bytes).unwrap();
    }
    println!("{count} pages, {} bytes", bytes.len());
}
