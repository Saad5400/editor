"""Bugs planted in cells merged the old editor's own way and columns that say their share."""
CMD = 'cargo test -q -p ed-clm-import --test import -- cells_merged cells_that_lay tables_and_pictures'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('the cells lain over are cells', I, "        for old in row.iter().filter(|old| !under(old)) {", "        for old in row.iter() {"),
 ('a cell under one that is not there is no cell', I, "named(old, \"rmMergedTo\").is_some_and(|origin| over.contains(&origin))", "named(old, \"rmMergedTo\").is_some()"),
 ('a cell reaches though it does not say it is one that does', I, "                let own = if reaches(old) { read(other) } else { None };", "                let own = read(other);"),
 ('how far it reaches its own way is not read', I, "                let own = if reaches(old) { read(other) } else { None };", "                let own = None::<u64>;"),
 ('down is read as across', I, 'let other = if name == "colspan" { "rmColspan" } else { "rmRowspan" };', 'let other = "rmColspan";'),
 ('shares are not read', I, "        let shares = column_shares(node, cols, self.text_area());", "        let shares: Vec<i64> = Vec::new();"),
 ('shares that are not one a column are taken', I, "    if shares.len() != cols || shares.iter().any(|share| *share <= 0.0) || all <= 0.0 {", "    if shares.iter().any(|share| *share <= 0.0) || all <= 0.0 {"),
 ('a share is hundredths of the room whatever they add up to', I, "(room as f64 * share / all).round() as i64", "(room as f64 * share / 90.0).round() as i64"),
 ('a share wins over what the cell says', I, ".copied().flatten().or(part);", ".copied().flatten(); let width = part.or(width);"),
]
