"""Bugs planted in text that goes round a floating picture: which side it takes, the room beside it, lines under it, blocks after it."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- the_text_of_a_block_goes_round the_text_of_the_blocks_after text_beside_a_floating'
P = 'crates/inline/src/para.rs'
F = 'crates/layout/src/flow.rs'
L = 'crates/layout/src/layout.rs'
MUTANTS = [
 ('a picture takes the side it is further from', P, "            if middle < self.inline.0.div_euclid(2) {", "            if middle >= self.inline.0.div_euclid(2) {"),
 ('no room is left between the picture and the text', P, "                at_start = at_start.max(hole.to.plus(BESIDE).minus(lead));", "                at_start = at_start.max(hole.to.minus(lead));"),
 ('lines at the other edge run under the picture', P, "                at_end = at_end.max(ends.minus(hole.from.minus(BESIDE)));", ""),
 ('a line too narrow for text is set beside the picture all the same', P, "            return Err(under);", "            return Ok((at_start, at_end));"),
 ('lines under the picture are still narrow', P, "        for hole in holes.iter().filter(|hole| hole.top < top.plus(tall) && hole.bottom > top) {", "        for hole in holes.iter().filter(|hole| hole.top < top.plus(tall)) {"),
 ('the blocks after the picture are not told of it', F, "            self.0.push(Kept { top: kept.top.plus(top), bottom: kept.bottom.plus(top), ..kept });", ""),
 ('the picture is taken to stand at the holder\'s top', F, "            self.0.push(Kept { top: kept.top.plus(top), bottom: kept.bottom.plus(top), ..kept });", "            self.0.push(kept);"),
 ('a block is told the picture stands at its own top', F, "        below.map(|kept| Kept { top: kept.top.minus(top), bottom: kept.bottom.minus(top), ..*kept }).collect()", "        below.copied().collect()"),
 ('what is kept of a block forgets the room it kept out of', L, "        let hash = self.intruding.iter().fold(node.content_hash(), |hash, kept| {", "        let hash = self.intruding.iter().take(0).fold(node.content_hash(), |hash, kept| {"),
 ('a block from the right counts the room from the wrong edge', P, "            let (from, to) = if setting.rtl {", "            let (from, to) = if false {"),
 ('a block that carries on forgets the room it kept out of', L, "            self.intruding = kept;", ""),
]
