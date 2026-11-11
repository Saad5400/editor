//! The layout of a node that holds text.

use std::sync::Arc;

use ed_base::{Au, Size};
use ed_layout::{Appeal, BlockLayout, Cx, Fragment, Outcome, Prepared, Rest, Rules, Space, Token};
use ed_model::{Body, Node};
use ed_text::{Base, Span, Style};

use crate::fonts::Fonts;
use crate::para::{Paint, Para, Ready, TextPiece};
use crate::style::{BlockStyle, Styles, TextStyle};

/// Lays a text node out in lines. `text` and `block` are what the node starts from; what the plugins said
/// in `styles` changes them per node and per stretch of text.
#[derive(Clone, Debug)]
pub struct TextBlock {
    pub styles: Arc<Styles>,
    pub text: TextStyle,
    pub block: BlockStyle,
}

/// A text size the text engine can work with, whatever was asked for.
fn sane(size: Au) -> Au {
    size.max(Au::points(1)).min(Au::points(4000))
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

fn wide(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// Turns looks into what the text engine and the painter need, making each distinct one once.
struct Looks<'a> {
    /// No picture is set wider than this: the room a line has.
    widest: Au,
    fonts: Option<&'a Fonts>,
    made: Vec<(TextStyle, Arc<Style>)>,
    spans: Vec<Span>,
    paints: Vec<Paint>,
}

impl Looks<'_> {
    fn style(&mut self, look: &TextStyle) -> Arc<Style> {
        if let Some((_, style)) = self.made.iter().find(|(made, _)| made == look) {
            return Arc::clone(style);
        }
        let fonts = self.fonts.map(|fonts| fonts.chain(&look.families, look.bold, look.italic));
        let object = self.object(look).map(|(_, width, height)| (width, height));
        let style = Arc::new(Style { fonts: fonts.unwrap_or_default(), size: sane(look.size), object });
        self.made.push((look.clone(), Arc::clone(&style)));
        style
    }

    /// The picture a look stands for, as large as it is set: no wider than a line, keeping its shape,
    /// and never of no size.
    fn object(&self, look: &TextStyle) -> Option<(Arc<str>, Au, Au)> {
        let object = look.object.as_ref()?;
        let least = Au::points(1);
        let (asked, height) = (object.width.max(least), object.height.max(least));
        let width = asked.min(self.widest.max(least));
        let scaled = i64::from(height.0).saturating_mul(i64::from(width.0)).div_euclid(i64::from(asked.0));
        let height = Au(i32::try_from(scaled).unwrap_or(i32::MAX)).max(least);
        Some((Arc::clone(&object.src), width, height))
    }

    /// The text up to byte `end` has this look.
    fn push(&mut self, look: &TextStyle, end: usize) {
        let style = self.style(look);
        match self.spans.last_mut() {
            Some(last) if Arc::ptr_eq(&last.style, &style) => last.end = end,
            _ => self.spans.push(Span { end, style }),
        }
        let size = sane(look.size);
        let paint = Paint {
            end,
            color: look.color,
            underline: look.underline,
            strike: look.strike,
            highlight: look.highlight,
            size,
            object: self.object(look),
        };
        match self.paints.last_mut() {
            Some(last) if last.same_look(&paint) => last.end = end,
            _ => self.paints.push(paint),
        }
    }
}

impl TextBlock {
    fn para(&self, node: &Node, inline: Au, cx: &Cx<'_>) -> Para {
        let block = self.styles.block(node, self.block);
        let start = self.styles.node_text(node, &self.text);
        let mut looks = Looks {
            widest: inline
                .minus(block.indent_start)
                .minus(block.indent_end)
                .minus(block.first_line.max(block.hanging)),
            fonts: cx.resources.get::<Fonts>(),
            made: Vec::new(),
            spans: Vec::new(),
            paints: Vec::new(),
        };
        let mut text = String::new();
        if let Body::Inline(runs) = node.body() {
            let mut last: Option<(&ed_model::Props, TextStyle)> = None;
            for run in runs.iter().filter(|run| run.is_live()) {
                let look = match last.take() {
                    Some((props, look)) if props == run.props() => look,
                    _ => self.styles.text(run.props(), &start),
                };
                text.push_str(run.text());
                looks.push(&look, text.len());
                last = Some((run.props(), look));
            }
        }
        if looks.spans.is_empty() {
            looks.push(&start, 0);
        }
        Para::build(&text, &looks.spans, looks.paints, &block, inline, sane(start.size))
    }
}

