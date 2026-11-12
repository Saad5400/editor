//! Words checked against a dictionary, for a browser: a small program of its own beside the
//! editor's, fetched only where spelling is checked. The dictionaries are Hunspell's — the two
//! files a language has there, its rules (`.aff`) and its words (`.dic`).

use wasm_bindgen::prelude::wasm_bindgen;

/// The most words suggested for one that is not known.
const MOST: usize = 6;
/// No word longer than this is looked at: it is no word.
const LONGEST: usize = 64;

/// One language's dictionary.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Speller(spellbook::Dictionary);

#[wasm_bindgen]
impl Speller {
    /// A dictionary from its two files. Nothing where they cannot be read as a dictionary.
    #[must_use]
    pub fn open(aff: &str, dic: &str) -> Option<Self> {
        spellbook::Dictionary::new(aff, dic).ok().map(Self)
    }

    /// Words, a line each: for every one a byte, 1 where the dictionary knows it and 0 where it
    /// does not. A word too long to be one is not known.
    #[must_use]
    pub fn check(&self, words: &str) -> Vec<u8> {
        words.lines().map(|word| u8::from(self.knows(word))).collect()
    }

    /// Words the dictionary knows that the one given may have been meant to be, a line each, the
    /// likeliest first; nothing for a word it knows or has nothing like.
    #[must_use]
    pub fn suggest(&self, word: &str) -> String {
        let mut found = Vec::new();
        if word.len() <= LONGEST && !self.knows(word) {
            self.0.suggest(word, &mut found);
        }
        found.truncate(MOST);
        found.join("\n")
    }
}

impl Speller {
    fn knows(&self, word: &str) -> bool {
        word.len() <= LONGEST && self.0.check(word)
    }
}

#[cfg(test)]
mod tests {
    use super::Speller;

    fn open(lang: &str) -> Speller {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dictionaries");
        let read = |end: &str| std::fs::read_to_string(format!("{dir}/{lang}.{end}")).unwrap();
        Speller::open(&read("aff"), &read("dic")).unwrap()
    }

    #[test]
    fn english_words_are_known_and_a_slip_is_not_and_is_set_right() {
        let english = open("en_US");
        assert_eq!(english.check("agreement\nagrement\nparties\nrecieve\nContractor's"), [1, 0, 1, 0, 1]);
        assert_eq!(english.suggest("agrement").lines().next(), Some("agreement"));
        assert_eq!(english.suggest("agreement"), "");
        assert_eq!(english.check(&"a".repeat(200)), [0]);
        assert_eq!(english.suggest(&"a".repeat(200)), "");
    }

    #[test]
    fn arabic_words_are_known_with_what_is_joined_to_them_and_with_their_short_vowels() {
        let arabic = open("ar");
        let right = "يلتزم\nالطرف\nوللطرفين\nبمقتضاه\nوالتزاماته\nالعَقْدُ\nمسؤولية";
        assert!(arabic.check(right).iter().all(|known| *known == 1), "{:?}", arabic.check(right));
        assert_eq!(arabic.check("المملكه\nالعقدد\nالتزامت"), [0, 0, 0]);
        assert!(arabic.suggest("المملكه").lines().any(|word| word == "المملكة"));
        assert!(arabic.suggest("العقدد").lines().count() <= 6);
    }
}
