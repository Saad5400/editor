//! Shaping, lines and carets against two real fonts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::precedence,
    reason = "test code"
)]

use std::sync::{Arc, OnceLock};

use ed_base::Au;
use ed_text::{
    Affinity, Base, Break, Font, Line, LineEnd, Seg, Shaped, Span, Style, next_line, shape, solid,
};
use proptest::prelude::*;
use unicode_bidi::{BidiInfo, Level};

fn font(file: &str) -> Arc<Font> {
    let path = format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    Font::new(std::fs::read(path).unwrap()).unwrap()
}

/// Latin first, Arabic as the fallback.
fn fonts() -> &'static (Arc<Font>, Arc<Font>) {
    static FONTS: OnceLock<(Arc<Font>, Arc<Font>)> = OnceLock::new();
    FONTS.get_or_init(|| (font("CrimsonText-Regular.ttf"), font("Amiri-Regular.ttf")))
}

fn style(points: i32) -> Arc<Style> {
    let (latin, arabic) = fonts();
    Arc::new(Style {
        fonts: vec![Arc::clone(latin), Arc::clone(arabic)],
        size: Au::points(points),
        object: None,
        under: Au::ZERO,
        kern: true,
    })
}

fn plain(text: &str, base: Base) -> Shaped {
    shape(text, &[Span { end: text.len(), style: style(12) }], base)
}

fn text_of<'a>(shaped: &Shaped, text: &'a str, cluster: usize) -> &'a str {
    &text[shaped.clusters[cluster].start..shaped.clusters[cluster].end]
}

/// Every line of a paragraph in a room of `width`.
fn lines(shaped: &Shaped, width: Au) -> Vec<(usize, LineEnd)> {
    let mut found = Vec::new();
    let mut start = 0;
    loop {
        let end = next_line(shaped, start, width);
        assert!(end.end > start || shaped.clusters.is_empty(), "a line that takes nothing");
        found.push((start, end));
        if end.kind == Break::End {
            return found;
        }
        start = end.end;
    }
}

fn seen_text(shaped: &Shaped, text: &str, line: &Line) -> Vec<String> {
    line.seen.iter().map(|seen| text_of(shaped, text, seen.cluster).to_owned()).collect()
}

fn alphabet() -> impl Strategy<Value = String> {
    let pieces = vec![
        "a", "b", "f", "i", "W", " ", " ", " ", "ب", "ل", "ا", "م", "ن", "ي", "ة", "س", "\u{64E}", "\u{651}",
        "1", "2", "٣", ".", ",", "(", ")", "-", "\t", "😀", "e\u{301}", "\u{200C}", "\u{2028}", "ـ",
    ];
    prop::collection::vec(prop::sample::select(pieces), 0..60).prop_map(|parts| parts.concat())
}

