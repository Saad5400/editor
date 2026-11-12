"""Bugs planted in the layout for reading on a small screen and in moving a block to where
another stands."""
CMD = 'cargo test -q -p ed-product-clm --test pages'
P = 'crates/layout/src/pages.rs'
B = 'crates/inline/src/block.rs'
G = 'plugins/paragraph/src/lib.rs'
MUTANTS = [
 ('read on a small screen, the document keeps its own sheet', 'crates/layout/src/pages.rs', '            Some(doc) if self.reading() => {\n                Geometry { rtl: self.layouts.geometry(doc, self.base).rtl, ..self.base }\n            }\n', ''),
 ('read on a small screen, the document loses the side it starts at', 'crates/layout/src/pages.rs', 'Geometry { rtl: self.layouts.geometry(doc, self.base).rtl, ..self.base }', 'self.base'),
 ('the head of pages stands in the reading layout', 'crates/layout/src/pages.rs', '        if self.reading() {\n            return Vec::new();\n        }\n', ''),
 ('the lines at the ends of pages are drawn in the reading layout', 'crates/layout/src/pages.rs', 'if let Some(doc) = self.doc.as_ref().filter(|_| !self.reading()) {', 'if let Some(doc) = self.doc.as_ref() {'),
 ('asked for reading, nothing changes', 'crates/layout/src/pages.rs', '        self.resources = if reading {\n            resources.with(Arc::new(crate::Reading))\n        } else {', '        self.resources = if false {\n            resources.with(Arc::new(crate::Reading))\n        } else {'),
 ('asked for print again, the reading layout stays', 'crates/layout/src/pages.rs', '        self.resources = if reading {\n            resources.with(Arc::new(crate::Reading))\n        } else {', '        self.resources = if true {\n            resources.with(Arc::new(crate::Reading))\n        } else {'),
 ('what floats still floats in the reading layout', 'crates/inline/src/block.rs', 'let float = object.float.filter(|_| !self.reading);', 'let float = object.float;'),
 ('nothing floats on the printed page', 'crates/inline/src/block.rs', 'let float = object.float.filter(|_| !self.reading);', 'let float = object.float.filter(|_| false);'),
 ('a block moved before another goes after it', 'plugins/paragraph/src/lib.rs', '        if after { Some(target) } else { aim.checked_sub(1).and_then(|before| shown.get(before)).copied() };', '        if true { Some(target) } else { aim.checked_sub(1).and_then(|before| shown.get(before)).copied() };'),
 ('blocks moved together change their order', 'plugins/paragraph/src/lib.rs', '        tx.push(ed_api::model::Op::Move { node: block, pos })?;\n        last = Some(block);', '        tx.push(ed_api::model::Op::Move { node: block, pos })?;'),
 ('a block dropped where it stands is moved', 'plugins/paragraph/src/lib.rs', '    if stays {\n        return Ok(Applied::NotApplicable);\n    }\n', ''),
 ('a block is carried into a table', 'plugins/paragraph/src/lib.rs', '    while let Some(node) = target.filter(|node| doc.parent_of(*node) != Some(at.holder)) {\n        target = doc.parent_of(node);\n    }\n', ''),
 ('a place there is none of moves nothing, quietly', 'plugins/paragraph/src/lib.rs', '        return Err(bad("to"));\n    };\n    // The neighbour', '        return Ok(Applied::NotApplicable);\n    };\n    // The neighbour'),
 ('with no block named a new one goes first', 'plugins/paragraph/src/lib.rs', '            let last = shown.filter(|node| node.is_live()).last();', '            let last = shown.filter(|node| node.is_live() && !ed_api::is_hidden(node)).next();'),
]