/// One line of text in one look, not broken whatever its length: what stands outside the document's own
/// text, such as the line at the head of a page.
pub fn one_line(text: &str, look: &TextStyle, base: Base, fonts: Option<&Fonts>) -> Para {
    let mut looks =
        Looks { widest: Au(i32::MAX), fonts, made: Vec::new(), spans: Vec::new(), paints: Vec::new() };
    looks.push(look, text.len());
    let block = BlockStyle { base, ..BlockStyle::default() };
    Para::build(text, &looks.spans, looks.paints, &block, Au(i32::MAX), sane(look.size))
}

impl TextBlock {
    /// A label as one line of text in the look the node's text starts from, read in the node's direction.
    fn label(&self, node: &Node, text: &str, rtl: bool, cx: &Cx<'_>) -> Para {
        let start = self.styles.node_text(node, &self.text);
        let base = if rtl { Base::Rtl } else { Base::Ltr };
        one_line(text, &start, base, cx.resources.get::<Fonts>())
    }
}

impl BlockLayout for TextBlock {
    fn rules(&self, node: &Node) -> Rules {
        self.styles.block(node, self.block).rules
    }

    fn prepare(&self, node: &Arc<Node>, inline: Au, cx: &mut Cx<'_>) -> Arc<dyn Prepared> {
        Arc::new(Ready(Arc::new(self.para(node, inline, cx))))
    }

    fn fragment(
        &self,
        node: &Arc<Node>,
        prepared: &dyn Prepared,
        space: &Space,
        resume: Option<&Token>,
        cx: &mut Cx<'_>,
    ) -> Outcome {
        let Some(Ready(para)) = prepared.as_any().downcast_ref::<Ready>() else {
            return Outcome::BreakBefore;
        };
        let total = para.rows.len();
        let first = resume.map_or(0, |token| usize::try_from(token.cursor).unwrap_or(total)).min(total);
        let left = total.saturating_sub(first);
        let (mut take, mut appeal) = (left, Appeal::Perfect);
        if let Some(page) = space.page {
            let fits = |rows: &usize| para.span(&(first..first.saturating_add(*rows))) <= page.left;
            let fit = (1..=left).take_while(fits).count();
            if fit < left {
                // Leave enough lines on both sides, or break nowhere inside.
                take = fit.min(left.saturating_sub(wide(cx.policy.widows)));
                if take == 0 || (first == 0 && take < wide(cx.policy.orphans)) {
                    if fit == 0 && !page.at_start {
                        return Outcome::BreakBefore;
                    }
                    take = fit.clamp(1, left);
                    appeal = Appeal::ViolatesWidowsOrphans;
                }
            }
        }
        let rows = first..first.saturating_add(take);
        let more = rows.end < total;
        let text = cx.label(node.id()).filter(|_| first == 0).cloned();
        let label = text.map(|text| Arc::new(self.label(node, &text, para.rtl, cx)));
        let fragment = Arc::new(Fragment {
            node: node.id(),
            size: Size { inline: space.inline, block: para.span(&rows) },
            children: Vec::new(),
            continues: first > 0,
            more,
            payload: Some(Arc::new(TextPiece { para: Arc::clone(para), rows: rows.clone(), label })),
        });
        let rest =
            more.then(|| Rest { token: Token::new(node.id(), None, count(rows.end), Vec::new()), appeal });
        Outcome::Placed { fragment, rest }
    }
}
