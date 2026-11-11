//! The fonts at hand, by family name.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_text::Font;

#[derive(Clone, Debug)]
struct Face {
    bold: bool,
    italic: bool,
    font: Arc<Font>,
}

/// Every font the layout may use. Layouts find it among the resources they are handed.
#[derive(Clone, Debug, Default)]
pub struct Fonts {
    families: BTreeMap<String, Vec<Face>>,
    /// Families tried, in this order, after the ones a text asks for.
    fallback: Vec<String>,
}

impl Fonts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one font file to a family. Family names are compared without regard to case.
    pub fn add(&mut self, family: &str, bold: bool, italic: bool, font: Arc<Font>) {
        self.families.entry(family.to_lowercase()).or_default().push(Face { bold, italic, font });
    }

    /// Try this family for every text, after the ones already named here.
    pub fn fall_back_to(&mut self, family: &str) {
        self.fallback.push(family.to_lowercase());
    }

    /// The font of a family nearest to what is asked for: the weight matters more than the slant.
    fn face(&self, family: &str, bold: bool, italic: bool) -> Option<&Arc<Font>> {
        let faces = self.families.get(family)?;
        let score = |face: &Face| (face.bold != bold, face.italic != italic);
        faces.iter().min_by_key(|face| score(face)).map(|face| &face.font)
    }

    /// The fonts to try for a text, in order: the families it names, then the fallbacks.
    pub fn chain(&self, families: &[Arc<str>], bold: bool, italic: bool) -> Vec<Arc<Font>> {
        let named = families.iter().map(|family| family.to_lowercase());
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
