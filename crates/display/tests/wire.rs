//! The bytes sent to the shell say exactly what the list says.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "test code"
)]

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
    prop_oneof![glyphs, fill]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(256), failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn a_list_comes_back_from_its_bytes(items in prop::collection::vec(item(), 0..12)) {
        let list = List { items };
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
        let list = List { items };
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
    let words: Vec<u32> =
        encode(&list).chunks(4).map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap())).collect();
    assert_eq!(words, vec![0x4C44_4445, 1, 0, 1, 2, 1, 2, 3, (-4i32).cast_unsigned(), 0x0000_00FF]);
}
