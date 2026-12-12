//! The text of a block written out: its words with their looks, its line breaks, its fields and
//! its pictures.

use ed_api::model::{AttrValue, Body, Node, Props};
use ed_product_clm::{field, image, marks};
use serde_json::{Map, Value, json};

use crate::{Floating, PDF_PAGE, Place, Walk, colour, exact, number, pixels, prop_named, word};

/// All the words of what a block holds, for telling which way it reads.
pub(crate) fn gather(content: &[Value], into: &mut String) {
    for part in content {
        if let Some(text) = part.get("text").and_then(Value::as_str) {
            into.push_str(text);
        }
    }
}

/// A size of text as a stylesheet says one: in pixels where that is a whole number of them, as
/// the old editor wrote sizes, else in points.
fn size(units: i64) -> String {
    if units.rem_euclid(48) == 0 {
        format!("{}px", units.div_euclid(48))
    } else if units.rem_euclid(64) == 0 {
        format!("{}pt", units.div_euclid(64))
    } else {
        format!("{}px", exact(units) / 48.0)
    }
}

/// The marks a stretch of text carries for its looks, in one order always.
fn looks(props: &Props) -> Vec<Value> {
    let on = |name: &str| props.get(prop_named(name, true)) == Some(&AttrValue::Bool(true));
    let mut found = Vec::new();
    if let Some(href) = word(props, marks::LINK, true) {
        found.push(json!({ "type": "link", "attrs": { "href": href } }));
    }
    for (name, mark) in [
        (marks::BOLD, "bold"),
        (marks::ITALIC, "italic"),
        (marks::UNDERLINE, "underline"),
        (marks::STRIKE, "strike"),
        (marks::CODE, "code"),
    ] {
        if on(name) {
            found.push(json!({ "type": mark }));
        }
    }
    let styled = (
        number(props, marks::COLOR, true).map(colour),
        number(props, marks::HIGHLIGHT, true).map(colour),
        number(props, marks::SIZE, true).map(size),
        word(props, marks::FONT, true),
    );
    if styled != (None, None, None, None) {
        let (color, behind, size, family) = styled;
        found.push(json!({
            "type": "textStyle",
            "attrs": { "color": color, "backgroundColor": behind, "fontSize": size, "fontFamily": family },
        }));
    }
    found
}

/// The address a picture had in the old document: one the old editor knew by the name of a kept
/// file by that name alone, one that is a single colour as the drawing of a box of that colour.
fn address(src: &str) -> String {
    let named = |name: &str| {
        name.len() == 36
            && name.bytes().enumerate().all(|(at, byte)| {
                if [8, 13, 18, 23].contains(&at) { byte == b'-' } else { byte.is_ascii_hexdigit() }
            })
    };
    if let Some(name) = src.strip_prefix("/media/").filter(|name| named(name)) {
        return name.to_owned();
    }
    let filled = src.strip_prefix(image::FILL).and_then(|colour| colour.get(..6));
    if let Some(colour) = filled {
        let drawing = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg"><rect width="100%" height="100%" fill="#{colour}"/></svg>"##
        );
        return format!("data:image/svg+xml;base64,{}", written(drawing.as_bytes()));
    }
    src.to_owned()
}

/// Bytes written with the 64 letters a picture inside a document is written with.
fn written(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let at = |index: usize| u32::from(three.get(index).copied().unwrap_or(0));
        let held = (at(0) << 16) | (at(1) << 8) | at(2);
        for (place, shift) in [18u32, 12, 6, 0].into_iter().enumerate() {
            let letter = usize::try_from((held >> shift) & 63).ok().and_then(|index| LETTERS.get(index));
            match letter {
                Some(letter) if place <= three.len() => out.push(char::from(*letter)),
                _ => out.push('='),
            }
        }
    }
    out
}

/// A picture as the old editor said one: where it is had from, what it shows, how large it is.
pub(crate) fn picture(props: &Props) -> Map<String, Value> {
    let mut attrs = Map::new();
    let src = word(props, image::IMAGE, false).unwrap_or("");
    attrs.insert("src".to_owned(), json!(address(src)));
    attrs.insert("alt".to_owned(), json!(word(props, image::ALT, false)));
    for (name, side) in [("width", image::WIDTH), ("height", image::HEIGHT)] {
        attrs.insert(name.to_owned(), number(props, side, false).map_or(Value::Null, pixels));
    }
    if props.get(prop_named(image::LOCKED, false)) == Some(&AttrValue::Bool(true)) {
        attrs.insert("locked".to_owned(), json!(true));
    }
    attrs
}

