//! Image header check for game art: PNG, JPEG or WebP by magic bytes, with the declared size.
//! Pure and header-only (D73): no decoding, no allocation from a length in the file. Every
//! read is bounds-checked, so any input, however broken, returns a value and never panics (B2).
//! Spec: docs/specs/ui/game-art.md (Limits and recommendations).

/// The largest image accepted, in bytes.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// The largest declared width or height accepted, in pixels.
pub const MAX_SIDE: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    #[error("not a PNG, JPEG or WebP image")]
    Unrecognized,
    #[error("the image header is cut short")]
    Truncated,
    #[error("the image header is malformed")]
    Malformed,
    #[error("the image is too big (bytes or pixels)")]
    TooLarge,
    #[error("animated images are not accepted")]
    Animated,
}

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// The file extension (no dot) a cached image of this format gets.
#[must_use]
pub fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
    }
}

/// Reads only the headers of `bytes`.
///
/// # Errors
/// `Unrecognized` for another format, `Truncated` or `Malformed` for a broken header,
/// `TooLarge` over [`MAX_BYTES`] or a side over [`MAX_SIDE`] (or zero), `Animated` for an APNG
/// or an animated WebP.
pub fn sniff(bytes: &[u8]) -> Result<ImageInfo, ImageError> {
    if bytes.len() > MAX_BYTES {
        return Err(ImageError::TooLarge);
    }
    let (format, width, height) = if bytes.starts_with(PNG_MAGIC) {
        let (w, h) = png(bytes)?;
        (ImageFormat::Png, w, h)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let (w, h) = jpeg(bytes)?;
        (ImageFormat::Jpeg, w, h)
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let (w, h) = webp(bytes)?;
        (ImageFormat::Webp, w, h)
    } else {
        return Err(ImageError::Unrecognized);
    };
    if width == 0 || height == 0 {
        return Err(ImageError::Malformed);
    }
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err(ImageError::TooLarge);
    }
    Ok(ImageInfo {
        format,
        width,
        height,
    })
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn le24(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(3)?)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}

/// IHDR, then chunks up to the first `IDAT`; an `acTL` before it means APNG.
fn png(b: &[u8]) -> Result<(u32, u32), ImageError> {
    let t = ImageError::Truncated;
    if b.get(12..16).ok_or(t)? != b"IHDR" || be32(b, 8).ok_or(t)? != 13 {
        return Err(ImageError::Malformed);
    }
    let size = (be32(b, 16).ok_or(t)?, be32(b, 20).ok_or(t)?);
    b.get(24..29).ok_or(t)?;
    // Chunk = length (4) + type (4) + data + CRC (4). The IHDR chunk is 25 bytes.
    let mut at = 8 + 25;
    loop {
        let len = usize::try_from(be32(b, at).ok_or(t)?).map_err(|_| ImageError::Malformed)?;
        match b.get(at + 4..at + 8).ok_or(t)? {
            b"acTL" => return Err(ImageError::Animated),
            b"IDAT" => return Ok(size),
            _ => {}
        }
        at = at
            .checked_add(len)
            .and_then(|n| n.checked_add(12))
            .ok_or(ImageError::Malformed)?;
    }
}

/// Marker walk to the first start-of-frame segment.
#[allow(clippy::many_single_char_names)] // Byte slice, cut error, marker, width, height.
fn jpeg(b: &[u8]) -> Result<(u32, u32), ImageError> {
    let t = ImageError::Truncated;
    let mut at = 2;
    loop {
        if *b.get(at).ok_or(t)? != 0xFF {
            return Err(ImageError::Malformed);
        }
        let mut m = *b.get(at + 1).ok_or(t)?;
        at += 2;
        while m == 0xFF {
            m = *b.get(at).ok_or(t)?;
            at += 1;
        }
        match m {
            0x00 | 0x01 | 0xD0..=0xD8 => continue,
            0xD9 | 0xDA => return Err(ImageError::Malformed),
            _ => {}
        }
        let len = usize::from(be16(b, at).ok_or(t)?);
        if len < 2 {
            return Err(ImageError::Malformed);
        }
        if matches!(m, 0xC0..=0xCF) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            if len < 8 {
                return Err(ImageError::Malformed);
            }
            let h = be16(b, at + 3).ok_or(t)?;
            let w = be16(b, at + 5).ok_or(t)?;
            return Ok((u32::from(w), u32::from(h)));
        }
        at = at.checked_add(len).ok_or(ImageError::Malformed)?;
    }
}

