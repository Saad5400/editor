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
    fn places_are_counted_as_text_counts_them() {
        // A sign outside the first plane takes two places.
        assert_eq!(all("😀 deal 😀 deal", "deal"), [(3, 7), (11, 15)]);
    }
}
