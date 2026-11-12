//! The document read as prose: what plugins say so that a file of text — a Word file — can be written
//! from it, and the walk that gathers it.

use std::collections::BTreeMap;
use std::sync::Arc;

use ed_base::Au;
use ed_inline::{Base, BlockStyle, End, Grid, Passage, Piece, Prose, Stretch, TextStyle};
use ed_layout::{Geometry, Labels, Model};
use ed_model::{Body, Document, KindId, Node};

use crate::Registry;

/// Says what table a node is: handed the node, the room it has across, and what answers with the
/// prose inside a cell that has so much room. Which side the table starts at is not its to say.
pub type GridFn =
    dyn Fn(&Node, Au, &mut dyn FnMut(&Arc<Node>, Au) -> Vec<Piece>) -> Option<Grid> + Send + Sync;

/// Says what stretches of a document's text a plugin wants a colour laid behind, on everyone's pages:
/// each from one place to another, in a colour. No part of the document.
pub type OverFn =
    dyn Fn(&Document) -> Vec<(ed_model::Anchor, ed_model::Anchor, ed_display::Color)> + Send + Sync;

/// Says whether a node is a title, and of what level counted from one.
pub type TitleFn = dyn Fn(&Node) -> Option<u8> + Send + Sync;

/// Says where a stretch of text with these properties leads, if it leads somewhere.
pub type LinkFn = dyn Fn(&ed_model::Props) -> Option<Arc<str>> + Send + Sync;

/// Says what stands at the head and the foot of every page of a document on a sheet.
pub type EndsFn = dyn Fn(&Document, &Geometry) -> Vec<Ended> + Send + Sync;

/// Something that stands at one end of every page.
#[derive(Clone, Debug)]
pub struct Ended {
    /// At the head; otherwise at the foot.
    pub head: bool,
    /// How far from the sheet's edge.
    pub edge: Au,
    pub what: Stands,
}

#[derive(Clone, Debug)]
pub enum Stands {
    /// The blocks inside a node of the document.
    Blocks(Arc<Node>),
    /// One block of text that is no node.
    Line(Passage),
}

/// What the plugins said about prose.
#[derive(Clone, Default)]
pub(crate) struct Said {
    /// The kinds laid out in lines of text, and the look each starts from.
    pub(crate) texts: BTreeMap<KindId, (TextStyle, BlockStyle)>,
    pub(crate) grids: BTreeMap<KindId, Arc<GridFn>>,
    pub(crate) titles: Vec<Arc<TitleFn>>,
    pub(crate) overs: Vec<Arc<OverFn>>,
    pub(crate) links: Vec<Arc<LinkFn>>,
    pub(crate) ends: Vec<Arc<EndsFn>>,
}

/// Whether text starts at the right, read from its first character that has a direction.
pub fn starts_at_right(text: &str) -> bool {
    text.chars().find_map(ed_inline::strong).unwrap_or(false)
}

struct Walk<'a> {
    registry: &'a Registry,
    labels: Labels,
    rtl: bool,
}

impl Walk<'_> {
    fn passage(&self, node: &Node, text: &TextStyle, block: &BlockStyle, room: Au) -> Passage {
        let styles = self.registry.styles();
        let block = styles.block(node, *block);
        let start = styles.node_text(node, text);
        let mut found: Vec<Stretch> = Vec::new();
        let mut whole = String::new();
        if let Body::Inline(runs) = node.body() {
            for run in runs.iter().filter(|run| run.is_live() && !run.text().is_empty()) {
                let look = styles.text(run.props(), &start);
                let link = self.registry.said().links.iter().find_map(|link| link(run.props()));
                whole.push_str(run.text());
                match found.last_mut() {
                    Some(last) if last.look == look && last.link == link => {
                        last.text = Arc::from(format!("{}{}", last.text, run.text()));
                    }
                    _ => found.push(Stretch { text: Arc::from(run.text()), look, link }),
                }
            }
        }
        let rtl = match block.base {
            Base::Rtl => true,
            Base::Ltr => false,
            Base::Auto => starts_at_right(&whole),
        };
        let label = self.labels.get(&node.id()).cloned();
        let title = self.registry.said().titles.iter().find_map(|title| title(node));
        Passage { block, rtl, room, look: start, label, title, text: found }
    }

    fn children(&self, node: &Node, room: Au) -> Vec<Piece> {
        let mut found = Vec::new();
        if let Body::Blocks(children) = node.body() {
            for child in children {
                self.node(child.node(), room, &mut found);
            }
        }
        found
    }

    fn node(&self, node: &Arc<Node>, room: Au, found: &mut Vec<Piece>) {
        let layouts = self.registry.layouts();
        if !node.is_live() || layouts.hides(node) {
            return;
        }
        if let Some((text, block)) = self.registry.said().texts.get(&node.kind()) {
            found.push(Piece::Text(self.passage(node, text, block, room)));
            return;
        }
        if let Some(grid) = self.registry.said().grids.get(&node.kind()) {
            let mut inside = |cell: &Arc<Node>, room: Au| self.children(cell, room);
            if let Some(grid) = grid(node, room, &mut inside) {
                found.push(Piece::Grid(Grid { rtl: self.rtl, ..grid }));
            }
            return;
        }
        let room = match layouts.get(node.kind()) {
            Some(Model::Flow(flow)) => room.minus(flow.start).minus(flow.end),
            _ => room,
        };
        found.extend(self.children(node, room));
    }
}