fn base() -> impl Strategy<Value = Base> {
    prop::sample::select(vec![Base::Ltr, Base::Rtl, Base::Auto])
}

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), ..ProptestConfig::default() })]

    /// Clusters follow one another through the whole text, each ends where a caret may stand, every glyph
    /// belongs to exactly one of them, and shaping the same text twice gives the same result.
    #[test]
    fn clusters_cover_the_text(text in alphabet(), base in base()) {
        let shaped = plain(&text, base);
        prop_assert_eq!(&shaped, &plain(&text, base));
        let mut at = 0;
        let mut used = vec![0usize; shaped.items.len()];
        for cluster in &shaped.clusters {
            prop_assert_eq!(cluster.start, at);
            prop_assert!(cluster.end > cluster.start);
            prop_assert!(text.is_char_boundary(cluster.end));
            prop_assert!(shaped.graphemes.binary_search(&cluster.end).is_ok(), "a cluster ends inside a character");
            let item = &shaped.items[cluster.item];
            let glyphs = &item.glyphs[cluster.glyphs.clone()];
            let sum = glyphs.iter().fold(Au::ZERO, |all, glyph| all.plus(glyph.advance));
            prop_assert_eq!(cluster.advance, sum);
            prop_assert!(!glyphs.is_empty(), "a cluster without glyphs");
            prop_assert_eq!(cluster.level, item.level);
            used[cluster.item] += glyphs.len();
            at = cluster.end;
        }
        prop_assert_eq!(at, text.len());
        for (item, used) in shaped.items.iter().zip(used) {
            prop_assert_eq!(item.glyphs.len(), used, "a glyph in no cluster, or in two");
        }
    }

    /// Lines take the clusters in order with none left out; a line ends only where it may, fits its room
    /// unless it holds a single thing wider than the room, and takes all that fits.
    #[test]
    fn lines_take_all_that_fits(text in alphabet(), base in base(), room in 15i32..260) {
        let shaped = plain(&text, base);
        let room = Au::points(room);
        let mut expect = 0;
        for (start, end) in lines(&shaped, room) {
            prop_assert_eq!(start, expect);
            expect = end.end;
            prop_assert_eq!(end.width, solid(&shaped, start, end.end));
            let things = shaped.clusters[start..end.end].iter().filter(|c| !c.space && !c.tab && !c.hidden).count();
            prop_assert!(end.width <= room || things == 1, "a line of {} things runs over", things);
            let next = shaped.clusters.get(end.end);
            match end.kind {
                Break::Soft => {
                    prop_assert!(next.unwrap().break_before);
                    let further = (end.end + 1..shaped.clusters.len())
                        .find(|at| shaped.clusters[*at].break_before)
                        .unwrap_or(shaped.clusters.len());
                    prop_assert!(solid(&shaped, start, further) > room, "the line could have taken more");
                }
                Break::Mandatory => prop_assert!(next.unwrap().mandatory),
                Break::Emergency => {
                    let no_place = shaped.clusters[start + 1..=end.end].iter().all(|c| !c.break_before);
                    prop_assert!(no_place, "a word was cut although the line had a place to end");
                }
                Break::End => prop_assert!(next.is_none()),
            }
        }
        prop_assert_eq!(expect, shaped.clusters.len());
    }

    /// The order clusters are seen in on every line is the order the bidirectional algorithm gives,
    /// worked out a second way by another part of the library.
    #[test]
    fn lines_are_seen_in_the_order_the_standard_gives(text in alphabet(), base in base(), room in 15i32..260) {
        let shaped = plain(&text, base);
        let level = match base {
            Base::Ltr => Some(Level::ltr()),
            Base::Rtl => Some(Level::rtl()),
            Base::Auto => None,
        };
        let info = BidiInfo::new(&text, level);
        for (start, end) in lines(&shaped, Au::points(room)) {
            if start == end.end {
                continue;
            }
            let line = Line::new(&shaped, start, end.end);
            let bytes = shaped.clusters[start].start..shaped.clusters[end.end - 1].end;
            let (levels, runs) = info.visual_runs(&info.paragraphs[0], bytes);
            // A cluster whose characters the standard puts on two levels has no single place: skip the line.
            let one_level = |c: &ed_text::Cluster| levels[c.start..c.end].iter().all(|level| *level == levels[c.start]);
            if !shaped.clusters[start..end.end].iter().all(one_level) {
                continue;
            }
            let mut expected = Vec::new();
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let mut inside: Vec<usize> = (start..end.end)
                    .filter(|at| run.contains(&shaped.clusters[*at].start))
                    .collect();
                if rtl {
                    inside.reverse();
                }
                expected.extend(inside);
            }
            let seen: Vec<usize> = line.seen.iter().map(|seen| seen.cluster).collect();
            prop_assert_eq!(seen, expected, "line {}..{} of {:?}", start, end.end, text);
            // Seen clusters sit side by side from the left edge with no gap.
            let mut x = Au::ZERO;
            for seen in &line.seen {
                prop_assert_eq!(seen.x, x);
                x = x.plus(seen.width);
            }
            prop_assert_eq!(x, line.width);
        }
    }

    /// A caret placed where a click lands is drawn where the click said, and every place a caret may
    /// stand on a line can be reached by a click.
    #[test]
    fn a_click_and_a_caret_agree(text in alphabet(), base in base(), room in 15i32..260) {
        let shaped = plain(&text, base);
        for (start, end) in lines(&shaped, Au::points(room)) {
            let line = Line::new(&shaped, start, end.end);
            for cluster in &shaped.clusters[start..end.end] {
                for stop in shaped.stops(cluster) {
                    for affinity in [Affinity::Before, Affinity::After] {
                        let Some(x) = line.caret(&shaped, *stop, affinity) else {
                            prop_assert!(false, "offset {} of the line has no caret place", stop);
                            continue;
                        };
                        prop_assert!(x >= Au::ZERO && x <= line.width);
                        let (offset, side) = line.hit(&shaped, x);
                        let back = line.caret(&shaped, offset, side);
                        let wide = cluster.advance > Au::ZERO || cluster.tab;
                        prop_assert!(back == Some(x) || !wide, "clicked at {:?}, caret at {:?}", x, back);
                    }
                }
            }
        }
    }
}

