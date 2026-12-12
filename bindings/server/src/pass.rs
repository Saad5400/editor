//! Passes: what the application hands a user to show at the door of a document's room. A pass says
//! which document, who the bearer is, in which seat, and until when; the application signs it with a
//! secret it shares with the server, so nobody else can write one.
//!
//! The words signed are five lines: `v1`, the document's name, who, the seat, the last second (of Unix
//! time) the pass is good at. A pass is those words in base64 for URLs without padding, a dot, and
//! their HMAC-SHA256 under the secret in hexadecimal.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// What a pass says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pass {
    pub doc: String,
    /// The bearer, as the application names them.
    pub who: String,
    pub seat: String,
    pub expires: u64,
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
/// No pass is longer than this.
const LONGEST: usize = 2048;

fn words(pass: &Pass) -> String {
    format!("v1\n{}\n{}\n{}\n{}", pass.doc, pass.who, pass.seat, pass.expires)
}

fn signer(secret: &[u8]) -> Option<Hmac<Sha256>> {
    Hmac::<Sha256>::new_from_slice(secret).ok()
}

/// The seal of some bytes under the secret: their HMAC-SHA256 in hexadecimal. What the server puts
/// on a message to the application, so that the application knows who sent it.
pub fn seal(secret: &[u8], bytes: &[u8]) -> Option<String> {
    use core::fmt::Write as _;
    let mut signer = signer(secret)?;
    signer.update(bytes);
    let mut out = String::new();
    for byte in signer.finalize().into_bytes() {
        let _ = write!(out, "{byte:02x}");
    }
    Some(out)
}

/// A pass as the application writes it. `None` if a part of it would not read back: a line break in a
/// name, or nothing where a name must be.
pub fn write(secret: &[u8], pass: &Pass) -> Option<String> {
    signed(secret, pass, &words(pass))
}

/// A room pass bound to the current access generation. An application pass
/// cannot be made from it, even if the bearer knows the generation.
pub fn write_room(secret: &[u8], pass: &Pass, epoch: u64) -> Option<String> {
    signed(secret, pass, &format!("v2:{epoch}\n{}\n{}\n{}\n{}", pass.doc, pass.who, pass.seat, pass.expires))
}

fn signed(secret: &[u8], pass: &Pass, words: &str) -> Option<String> {
    let sound = |part: &str| !part.is_empty() && !part.chars().any(char::is_control);
    if !(sound(&pass.doc) && sound(&pass.who) && sound(&pass.seat)) {
        return None;
    }
    let mut out = String::new();
    let letter = |bits: u32| LETTERS.get(usize::try_from(bits & 63).ok()?).copied().map(char::from);
    // Six bits a letter: the bytes go through `bits`, and `held` counts those not yet written.
    let (mut bits, mut held) = (0_u32, 0_u32);
    for byte in words.bytes() {
        bits = (bits << 8 | u32::from(byte)) & 0xFFFF;
        held = held.saturating_add(8);
        while held >= 6 {
            held = held.saturating_sub(6);
            out.push(letter(bits >> held)?);
        }
    }
    if held > 0 {
        out.push(letter(bits << 6_u32.saturating_sub(held))?);
    }
    let mut signer = signer(secret)?;
    signer.update(words.as_bytes());
    out.push('.');
    for byte in signer.finalize().into_bytes() {
        for half in [byte >> 4, byte & 15] {
            out.push(char::from_digit(u32::from(half), 16)?);
        }
    }
    Some(out)
}

/// Bytes in base64 as most write it: with `+` and `/`, and `=` to fill up.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const USUAL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let letter = |bits: u32| USUAL.get((bits & 63) as usize).copied().map_or('A', char::from);
    let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    for three in bytes.chunks(3) {
        let at = |index: usize| three.get(index).copied().map_or(0, u32::from);
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        out.push(letter(bits >> 18));
        out.push(letter(bits >> 12));
        out.push(if three.len() > 1 { letter(bits >> 6) } else { '=' });
        out.push(if three.len() > 2 { letter(bits) } else { '=' });
    }
    out
}

/// What [`base64`] wrote, or the same in the letters a pass is written in.
pub(crate) fn unbase64_usual(text: &str) -> Option<Vec<u8>> {
    unbase64(&text.trim_end_matches('=').replace('+', "-").replace('/', "_"))
}

pub(crate) fn unbase64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0_u32, 0_u32);
    for letter in text.bytes() {
        let index = LETTERS.iter().position(|known| *known == letter)?;
        bits = (bits << 6 | u32::try_from(index).ok()?) & 0xFFFF;
        held = held.saturating_add(6);
        if held >= 8 {
            held = held.saturating_sub(8);
            out.push(u8::try_from((bits >> held) & 255).ok()?);
        }
    }
    // What is left over is less than a letter and says nothing.
    let spare = bits & !(u32::MAX << held);
    (held < 6 && spare == 0).then_some(out)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| char::from(byte).to_digit(16).and_then(|digit| u8::try_from(digit).ok());
    let pair = |pair: &[u8]| match pair {
        [high, low] => Some(digit(*high)? << 4 | digit(*low)?),
        _ => None,
    };
    text.as_bytes().chunks(2).map(pair).collect()
}

/// What a pass says, if it was signed with the secret and is still good at `now`. `Err` is why not.
pub fn read(secret: &[u8], pass: &[u8], now: u64) -> Result<Pass, &'static str> {
    let (said, epoch) = read_room(secret, pass, now)?;
    if epoch.is_some() {
        return Err("a pass of another version");
    }
    Ok(said)
}

pub(crate) fn read_room(secret: &[u8], pass: &[u8], now: u64) -> Result<(Pass, Option<u64>), &'static str> {
    let unreadable = "a pass that cannot be read";
    let text = core::str::from_utf8(pass).ok().filter(|text| text.len() <= LONGEST).ok_or(unreadable)?;
    let (words, signature) = text.split_once('.').ok_or(unreadable)?;
    let (words, signature) = (unbase64(words).ok_or(unreadable)?, unhex(signature).ok_or(unreadable)?);
    let mut signer = signer(secret).ok_or("no secret to check passes with")?;
    signer.update(&words);
    // Compared in the same time whatever the signature shown.
    signer.verify_slice(&signature).map_err(|_| "a pass nobody signed")?;
    let words = String::from_utf8(words).map_err(|_| unreadable)?;
    let lines: Vec<&str> = words.split('\n').collect();
    let [version, doc, who, seat, expires] = lines.as_slice() else {
        return Err(unreadable);
    };
    let epoch = if *version == "v1" {
        None
    } else {
        Some(
            version
                .strip_prefix("v2:")
                .and_then(|word| word.parse().ok())
                .ok_or("a pass of another version")?,
        )
    };
    let expires: u64 = expires.parse().map_err(|_| unreadable)?;
    if now > expires {
        return Err("a pass that is no longer good");
    }
    Ok((Pass { doc: (*doc).to_owned(), who: (*who).to_owned(), seat: (*seat).to_owned(), expires }, epoch))
}