/// Where on the pages the things stand that a file of pages keeps besides what it draws.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Landmarks {
    /// Each box of text that leads somewhere: its page, the box, the address.
    pub links: Vec<(usize, ed_display::Rect, Arc<str>)>,
    /// Each title in reading order: its level, its words, its page and how far down it stands.
    pub titles: Vec<(u8, String, usize, Au)>,
}

impl Registry {
    /// The links and the titles of a document where they stand on its pages, as the plugins say
    /// which text leads somewhere and which blocks are titles. What stands on a page not made yet
    /// is left out.
    pub fn landmarks(&self, doc: &Document, pages: &ed_layout::Paginator) -> Landmarks {
        let geometry = pages.geometry();
        let mut found = Landmarks::default();
        for id in crate::text_nodes(doc) {
            let Some(node) = doc.node(id) else { continue };
            if let Some(level) = self.said().titles.iter().find_map(|title| title(&node)) {
                let text = doc.text(id).unwrap_or_default();
                if let Some((page, frame)) = pages.frame(id).filter(|_| !text.trim().is_empty()) {
                    found.titles.push((level, text, page, frame.y));
                }
            }
            let Body::Inline(runs) = node.body() else { continue };
            // Runs side by side that lead to one address are one stretch.
            let mut stretches: Vec<(u64, u64, Arc<str>)> = Vec::new();
            let mut at = 0_u64;
            for run in runs.iter().filter(|run| run.is_live()) {
                let end = at.saturating_add(u64::try_from(run.text().encode_utf16().count()).unwrap_or(0));
                if let Some(address) = self.said().links.iter().find_map(|link| link(run.props())) {
                    match stretches.last_mut() {
                        Some((_, last, known)) if *last == at && *known == address => *last = end,
                        _ => stretches.push((at, end, address)),
                    }
                }
                at = end;
            }
            for (from, to, address) in stretches {
                for number in pages.pages_of(id) {
                    let Some(page) = pages.pages().get(number) else { continue };
                    for rect in ed_layout::cover(page, &geometry, id, from, to) {
                        found.links.push((number, rect, Arc::clone(&address)));
                    }
                }
            }
        }
        found
    }

    /// What the plugins want laid behind the document's text: each stretch and its colour.
    pub fn laid_over(&self, doc: &Document) -> Vec<(ed_model::Anchor, ed_model::Anchor, ed_display::Color)> {
        self.said().overs.iter().flat_map(|over| over(doc)).collect()
    }

    /// The document as prose, on the sheet it asks for; what it does not say about its sheet is as on
    /// `otherwise`.
    pub fn prose(&self, doc: &Document, otherwise: Geometry) -> Prose {
        let sheet = self.layouts().geometry(doc, otherwise);
        let walk = Walk { registry: self, labels: self.layouts().labels(doc), rtl: sheet.rtl };
        let room = sheet.body().inline;
        let mut body = Vec::new();
        walk.node(doc.root(), room, &mut body);
        let (mut head, mut foot): (Option<End>, Option<End>) = (None, None);
        for ended in self.said().ends.iter().flat_map(|ends| ends(doc, &sheet)) {
            let pieces = match ended.what {
                Stands::Blocks(node) => walk.children(&node, room),
                Stands::Line(passage) => vec![Piece::Text(passage)],
            };
            let end = if ended.head { &mut head } else { &mut foot };
            match end {
                Some(end) => end.pieces.extend(pieces),
                None => *end = Some(End { edge: ended.edge, pieces }),
            }
        }
        Prose { sheet, body, head, foot }
    }
}