/// The first chunk after `RIFF....WEBP`: `VP8 ` (lossy), `VP8L` (lossless) or `VP8X` (extended;
/// bit 1 of its flags is the animation flag).
#[allow(clippy::many_single_char_names)] // Byte slice, cut error, width, height.
fn webp(b: &[u8]) -> Result<(u32, u32), ImageError> {
    let t = ImageError::Truncated;
    let kind = b.get(12..16).ok_or(t)?;
    let d = 20;
    match kind {
        b"VP8X" => {
            if b.get(d).ok_or(t)? & 0x02 != 0 {
                return Err(ImageError::Animated);
            }
            Ok((le24(b, d + 4).ok_or(t)? + 1, le24(b, d + 7).ok_or(t)? + 1))
        }
        b"VP8L" => {
            if *b.get(d).ok_or(t)? != 0x2F {
                return Err(ImageError::Malformed);
            }
            let bits = le32(b, d + 1).ok_or(t)?;
            Ok(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        b"VP8 " => {
            if b.get(d).ok_or(t)? & 1 != 0 {
                return Err(ImageError::Malformed);
            }
            if b.get(d + 3..d + 6).ok_or(t)? != [0x9D, 0x01, 0x2A] {
                return Err(ImageError::Malformed);
            }
            let w = le16(b, d + 6).ok_or(t)? & 0x3FFF;
            let h = le16(b, d + 8).ok_or(t)? & 0x3FFF;
            Ok((u32::from(w), u32::from(h)))
        }
        _ => Err(ImageError::Malformed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = include_bytes!("golden/art/tiny.png");
    const JPG: &[u8] = include_bytes!("golden/art/tiny.jpg");
    const WEBP: &[u8] = include_bytes!("golden/art/tiny.webp");
    const APNG: &[u8] = include_bytes!("golden/art/anim.png");
    const AWEBP: &[u8] = include_bytes!("golden/art/anim.webp");

    fn info(f: ImageFormat) -> ImageInfo {
        ImageInfo {
            format: f,
            width: 16,
            height: 8,
        }
    }

    #[test]
    fn fixtures_are_tiny() {
        for f in [PNG, JPG, WEBP, APNG, AWEBP] {
            assert!(f.len() < 1024);
        }
    }

    #[test]
    fn vp8_non_keyframe_is_malformed() {
        // Minimal lossy header: RIFF, "VP8 " chunk, frame tag, start code, 16x8.
        let mut b = WEBP[..12].to_vec();
        b.extend_from_slice(b"VP8 ");
        b.extend_from_slice(&10u32.to_le_bytes());
        b.extend_from_slice(&[0x10, 0, 0, 0x9D, 0x01, 0x2A, 16, 0, 8, 0]);
        assert_eq!(
            sniff(&b),
            Ok(info(ImageFormat::Webp)),
            "keyframe control case"
        );
        b[20] |= 1;
        assert_eq!(sniff(&b), Err(ImageError::Malformed));
    }

    #[test]
    fn accepts_real_images() {
        assert_eq!(sniff(PNG), Ok(info(ImageFormat::Png)));
        assert_eq!(sniff(JPG), Ok(info(ImageFormat::Jpeg)));
        assert_eq!(sniff(WEBP), Ok(info(ImageFormat::Webp)));
    }

    #[test]
    fn extensions() {
        assert_eq!(extension(ImageFormat::Png), "png");
        assert_eq!(extension(ImageFormat::Jpeg), "jpg");
        assert_eq!(extension(ImageFormat::Webp), "webp");
    }

    #[test]
    fn refuses_animation() {
        assert_eq!(sniff(APNG), Err(ImageError::Animated));
        assert_eq!(sniff(AWEBP), Err(ImageError::Animated));
    }

    #[test]
    fn refuses_truncated_and_wrong_magic() {
        for f in [PNG, JPG, WEBP] {
            assert!(sniff(&f[..f.len().min(10)]).is_err());
            assert!(sniff(&f[..20]).is_err());
        }
        assert!(sniff(&PNG[..PNG.len() - 40]).is_err());
        assert_eq!(sniff(b""), Err(ImageError::Unrecognized));
        assert_eq!(
            sniff(b"GIF89a\x01\x00\x01\x00"),
            Err(ImageError::Unrecognized)
        );
        assert_eq!(
            sniff(b"hello world, not an image"),
            Err(ImageError::Unrecognized)
        );
    }

    #[test]
    fn refuses_a_side_over_the_cap() {
        let mut png = PNG.to_vec();
        png[16..20].copy_from_slice(&4097u32.to_be_bytes());
        assert_eq!(sniff(&png), Err(ImageError::TooLarge));
        png[16..20].copy_from_slice(&4096u32.to_be_bytes());
        assert!(sniff(&png).is_ok());
        png[16..20].copy_from_slice(&0u32.to_be_bytes());
        assert!(sniff(&png).is_err());

        let mut jpg = JPG.to_vec();
        let at = jpg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        jpg[at + 7..at + 9].copy_from_slice(&4097u16.to_be_bytes());
        assert_eq!(sniff(&jpg), Err(ImageError::TooLarge));

        // A VP8X header declaring 4097 x 1 (canvas size is stored minus one, 24 bits).
        let mut vp8x = Vec::new();
        vp8x.extend_from_slice(b"RIFF\x16\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0");
        vp8x.extend_from_slice(&[0x00, 0x10, 0x00]); // 4096 + 1
        vp8x.extend_from_slice(&[0, 0, 0]); // 1
        assert_eq!(sniff(&vp8x), Err(ImageError::TooLarge));
        vp8x[24] = 0xFF; // 4095 + 1 = 4096
        vp8x[25] = 0x0F;
        assert_eq!(
            sniff(&vp8x),
            Ok(ImageInfo {
                format: ImageFormat::Webp,
                width: 4096,
                height: 1
            })
        );
    }

    #[test]
    fn refuses_more_than_max_bytes() {
        let mut big = PNG.to_vec();
        big.resize(MAX_BYTES + 1, 0);
        assert_eq!(sniff(&big), Err(ImageError::TooLarge));
    }

    #[test]
    #[allow(clippy::cast_possible_truncation)] // Random bytes: truncation is the point.
    fn never_panics_on_random_bytes() {
        let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let seeds: [&[u8]; 6] = [PNG, JPG, WEBP, APNG, AWEBP, b""];
        for i in 0..20_000 {
            let seed = seeds[i % seeds.len()];
            let mut v = seed.to_vec();
            let extra = (next() % 64) as usize;
            for _ in 0..extra {
                v.push(next() as u8);
            }
            for _ in 0..(next() % 4) {
                if !v.is_empty() {
                    let at = (next() as usize) % v.len();
                    v[at] = next() as u8;
                }
            }
            if next() % 2 == 0 && !v.is_empty() {
                let cut = (next() as usize) % v.len();
                v.truncate(cut);
            }
            let _ = sniff(&v);
        }
    }
}