#[test]
fn arabic_letters_join_and_mixed_text_is_seen_in_the_right_order() {
    let alone = plain("ب", Base::Auto);
    let joined = plain("ببب", Base::Auto);
    assert_eq!(joined.base_level, 1, "Arabic text starts a right-to-left paragraph");
    let ids = |shaped: &Shaped| -> Vec<u32> { shaped.items[0].glyphs.iter().map(|glyph| glyph.id).collect() };
    let (single, three) = (ids(&alone), ids(&joined));
    assert_eq!(three.len(), 3);
    assert!(three.iter().all(|id| *id != single[0]), "joined letters use other forms than a letter alone");
    assert_eq!(
        three.iter().collect::<std::collections::BTreeSet<_>>().len(),
        3,
        "first, middle and last differ"
    );
    // A span that changes neither font nor size (a colour, a comment) changes no glyph.
    let spans = |sizes: [i32; 3]| {
        let ends = [2usize, 4, 6];
        ends.iter().zip(sizes).map(|(end, size)| Span { end: *end, style: style(size) }).collect::<Vec<_>>()
    };
    let same_style = shape("ببب", &spans([12, 12, 12]), Base::Auto);
    assert_eq!(same_style, joined);
    // A real change of size in the middle of a word still leaves the letters joined.
    let resized = shape("ببب", &spans([12, 14, 12]), Base::Auto);
    assert_eq!(resized.items.len(), 3);
    for cluster in &resized.clusters {
        let id = resized.items[cluster.item].glyphs[cluster.glyphs.start].id;
        assert_ne!(id, single[0], "a letter stands alone after a change of size");
    }

    let text = "abc ابج def";
    let shaped = plain(text, Base::Auto);
    let line = Line::new(&shaped, 0, shaped.clusters.len());
    assert_eq!(seen_text(&shaped, text, &line), ["a", "b", "c", " ", "ج", "ب", "ا", " ", "d", "e", "f"]);

    let text = "السلام 123 abc";
    let shaped = plain(text, Base::Auto);
    let line = Line::new(&shaped, 0, shaped.clusters.len());
    let seen = seen_text(&shaped, text, &line).concat();
    assert_eq!(seen, "abc 123 مالسلا", "numbers and Latin keep their own order inside right-to-left text");
}

#[test]
fn each_script_takes_the_first_font_that_has_it() {
    let (latin, arabic) = fonts();
    let text = "abc ابج def";
    let shaped = plain(text, Base::Ltr);
    let font_of = |at: usize| shaped.items[shaped.clusters[at].item].font.clone().unwrap();
    assert_eq!(font_of(0), *latin);
    assert_eq!(font_of(4), *arabic);
    assert_eq!(font_of(8), *latin, "Latin after Arabic goes back to the Latin font");
    assert_eq!(shaped.missing().count(), 0);
    // Two scripts are shaped apart even when one font serves both, here because it has neither's letters.
    assert_eq!(plain("abc где", Base::Ltr).items.len(), 2);
    // A character no font has is reported, not hidden.
    let text = "a😀b";
    let shaped = plain(text, Base::Ltr);
    let missing: Vec<&str> = shaped.missing().map(|cluster| &text[cluster.start..cluster.end]).collect();
    assert_eq!(missing, ["😀"]);
    // A line is as tall as the tallest font on it.
    let line = Line::new(&plain("abc", Base::Ltr), 0, 3);
    let mixed = plain("abc ب", Base::Ltr);
    let tall = Line::new(&mixed, 0, mixed.clusters.len());
    assert!(tall.ascent > line.ascent && tall.descent > line.descent);
    assert!(line.descent > Au::ZERO, "depth below the baseline is a positive length");
    // Whichever font comes last on the line.
    let turned = plain("ب abc", Base::Ltr);
    let other = Line::new(&turned, 0, turned.clusters.len());
    assert_eq!((other.ascent, other.descent), (tall.ascent, tall.descent));
    assert_eq!(line.ascent, latin.ascent(Au::points(12)));
    // An empty paragraph still has the height of its style.
    let empty = plain("", Base::Ltr);
    let none = Line::new(&empty, 0, 0);
    assert_eq!((none.ascent, none.descent), (line.ascent, line.descent));
    assert_eq!(none.hit(&empty, Au::points(5)), (0, Affinity::After));
}

