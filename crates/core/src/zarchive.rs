//! Reads one small file out of a `ZArchive` (`.wua`, Cemu's compressed Wii U title archive).
//! Pure: the caller reads the bytes through `read_at` (offset, length → exactly that many bytes,
//! or `None`). Untrusted input (B2): every section is checked against the file size, every tree
//! index against the tree, every block against the compressed-data section; the file read is
//! capped at [`MAX_FILE`] and only the blocks it spans are read and decompressed, each to exactly
//! one 64 KiB block; folder walks are capped and the whole lookup has a read budget
//! ([`MAX_READS`], [`MAX_READ_BYTES`]). Format from Exzap/ZArchive `include/zarchive/zarchivecommon.h`,
//! `src/zarchivereader.cpp` and `src/zarchivewriter.cpp`, cited in
//! docs/specs/emulator-profiles.md (Game discovery, Cemu).

use std::io::Read;

/// The footer at the end of the file: six `{offset, size}` sections, a 32-byte hash, the total
/// size, the version and the magic, all big-endian (`Footer`).
pub const FOOTER_LEN: usize = 16 * 6 + 32 + 8 + 4 + 4;
/// Uncompressed size of every block (`COMPRESSED_BLOCK_SIZE`).
pub const BLOCK: usize = 64 * 1024;
/// Largest file this reader returns.
pub const MAX_FILE: u64 = 1024 * 1024;
/// Entries of the root folder looked at.
pub const MAX_ROOT_ENTRIES: u32 = 4096;
/// Entries of any other folder looked at.
pub const MAX_DIR_ENTRIES: u32 = 256;
/// Title folders tried.
pub const MAX_TITLES: usize = 16;
/// Reads of the archive per [`title_meta`], the footer included.
pub const MAX_READS: u32 = 512;
/// Bytes read from the archive per [`title_meta`], the footer included.
pub const MAX_READ_BYTES: u64 = 4 * 1024 * 1024;
/// Longest title folder name: 16 hex digits, `_v`, a `u32` version (10 digits).
const MAX_TITLE_NAME: u64 = 16 + 2 + 10;
const MAGIC: u32 = 0x169F_52D6;
const VERSION_1: u32 = 0x61BF_3A01;
/// Blocks per offset record: a `u64` base offset, then 16 `u16` sizes minus one.
const PER_RECORD: u64 = 16;
const RECORD_LEN: u64 = 8 + 2 * PER_RECORD;
const ENTRY_LEN: u64 = 16;
/// A zstd window larger than one block is refused: a block decompresses to exactly 64 KiB.
const MAX_WINDOW: u64 = BLOCK as u64;

type ReadAt<'a> = &'a mut dyn FnMut(u64, usize) -> Option<Vec<u8>>;

fn be_u64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be_u16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

/// One footer section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub offset: u64,
    pub size: u64,
}

impl Section {
    fn end(self) -> Option<u64> {
        self.offset.checked_add(self.size)
    }
}

/// The sections this reader uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Footer {
    pub data: Section,
    pub records: Section,
    pub names: Section,
    pub tree: Section,
}

/// Reads the footer (the file's last [`FOOTER_LEN`] bytes). Checks as the reference reader
/// does (`OpenFromStream`): magic, version 1, the total size equal to `file_len`, every section
/// inside the file, the record and tree sections whole multiples of their entry sizes and not
/// empty, the name table under 2 GiB.
#[must_use]
pub fn parse_footer(footer: &[u8], file_len: u64) -> Option<Footer> {
    if footer.len() != FOOTER_LEN
        || be_u32(footer, FOOTER_LEN - 4)? != MAGIC
        || be_u32(footer, FOOTER_LEN - 8)? != VERSION_1
        || be_u64(footer, FOOTER_LEN - 16)? != file_len
    {
        return None;
    }
    let section = |i: usize| -> Option<Section> {
        let s = Section {
            offset: be_u64(footer, i * 16)?,
            size: be_u64(footer, i * 16 + 8)?,
        };
        (s.end()? <= file_len).then_some(s)
    };
    let sections: Vec<Section> = (0..6).map(section).collect::<Option<_>>()?;
    let f = Footer {
        data: sections[0],
        records: sections[1],
        names: sections[2],
        tree: sections[3],
    };
    let whole = |s: Section, len: u64| s.size != 0 && s.size.is_multiple_of(len);
    (whole(f.records, RECORD_LEN) && whole(f.tree, ENTRY_LEN) && f.names.size <= 0x7FFF_FFFF)
        .then_some(f)
}