/// What the choices of a field were kept as in its old settings: the words of each.
fn options(settings: &Map<String, Value>) -> Vec<String> {
    let said = settings.get("options").and_then(Value::as_array);
    let mut found: Vec<String> = Vec::new();
    for option in said.map_or(&[][..], Vec::as_slice) {
        let label = ["label", "value", "name", "text"]
            .iter()
            .find_map(|name| option.get(name).and_then(Value::as_str))
            .or_else(|| option.as_str());
        let label: String =
            label.unwrap_or("").chars().filter(|c| !c.is_control() && *c != field::BETWEEN).collect();
        let label = label.trim().to_owned();
        if !label.is_empty() && !found.contains(&label) {
            found.push(label);
        }
    }
    found
}

/// The settings the application kept for a field, as it kept them, with what this editor says
/// otherwise now written over them: whether it must be filled, how a date is written, what may
/// be chosen.
fn settings(props: &Props, kept: Option<&Value>) -> Map<String, Value> {
    let mut settings = kept.and_then(Value::as_object).cloned().unwrap_or_default();
    let kind = word(props, field::KIND, false).unwrap_or("text");
    let must = props.get(prop_named(field::REQUIRED, false)) == Some(&AttrValue::Bool(true));
    if must != (settings.get("required") == Some(&Value::Bool(true))) {
        settings.insert("required".to_owned(), json!(must));
    }
    // The looks of the field's words, as the old editor kept them among its settings.
    let on = |name: &str| props.get(prop_named(name, true)) == Some(&AttrValue::Bool(true));
    let looks = [
        ("color", number(props, marks::COLOR, true).map(colour)),
        ("fontSize", number(props, marks::SIZE, true).map(size)),
        ("fontFamily", word(props, marks::FONT, true).map(str::to_owned)),
        ("fontWeight", on(marks::BOLD).then(|| "bold".to_owned())),
        ("fontStyle", on(marks::ITALIC).then(|| "italic".to_owned())),
        ("textDecoration", on(marks::UNDERLINE).then(|| "underline".to_owned())),
    ];
    for (name, look) in looks {
        match look {
            Some(look) => settings.insert(name.to_owned(), json!(look)),
            None => settings.remove(name),
        };
    }
    if kind == "date" {
        let format = word(props, field::FORMAT, false).unwrap_or("");
        let kept = settings.get("dateFormat").and_then(Value::as_str).unwrap_or("");
        if format != Some(kept).filter(|kept| field::FORMATS.contains(kept)).unwrap_or("") {
            settings.insert("dateFormat".to_owned(), json!(format));
        }
        let hijri = word(props, field::CALENDAR, false) == Some(field::HIJRI);
        if hijri != (settings.get("calendarType").and_then(Value::as_str) == Some(field::HIJRI)) {
            settings.insert("calendarType".to_owned(), json!(if hijri { field::HIJRI } else { "gregorian" }));
        }
    }
    if matches!(kind, "choice" | "single" | "multi") {
        let split = |name: &str| -> Vec<String> {
            let all = word(props, name, false).unwrap_or("");
            all.split(field::BETWEEN).filter(|one| !one.is_empty()).map(str::to_owned).collect()
        };
        let (choices, picked, kept) = (split(field::CHOICES), split(field::VALUE), options(&settings));
        let same = kept.iter().all(|one| choices.contains(one))
            && choices.iter().all(|one| kept.contains(one) || picked.contains(one));
        if !same {
            settings.insert("options".to_owned(), json!(choices));
        }
    }
    settings
}

