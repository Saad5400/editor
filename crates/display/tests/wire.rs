//! The bytes sent to the shell say exactly what the list says.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code"
)]

use std::sync::Arc;

use ed_base::Au;
use ed_display::{Color, GlyphAt, Item, List, Rect, decode, encode};
use proptest::prelude::*;

fn cases(default: u32) -> u32 {
    std::env::var("ED_CASES").ok().and_then(|value| value.parse().ok()).unwrap_or(default)
}

fn au() -> impl Strategy<Value = Au> {
    any::<i32>().prop_map(Au)
}

fn item() -> impl Strategy<Value = Item> {
    let glyph = (any::<u32>(), au(), au()).prop_map(|(id, x, y)| GlyphAt { id, x, y });
    let glyphs = (0u128..4, au(), any::<u32>(), au(), au(), prop::collection::vec(glyph, 0..6)).prop_map(
        |(font, size, color, x, y, glyphs)| Item::Glyphs { font, size, color: Color(color), x, y, glyphs },
    );
    let fill = (au(), au(), au(), au(), any::<u32>()).prop_map(|(x, y, width, height, color)| Item::Fill {
        rect: Rect { x, y, width, height },
        color: Color(color),
    });
    let image = ("[a-z/:.ع]{0,9}", au(), au(), au(), au()).prop_map(|(src, x, y, width, height)| {
        Item::Image { src: Arc::from(src), rect: Rect { x, y, width, height } }
    });
    prop_oneof![glyphs, fill, image]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn a_list_comes_back_from_its_bytes(items in prop::collection::vec(item(), 0..12)) {
        let list = List { items, texts: Vec::new() };
        let bytes = encode(&list);
        prop_assert_eq!(bytes.len() % 4, 0);
        prop_assert_eq!(decode(&bytes), Some(list.clone()));
        prop_assert_eq!(decode(&bytes).unwrap().digest(), list.digest());
    }

    #[test]
    fn bytes_cut_short_or_changed_are_never_read_as_another_list(
        items in prop::collection::vec(item(), 1..8),
        cut in any::<prop::sample::Index>(),
        flip in any::<prop::sample::Index>(),
        bit in 0u8..8,
    ) {
        let list = List { items, texts: Vec::new() };
        let bytes = encode(&list);
        let short = &bytes[..cut.index(bytes.len())];
        prop_assert_eq!(decode(short), None);
        let mut changed = bytes.clone();
        changed[flip.index(bytes.len())] ^= 1 << bit;
        prop_assert_ne!(decode(&changed), Some(list));
        let mut longer = bytes;
        longer.push(0);
        prop_assert_eq!(decode(&longer), None);
    }
}

#[test]
fn the_bytes_of_a_small_list_are_fixed() {
    let mut list = List::new();
    list.push(Item::Fill {
        rect: Rect { x: Au(1), y: Au(2), width: Au(3), height: Au(-4) },
        color: Color::BLACK,
    });
    for src in ["/a.png", "/a.png", "b"] {
        list.push(Item::Image {
            src: Arc::from(src),
            rect: Rect { x: Au(5), y: Au(6), width: Au(7), height: Au(8) },
        });
    }
    let words: Vec<u32> =
        encode(&list).chunks(4).map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap())).collect();
    let text = |bytes: &[u8; 4]| u32::from_le_bytes(*bytes);
    let expected = vec![
        0x4C44_4445,
        2,
        0,
        2,
        4,
        // Where each picture is fetched from, once: its length, its bytes, zeros to a whole word.
        6,
        text(b"/a.p"),
        text(b"ng\0\0"),
        1,
        text(b"b\0\0\0"),
        2,
        1,
        2,
        3,
        (-4i32).cast_unsigned(),
        0x0000_00FF,
        3,
        0,
        5,
        6,
        7,
        8,
        3,
        0,
        5,
        6,
        7,
        8,
        3,
        1,
        5,
        6,
        7,
        8,
    ];
    assert_eq!(words, expected);
    assert_eq!(decode(&encode(&list)), Some(list));
}

#[test]
fn where_a_picture_is_fetched_from_is_part_of_what_a_page_shows() {
    let picture = |src: &str| {
        let mut list = List::new();
        list.push(Item::Image {
            src: Arc::from(src),
            rect: Rect { x: Au(1), y: Au(2), width: Au(3), height: Au(4) },
        });
        list
    };
    assert_ne!(picture("/a.png").digest(), picture("/b.png").digest());
    assert_ne!(picture("/a").digest(), picture("/a.png").digest());
    // The zeros after an address are zeros, or the bytes are no list.
    let mut bytes = encode(&picture("/a"));
    assert_eq!(decode(&bytes), Some(picture("/a")));
    let padding = 5 * 4 + 4 + 3;
    assert_eq!(bytes[padding], 0);
    bytes[padding] = 1;
    assert_eq!(decode(&bytes), None);
}