/// One file tree entry (`FileDirectoryEntry`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Dir { name: u32, start: u32, count: u32 },
    File { name: u32, offset: u64, size: u64 },
}

impl Entry {
    fn name(self) -> u32 {
        match self {
            Self::Dir { name, .. } | Self::File { name, .. } => name,
        }
    }
}

/// An open archive: the footer, the reader of its bytes, what is left of the read budget
/// ([`MAX_READS`], [`MAX_READ_BYTES`]) and the last offset record read.
struct Archive<'a> {
    footer: Footer,
    source: ReadAt<'a>,
    reads: u32,
    bytes: u64,
    /// A read was refused because the budget was spent.
    spent: bool,
    record: Option<(u64, Vec<u8>)>,
}

impl Archive<'_> {
    /// `len` bytes at `at`, counted against the budget; `None` once it is spent.
    fn read_at(&mut self, at: u64, len: usize) -> Option<Vec<u8>> {
        let bytes = self.bytes.saturating_add(len as u64);
        if self.reads >= MAX_READS || bytes > MAX_READ_BYTES {
            self.spent = true;
            return None;
        }
        self.reads += 1;
        self.bytes = bytes;
        (self.source)(at, len)
    }

    fn entry(&mut self, index: u32) -> Option<Entry> {
        let at = u64::from(index).checked_mul(ENTRY_LEN)?;
        if at.checked_add(ENTRY_LEN)? > self.footer.tree.size {
            return None;
        }
        let b = self.read_at(self.footer.tree.offset + at, 16)?;
        let flag = be_u32(&b, 0)?;
        let (w1, w2, w3) = (be_u32(&b, 4)?, be_u32(&b, 8)?, be_u32(&b, 12)?);
        let name = flag & 0x7FFF_FFFF;
        Some(if flag & 0x8000_0000 == 0 {
            Entry::Dir {
                name,
                start: w1,
                count: w2,
            }
        } else {
            Entry::File {
                name,
                offset: u64::from(w1) | (u64::from(w3 & 0xFFFF) << 32),
                size: u64::from(w2) | (u64::from(w3 & 0xFFFF_0000) << 16),
            }
        })
    }

    /// Where a node name's bytes are: (file offset, length). The name is a length byte (MSB
    /// set: a second byte holds bits 7..15, as the writer stores it), then the bytes; only the
    /// length is read. `None` for the root's `0x7FFFFFFF`, an empty name, or one that runs
    /// past the name table.
    fn name_span(&mut self, offset: u32) -> Option<(u64, u64)> {
        let names = self.footer.names;
        let off = u64::from(offset);
        if offset == 0x7FFF_FFFF || off >= names.size {
            return None;
        }
        let head_len = usize::try_from((names.size - off).min(2)).ok()?;
        let head = self.read_at(names.offset + off, head_len)?;
        let first = *head.first()?;
        let (len, skip) = if first & 0x80 == 0 {
            (u64::from(first), 1)
        } else {
            (u64::from(first & 0x7F) | (u64::from(*head.get(1)?) << 7), 2)
        };
        let start = off + skip;
        if start.checked_add(len)? > names.size || len == 0 {
            return None;
        }
        Some((names.offset + start, len))
    }

    /// The name at `offset`, read only when it is at most `max` bytes long.
    fn name_upto(&mut self, offset: u32, max: u64) -> Option<Vec<u8>> {
        let (at, len) = self.name_span(offset)?;
        if len > max {
            return None;
        }
        self.read_at(at, usize::try_from(len).ok()?)
    }

    /// The child of `dir` named `name`, ASCII case ignored (`CompareNodeNameBool`): the first
    /// match among its first [`MAX_DIR_ENTRIES`] entries. A name of another length is not read.
    fn child(&mut self, dir: Entry, name: &str) -> Option<Entry> {
        let Entry::Dir { start, count, .. } = dir else {
            return None;
        };
        let want = name.as_bytes();
        for i in 0..count.min(MAX_DIR_ENTRIES) {
            let entry = self.entry(start.checked_add(i)?)?;
            let len = want.len() as u64;
            if let Some((at, n)) = self.name_span(entry.name())
                && n == len
                && self
                    .read_at(at, want.len())
                    .is_some_and(|got| got.eq_ignore_ascii_case(want))
            {
                return Some(entry);
            }
        }
        None
    }

    /// The root's title folders (named `<16 hex>_v<n>`), in archive order: at most
    /// [`MAX_TITLES`] among its first [`MAX_ROOT_ENTRIES`] entries. Files and names longer than
    /// a title folder name are skipped unread.
    fn titles(&mut self, root: Entry) -> Vec<(Entry, u64)> {
        let mut out = Vec::new();
        let Entry::Dir { start, count, .. } = root else {
            return out;
        };
        for i in 0..count.min(MAX_ROOT_ENTRIES) {
            if out.len() >= MAX_TITLES {
                break;
            }
            let Some(entry) = start.checked_add(i).and_then(|i| self.entry(i)) else {
                break;
            };
            if !matches!(entry, Entry::Dir { .. }) {
                continue;
            }
            if let Some(id) = self
                .name_upto(entry.name(), MAX_TITLE_NAME)
                .and_then(|n| title_folder(&n))
            {
                out.push((entry, id));
            }
        }
        out
    }

    /// The bytes of the file at `rel` (`a/b/c`) below `dir`, at most 8 levels.
    fn file(&mut self, dir: Entry, rel: &str) -> Option<Vec<u8>> {
        if rel.split('/').count() > 8 {
            return None;
        }
        let mut node = dir;
        for part in rel.split('/') {
            node = self.child(node, part)?;
        }
        self.read(node)
    }

    /// Offset record `index`, kept for the next block (a file's blocks share records).
    fn record(&mut self, index: u64) -> Option<Vec<u8>> {
        if let Some((i, rec)) = &self.record
            && *i == index
        {
            return Some(rec.clone());
        }
        let rec_at = index.checked_mul(RECORD_LEN)?;
        if rec_at.checked_add(RECORD_LEN)? > self.footer.records.size {
            return None;
        }
        let rec = self.read_at(
            self.footer.records.offset + rec_at,
            usize::try_from(RECORD_LEN).ok()?,
        )?;
        self.record = Some((index, rec.clone()));
        Some(rec)
    }

    /// One decompressed block (`LoadBlock`): its compressed offset is the record's base plus
    /// the sizes before it; a block stored at exactly 64 KiB is raw, anything else is one zstd
    /// frame that must decompress to exactly 64 KiB.
    fn block(&mut self, index: u64) -> Option<Vec<u8>> {
        let rec = self.record(index / PER_RECORD)?;
        let sub = usize::try_from(index % PER_RECORD).ok()?;
        let mut offset = be_u64(&rec, 0)?;
        for i in 0..sub {
            offset = offset.checked_add(u64::from(be_u16(&rec, 8 + i * 2)?) + 1)?;
        }
        let size = usize::from(be_u16(&rec, 8 + sub * 2)?) + 1;
        if offset.checked_add(size as u64)? > self.footer.data.size {
            return None;
        }
        let raw = self.read_at(self.footer.data.offset + offset, size)?;
        if size == BLOCK {
            return Some(raw);
        }
        let decoder = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(
            raw.as_slice(),
            MAX_WINDOW,
        )
        .ok()?;
        let mut out = Vec::with_capacity(BLOCK);
        decoder.take(BLOCK as u64 + 1).read_to_end(&mut out).ok()?;
        (out.len() == BLOCK).then_some(out)
    }

    /// The bytes of a file entry, reading only the blocks it spans.
    fn read(&mut self, file: Entry) -> Option<Vec<u8>> {
        let Entry::File { offset, size, .. } = file else {
            return None;
        };
        if size > MAX_FILE {
            return None;
        }
        let end = offset.checked_add(size)?;
        let mut out = Vec::with_capacity(usize::try_from(size).ok()?);
        let mut at = offset;
        while at < end {
            let block = self.block(at / BLOCK as u64)?;
            let from = usize::try_from(at % BLOCK as u64).ok()?;
            let take = usize::try_from((end - at).min((BLOCK - from) as u64)).ok()?;
            out.extend_from_slice(block.get(from..from + take)?);
            at += take as u64;
        }
        Some(out)
    }
}

