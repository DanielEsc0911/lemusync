//! `GameCube` disc identity from the first bytes of an ISO/GCM, CISO, WIA or RVZ file. Pure: the
//! caller reads the bytes (bounded) and passes slices. Untrusted input (B2): every offset is
//! checked, nothing is allocated from a length in the file. Facts from Dolphin 2609b `DiscIO`,
//! cited in docs/specs/emulator-profiles.md (Game discovery, Dolphin).

/// Bytes the caller reads at file offset 0: enough to find the container and, for ISO/GCM,
/// WIA and RVZ, the whole disc header copy.
pub const PROBE_LEN: usize = WIA_HEADER_OFFSET + HEADER_LEN;
/// The disc header bytes used: game id at 0, magic words at 0x18/0x1C, name at 0x20..0x80.
pub const HEADER_LEN: usize = 0x80;
/// CISO: a 0x8000-byte header (magic, block size, block map), then the blocks (`CISOBlob.h`).
pub const CISO_DATA_OFFSET: u64 = 0x8000;
/// WIA/RVZ: header 1 (0x48 bytes) then header 2, whose `disc_header` copy starts 0x10 bytes in.
const WIA_HEADER_OFFSET: usize = 0x58;
const GAMECUBE_MAGIC: [u8; 4] = [0xC2, 0x33, 0x9F, 0x3D];
const WII_MAGIC: [u8; 4] = [0x5D, 0x1C, 0x9E, 0xA3];
const NAME_START: usize = 0x20;

/// One `GameCube` disc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GcDisc {
    /// The 6-character game id, `GZ2E01`: game code (4) then maker code (2).
    pub id: String,
    /// The disc number (header byte 6; 0 for the first disc).
    pub disc: u8,
    /// The internal name, decoded; `None` when empty. Cosmetic only.
    pub name: Option<String>,
}

/// Where the disc header sits in the file, from the bytes at offset 0: 0 for a plain image,
/// 0x58 for WIA/RVZ, 0x8000 for a CISO whose first block is stored. `None` for a CISO without
/// its first block (nothing to read) or a probe too short to tell.
#[must_use]
pub fn header_offset(probe: &[u8]) -> Option<u64> {
    match probe.get(..4)? {
        b"WIA\x01" | b"RVZ\x01" => Some(WIA_HEADER_OFFSET as u64),
        // Block map at byte 8: 1 = stored. Block 0 holds disc offset 0 (`CISOBlob.cpp`).
        b"CISO" => (probe.get(8) == Some(&1)).then_some(CISO_DATA_OFFSET),
        _ => Some(0),
    }
}

/// Reads a disc header (from `header_offset`). Requires the `GameCube` magic and no Wii magic,
/// and a 6-character ASCII alphanumeric id. The name may be cut short by the slice.
#[must_use]
pub fn parse_header(header: &[u8]) -> Option<GcDisc> {
    if header.get(0x18..0x1C)? == WII_MAGIC || header.get(0x1C..0x20)? != GAMECUBE_MAGIC {
        return None;
    }
    let id = header.get(..6)?;
    if !id.iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }
    let id = String::from_utf8(id.to_vec()).ok()?;
    let disc = *header.get(6)?;
    let raw = header.get(NAME_START..header.len().min(HEADER_LEN))?;
    let raw = &raw[..raw.iter().position(|b| *b == 0).unwrap_or(raw.len())];
    let japanese = id.as_bytes()[3] == b'J';
    let name = if japanese {
        ascii_only(raw).unwrap_or_default()
    } else {
        raw.iter().map(|b| cp1252(*b)).collect()
    };
    let name = name.trim().to_owned();
    Some(GcDisc {
        id,
        disc,
        name: (!name.is_empty()).then_some(name),
    })
}

