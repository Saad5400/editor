//! PDF viewers can interpolate RGB and the soft mask separately. With a single ink
//! colour, extending it under fully transparent pixels makes this equivalent to
//! interpolating premultiplied RGBA. The mask still defines the exact stroke.
use png::{BitDepth, ColorType, Decoder, Encoder};
use std::io::Cursor;

fn encode(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, width, height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

/// Leave large, animated, profiled and multicolour files on the original path.
pub(super) fn extend(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let info = reader.info();
    if info.color_type != ColorType::Rgba
        || info.bit_depth != BitDepth::Eight
        || info.animation_control.is_some()
        || info.icc_profile.is_some()
    {
        return None;
    }
    let size = reader.output_buffer_size()?;
    if size > 4 * 1024 * 1024 {
        return None;
    }
    let mut rgba = vec![0; size];
    let frame = reader.next_frame(&mut rgba).ok()?;
    let mut pen = None;
    let mut clear = false;
    let (pixels, _) = rgba.as_chunks_mut::<4>();
    for &[r, g, b, a] in pixels.iter() {
        if a == 0 {
            clear = true;
        } else if *pen.get_or_insert([r, g, b]) != [r, g, b] {
            return None;
        }
    }
    let ink = pen?;
    if !clear {
        return None;
    }
    for pixel in pixels {
        if let [r, g, b, 0] = pixel {
            [*r, *g, *b] = ink;
        }
    }
    encode(frame.width, frame.height, &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transparent_rgb_matches_the_pen_and_coverage_is_unchanged() {
        let png = encode(3, 1, &[0, 0, 0, 0, 22, 77, 119, 127, 22, 77, 119, 255]).unwrap();
        let mut reader = Decoder::new(Cursor::new(extend(&png).unwrap())).read_info().unwrap();
        let mut pixels = [0; 12];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, [22, 77, 119, 0, 22, 77, 119, 127, 22, 77, 119, 255]);
    }
    #[test]
    fn other_pictures_keep_their_original_encoding() {
        for rgba in [[0, 0, 0, 0, 1, 2, 3, 255, 3, 2, 1, 255], [3; 12], [0; 12]] {
            assert!(extend(&encode(3, 1, &rgba).unwrap()).is_none());
        }
        assert!(extend(b"bad").is_none());
    }
}
