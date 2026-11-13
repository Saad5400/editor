"""Bugs planted in what the old editor's review cases brought: a suggestion's words told as they stand, new words after those proposed to go, a caret put elsewhere by a command, a note's words across blocks, who took words out, content put after a block, an item's number set as its words."""
CMD = ('cargo test -q -p ed-bind-wasm --test session && cargo test -q -p ed-product-clm --test pages content_is_put_in'
       ' && cargo test -q -p ed-product-clm --test pages an_item_s_number')
S = 'plugins/suggest/src/lib.rs'
E = 'plugins/editing/src/lib.rs'
W = 'bindings/wasm/src/lib.rs'
C = 'plugins/comment/src/lib.rs'
M = 'crates/model/src/op.rs'
P = 'plugins/paste/src/lib.rs'
B = 'crates/inline/src/block.rs'
MUTANTS = [
 ('words told in the order they were written', S, "    pieces.sort_by(|one, other| one.0.cmp(&other.0));\n", ""),
 ('words taken out again are told', S, "        Did::Visibility { op: Some(_), deleted: true, elems } => mine(elems),", "        Did::Visibility { op: Some(_), deleted: true, .. } => false,"),
 ('new words stand before those proposed to go', E, "            to.saturating_sub(gone).max(at)", "            at"),
 ('new words stand past what really went', E, "            to.saturating_sub(gone).max(at)", "            to.max(at)"),
 ('a caret put elsewhere by a command starts nothing new', W, "                        self.elsewhere |= self.view.editor().selection() != stood;\n", ""),
 ('a note across blocks tells its first block only', C, "    Some(lines.join(\"\\n\"))", "    lines.into_iter().next()"),
 ('a note across blocks leaves out the blocks between', C, "        lines.push(part(block.id(), None, None)?);\n", ""),
 ('who wrote the words is told as who took them out', W, "            let said = match now.taken_out_by(piece) {", "            let said = match Some(piece.actor) {"),
 ('words that went with their row name nobody', M, "                    cell.and_then(|(row, col)| first(row.deleted_by()).or_else(|| first(col.deleted_by())))", "                    cell.and_then(|(_, col)| first(col.deleted_by()))"),
 ('content put after a block moves the caret', P, "    tx.select(before);\n    Ok(Applied::Yes)\n}\n\nfn paste", "    Ok(Applied::Yes)\n}\n\nfn paste"),
 ('a table put after a block leaves an empty block', P, "    if matches!(all.first(), Some(Block::Table(..))) && tx.doc().text_len(first) == Some(0) {", "    if false {"),
 ('a name that is taken is given again', P, "            if paragraph::nameable(name) && paragraph::find(tx.doc(), name).is_none() =>", "            if paragraph::nameable(name) =>"),
 ('the number keeps the block\'s own size', B, "                TextStyle { families: first.families, size: first.size, color: first.color, ..start }", "                TextStyle { families: first.families, color: first.color, ..start }"),
 ('the number is bold with its words', B, "                TextStyle { families: first.families, size: first.size, color: first.color, ..start }", "                first"),
 ('the words around a quote are not looked at', C, "        let fits = head.trim_end().ends_with(before) && tail.trim_start().starts_with(after);", "        let fits = true;"),
 ('the first stand of a quote is taken whatever was said', C, "        ((!fits, near.map_or(0, |near| near.abs_diff(from))), from)", "        ((false, 0), from)"),
 ('a quote is found where it was said to be, whatever the words around', C, "        ((!fits, near.map_or(0, |near| near.abs_diff(from))), from)", "        ((false, near.map_or(0, |near| near.abs_diff(from))), from)"),
 ('lines that do not end the block are taken', C, "    let fits = text.ends_with(first) && between && end.is_some_and(|node| words_of(node).starts_with(last));", "    let fits = between && end.is_some_and(|node| words_of(node).starts_with(last));"),
 ('lines with other words between are taken', C, "    let fits = text.ends_with(first) && between && end.is_some_and(|node| words_of(node).starts_with(last));", "    let fits = text.ends_with(first) && end.is_some_and(|node| words_of(node).starts_with(last));"),
 ('an empty stretch said by its places is a note', C, "        return Ok((from < to).then_some((block, from, block, to)));", "        return Ok(Some((block, from, block, to)));"),
]