#[test]
fn kerning_is_the_style_s_to_turn_off_and_parts_a_run_where_it_changes() {
    let unkerned = |points: i32| Arc::new(Style { kern: false, ..(*style(points)).clone() });
    let width =
        |shaped: &Shaped| shaped.clusters.iter().fold(Au::ZERO, |sum, cluster| sum.plus(cluster.advance));
    // Amiri moves a ز away from the ي after it, and a W towards the A in Crimson.
    for text in ["وزير", "WAVE"] {
        let kerned = plain(text, Base::Auto);
        let plainly = shape(text, &[Span { end: text.len(), style: unkerned(12) }], Base::Auto);
        assert_ne!(width(&kerned), width(&plainly), "{text}");
        assert!(plainly.items[0].glyphs.iter().all(|glyph| glyph.dx == Au::ZERO), "{text}");
    }
    let text = "وزير وزير";
    let half = Span { end: "وزير ".len(), style: style(12) };
    let both = shape(text, &[half, Span { end: text.len(), style: unkerned(12) }], Base::Auto);
    assert_eq!(both.items.len(), 2, "a change of kerning shapes the text on either side apart");
}

#[test]
fn a_ligature_is_one_cluster_a_caret_can_stand_inside() {
    let shaped = plain("fi", Base::Ltr);
    assert_eq!(shaped.clusters.len(), 1, "the font draws f and i as one glyph");
    let cluster = &shaped.clusters[0];
    assert_eq!(shaped.stops(cluster), [0, 1, 2]);
    let line = Line::new(&shaped, 0, 1);
    let middle = line.caret(&shaped, 1, Affinity::After).unwrap();
    assert!(middle > Au::ZERO && middle < cluster.advance);
    assert_eq!(line.hit(&shaped, Au(middle.0 - 10)).0, 1);
    assert_eq!(line.hit(&shaped, Au(10)), (0, Affinity::After));
    assert_eq!(line.hit(&shaped, Au(cluster.advance.0 - 10)), (2, Affinity::Before));
    // A click exactly on the right edge of the last thing on a line lands after it, however thin it is:
    // here a tab one unit wide, found by the random test after twenty thousand texts.
    let text = "نةل٣ب.\t";
    let thin = plain(text, Base::Ltr);
    let line = Line::new(&thin, 0, thin.clusters.len());
    assert_eq!(line.seen.last().map(|seen| seen.width), Some(Au(1)));
    assert_eq!(line.hit(&thin, line.width), (text.len(), Affinity::Before));
}

#[test]
fn where_the_direction_turns_one_offset_has_two_places() {
    // Offset 4 is after the space and before the Arabic word, which is seen from its far end.
    let text = "abc ابج";
    let shaped = plain(text, Base::Ltr);
    let line = Line::new(&shaped, 0, shaped.clusters.len());
    let after_space = line.caret(&shaped, 4, Affinity::Before).unwrap();
    let before_alef = line.caret(&shaped, 4, Affinity::After).unwrap();
    assert_eq!(before_alef, line.width, "the first Arabic letter is the rightmost");
    assert!(after_space < before_alef);
    // And one place has two offsets: right of the space is also the far end of the Arabic word.
    assert_eq!(line.caret(&shaped, text.len(), Affinity::Before), Some(after_space));
    let (offset, side) = line.hit(&shaped, after_space);
    assert!([4, text.len()].contains(&offset));
    assert_eq!(line.caret(&shaped, offset, side), Some(after_space));
    // Clicking on the right half of the rightmost letter lands before it in the text.
    assert_eq!(line.hit(&shaped, Au(line.width.0 - 5)), (4, Affinity::After));
}

