//! A document of three sections whose pages have heads and feet of their own: even pages theirs, the
//! second section its own head, the third its own first page's — as a PDF file or, with a name that
//! ends in `.docx`, a Word file: `cargo run -p ed-product-clm --example ends -- out.pdf`. Each page's
//! text names its section (`SectionA`…); `cargo xtask docx-test` checks what each page's ends say.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a tool run by hand and by the Word check")]

use std::sync::Arc;

use ed_api::inline::Fonts;
use ed_api::{Args, Name, Registry};
use ed_base::{ActorId, Au};
use ed_engine::{Editor, Replica, View};
use ed_layout::{Geometry, Paginator, Policy, Resources};
use ed_model::{AllowAll, AttrValue};
use ed_product_clm::{blank, document, editing, plugins};
use ed_text::Font;

fn file(path: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../fixtures/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn word(text: &str) -> AttrValue {
    AttrValue::Str(Arc::from(text))
}

const LINE: &str = "text of this section that goes on for a while so that its pages fill one after another";

fn main() {
    let out = std::env::args().nth(1).unwrap();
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
    let bytes = file("fonts/CrimsonText-Regular.ttf");
    let font = Font::new(bytes.clone()).unwrap();
    let digest = font.digest();
    let mut fonts = Fonts::new();
    fonts.add("crimson", false, false, font);
    fonts.fall_back_to("crimson");
    pages.set_resources(Resources::new().with(Arc::new(fonts)));
    let mut view = View::new(Editor::new(Arc::clone(&registry), replica, 1), pages);
    view.press(ed_engine::Motion::DocStart, false);
    let run = |view: &mut View, name: &str, args: Args| {
        view.run(&Name::new(name), &args).unwrap();
    };
    let text = |text: &str| Args::new().with("text", word(text));
    // Three sections of five, four and five pages' text, each line naming its section.
    for (section, lines) in [("SectionA", 120), ("SectionB", 96), ("SectionC", 120)] {
        if section != "SectionA" {
            run(&mut view, document::INSERT_SECTION, Args::new());
        }
        for _ in 0..lines {
            run(&mut view, editing::INSERT_TEXT, text(&format!("{section} {LINE}")));
            run(&mut view, editing::SPLIT_BLOCK, Args::new());
        }
    }
    let told = registry.ask(&Name::new(document::SECTIONS), view.editor().view(), &Args::new()).unwrap();
    let ids: Vec<AttrValue> = told.iter().filter_map(|told| told.said.get("id").cloned()).collect();
    let (second, third) = (ids.first().cloned().unwrap(), ids.get(1).cloned().unwrap());
    let yes = AttrValue::Bool(true);
    run(&mut view, document::SET_PAGE, Args::new().with(document::EVEN_PAGES, yes.clone()));
    run(&mut view, document::ADD_PAGE_HEAD, text("HeadOdd"));
    run(&mut view, document::ADD_PAGE_HEAD, text("HeadEven").with("even", yes.clone()));
    run(&mut view, document::ADD_PAGE_FOOT, text("FootOdd {page}"));
    run(&mut view, document::ADD_PAGE_FOOT, text("FootEven {page}").with("even", yes.clone()));
    run(&mut view, document::ADD_PAGE_HEAD, text("HeadSecond").with("section", second));
    let cover = text("HeadCover").with("section", third).with("first", yes);
    run(&mut view, document::ADD_PAGE_HEAD, cover);
    view.layout(usize::MAX);
    if std::path::Path::new(&out).extension().is_some_and(|kind| kind.eq_ignore_ascii_case("docx")) {
        let prose = registry.prose(view.editor().view(), a4);
        let sources = ed_docx::Sources {
            image: &|_| None,
            plain: &[],
            family: Some("Crimson Text"),
            review: false,
            title: None,
            author: None,
        };
        let made = ed_docx::export(&prose, &sources);
        std::fs::write(&out, &made).unwrap();
        println!("a Word file, {} bytes", made.len());
        return;
    }
    let count = view.pages().pages().len();
    let lists: Vec<_> = (0..count).filter_map(|page| view.pages().show(page)).collect();
    let sizes: Vec<_> =
        (0..count).map(|page| view.pages().sheet(page)).map(|sheet| (sheet.width, sheet.height)).collect();
    let font = |found: u128| (found == digest).then(|| bytes.clone());
    let sources = ed_pdf::Sources { font: &font, weight: &|_| None, styled: &|_| None, image: &|_| None };
    let made = ed_pdf::export_sized(&lists, &sizes, &sources, &ed_pdf::Marks::default()).unwrap();
    std::fs::write(&out, &made).unwrap();
    println!("{count} pages, {} bytes", made.len());
}
