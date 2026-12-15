//! Rough timing of shaping and breaking one paragraph. Informational; not a gate.
#![allow(
    clippy::disallowed_types,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    reason = "a measurement tool reads the clock and prints"
)]

use std::sync::Arc;
use std::time::Instant;

use ed_base::Au;
use ed_text::{Base, Break, Font, Line, Span, Style, next_line, shape};

fn font(file: &str) -> Arc<Font> {
    let path = format!("{}/../../fixtures/fonts/{file}", env!("CARGO_MANIFEST_DIR"));
    Font::new(std::fs::read(path).unwrap()).unwrap()
}

fn main() {
    let style = Arc::new(Style {
        fonts: vec![font("CrimsonText-Regular.ttf"), font("Amiri-Regular.ttf")],
        size: Au::points(12),
        object: None,
        under: Au::ZERO,
        kern: true,
    });
    let arabic = "يلتزم الطرف الثاني بسداد كامل المبلغ المتفق عليه خلال ثلاثين يوماً من تاريخ توقيع هذا العقد. "
        .repeat(3);
    let mixed = "العقد شريعة المتعاقدين and the parties agree to the following terms. ".repeat(3);
    let latin = "The parties agree to the following terms and conditions of this agreement. ".repeat(3);
    for (name, text) in [("Arabic", &arabic), ("mixed", &mixed), ("Latin", &latin)] {
        let spans = [Span { end: text.len(), style: Arc::clone(&style) }];
        let rounds = 2000u32;
        let started = Instant::now();
        let mut shaped = shape(text, &spans, Base::Auto);
        for _ in 1..rounds {
            shaped = shape(text, &spans, Base::Auto);
        }
        let shaping = started.elapsed().as_nanos() as f64 / f64::from(rounds) / 1000.0;
        let started = Instant::now();
        let mut count = 0usize;
        for _ in 0..rounds {
            let mut start = 0;
            loop {
                let end = next_line(&shaped, start, Au::points(451));
                let line = Line::new(&shaped, start, end.end);
                count += line.glyphs(&shaped).len();
                if end.kind == Break::End {
                    break;
                }
                start = end.end;
            }
        }
        let breaking = started.elapsed().as_nanos() as f64 / f64::from(rounds) / 1000.0;
        println!(
            "{name}: {} characters, {} glyphs; shaping {shaping:.0} µs, lines with every glyph placed {breaking:.0} µs",
            text.chars().count(),
            count / rounds as usize
        );
    }
}