/// A title folder name, `<16 hex digits>_v<version>`: its title id.
#[must_use]
pub fn title_folder(name: &[u8]) -> Option<u64> {
    let name = std::str::from_utf8(name).ok()?;
    let (id, version) = name.split_once("_v")?;
    let hex = id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
    let digits =
        !version.is_empty() && version.len() <= 10 && version.bytes().all(|b| b.is_ascii_digit());
    if !hex || !digits {
        return None;
    }
    u64::from_str_radix(id, 16).ok()
}

/// What [`title_meta`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleMeta {
    /// The title id in the folder name (0 for the placeholder `0000000000000000_v0`).
    pub folder_id: u64,
    /// The bytes of `<folder>/<marker>`, at most [`MAX_FILE`].
    pub meta: Vec<u8>,
    /// The bytes of `<folder>/<app>` when asked for and readable, at most [`MAX_FILE`].
    pub app: Option<Vec<u8>>,
}

/// `<title folder>/<marker>` (`meta/meta.xml`) of a `.wua` of `file_len` bytes, and
/// `<title folder>/<app>` (`code/app.xml`) when given. Title folders are the root's folders
/// named `<16 hex>_v<n>` (at most [`MAX_TITLES`]); one whose id's high half is `00050000` (a
/// base game) is tried first, then the others in archive order. Names match with ASCII case
/// ignored. `None` when no title folder has a readable marker, or when the read budget
/// ([`MAX_READS`], [`MAX_READ_BYTES`]) runs out before the answer is complete.
pub fn title_meta(
    file_len: u64,
    read_at: ReadAt<'_>,
    marker: &str,
    app: Option<&str>,
) -> Option<TitleMeta> {
    let footer_at = file_len.checked_sub(FOOTER_LEN as u64)?;
    if footer_at == 0 {
        return None;
    }
    let footer = parse_footer(&read_at(footer_at, FOOTER_LEN)?, file_len)?;
    let mut archive = Archive {
        footer,
        source: read_at,
        reads: 1,
        bytes: FOOTER_LEN as u64,
        spent: false,
        record: None,
    };
    let root = archive.entry(0)?;
    if !matches!(root, Entry::Dir { .. }) {
        return None;
    }
    let mut titles = archive.titles(root);
    titles.sort_by_key(|(_, id)| id >> 32 != 0x0005_0000);
    let found = titles.into_iter().find_map(|(dir, folder_id)| {
        let meta = archive.file(dir, marker)?;
        Some(TitleMeta {
            folder_id,
            meta,
            app: app.and_then(|a| archive.file(dir, a)),
        })
    });
    // A half-read answer (app.xml cut off by the budget) could misjudge the title.
    found.filter(|_| !archive.spent)
}