#[test]
fn lines_break_at_spaces_then_inside_a_word_too_long() {
    let text = "one two three four five six seven eight nine ten";
    let shaped = plain(text, Base::Ltr);
    let all = lines(&shaped, Au::points(80));
    assert!(all.len() >= 3);
    for (start, end) in &all[..all.len() - 1] {
        assert_eq!(end.kind, Break::Soft);
        let last = text_of(&shaped, text, end.end - 1);
        assert_eq!(last, " ", "the space stays at the end of line {start}");
        assert!(end.width < Line::new(&shaped, *start, end.end).width, "and takes no room there");
    }
    // The same line start and room give the same line, wherever layout comes from.
    let again = next_line(&shaped, all[2].0, Au::points(80));
    assert_eq!(again, all[2].1);

    let long = "Pneumonoultramicroscopicsilicovolcanoconiosis";
    let shaped = plain(long, Base::Ltr);
    let all = lines(&shaped, Au::points(60));
    assert!(all.len() > 2);
    assert!(
        all[..all.len() - 1]
            .iter()
            .all(|(_, end)| end.kind == Break::Emergency && end.width <= Au::points(60))
    );

    // A long Arabic word is cut after a letter that does not join the next, where one is on the line:
    // cutting between two joined letters would leave them drawn as if still joined.
    let word = "مدرسةمدرسةمدرسةمدرسةمدرسةمدرسة";
    let shaped = plain(word, Base::Rtl);
    assert!(shaped.clusters.iter().skip(1).any(|c| c.unsafe_to_break));
    let all = lines(&shaped, Au::points(40));
    assert!(all.len() > 2);
    for (_, end) in &all[..all.len() - 1] {
        assert_eq!(end.kind, Break::Emergency);
        assert!(!shaped.clusters[end.end].unsafe_to_break, "cut between two joined letters");
    }

    let forced = "a\u{2028}b";
    let shaped = plain(forced, Base::Ltr);
    let all = lines(&shaped, Au::points(500));
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].1.kind, Break::Mandatory);

    let tabbed = plain("a\tb", Base::Ltr);
    let line = Line::new(&tabbed, 0, 3);
    assert_eq!(line.seen[2].x, Au::points(36), "a tab moves to the next stop");
}

/// The glyphs and measures of a fixed text in the two test fonts. A change here means lines can break
/// elsewhere in documents already written: it needs a new layout version, not a new number.
#[test]
fn shaping_of_a_fixed_text_has_not_changed() {
    let text = "البند الأول: يلتزم الطرف الثاني (the Second Party) بسداد 1,250.50 ريال خلال ٣٠ يوماً. \
                Office files, affinity — «مُحَمَّد»\tend";
    let mut digest = 0u128;
    for (size, base) in [(11, Base::Auto), (12, Base::Ltr), (14, Base::Rtl)] {
        let shaped = shape(
            text,
            &[Span { end: 40, style: style(size) }, Span { end: text.len(), style: style(size + 2) }],
            base,
        );
        digest ^= shaped.digest().rotate_left(size as u32);
        for (start, end) in lines(&shaped, Au::points(180)) {
            let line = Line::new(&shaped, start, end.end);
            digest =
                digest.rotate_left(7) ^ u128::from(line.width.0.unsigned_abs()) ^ (end.end as u128) << 64;
            digest ^= u128::from(line.ascent.0.unsigned_abs()) << 32
                ^ u128::from(line.descent.0.unsigned_abs()) << 96;
            for (_, glyph, x, y) in line.glyphs(&shaped) {
                digest = digest.rotate_left(3) ^ u128::from(glyph.id) ^ u128::from(x.0.unsigned_abs()) << 40;
                digest ^= u128::from(y.0.unsigned_abs()) << 80;
            }
        }
    }
    assert_eq!(format!("{digest:032x}"), "c8ed2b4530cec9fa72baa74c1efcffef");
}

