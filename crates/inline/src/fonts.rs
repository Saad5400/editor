//! The fonts at hand, by family name.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_text::Font;

#[derive(Clone, Debug)]
struct Face {
    bold: bool,
    italic: bool,
    font: Arc<Font>,
    /// The font drawn heavier, slanted, and both: what stands in for a file the family lacks.
    styled: [Arc<Font>; 3],
}

/// Every font the layout may use. Layouts find it among the resources they are handed.
#[derive(Clone, Debug, Default)]
pub struct Fonts {
    families: BTreeMap<String, Vec<Face>>,
    /// Families tried, in this order, after the ones a text asks for.
    fallback: Vec<String>,
}

/// A family's name as families are compared by: its letters and digits alone, in small letters.
/// `Readex Pro`, `readexpro` and `readex-pro` are one family.
fn key(family: &str) -> String {
    family.chars().filter(|sign| sign.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl Fonts {
    pub fn new() -> Self {
        Self::default()
    }

    /// A family's name as families are told apart by: its letters and digits, in small letters.
    /// Whoever keeps something by family — a weight, a file — keeps it by this.
    pub fn key(family: &str) -> String {
        key(family)
    }

    /// Add one font file to a family. Family names are compared without regard to case, to
    /// spaces or to the signs between their words.
    pub fn add(&mut self, family: &str, bold: bool, italic: bool, font: Arc<Font>) {
        let styled = [font.styled(true, false), font.styled(false, true), font.styled(true, true)];
        self.families.entry(key(family)).or_default().push(Face { bold, italic, font, styled });
    }

    /// Try this family for every text, after the ones already named here.
    pub fn fall_back_to(&mut self, family: &str) {
        self.fallback.push(key(family));
    }

    /// Text that asks for the family `name` is set in the fonts of `family`, where `name` has none
    /// of its own: a document written with Arial, set in a family of the same widths. Says
    /// whether there is such a family to stand in.
    pub fn stand_in(&mut self, name: &str, family: &str) -> bool {
        let (name, family) = (key(name), key(family));
        if name.is_empty() || self.families.contains_key(&name) {
            return false;
        }
        let Some(faces) = self.families.get(&family).cloned() else {
            return false;
        };
        self.families.insert(name, faces);
        true
    }

    /// The font of a family nearest to what is asked for: the weight matters more than the slant.
    /// Where the family has no bold or no italic file, the nearest is drawn heavier or slanted,
    /// as a browser does: bold text is never plain for want of a file.
    fn face(&self, family: &str, bold: bool, italic: bool) -> Option<&Arc<Font>> {
        let faces = self.families.get(family)?;
        let score = |face: &Face| (face.bold != bold, face.italic != italic);
        let face = faces.iter().min_by_key(|face| score(face))?;
        let [heavy, slanted, both] = &face.styled;
        Some(match (bold && !face.bold, italic && !face.italic) {
            (false, false) => &face.font,
            (true, false) => heavy,
            (false, true) => slanted,
            (true, true) => both,
        })
    }

    /// A font handed out here by its digest: one that was added, or one drawn heavier or slanted
    /// from it. Whoever draws asks its [`Font::look`].
    pub fn by_digest(&self, digest: u128) -> Option<&Arc<Font>> {
        let faces = self.families.values().flatten();
        faces
            .flat_map(|face| core::iter::once(&face.font).chain(&face.styled))
            .find(|font| font.digest() == digest)
    }

    /// The first configured regular fallback that actually covers a character.
    pub fn fallback_for(&self, sign: char) -> Option<&str> {
        self.fallback
            .iter()
            .find(|key| self.face(key, false, false).is_some_and(|font| font.has(sign)))
            .map(String::as_str)
    }

    /// The fonts to try for a text, in order: the families it names, then the fallbacks.
    pub fn chain(&self, families: &[Arc<str>], bold: bool, italic: bool) -> Vec<Arc<Font>> {
        let named = families.iter().map(|family| key(family));
        let mut chain: Vec<Arc<Font>> = Vec::new();
        for family in named.chain(self.fallback.iter().cloned()) {
            if let Some(font) = self.face(&family, bold, italic)
                && !chain.iter().any(|found| found.digest() == font.digest())
            {
                chain.push(Arc::clone(font));
            }
        }
        chain
    }
}