/// The disc in a file: `probe` is the file's first bytes (up to [`PROBE_LEN`]); `read_at` reads
/// [`HEADER_LEN`] bytes at an offset (only called for CISO).
pub fn identify(probe: &[u8], read_at: impl FnOnce(u64) -> Option<Vec<u8>>) -> Option<GcDisc> {
    let offset = header_offset(probe)?;
    let start = usize::try_from(offset).ok()?;
    if offset == CISO_DATA_OFFSET {
        return parse_header(&read_at(offset)?);
    }
    let rest = probe.get(start..)?;
    parse_header(&rest[..rest.len().min(HEADER_LEN)])
}

/// The catalog key of a game id: `<maker>-<game code>` lowercased (`GZ2E01` → `01-gz2e`), the
/// prefix Dolphin gives every `.gci` file of the game (`<maker>-<game code>-<file name>.gci`).
#[must_use]
pub fn catalog_key(id: &str) -> Option<String> {
    if id.len() != 6 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!("{}-{}", &id[4..], &id[..4]).to_ascii_lowercase())
}

/// Shift-JIS names are not decoded (no table, P1; names are cosmetic): a name that is plain
/// ASCII is kept, any other is unknown, so the catalog never shows mojibake.
fn ascii_only(raw: &[u8]) -> Option<String> {
    raw.iter()
        .all(|b| b.is_ascii() && !b.is_ascii_control())
        .then(|| raw.iter().map(|b| char::from(*b)).collect())
}

