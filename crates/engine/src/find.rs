//! Words looked for in text: what a search finds, as the eye reads and not as the bytes are.

/// How words are looked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Wanted<'a> {
    pub words: &'a str,
    /// Capital letters are other letters than small ones.
    pub exact_case: bool,
    /// What is found starts and ends a word.
    pub whole_words: bool,
}

/// The most stretches one search finds: more than anyone goes through one by one.
pub const MOST_FOUND: usize = 5_000;

/// A sign that is written on a letter and is no letter itself — the Arabic short vowels and their
/// like — or only lengthens the line between two letters. A search reads over them.
fn passed_over(c: char) -> bool {
    matches!(c, '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | '\u{0640}')
}

/// A letter as a search reads it: the shapes of alef are one alef, and unless the case is to be
/// kept, a capital is its small letter.
fn read_as(c: char, exact_case: bool) -> char {
    match c {
        '\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0671}' => '\u{0627}',
        _ if exact_case => c,
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// The letters of a text as a search reads them, each with where it starts and ends in the text in
/// UTF-16 units; the signs written on a letter end with it.
fn letters(text: &str, exact_case: bool) -> Vec<(char, u64, u64)> {
    let mut found: Vec<(char, u64, u64)> = Vec::new();
    let mut at = 0_u64;
    for c in text.chars() {
        let end = at.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
        if passed_over(c) {
            if let Some(last) = found.last_mut() {
                last.2 = end;
            }
        } else {
            found.push((read_as(c, exact_case), at, end));
        }
        at = end;
    }
    found
}

/// A sign that is part of a word: a letter, a digit, or a sign written on one.
fn of_word(c: char) -> bool {
    c.is_alphanumeric() || passed_over(c) || matches!(c, '\u{0300}'..='\u{036F}' | '_')
}

/// The word a place in a text stands in or right after, from its start to its end in UTF-16
/// units, in the order the text is written in. A place among spaces is that run of spaces; a
/// sign that is neither is itself alone. An empty text has none: nought to nought.
pub(crate) fn word_at(text: &str, offset: u64) -> (u64, u64) {
    let mut signs: Vec<(char, u64, u64)> = Vec::new();
    let mut at = 0_u64;
    for c in text.chars() {
        let end = at.saturating_add(u64::try_from(c.len_utf16()).unwrap_or(1));
        signs.push((c, at, end));
        at = end;
    }
    // The sign the place stands before; at the end of a word, or of the text, the one before it.
    let after = signs.iter().position(|(_, start, end)| *start <= offset && offset < *end);
    let before = signs.iter().rposition(|(_, _, end)| *end <= offset);
    let word =
        |index: Option<usize>| index.and_then(|index| signs.get(index)).is_some_and(|(c, _, _)| of_word(*c));
    let Some(index) = (if word(after) || !word(before) { after.or(before) } else { before }) else {
        return (0, 0);
    };
    let kind = |c: char| {
        if of_word(c) {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let Some((clicked, start, end)) = signs.get(index).copied() else {
        return (0, 0);
    };
    if kind(clicked) == 2 {
        return (start, end);
    }
    let same = |(c, _, _): &(char, u64, u64)| kind(*c) == kind(clicked);
    let first = signs
        .get(..index)
        .map_or(index, |left| left.iter().rposition(|sign| !same(sign)).map_or(0, |at| at.saturating_add(1)));
    let last = signs.get(index..).map_or(index, |right| {
        right
            .iter()
            .position(|sign| !same(sign))
            .map_or(signs.len(), |at| index.saturating_add(at))
            .saturating_sub(1)
    });
    (signs.get(first).map_or(start, |sign| sign.1), signs.get(last).map_or(end, |sign| sign.2))
}

/// Where the words stand in a text, first to last, none over another: each from where it starts
/// to where it ends, in UTF-16 units.
pub fn find_in(text: &str, wanted: &Wanted<'_>) -> Vec<(u64, u64)> {
    let needle: Vec<char> = letters(wanted.words, wanted.exact_case).into_iter().map(|(c, _, _)| c).collect();
    let hay = letters(text, wanted.exact_case);
    let mut found = Vec::new();
    if needle.is_empty() {
        return found;
    }
    let of_a_word = |at: Option<&(char, u64, u64)>| at.is_some_and(|(c, _, _)| c.is_alphanumeric());
    let mut at = 0_usize;
    while let Some(window) = hay.get(at..at.saturating_add(needle.len())) {
        let same = window.iter().map(|(c, _, _)| c).eq(needle.iter());
        let end = at.saturating_add(needle.len());
        let alone = !wanted.whole_words
            || !(at.checked_sub(1).is_some_and(|before| of_a_word(hay.get(before)))
                || of_a_word(hay.get(end)));
        match (same && alone, window.first(), window.last()) {
            (true, Some((_, from, _)), Some((_, _, to))) => {
                found.push((*from, *to));
                at = end;
            }
            _ => at = at.saturating_add(1),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{Wanted, find_in};

    fn all(text: &str, words: &str) -> Vec<(u64, u64)> {
        find_in(text, &Wanted { words, ..Wanted::default() })
    }

    #[test]
    fn words_are_found_whatever_their_case_unless_it_is_to_be_kept() {
        assert_eq!(all("The party and the Party", "party"), [(4, 9), (18, 23)]);
        let exact = Wanted { words: "Party", exact_case: true, whole_words: false };
        assert_eq!(find_in("The party and the Party", &exact), [(18, 23)]);
        assert_eq!(all("aaaa", "aa"), [(0, 2), (2, 4)], "none over another");
        assert_eq!(all("anything", ""), []);
        assert_eq!(all("short", "longer than it"), []);
    }

    #[test]
    fn whole_words_only_where_that_is_asked() {
        let whole = Wanted { words: "art", exact_case: false, whole_words: true };
        assert_eq!(find_in("art, party; (art) art2 art", &whole), [(0, 3), (13, 16), (23, 26)]);
        assert_eq!(all("party", "art"), [(1, 4)]);
        assert_eq!(find_in("cart art", &whole), [(5, 8)], "letters before it make it no word of its own");
    }

    #[test]
    fn arabic_is_read_over_its_signs_and_one_alef_is_every_alef() {
        // «العَقْد» written with its short vowels is found by the bare word, signs and all.
        let text = "هذا العَقْدُ مُلزِم";
        let found = all(text, "العقد");
        assert_eq!(found, [(4, 12)]);
        // And the other way round: vowels in what is looked for do not keep it from bare text.
        assert_eq!(all("هذا العقد", "العَقد"), [(4, 9)]);
        // A lengthened join is no letter, and an alef under a hamza is an alef.
        assert_eq!(all("الـــعقد", "العقد"), [(0, 8)]);
        assert_eq!(all("أحكام الإيجار", "احكام الايجار"), [(0, 13)]);
    }

    #[test]
    fn the_word_at_a_place_is_found_in_the_order_the_text_is_written_in() {
        use super::word_at;
        let text = "one two, three";
        assert_eq!(word_at(text, 0), (0, 3));
        assert_eq!(word_at(text, 2), (0, 3));
        assert_eq!(word_at(text, 3), (0, 3), "at a word's end, that word");
        assert_eq!(word_at(text, 5), (4, 7));
        assert_eq!(word_at(text, 7), (4, 7), "before a comma that follows a word, the word");
        assert_eq!(word_at(text, 8), (8, 9), "among spaces, the spaces");
        assert_eq!(word_at(text, 14), (9, 14), "at the text's end, the last word");
        assert_eq!(word_at(", x", 0), (0, 1), "a sign that is neither is itself alone");
        assert_eq!(word_at("a,, b", 2), (2, 3), "and not with a sign like it beside it");
        assert_eq!(word_at("", 0), (0, 0));
        // Arabic, with its short vowels: one word, whichever way its line runs.
        let arabic = "هذا العَقْدُ قصير";
        assert_eq!(word_at(arabic, 6), (4, 12));
        assert_eq!(word_at(arabic, 1), (0, 3));
        assert_eq!(word_at(arabic, 14), (13, 17));
    }

    #[test]
    fn places_are_counted_as_text_counts_them() {
        // A sign outside the first plane takes two places.
        assert_eq!(all("😀 deal 😀 deal", "deal"), [(3, 7), (11, 15)]);
    }
}
