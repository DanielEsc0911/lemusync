//! The product code (`WUP-P-ALZE`) of a Wii U disc image, `.wud` or `.wux`. Pure: the caller
//! reads the bytes through `read_at` (offset, length → exactly that many bytes, or `None`).
//! Untrusted input (B2): every offset is computed with checked arithmetic and checked against
//! the file size before it is read; nothing is allocated from a length in the file. Layout from
//! Cemu v2.6 `src/Cafe/Filesystem/WUD/wud.{h,cpp}`, cited in docs/specs/emulator-profiles.md
//! (Game discovery, Cemu).

/// The bytes read from the start of the disc (sector 0): the product code and what follows.
pub const CODE_LEN: usize = 32;
/// The `.wux` header: two magic words, sector size, then the uncompressed size at 0x10 (the
/// `u64` is 8-byte aligned), flags at 0x18, padded to 0x20 (`wuxHeader_t`).
pub const WUX_HEADER_LEN: usize = 0x20;
const WUX_MAGIC_0: &[u8; 4] = b"WUX0";
const WUX_MAGIC_1: u32 = 0x1099_D02E;

fn u32_le(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn u64_le(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// The product code at the start of sector 0: `WUP-<letter>-<4 letters or digits>`, followed
/// by `-`, a NUL or the end of the slice (a disc reads `WUP-P-ALZE-00-…`).
#[must_use]
pub fn product_code(sector0: &[u8]) -> Option<String> {
    let code = sector0.get(..10)?;
    let ok = code.starts_with(b"WUP-")
        && code[4].is_ascii_uppercase()
        && code[5] == b'-'
        && code[6..]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && matches!(sector0.get(10), None | Some(b'-' | 0));
    ok.then(|| String::from_utf8_lossy(code).into_owned())
}

/// Where sector 0's data starts in the file. A `.wux` (`WUX0` magic and the second magic word)
/// maps it through the first entry of its sector index table; anything else is a plain `.wud`
/// whose sector 0 is at offset 0. `header` is the first [`WUX_HEADER_LEN`] bytes (or fewer for
/// a short file); `read_at` reads the index entry. `None` when a `.wux` header is invalid or
/// points outside the file.
pub fn sector0_offset(
    header: &[u8],
    file_len: u64,
    read_at: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>,
) -> Option<u64> {
    if header.get(..4) != Some(WUX_MAGIC_0) || u32_le(header, 4) != Some(WUX_MAGIC_1) {
        return Some(0);
    }
    let sector = u64::from(u32_le(header, 8)?);
    // Cemu's bounds (wud.cpp L32).
    if !(0x100..0x1000_0000).contains(&sector) {
        return None;
    }
    let size = u64_le(header, 0x10)?;
    let entries = size.div_ceil(sector);
    if entries == 0 {
        return None;
    }
    let table = WUX_HEADER_LEN as u64;
    let table_end = entries.checked_mul(4)?.checked_add(table)?;
    if table_end > file_len {
        return None;
    }
    let first = read_at(table, 4)?;
    let index = u64::from(u32_le(&first, 0)?);
    let data = table_end.div_ceil(sector).checked_mul(sector)?;
    let at = index.checked_mul(sector)?.checked_add(data)?;
    (at.checked_add(CODE_LEN as u64)? <= file_len).then_some(at)
}

/// The product code of a `.wud` or `.wux` file of `file_len` bytes.
pub fn identify(
    file_len: u64,
    read_at: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>,
) -> Option<String> {
    let head_len = usize::try_from(file_len.min(WUX_HEADER_LEN as u64)).ok()?;
    if head_len < 10 {
        return None;
    }
    let header = read_at(0, head_len)?;
    let at = sector0_offset(&header, file_len, read_at)?;
    if at == 0 {
        return product_code(&header);
    }
    product_code(&read_at(at, CODE_LEN)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &[u8] = b"WUP-P-ALZE-00-551USA-0\0\0\0\0\0\0\0\0\0\0";

    fn reader(file: &[u8]) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
        move |at, len| {
            let at = usize::try_from(at).ok()?;
            file.get(at..at.checked_add(len)?).map(<[u8]>::to_vec)
        }
    }

    /// A `.wux` with `sectors` sectors of `sector` bytes; sector 0 is stored as the stored
    /// sector `index` (earlier stored sectors hold zeros).
    fn wux(sector: u32, sectors: u64, index: u32) -> Vec<u8> {
        let mut f = Vec::new();
        f.extend_from_slice(WUX_MAGIC_0);
        f.extend_from_slice(&WUX_MAGIC_1.to_le_bytes());
        f.extend_from_slice(&sector.to_le_bytes());
        f.extend_from_slice(&[0; 4]);
        f.extend_from_slice(&(sectors * u64::from(sector)).to_le_bytes());
        f.extend_from_slice(&[0; 8]);
        f.extend_from_slice(&index.to_le_bytes());
        for i in 1..sectors {
            f.extend_from_slice(&u32::try_from(i).unwrap().to_le_bytes());
        }
        let data = f.len().div_ceil(sector as usize) * sector as usize;
        f.resize(data + index as usize * sector as usize, 0);
        let mut s = vec![0u8; sector as usize];
        s[..CODE.len()].copy_from_slice(CODE);
        f.extend_from_slice(&s);
        f
    }

    #[test]
    fn a_wud_has_the_code_at_offset_zero() {
        let mut wud = CODE.to_vec();
        wud.resize(0x8000, 0);
        let len = wud.len() as u64;
        assert_eq!(
            identify(len, &mut reader(&wud)).as_deref(),
            Some("WUP-P-ALZE")
        );
    }

    #[test]
    fn a_wux_maps_sector_zero_through_its_index_table() {
        for (sector, sectors, index) in [(0x8000, 3, 0), (0x100, 70, 5), (0x8000, 1, 0)] {
            let f = wux(sector, sectors, index);
            assert_eq!(
                identify(f.len() as u64, &mut reader(&f)).as_deref(),
                Some("WUP-P-ALZE"),
                "{sector} {sectors} {index}"
            );
        }
    }

    #[test]
    fn product_codes_follow_the_shape() {
        assert_eq!(product_code(b"WUP-N-AB12").as_deref(), Some("WUP-N-AB12"));
        for bad in [
            &b"WUP-P-ALZ"[..],
            b"WUP-p-ALZE-",
            b"WUP-PP-ALZE",
            b"WUP-P-alze-",
            b"WUP-P-ALZEX",
            b"XUP-P-ALZE-",
            b"WUP-P-AL E-",
            b"",
        ] {
            assert_eq!(product_code(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_bad_wux_header_or_an_index_outside_the_file_is_refused() {
        let good = wux(0x8000, 3, 0);
        let len = good.len() as u64;
        // Sector size out of Cemu's bounds.
        for size in [0u32, 0xFF, 0x1000_0000, u32::MAX] {
            let mut f = good.clone();
            f[8..12].copy_from_slice(&size.to_le_bytes());
            assert_eq!(identify(len, &mut reader(&f)), None, "{size}");
        }
        // Zero size, and a table larger than the file.
        for size in [0u64, u64::MAX, 1 << 60] {
            let mut f = good.clone();
            f[16..24].copy_from_slice(&size.to_le_bytes());
            assert_eq!(identify(len, &mut reader(&f)), None, "{size}");
        }
        // Sector index past the end.
        for index in [1u32, 3, u32::MAX] {
            let mut f = good.clone();
            f[0x20..0x24].copy_from_slice(&index.to_le_bytes());
            assert_eq!(identify(len, &mut reader(&f)), None, "{index}");
        }
        // Truncated anywhere.
        for cut in 0..good.len() {
            let f = &good[..cut];
            let got = identify(f.len() as u64, &mut reader(f));
            assert!(got.is_none() || cut >= good.len() - 0x8000 + 10, "{cut}");
        }
    }

    #[test]
    fn random_and_mutated_bytes_never_panic() {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let good = wux(0x100, 4, 2);
        for _ in 0..5_000 {
            let len = usize::try_from(next() % 600).unwrap_or(0);
            let random: Vec<u8> = (0..len).map(|_| next().to_le_bytes()[0]).collect();
            let _ = identify(random.len() as u64, &mut reader(&random));
            // A lying file size must not make it read past what exists.
            let _ = identify(next(), &mut reader(&random));
            let mut mutated = good.clone();
            for _ in 0..4 {
                let at = usize::try_from(next() % 0x40).unwrap_or(0);
                mutated[at] = next().to_le_bytes()[0];
            }
            if let Some(code) = identify(mutated.len() as u64, &mut reader(&mutated)) {
                assert!(product_code(code.as_bytes()).is_some());
            }
        }
    }
}