/// Builds archives for tests (this crate's and, with the `test-util` feature, the engine's).
#[cfg(any(test, feature = "test-util"))]
pub mod testing {
    use super::{BLOCK, MAGIC, VERSION_1};

    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Node {
        children: BTreeMap<String, Node>,
        file: Option<(u64, u64)>,
    }

    /// The low 32 bits, big-endian.
    fn be32(v: u64) -> [u8; 4] {
        u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0).to_be_bytes()
    }

    /// The frame header as libzstd writes it for a 64 KiB block (`ZSTD_compress`, the content
    /// size known): single segment, so the window is the 64 KiB content size. `ruzstd` writes
    /// a window descriptor instead of the content size: the descriptor byte keeps only its
    /// checksum flag, gains the single-segment flag and a 2-byte content size (65536 - 256).
    fn single_segment(frame: &[u8]) -> Vec<u8> {
        assert_eq!(
            frame[4] & 0xE3,
            0,
            "no content size, single segment or dictionary"
        );
        let mut out = frame[..4].to_vec();
        out.push(0x40 | 0x20 | (frame[4] & 0x04));
        out.extend_from_slice(&u16::try_from(BLOCK - 256).unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&frame[6..]);
        out
    }

    /// Data blocks (zstd unless that isn't smaller, as `StoreBlock`) and their offset records.
    fn blocks(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut out, mut records) = (Vec::new(), Vec::new());
        for (i, block) in data.chunks(BLOCK).enumerate() {
            let packed = single_segment(&ruzstd::encoding::compress_to_vec(
                block,
                ruzstd::encoding::CompressionLevel::Fastest,
            ));
            let stored: &[u8] = if packed.len() < BLOCK { &packed } else { block };
            if i % 16 == 0 {
                records.extend_from_slice(&(out.len() as u64).to_be_bytes());
                records.extend_from_slice(&[0; 32]);
            }
            let at = records.len() - 32 + (i % 16) * 2;
            records[at..at + 2].copy_from_slice(&be32(stored.len() as u64 - 1)[2..]);
            out.extend_from_slice(stored);
        }
        (out, records)
    }

    /// The name table and the tree, breadth-first: root at 0 (name `0x7FFFFFFF`), each
    /// folder's children contiguous and sorted.
    fn tree(root: &Node) -> (Vec<u8>, Vec<u8>) {
        let (mut names, mut tree) = (Vec::new(), Vec::new());
        let mut queue: Vec<(u64, &Node)> = vec![(0x7FFF_FFFF, root)];
        let mut i = 0;
        while let Some(&(name, node)) = queue.get(i) {
            if let Some((off, size)) = node.file {
                tree.extend_from_slice(&be32(name | 0x8000_0000));
                tree.extend_from_slice(&be32(off));
                tree.extend_from_slice(&be32(size));
                tree.extend_from_slice(&be32(
                    ((off >> 32) & 0xFFFF) | ((size >> 16) & 0xFFFF_0000),
                ));
            } else {
                tree.extend_from_slice(&be32(name));
                tree.extend_from_slice(&be32(queue.len() as u64));
                tree.extend_from_slice(&be32(node.children.len() as u64));
                tree.extend_from_slice(&[0; 4]);
                for (n, child) in &node.children {
                    let at = names.len() as u64;
                    names.push(u8::try_from(n.len() & 0x7F).unwrap_or(0));
                    names.extend_from_slice(n.as_bytes());
                    queue.push((at, child));
                }
            }
            i += 1;
        }
        (names, tree)
    }

    /// A test-only `ZArchive` writer following `zarchivewriter.cpp`: file data in 64 KiB blocks
    /// (the last padded with zeros), offset records, the name table (names under 128 bytes),
    /// the tree, then the footer (the hash left zero: readers don't check it). Path parts are
    /// lowercased.
    #[must_use]
    pub fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut data = Vec::new();
        let mut root = Node::default();
        for (path, bytes) in files {
            let mut node = &mut root;
            for part in path.split('/') {
                node = node.children.entry(part.to_ascii_lowercase()).or_default();
            }
            node.file = Some((data.len() as u64, bytes.len() as u64));
            data.extend_from_slice(bytes);
        }
        data.resize(data.len().div_ceil(BLOCK).max(1) * BLOCK, 0);
        let (mut out, records) = blocks(&data);
        let mut sections = vec![(0u64, out.len() as u64)];
        out.resize(out.len().div_ceil(8) * 8, 0);
        let (names, tree) = tree(&root);
        for part in [records, names, tree] {
            sections.push((out.len() as u64, part.len() as u64));
            out.extend_from_slice(&part);
        }
        let end = out.len() as u64;
        sections.extend([(end, 0), (end, 0)]);
        for (off, size) in sections {
            out.extend_from_slice(&off.to_be_bytes());
            out.extend_from_slice(&size.to_be_bytes());
        }
        out.extend_from_slice(&[0; 32]);
        let total = out.len() as u64 + 16;
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(&VERSION_1.to_be_bytes());
        out.extend_from_slice(&MAGIC.to_be_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::testing::build;
    use super::*;

    fn reader(file: &[u8]) -> impl FnMut(u64, usize) -> Option<Vec<u8>> + '_ {
        move |at, len| {
            let at = usize::try_from(at).ok()?;
            file.get(at..at.checked_add(len)?).map(<[u8]>::to_vec)
        }
    }

    fn meta_of(file: &[u8]) -> Option<TitleMeta> {
        title_meta(
            file.len() as u64,
            &mut reader(file),
            "meta/meta.xml",
            Some("code/app.xml"),
        )
    }

    const META: &[u8] = b"<menu><title_id>0005000010172600</title_id></menu>";

    #[test]
    fn finds_meta_xml_in_the_title_folder() {
        let filler = vec![7u8; 150_000];
        let f = build(&[
            ("0000000000000000_v0/code/app.xml", b"<app/>"),
            ("0000000000000000_v0/content/big.bin", &filler),
            ("0000000000000000_v0/meta/meta.xml", META),
        ]);
        assert_eq!(
            meta_of(&f),
            Some(TitleMeta {
                folder_id: 0,
                meta: META.to_vec(),
                app: Some(b"<app/>".to_vec()),
            })
        );
    }

    #[test]
    fn a_file_across_blocks_is_read_whole_from_compressed_and_raw_blocks() {
        // Random bytes don't compress: those blocks are stored raw.
        let mut seed: u64 = 1;
        let noise: Vec<u8> = (0..BLOCK + 300)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (seed >> 56) as u8
            })
            .collect();
        let mut meta = META.to_vec();
        meta.extend(std::iter::repeat_n(b' ', 2 * BLOCK));
        let f = build(&[
            ("0005000010172600_v0/a.bin", &noise),
            ("0005000010172600_v0/meta/meta.xml", &meta),
        ]);
        let got = meta_of(&f).unwrap();
        assert_eq!(got.folder_id, 0x0005_0000_1017_2600);
        assert_eq!(got.meta, meta);
        assert_eq!(got.app, None, "no app.xml in this one");
    }

    #[test]
    fn the_base_title_is_preferred_over_an_update() {
        let f = build(&[
            ("0005000e10172600_v33/meta/meta.xml", b"update"),
            ("0005000010172600_v0/meta/meta.xml", b"base"),
            ("notatitle/meta/meta.xml", b"no"),
        ]);
        assert_eq!(meta_of(&f).unwrap().meta, b"base");
        let f = build(&[("0005000e10172600_v33/meta/meta.xml", b"update")]);
        assert_eq!(meta_of(&f).unwrap().meta, b"update");
        let f = build(&[("notatitle/meta/meta.xml", b"no")]);
        assert_eq!(meta_of(&f), None);
    }

    #[test]
    fn a_meta_xml_over_the_cap_is_refused() {
        let big = vec![b' '; usize::try_from(MAX_FILE).unwrap() + 1];
        let f = build(&[("0005000010172600_v0/meta/meta.xml", &big)]);
        assert_eq!(meta_of(&f), None);
    }

    /// Every read's (offset, length), and the title found.
    fn reads_of(file: &[u8]) -> (Option<TitleMeta>, Vec<(u64, usize)>) {
        let mut log = Vec::new();
        let mut inner = reader(file);
        let got = title_meta(
            file.len() as u64,
            &mut |at, len| {
                log.push((at, len));
                inner(at, len)
            },
            "meta/meta.xml",
            Some("code/app.xml"),
        );
        (got, log)
    }

    #[test]
    fn long_names_are_never_read() {
        const LONG: usize = 120;
        let long_name =
            |prefix: &str, i: usize| format!("{prefix}{i:0>w$}", w = LONG - prefix.len());
        let roots: Vec<String> = (0..100)
            .map(|i| format!("{}/f", long_name("a", i)))
            .collect();
        let metas: Vec<String> = (0..100)
            .map(|i| format!("0005000010172600_v0/meta/{}", long_name("a", i)))
            .collect();
        let mut files: Vec<(&str, &[u8])> = vec![("0005000010172600_v0/meta/meta.xml", META)];
        files.extend(roots.iter().chain(&metas).map(|p| (p.as_str(), &b"x"[..])));
        let f = build(&files);
        let (got, log) = reads_of(&f);
        assert_eq!(got.unwrap().meta, META);
        assert!(
            log.iter().all(|&(_, len)| len != LONG),
            "a long name was read"
        );
        let total: usize = log.iter().map(|&(_, len)| len).sum();
        assert!(
            log.len() <= MAX_READS as usize && total < 64 * 1024,
            "{total}"
        );
    }

    #[test]
    fn many_title_folders_stop_at_the_cap() {
        let paths: Vec<String> = (0..4096).map(|i| format!("{i:016x}_v0/x")).collect();
        let files: Vec<(&str, &[u8])> = paths.iter().map(|p| (p.as_str(), &b"x"[..])).collect();
        let (got, log) = reads_of(&build(&files));
        assert_eq!(got, None);
        // The root walk stops at 16 title folders; each one costs a handful of reads.
        assert!(log.len() < 200, "{}", log.len());
    }

    #[test]
    fn a_hostile_root_runs_out_of_budget() {
        // 4096 folders that aren't titles, then the title, past the budget.
        let paths: Vec<String> = (0..4096).map(|i| format!("0000-{i:04}/x")).collect();
        let mut files: Vec<(&str, &[u8])> = paths.iter().map(|p| (p.as_str(), &b"x"[..])).collect();
        files.push(("0005000010172600_v0/meta/meta.xml", META));
        let (got, log) = reads_of(&build(&files));
        assert_eq!(got, None);
        assert_eq!(log.len(), MAX_READS as usize);
        let total: usize = log.iter().map(|&(_, len)| len).sum();
        assert!(total as u64 <= MAX_READ_BYTES);
    }

    #[test]
    fn a_file_over_many_blocks_reads_each_record_once() {
        let mut meta = META.to_vec();
        meta.extend(std::iter::repeat_n(b' ', 10 * BLOCK));
        let f = build(&[("0005000010172600_v0/meta/meta.xml", &meta)]);
        let (got, log) = reads_of(&f);
        assert_eq!(got.unwrap().meta, meta);
        let records = log
            .iter()
            .filter(|&&(_, len)| len as u64 == RECORD_LEN)
            .count();
        assert_eq!(records, 1);
    }

    #[test]
    fn title_folders_follow_the_shape() {
        assert_eq!(
            title_folder(b"0005000010172600_v0"),
            Some(0x0005_0000_1017_2600)
        );
        assert_eq!(title_folder(b"0000000000000000_v12"), Some(0));
        for bad in [
            &b"0005000010172600"[..],
            b"0005000010172600_v",
            b"000500001017260_v0",
            b"0005000010172600_vx",
            b"000500001017260g_v0",
            b"",
        ] {
            assert_eq!(title_folder(bad), None);
        }
    }

    #[test]
    fn footer_checks_refuse_bad_archives() {
        let good = build(&[("0005000010172600_v0/meta/meta.xml", META)]);
        let len = good.len();
        let foot = len - FOOTER_LEN;
        let patch = |at: usize, bytes: &[u8]| {
            let mut f = good.clone();
            f[at..at + bytes.len()].copy_from_slice(bytes);
            f
        };
        for bad in [
            patch(len - 4, &0u32.to_be_bytes()),
            patch(len - 8, &0u32.to_be_bytes()),
            patch(len - 16, &(len as u64 + 1).to_be_bytes()),
            // Each section's size pushed past the end of the file.
            patch(foot + 8, &u64::MAX.to_be_bytes()),
            patch(foot + 24, &(len as u64).to_be_bytes()),
            patch(foot + 40, &u64::MAX.to_be_bytes()),
            patch(foot + 56, &3u64.to_be_bytes()),
            patch(foot + 16, &u64::MAX.to_be_bytes()),
        ] {
            assert_eq!(meta_of(&bad), None);
        }
        assert_eq!(meta_of(&good[..FOOTER_LEN]), None);
        assert_eq!(meta_of(&[]), None);
    }

    #[test]
    fn truncated_archives_never_panic_or_read_out_of_range() {
        let good = build(&[
            ("0005000010172600_v0/meta/meta.xml", META),
            ("0005000010172600_v0/code/app.xml", b"<app/>"),
        ]);
        for cut in 0..good.len() {
            assert_eq!(meta_of(&good[..cut]), None, "{cut}");
            // The tail only, as if the start were missing: the footer's total size is wrong.
            assert_eq!(meta_of(&good[cut.max(1)..]), None, "{cut}");
        }
    }

    #[test]
    fn random_and_mutated_bytes_never_panic() {
        let mut seed: u64 = 0xA076_1D64_78BD_642F;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let good = build(&[
            ("0005000010172600_v0/meta/meta.xml", META),
            ("0005000010172600_v0/code/app.xml", b"<app/>"),
        ]);
        let tail = good.len() - FOOTER_LEN - 200;
        for _ in 0..3_000 {
            let len = usize::try_from(next() % 400).unwrap_or(0);
            let random: Vec<u8> = (0..len).map(|_| next().to_le_bytes()[0]).collect();
            let _ = meta_of(&random);
            let mut mutated = good.clone();
            for _ in 0..3 {
                // Mostly the metadata at the end; sometimes the compressed block.
                let span = if next() % 4 == 0 {
                    good.len()
                } else {
                    good.len() - tail
                };
                let at = good.len() - 1 - usize::try_from(next() % span as u64).unwrap_or(0);
                mutated[at] = next().to_le_bytes()[0];
            }
            if let Some(m) = meta_of(&mutated) {
                assert!(m.meta.len() as u64 <= MAX_FILE);
            }
        }
    }
}
