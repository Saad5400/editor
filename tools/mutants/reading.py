"""Bugs planted in the layout for reading on a small screen and in moving a block to where
another stands."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
P = 'crates/layout/src/pages.rs'
B = 'crates/inline/src/block.rs'
G = 'plugins/paragraph/src/lib.rs'
MUTANTS = [
 ('read on a small screen, the document keeps its own sheet', P, """            Some(doc) if self.reading() => {\n                Geometry { rtl: self.layouts.geometry(doc, self.base).rtl, ..self.base }\n            }\n""", ''),
 ('read on a small screen, the document loses the side it starts at', P, 'Geometry { rtl: self.layouts.geometry(doc, self.base).rtl, ..self.base }', 'self.base'),
 ('the head of pages stands in the reading layout', P, '        if self.reading() {\n            return Vec::new();\n        }\n', ''),
 ('the lines at the ends of pages are drawn in the reading layout', P, 'if let Some(doc) = self.doc.as_ref().filter(|_| !self.reading()) {', 'if let Some(doc) = self.doc.as_ref() {'),
 ('asked for reading, nothing changes', P, '            if reading { resources.with(Arc::new(crate::Reading)) } else { resources.without::<crate::Reading>() };', '            resources.without::<crate::Reading>();'),
 ('asked for print again, the reading layout stays', P, '            if reading { resources.with(Arc::new(crate::Reading)) } else { resources.without::<crate::Reading>() };', '            resources.with(Arc::new(crate::Reading));'),
 ('what floats still floats in the reading layout', B, 'let float = object.float.filter(|_| !self.reading);', 'let float = object.float;'),
 ('nothing floats on the printed page', B, 'let float = object.float.filter(|_| !self.reading);', 'let float = object.float.filter(|_| false);'),
 ('a block moved before another goes after it', G, '    let mut last = if after {\n        Some(target)\n    } else {', '    let mut last = if true {\n        Some(target)\n    } else {'),
 ('blocks moved together change their order', G, '        tx.push(ed_api::model::Op::Move { node: block, pos })?;\n        last = Some(block);', '        tx.push(ed_api::model::Op::Move { node: block, pos })?;'),
 ('a block dropped where it stands is moved', G, '    if stays {\n        return Ok(Applied::NotApplicable);\n    }\n', ''),
 ('a block is carried into a table', G, '    while let Some(node) = target.filter(|node| doc.parent_of(*node) != Some(at.holder)) {\n        target = doc.parent_of(node);\n    }\n', ''),
 ('a place there is none of moves nothing, quietly', G, '        return Err(bad("to"));\n    };\n    // The neighbour', '        return Ok(Applied::NotApplicable);\n    };\n    // The neighbour'),
 ('with no block named a new one goes first', G, '            let last = shown.filter(|node| node.is_live() && !ed_api::is_hidden(node)).last();', '            let last = shown.filter(|node| node.is_live() && !ed_api::is_hidden(node)).next();'),
 ('a new block may land in what is not shown', G, '            let last = shown.filter(|node| node.is_live() && !ed_api::is_hidden(node)).last();', '            let last = shown.filter(|node| node.is_live()).last();'),
]
