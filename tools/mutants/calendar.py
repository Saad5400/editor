"""Bugs planted in a date of the Hijri calendar and a choice of the filler's own words."""
CMD = 'cargo test -q -p ed-product-clm -p ed-clm-import --test pages --test import -- a_date_of_the_hijri a_field_of_dates a_field_of_choices a_field_that_is_chosen'
F = 'plugins/field/src/lib.rs'
I = 'products/clm/import/src/lib.rs'
MUTANTS = [
 ('a Hijri month has thirty-one days', F, "(1..=if hijri { 30 } else { 31 }).contains(&day)", "(1..=31).contains(&day)"),
 ('every month has thirty days', F, "(1..=if hijri { 30 } else { 31 }).contains(&day)", "(1..=30).contains(&day)"),
 ('the calendar is not looked at', F, "    let hijri = after(CALENDAR).as_deref() == Some(HIJRI);", "    let hijri = false;"),
 ('any calendar is taken', F, '        ("calendar", CALENDAR, &[HIJRI][..]),', '        ("calendar", CALENDAR, &[HIJRI, "lunar"][..]),'),
 ('a field never takes other words', F, "    if !CHOSEN.contains(&kind) || other {", "    if !CHOSEN.contains(&kind) {"),
 ('every field takes other words', F, "    if !CHOSEN.contains(&kind) || other {", "    if true {"),
 ('what the field says now is not looked at', F, "        || now.get(key(OTHER)) == Some(&AttrValue::Bool(true)),", "        || false,"),
 ('whoever asks is not told of other words', F, '                field = field.with("other", AttrValue::Bool(true));\n', ""),
 ('what comes over forgets its calendar', I, "                text(field::CALENDAR, calendar, 10),\n", ""),
 ('what comes over forgets it takes other words', I, "                (key(field::OTHER), other.then_some(AttrValue::Bool(true))),\n", ""),
 ('words written by hand are a choice where the field takes them', I, "        if !other {\n            add(&mut choices, &part);\n        }", "        add(&mut choices, &part);"),
]