/// Windows-1252, as Dolphin's `CP1252ToUTF8`; unassigned bytes become U+FFFD.
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{fffd}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{fffd}', 'Ž',
        '\u{fffd}', '\u{fffd}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{fffd}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disc header: id, `GameCube` magic at 0x1C, name at 0x20.
    fn header(id: &[u8], name: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; HEADER_LEN];
        h[..6].copy_from_slice(id);
        h[0x1C..0x20].copy_from_slice(&GAMECUBE_MAGIC);
        h[NAME_START..NAME_START + name.len()].copy_from_slice(name);
        h
    }

    fn wrapped(magic: &[u8], h: &[u8]) -> Vec<u8> {
        let mut f = vec![0u8; WIA_HEADER_OFFSET];
        f[..4].copy_from_slice(magic);
        f.extend_from_slice(h);
        f.resize(PROBE_LEN + 64, 0xAA);
        f
    }

    fn no_read(_: u64) -> Option<Vec<u8>> {
        panic!("only CISO reads more")
    }

    #[test]
    fn reads_a_plain_image() {
        let mut f = header(b"GZ2E01", b"The Legend of Zelda Twilight Princess");
        f.resize(4096, 0);
        let d = identify(&f, no_read).unwrap();
        assert_eq!(d.id, "GZ2E01");
        assert_eq!(d.disc, 0);
        assert_eq!(
            d.name.as_deref(),
            Some("The Legend of Zelda Twilight Princess")
        );
        assert_eq!(catalog_key(&d.id).as_deref(), Some("01-gz2e"));
    }

    #[test]
    fn reads_wia_and_rvz_at_0x58() {
        for magic in [b"RVZ\x01", b"WIA\x01"] {
            let f = wrapped(magic, &header(b"GSAE8P", b"SONIC ADVENTURE 2 BATTLE"));
            assert_eq!(header_offset(&f), Some(0x58));
            let d = identify(&f, no_read).unwrap();
            assert_eq!(d.id, "GSAE8P");
            assert_eq!(d.name.as_deref(), Some("SONIC ADVENTURE 2 BATTLE"));
        }
    }

    #[test]
    fn reads_a_ciso_through_read_at() {
        let mut probe = vec![0u8; PROBE_LEN];
        probe[..4].copy_from_slice(b"CISO");
        probe[4..8].copy_from_slice(&0x0020_0000u32.to_le_bytes());
        probe[8] = 1;
        let h = header(b"GALE01", b"Super Smash Bros Melee");
        let d = identify(&probe, |at| {
            assert_eq!(at, CISO_DATA_OFFSET);
            Some(h.clone())
        })
        .unwrap();
        assert_eq!(d.id, "GALE01");
        probe[8] = 0;
        assert_eq!(header_offset(&probe), None, "first block not stored");
        assert_eq!(identify(&probe, no_read), None);
        probe[8] = 1;
        assert_eq!(identify(&probe, |_| None), None, "unreadable block");
    }

    #[test]
    fn rejects_wii_discs_and_files_without_the_magic() {
        let mut wii = header(b"RMGE01", b"Super Mario Galaxy");
        wii[0x18..0x1C].copy_from_slice(&WII_MAGIC);
        wii[0x1C..0x20].copy_from_slice(&[0; 4]);
        assert_eq!(parse_header(&wii), None);
        wii[0x1C..0x20].copy_from_slice(&GAMECUBE_MAGIC);
        assert_eq!(parse_header(&wii), None, "both magics: not a GameCube disc");
        let mut plain = header(b"GZ2E01", b"x");
        plain[0x1C] = 0;
        assert_eq!(parse_header(&plain), None);
    }

    #[test]
    fn rejects_bad_ids_and_reads_names_carefully() {
        assert_eq!(parse_header(&header(b"GZ2E0/", b"x")), None);
        assert_eq!(parse_header(&header(b"GZ E01", b"x")), None);
        let d = parse_header(&header(b"GNHE5d", b"")).unwrap();
        assert_eq!(d.name, None, "empty name");
        assert_eq!(catalog_key("GNHE5d").as_deref(), Some("5d-gnhe"));
        let d = parse_header(&header(b"GABP01", b"Caf\xe9 \x80 \x81")).unwrap();
        assert_eq!(d.name.as_deref(), Some("Café € \u{fffd}"));
        let d = parse_header(&header(b"GZ2J01", b"\x83\x5b\x83\x8b\x83\x5f ZELDA")).unwrap();
        assert_eq!(d.name, None, "Shift-JIS is not decoded");
        let d = parse_header(&header(b"GZ2J01", b"ZELDA")).unwrap();
        assert_eq!(d.name.as_deref(), Some("ZELDA"));
        let mut two = header(b"GZ2E01", b"Disc 2");
        two[6] = 1;
        assert_eq!(parse_header(&two).unwrap().disc, 1);
        let full = header(b"GZ2E01", &[b'n'; HEADER_LEN - NAME_START]);
        assert_eq!(parse_header(&full).unwrap().name.unwrap().len(), 0x60);
        for bad in ["", "GZ2E0", "GZ2E011", "GZ2E-1", "GZ2É1"] {
            assert_eq!(catalog_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn truncated_input_is_none_never_a_panic() {
        let f = wrapped(b"RVZ\x01", &header(b"GZ2E01", b"Zelda"));
        for cut in 0..f.len() {
            let got = identify(&f[..cut], |_| None);
            if cut < WIA_HEADER_OFFSET + 0x20 {
                assert_eq!(got, None, "{cut}");
            }
        }
        let h = header(b"GZ2E01", b"Zelda");
        for cut in 0..h.len() {
            let _ = parse_header(&h[..cut]);
        }
        assert_eq!(parse_header(&h[..0x20]).unwrap().name, None);
    }

    #[test]
    fn random_and_mutated_bytes_never_panic() {
        let mut seed: u64 = 0xD1B5_4A32_D192_ED03;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let good = wrapped(b"RVZ\x01", &header(b"GZ2E01", b"Zelda"));
        for _ in 0..5_000 {
            let len = usize::try_from(next() % (PROBE_LEN as u64 + 32)).unwrap_or(0);
            let random: Vec<u8> = (0..len).map(|_| next().to_le_bytes()[0]).collect();
            let _ = identify(&random, |_| Some(random.clone()));
            let mut mutated = good.clone();
            for _ in 0..4 {
                let at = usize::try_from(next() % good.len() as u64).unwrap_or(0);
                mutated[at] = next().to_le_bytes()[0];
            }
            if let Some(d) = identify(&mutated, |_| None) {
                assert!(catalog_key(&d.id).is_some());
            }
        }
    }
}
