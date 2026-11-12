"""Bugs planted in what a field of dates may be filled with."""
CMD = 'cargo test -q -p ed-product-clm --test pages a_field_of'
F = 'plugins/field/src/lib.rs'
MUTANTS = [
 ('a field of dates takes anything', F, "        && dated(after(KIND).as_deref(), after(VALUE).as_deref())\n", ''),
 ('every field is held to a date', F, '    let (Some("date"), Some(value)) = (kind, value) else {', '    let (Some(_), Some(value)) = (kind, value) else {'),
 ('a year of any length', F, 'let year = year.filter(|year| year.len() == 4).and_then(|year| digits(year, 4));', 'let year = year.and_then(|year| digits(year, 4));'),
 ('a month of any number', F, 'month.is_some_and(|month| (1..=12).contains(&month))', 'month.is_some()'),
 ('a month nought', F, 'month.is_some_and(|month| (1..=12).contains(&month))', 'month.is_some_and(|month| (0..=12).contains(&month))'),
 ('a thirteenth month', F, 'month.is_some_and(|month| (1..=12).contains(&month))', 'month.is_some_and(|month| (1..=13).contains(&month))'),
 ('a day of any number', F, 'day.is_some_and(|day| (1..=31).contains(&day))', 'day.is_some()'),
 ('a day nought', F, 'day.is_some_and(|day| (1..=31).contains(&day))', 'day.is_some_and(|day| (0..=31).contains(&day))'),
 ('a day up to thirty only', F, 'day.is_some_and(|day| (1..=31).contains(&day))', 'day.is_some_and(|day| (1..=30).contains(&day))'),
 ('more parts than three', F, '    parts.next().is_none()\n        && year.is_some()', '    year.is_some()'),
 ('signs among the digits', F, 'part.bytes().all(|byte| byte.is_ascii_digit())', 'true'),
 ('parts of any length', F, '!part.is_empty() && part.len() <= most && part', '!part.is_empty() && part'),
 ('a year is not asked for', F, '        && year.is_some()\n', ''),
]
