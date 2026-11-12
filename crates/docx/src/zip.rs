//! A zip file: the box a Word file is. Each file in it squeezed, none larger than four gigabytes.

use std::io::Write;

use flate2::Compression;
use flate2::write::DeflateEncoder;

fn short(n: usize) -> [u8; 2] {
    u16::try_from(n).unwrap_or(u16::MAX).to_le_bytes()
}

fn long(n: usize) -> [u8; 4] {
    u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes()
}

/// The bytes squeezed, or `None` where that gains nothing.
fn squeezed(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).ok()?;
    encoder.finish().ok().filter(|made| made.len() < bytes.len())
}

/// The files, each under its name, as one zip file. The same files give the same bytes: no time of
/// day is written into it.
pub(crate) fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    // The first day a zip file can name.
    const DAY: [u8; 4] = [0, 0, 0x21, 0];
    let mut out: Vec<u8> = Vec::new();
    let mut index: Vec<u8> = Vec::new();
    for (name, bytes) in files {
        let mut check = flate2::Crc::new();
        check.update(bytes);
        let packed = squeezed(bytes);
        let (method, stored): (u16, &[u8]) = match &packed {
            Some(packed) => (8, packed),
            None => (0, bytes),
        };
        let at = out.len();
        let mut about: Vec<u8> = Vec::new();
        about.extend(20_u16.to_le_bytes());
        // The name is UTF-8.
        about.extend(0x0800_u16.to_le_bytes());
        about.extend(method.to_le_bytes());
        about.extend(DAY);
        about.extend(check.sum().to_le_bytes());
        about.extend(long(stored.len()));
        about.extend(long(bytes.len()));
        about.extend(short(name.len()));
        about.extend(0_u16.to_le_bytes());
        out.extend(0x0403_4b50_u32.to_le_bytes());
        out.extend(&about);
        out.extend(name.as_bytes());
        out.extend(stored);
        index.extend(0x0201_4b50_u32.to_le_bytes());
        index.extend(20_u16.to_le_bytes());
        index.extend(&about);
        // No comment, the first disk, no attributes.
        index.extend([0_u8; 10]);
        index.extend(long(at));
        index.extend(name.as_bytes());
    }
    let at = out.len();
    out.extend(&index);
    out.extend(0x0605_4b50_u32.to_le_bytes());
    out.extend([0_u8; 4]);
    out.extend(short(files.len()));
    out.extend(short(files.len()));
    out.extend(long(index.len()));
    out.extend(long(at));
    out.extend(0_u16.to_le_bytes());
    out
}