/// How many steps a glyph's outline has, and the box around every point it names.
fn ink(font: &Font, glyph: u32) -> (usize, [f32; 4]) {
    let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let outline = font.outline(glyph);
    for seg in &outline {
        for point in seg.numbers().chunks(2) {
            let (x, y) = (point[0], point[1]);
            bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
        }
    }
    (outline.len(), bounds)
}

#[test]
fn a_glyph_has_a_shape_to_draw_and_a_space_has_none() {
    let (latin, arabic) = fonts();
    let shaped = plain("l. ", Base::Ltr);
    let ids: Vec<u32> = shaped.items[0].glyphs.iter().map(|glyph| glyph.id).collect();
    assert_eq!(ids.len(), 3);
    assert_eq!(latin.units_per_em(), 1024);
    // An l stands on the baseline and is much taller than wide; a full stop is a small blot on it.
    let (steps, [left, bottom, right, top]) = ink(latin, ids[0]);
    assert!(steps > 4 && bottom.abs() < 20.0 && top > 600.0 && right - left < 400.0, "{steps} {top}");
    let (_, [_, bottom, _, top]) = ink(latin, ids[1]);
    assert!(bottom < 20.0 && top < 200.0 && top > bottom);
    assert_eq!(latin.outline(ids[2]), []);
    assert_eq!(latin.outline(u32::MAX), []);
    for font in [latin, arabic] {
        let outline = font.outline(ids[0]);
        assert!(matches!(outline.first(), Some(Seg::Move(_))));
        assert_eq!(outline.last(), Some(&Seg::Close));
    }
}

/// The shapes of every glyph of both fonts, as one number: the same on every machine.
#[test]
fn glyph_shapes_are_the_same_everywhere() {
    let mut sum = ed_base::Digest::new(0x51);
    let mut count = 0_u64;
    let (latin, arabic) = fonts();
    for font in [latin, arabic] {
        for glyph in 0..8000 {
            for seg in font.outline(glyph) {
                count += 1;
                let kind: u8 = match seg {
                    Seg::Move(_) => 0,
                    Seg::Line(_) => 1,
                    Seg::Quad(_) => 2,
                    Seg::Cubic(_) => 3,
                    Seg::Close => 4,
                };
                sum.bytes(&[kind]);
                for number in seg.numbers() {
                    sum.bytes(&number.to_bits().to_le_bytes());
                }
            }
        }
    }
    assert_eq!(
        (count, format!("{:032x}", sum.finish())),
        (347_494, "317af7a602797790fa7baeffc74e42bf".to_owned())
    );
}

#[test]
fn a_line_is_widened_at_its_spaces_and_never_narrowed() {
    let shaped = plain("aa bb cc ", Base::Ltr);
    let line = Line::new(&shaped, 0, shaped.clusters.len());
    let text = solid(&shaped, 0, shaped.clusters.len());
    assert!(text < line.width, "the space at the end is not text");
    // Room for less than the text, or for just the text, changes nothing.
    for room in [Au(text.0 - 100), text, Au::ZERO] {
        let mut same = line.clone();
        same.justify(&shaped, room);
        assert_eq!(same, line);
    }
    // Thirty-one units more: sixteen to the first space and fifteen to the second, none to the last.
    let mut wide = line.clone();
    wide.justify(&shaped, Au(text.0 + 31));
    let grown: Vec<i32> =
        wide.seen.iter().zip(&line.seen).map(|(now, was)| now.width.0 - was.width.0).collect();
    assert_eq!(grown, [0, 0, 16, 0, 0, 15, 0, 0, 0]);
    assert_eq!(wide.width, Au(line.width.0 + 31));
    assert_eq!(wide.seen[3].x, Au(line.seen[3].x.0 + 16));
    assert_eq!(wide.seen[8].x, Au(line.seen[8].x.0 + 31));
    // A line with no space between words stays as it is.
    let word = plain("aaaa", Base::Ltr);
    let mut one = Line::new(&word, 0, word.clusters.len());
    one.justify(&word, Au::points(500));
    assert_eq!(one, Line::new(&word, 0, word.clusters.len()));
}
