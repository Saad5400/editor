"""Bugs planted in saying where a picture that floats stands."""
CMD = 'cargo test -q -p ed-product-clm --test pages -- a_picture'
I = 'plugins/image/src/lib.rs'
MUTANTS = [
 ('the first picture is always the one meant', I, "let (node, at) = found.get(index).and_then(|picture| picture.at).ok_or_else(bad)?;", "let (node, at) = found.first().and_then(|picture| picture.at).ok_or_else(bad)?;"),
 ('a place may be one length', I, "    if x.is_some() != y.is_some() {\n        return Err(bad(\"y\"));\n    }\n", ''),
 ('a place as far as one likes', I, "Some(AttrValue::Int(units)) if (-FAR..=FAR).contains(units) => Ok(Some(AttrValue::Int(*units))),\n        Some(_) => Err(bad(name)),\n    };\n    let (x, y)", "Some(AttrValue::Int(units)) => Ok(Some(AttrValue::Int(*units))),\n        Some(_) => Err(bad(name)),\n    };\n    let (x, y)"),
 ('only how far across is set', I, "vec![(key(X), x), (key(Y), y)])?;", "vec![(key(X), x)])?;"),
 ('how far down is told as how far across', I, 'said = said.with("across", AttrValue::Int(*across)).with("down", AttrValue::Int(*down));', 'said = said.with("across", AttrValue::Int(*down)).with("down", AttrValue::Int(*across));'),
 ('how far it stands is not told', I, '                    said = said.with("across", AttrValue::Int(*across)).with("down", AttrValue::Int(*down));\n', ''),
 ('a number below nought is the first picture', I, "usize::try_from(*index).map_err(|_| bad())?", "usize::try_from(*index).unwrap_or(0)"),
 ('a picture named by its number is not made another size', I, "let found = if args.get(\"index\").is_some() { Some(numbered(tx, args)?) } else { picked(tx) };", "let found = picked(tx);"),
 ('a number there is no picture of is the last picture', I, "let (node, at) = found.get(index).and_then(|picture| picture.at).ok_or_else(bad)?;", "let (node, at) = found.get(index).or(found.last()).and_then(|picture| picture.at).ok_or_else(bad)?;"),
]