/// A field as the old editor said one: its name, its kind, what it is filled with and by whom,
/// what the application kept about it, and its box in pixels.
pub(crate) fn variable(props: &Props) -> Map<String, Value> {
    let kind = word(props, field::KIND, false).unwrap_or("text");
    let kept = word(props, field::DATA, false).and_then(|data| serde_json::from_str::<Value>(data).ok());
    let kept = |name: &str| kept.as_ref().and_then(|kept| kept.get(name));
    // What was chosen of several stood with commas between.
    let value = word(props, field::VALUE, false).unwrap_or("");
    let value = if kind == "multi" { value.replace(field::BETWEEN, ",") } else { value.to_owned() };
    let usual = field::usual(Some(kind));
    let mut attrs = Map::new();
    let mut put = |name: &str, value: Value| attrs.insert(name.to_owned(), value);
    put("id", json!(word(props, field::FIELD, false)));
    put("name", json!(word(props, field::NAME, false).unwrap_or("")));
    put("type", json!(kind));
    put("value", json!(value));
    put("participant_id", json!(word(props, field::PARTY, false)));
    put("description", kept("description").cloned().unwrap_or_else(|| json!("")));
    put("reference_id", kept("reference_id").cloned().unwrap_or(Value::Null));
    put("settings", Value::Object(settings(props, kept("settings"))));
    if props.get(prop_named(field::MANUAL, false)) == Some(&AttrValue::Bool(true)) {
        put("manuallyResized", json!(true));
    }
    put("width", pixels(number(props, field::WIDTH, false).unwrap_or(usual.0)));
    put("height", pixels(number(props, field::HEIGHT, false).unwrap_or(usual.1)));
    put("display", json!("inline"));
    attrs
}

/// Whether what a character says places it away from its line: it floats.
fn floats(props: &Props, across: &str, down: &str) -> bool {
    number(props, across, false).is_some() || number(props, down, false).is_some()
}

impl Walk<'_> {
    /// What a block of text holds, written out. What floats from it is kept aside, and the
    /// picture of a page of a PDF makes its block that page.
    pub(crate) fn inline(&mut self, node: &Node, place: Place) -> Vec<Value> {
        let Body::Inline(runs) = node.body() else {
            return Vec::new();
        };
        let mut found: Vec<Value> = Vec::new();
        for run in runs.iter().filter(|run| run.is_live()) {
            let props = run.props();
            let aside = Floating { block: node.id(), props: props.clone() };
            if word(props, field::FIELD, false).is_some() {
                for _ in run.text().chars() {
                    if floats(props, field::X, field::Y) && place != Place::Story {
                        self.fields.push(Floating { block: aside.block, props: aside.props.clone() });
                    } else {
                        found.push(json!({ "type": "variable", "attrs": variable(props) }));
                    }
                }
            } else if let Some(src) = word(props, image::IMAGE, false) {
                let page = src.strip_prefix(PDF_PAGE).and_then(|number| number.parse::<u64>().ok());
                let side = |name: &str| number(props, name, false).unwrap_or(0);
                if let Some(page) = page {
                    let lies = (side(image::X), side(image::Y), side(image::WIDTH), side(image::HEIGHT));
                    self.pages.insert(node.id(), (page, lies));
                } else if !floats(props, image::X, image::Y) {
                    let one = json!({ "type": "image", "attrs": picture(props) });
                    found.extend(run.text().chars().map(|_| one.clone()));
                } else if place != Place::Story {
                    self.pictures.push(aside);
                }
            } else {
                let text = run.text();
                let text = match place {
                    Place::Story => text.replace("{pages}", "{{NUMPAGES}}").replace("{page}", "{{PAGE}}"),
                    _ => text.to_owned(),
                };
                words(&mut found, &text, &looks(props));
            }
        }
        found
    }
}

/// A stretch of text added to what a block holds: its line breaks as breaks, its words joined to
/// the words before them where both look the same. A sign that stands for something this writes
/// nothing for is left out.
fn words(found: &mut Vec<Value>, text: &str, looks: &[Value]) {
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            found.push(json!({ "type": "hardBreak" }));
        }
        let line: String = line.chars().filter(|c| *c != field::OBJECT).collect();
        if line.is_empty() {
            continue;
        }
        let same = |last: &&mut Value| {
            let marks = last.get("marks").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            last.get("type").and_then(Value::as_str) == Some("text") && marks == looks
        };
        if let Some(Value::Object(last)) = found.last_mut().filter(same) {
            let before = last.get("text").and_then(Value::as_str).unwrap_or("");
            let joined = format!("{before}{line}");
            last.insert("text".to_owned(), json!(joined));
            continue;
        }
        let mut made = Map::new();
        made.insert("type".to_owned(), json!("text"));
        if !looks.is_empty() {
            made.insert("marks".to_owned(), Value::Array(looks.to_vec()));
        }
        made.insert("text".to_owned(), json!(line));
        found.push(Value::Object(made));
    }
}
