//! Installed games: the folders an emulator lists and the games found in them
//! (emulator-profiles §Game discovery). Read-only; everything read here is untrusted data (B2).

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use lemusync_api::{API_VERSION, GameInfo, GameSource, GamesReport};
use lemusync_core::game_ref::owner;
use lemusync_core::gc_disc;
use lemusync_core::ini::Ini;
use lemusync_core::profile::{GameDirs, GameFiles, GameScan, Games};

use crate::profiles::{bundled, read_bounded, resolve};
use crate::{Engine, EngineError, grants};

/// Entries looked at per folder; a game folder with more isn't a game folder.
pub const MAX_ENTRIES: usize = 5_000;
/// Characters of a game name kept.
pub const MAX_NAME_CHARS: usize = 200;
/// Game folders read from the emulator's config.
const MAX_DIRS: usize = 256;
/// Folder levels below a game folder a recursive file scan enters.
pub const MAX_DEPTH: usize = 4;
/// Entries a recursive file scan looks at in total, over every level.
pub const MAX_SCAN_ENTRIES: usize = 50_000;

/// How long a built catalog answers name and game lookups ([`Engine::catalog`]).
pub const CATALOG_MAX_AGE: Duration = Duration::from_secs(60);

/// The emulators whose catalog games own their save streams by key prefix
/// (`[games] stream_prefix`), from the bundled profiles. The engine loads no other profiles
/// (no user profile folder exists yet), so this is the set every command sees; read it from
/// the loaded set once user profiles land.
fn prefix_emulators() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        bundled()
            .unwrap_or_default()
            .into_iter()
            .filter(lemusync_core::profile::Profile::stream_prefix)
            .map(|p| p.id)
            .collect()
    })
}

/// True when `emulator`'s catalog games own every save stream whose key starts with
/// `<game key>-` (Dolphin, D55).
#[must_use]
pub fn stream_prefix(emulator: &str) -> bool {
    prefix_emulators().iter().any(|e| e == emulator)
}

/// One game found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub key: String,
    pub name: Option<String>,
    pub path: PathBuf,
    /// The disc number (0 for the first disc, and for anything that isn't a disc image).
    pub disc: u8,
}

/// A game key as `config` accepts it: 1–64 of `[a-z0-9_-]`.
#[must_use]
pub fn valid_key(key: &str) -> bool {
    (1..=64).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

/// Control characters and the invisible format characters that reorder or hide text
/// (bidi overrides and isolates, zero-width, BOM) turned into spaces, trimmed, capped.
/// `None` when nothing is left.
#[must_use]
pub fn clean_name(raw: &str) -> Option<String> {
    let hidden = |c: char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}' | '\u{061C}');
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() || hidden(c) { ' ' } else { c })
        .collect();
    let name: String = clean.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end().to_owned();
    (!name.is_empty()).then_some(name)
}

/// An absolute path without `..` or control characters.
#[must_use]
pub fn usable_dir(path: &Path) -> bool {
    path.is_absolute()
        && !path.to_string_lossy().chars().any(char::is_control)
        && !path.components().any(|c| matches!(c, Component::ParentDir))
}

/// Parses untrusted XML. `roxmltree` rejects a `DOCTYPE` by default, so no entity expansion.
fn parse(text: &str) -> Option<roxmltree::Document<'_>> {
    roxmltree::Document::parse(text).ok()
}

/// The texts of every element at `key` (`root/child/leaf`; the leaf may repeat).
fn texts(doc: &roxmltree::Document<'_>, key: &str) -> Vec<String> {
    let mut parts = key.split('/');
    let root = doc.root_element();
    if parts.next() != Some(root.tag_name().name()) {
        return Vec::new();
    }
    let parts: Vec<&str> = parts.collect();
    let Some((leaf, path)) = parts.split_last() else {
        return root.text().map(str::to_owned).into_iter().collect();
    };
    let mut node = root;
    for part in path {
        let Some(n) = node.children().find(|n| n.has_tag_name(*part)) else {
            return Vec::new();
        };
        node = n;
    }
    node.children()
        .filter(|n| n.has_tag_name(*leaf))
        .map(|n| n.text().unwrap_or("").trim().to_owned())
        .collect()
}

/// A regular file below `dir` at relative `rel`, with no symlink on the way.
fn plain_file(dir: &Path, rel: &str) -> Option<PathBuf> {
    let mut path = dir.to_path_buf();
    for part in rel.split('/') {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if meta.file_type().is_symlink() {
            return None;
        }
    }
    std::fs::symlink_metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|_| path)
}

/// The game folders an emulator's config lists, and whether it scans them recursively.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ListedDirs {
    pub dirs: Vec<PathBuf>,
    pub recursive: bool,
}

/// The game folders listed in the emulator's config (`games.dirs`), read only when granted.
pub fn emulator_dirs(
    dirs: &GameDirs,
    config_dir: &Path,
    granted: &dyn Fn(&Path) -> bool,
) -> ListedDirs {
    let file = config_dir.join(&dirs.file);
    if !granted(&file) {
        return ListedDirs::default();
    }
    let Some(text) = plain_file(config_dir, &dirs.file).and_then(|f| read_bounded(&f)) else {
        return ListedDirs::default();
    };
    let (found, recursive) = if dirs.is_ini() {
        ini_dirs(dirs, &text)
    } else {
        let Some(doc) = parse(&text) else {
            return ListedDirs::default();
        };
        (texts(&doc, &dirs.key), false)
    };
    ListedDirs {
        dirs: found
            .into_iter()
            .map(PathBuf::from)
            .filter(|p| usable_dir(p))
            .take(MAX_DIRS)
            .collect(),
        recursive,
    }
}

/// INI `games.dirs`: `<prefix>0` … `<prefix><count - 1>` in the key's section, empty values
/// skipped (Dolphin `GetIsoPaths`), and the `recursive` flag (default false).
fn ini_dirs(rule: &GameDirs, text: &str) -> (Vec<String>, bool) {
    let Some(ini) = Ini::parse(text) else {
        return (Vec::new(), false);
    };
    let recursive = rule
        .recursive
        .as_deref()
        .and_then(|k| k.split_once('/'))
        .and_then(|(s, k)| ini.get_bool(s, k))
        .unwrap_or(false);
    let count = rule
        .count
        .as_deref()
        .and_then(|k| k.split_once('/'))
        .and_then(|(s, k)| ini.get_count(s, k))
        .unwrap_or(0)
        .min(MAX_DIRS as u64);
    let Some((section, prefix)) = rule.key.split_once('/') else {
        return (Vec::new(), recursive);
    };
    let dirs = (0..count)
        .filter_map(|i| ini.get(section, &format!("{prefix}{i}")))
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
        .collect();
    (dirs, recursive)
}

/// `name` ends with one of `suffixes`, ASCII case ignored (Dolphin `DoFileSearch`).
fn has_suffix(name: &std::ffi::OsStr, suffixes: &[String]) -> bool {
    let name = name.as_encoded_bytes();
    suffixes.iter().any(|s| {
        name.len() > s.len() && name[name.len() - s.len()..].eq_ignore_ascii_case(s.as_bytes())
    })
}

/// At most `len` bytes of `file` from `offset`.
fn read_upto(file: &mut std::fs::File, offset: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut out = Vec::with_capacity(len);
    file.take(len as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

/// Opens `path` for reading only if it is a regular file, checked on the open handle so a
/// file swapped for a symlink or a FIFO after the folder listing is never followed or waited
/// on (B2). Unix: `O_NOFOLLOW | O_NONBLOCK`, then `fstat`. Elsewhere: `lstat`, then open.
#[cfg(unix)]
fn open_plain(path: &Path) -> Option<std::fs::File> {
    use rustix::fs::{Mode, OFlags};
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let file = std::fs::File::from(fd);
    file.metadata().ok()?.is_file().then_some(file)
}

#[cfg(not(unix))]
fn open_plain(path: &Path) -> Option<std::fs::File> {
    std::fs::symlink_metadata(path)
        .ok()?
        .is_file()
        .then_some(())?;
    let file = std::fs::File::open(path).ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// The game in one disc image: at most [`gc_disc::PROBE_LEN`] bytes at 0, plus
/// [`gc_disc::HEADER_LEN`] at 0x8000 for a CISO. Anything but a regular file is skipped.
fn disc_in(path: &Path) -> Option<Found> {
    let mut file = open_plain(path)?;
    let probe = read_upto(&mut file, 0, gc_disc::PROBE_LEN)?;
    let disc = gc_disc::identify(&probe, |at| read_upto(&mut file, at, gc_disc::HEADER_LEN))?;
    let key = gc_disc::catalog_key(&disc.id).filter(|k| valid_key(k))?;
    Some(Found {
        key,
        name: disc.name.as_deref().and_then(clean_name),
        path: path.to_path_buf(),
        disc: disc.disc,
    })
}

/// Game files in `dir` (`games.files`): regular files with a listed suffix, read by the
/// profile's reader. With `recursive`, folders down to [`MAX_DEPTH`] levels, at most
/// [`MAX_ENTRIES`] entries per folder and [`MAX_SCAN_ENTRIES`] in all (entries that could be
/// read; the scan ends as soon as the total is spent). Symlinks are never followed. One entry
/// per key: the lowest disc, then the first path.
#[must_use]
pub fn scan_files(rule: &GameFiles, dir: &Path, recursive: bool) -> Vec<Found> {
    if !usable_dir(dir) {
        return Vec::new();
    }
    let mut hits: Vec<Found> = Vec::new();
    let mut budget = MAX_SCAN_ENTRIES;
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    'scan: while let Some((folder, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten().take(MAX_ENTRIES) {
            if budget == 0 {
                break 'scan;
            }
            budget -= 1;
            // `DirEntry::file_type` does not follow a symlink: a link is neither file nor dir.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && recursive && depth < MAX_DEPTH {
                stack.push((entry.path(), depth + 1));
            } else if kind.is_file()
                && has_suffix(&entry.file_name(), &rule.suffixes)
                && let Some(hit) = disc_in(&entry.path())
            {
                hits.push(hit);
            }
        }
    }
    hits.sort_by(|a, b| (&a.key, a.disc, &a.path).cmp(&(&b.key, b.disc, &b.path)));
    hits.dedup_by(|b, a| a.key == b.key);
    hits
}

/// Every game one folder holds under the profile's `[games]` rules.
fn found_in(rules: &Games, dir: &Path, recursive: bool) -> Vec<Found> {
    let mut out = Vec::new();
    if let Some(scan) = &rules.scan {
        out.extend(scan_dir(scan, dir));
    }
    if let Some(files) = &rules.files {
        out.extend(scan_files(files, dir, recursive));
    }
    out
}

/// The game in `dir` itself, if `dir` holds the marker.
fn game_in(scan: &GameScan, dir: &Path) -> Option<Found> {
    let text = read_bounded(&plain_file(dir, &scan.marker)?)?;
    let doc = parse(&text)?;
    let raw = texts(&doc, &scan.key).into_iter().next()?;
    let raw = raw.trim().to_ascii_lowercase();
    let key = match scan.key_last {
        Some(n) if raw.len() >= n => raw.get(raw.len() - n..)?.to_owned(),
        Some(_) => return None,
        None => raw,
    };
    if !valid_key(&key) {
        return None;
    }
    let name = texts(&doc, &scan.name)
        .into_iter()
        .next()
        .and_then(|n| clean_name(&n));
    Some(Found {
        key,
        name,
        path: dir.to_path_buf(),
        disc: 0,
    })
}

/// Games in `dir` and in its direct subfolders (exactly one level), at most `MAX_ENTRIES`
/// entries looked at. Symlinked subfolders are skipped, so the scan never leaves `dir`.
#[must_use]
pub fn scan_dir(scan: &GameScan, dir: &Path) -> Vec<Found> {
    if !usable_dir(dir) {
        return Vec::new();
    }
    let mut out: Vec<Found> = game_in(scan, dir).into_iter().collect();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten().take(MAX_ENTRIES) {
        if entry.file_type().is_ok_and(|t| t.is_dir())
            && let Some(found) = game_in(scan, &entry.path())
        {
            out.push(found);
        }
    }
    out.sort_by(|a, b| (&a.key, &a.path).cmp(&(&b.key, &b.path)));
    out
}

/// One installed game: a merge of every source that knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameEntry {
    pub emulator: String,
    pub key: String,
    pub name: Option<String>,
    pub path: Option<PathBuf>,
    pub source: GameSource,
}

/// The last catalog built, reused by name and game lookups while it is still current.
pub(crate) struct CatalogCache {
    generation: u64,
    built: Instant,
    /// Modification times of every folder scanned and every emulator config read.
    stamps: Vec<(PathBuf, Option<SystemTime>)>,
    games: Arc<Vec<GameEntry>>,
}

fn stamp(path: &Path) -> Option<SystemTime> {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
}

impl CatalogCache {
    fn current(&self, generation: u64) -> bool {
        self.generation == generation
            && self.built.elapsed() < CATALOG_MAX_AGE
            && self.stamps.iter().all(|(p, t)| stamp(p) == *t)
    }
}

impl Engine {
    /// Every game this device knows, by emulator then key, read fresh from disk (and kept as
    /// the cached catalog). Local and offline: config.toml, the emulator's granted config, and
    /// metadata files in game folders; nothing is written.
    /// Path precedence: the user's `games.<key>`, then the emulator's folders, then `game_dirs`;
    /// within one of them the lowest disc, then the first folder, wins.
    ///
    /// # Errors
    /// `Config` for an invalid bundled profile.
    pub fn games(&self) -> Result<Vec<GameEntry>, EngineError> {
        let games = self.build_catalog()?;
        Ok(games.as_ref().clone())
    }

    /// The catalog for lookups (names, launch, play, game references): the last one built
    /// while the config is unchanged, it is younger than [`CATALOG_MAX_AGE`] and no scanned
    /// folder or emulator config changed its modification time; else built again. So one
    /// command reads the disk once.
    ///
    /// # Errors
    /// As [`Engine::games`].
    pub(crate) fn catalog(&self) -> Result<Arc<Vec<GameEntry>>, EngineError> {
        let generation = self.catalog_generation.load(Ordering::Acquire);
        if let Some(c) = self
            .catalog_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|c| c.current(generation))
        {
            return Ok(Arc::clone(&c.games));
        }
        self.build_catalog()
    }

    /// The catalog to find `game` of `emulator` in: [`Engine::catalog`], read again once when
    /// the game is missing or its path no longer exists. Only top folders' modification times
    /// are watched, so a disc just added in a subfolder would otherwise wait for
    /// [`CATALOG_MAX_AGE`].
    ///
    /// # Errors
    /// As [`Engine::games`].
    pub(crate) fn catalog_for(
        &self,
        emulator: &str,
        game: &str,
    ) -> Result<Arc<Vec<GameEntry>>, EngineError> {
        let games = self.catalog()?;
        let found = catalog_entry(&games, emulator, game)
            .is_some_and(|g| g.path.as_deref().is_some_and(Path::exists));
        if found {
            return Ok(games);
        }
        self.refresh_games();
        self.catalog()
    }

    /// Drops the cached catalog and bumps its generation: the next lookup reads the disk
    /// again, and a build that started earlier isn't kept. Called on every config write,
    /// `scan`, and after each sync; callers that know the games changed call it too.
    pub fn refresh_games(&self) {
        let mut cache = self
            .catalog_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.catalog_generation.fetch_add(1, Ordering::AcqRel);
        *cache = None;
    }

    /// The config changed: the cached catalog is dropped.
    pub(crate) fn config_changed(&self) {
        self.refresh_games();
    }

    /// How many times the catalog was read from disk (tests).
    #[cfg(test)]
    pub(crate) fn catalog_builds(&self) -> u64 {
        self.catalog_builds.load(Ordering::Relaxed)
    }

    fn build_catalog(&self) -> Result<Arc<Vec<GameEntry>>, EngineError> {
        self.build_catalog_at(self.catalog_generation.load(Ordering::Acquire))
    }

    /// Builds the catalog; caches it only if no refresh happened since `generation` was read.
    fn build_catalog_at(&self, generation: u64) -> Result<Arc<Vec<GameEntry>>, EngineError> {
        self.catalog_builds.fetch_add(1, Ordering::Relaxed);
        let mut watched: Vec<PathBuf> = Vec::new();
        let grants = self.config.grants.clone();
        let granted = move |p: &Path| grants::is_granted(&grants, p);
        let mut out = Vec::new();
        for profile in bundled()? {
            let settings = self.config.emulators.get(&profile.id);
            let mut merged: BTreeMap<String, (GameEntry, u8)> = BTreeMap::new();
            let mut add = |found: Found, source: GameSource| {
                let (e, disc) = merged.entry(found.key.clone()).or_insert_with(|| {
                    (
                        GameEntry {
                            emulator: profile.id.clone(),
                            key: found.key.clone(),
                            name: None,
                            path: None,
                            source,
                        },
                        u8::MAX,
                    )
                });
                // The first name found is kept. A later source wins the path; within one
                // source the lowest disc, then the first folder.
                e.name = e.name.take().or(found.name);
                if e.path.is_none() || e.source != source || found.disc < *disc {
                    e.path = Some(found.path);
                    e.source = source;
                    *disc = found.disc;
                }
            };
            if let Some(rules) = &profile.games {
                // The user's own folders: one level (files directly in them for `files`).
                for dir in settings.map(|s| s.game_dirs.as_slice()).unwrap_or_default() {
                    watched.push(dir.clone());
                    for found in found_in(rules, dir, false) {
                        add(found, GameSource::Scan);
                    }
                }
                let override_root = settings.and_then(|s| s.root.as_deref());
                if let (Some(listed), Some(install)) = (
                    &rules.dirs,
                    resolve(&profile, &self.env.locations, override_root, &granted)?,
                ) {
                    watched.push(install.config_dir.join(&listed.file));
                    let listed = emulator_dirs(listed, &install.config_dir, &granted);
                    for dir in &listed.dirs {
                        watched.push(dir.clone());
                        for found in found_in(rules, dir, listed.recursive) {
                            add(found, GameSource::Emulator);
                        }
                    }
                }
            }
            for (key, path) in settings.map(|s| &s.games).into_iter().flatten() {
                let key = key.to_ascii_lowercase();
                if valid_key(&key) {
                    add(
                        Found {
                            key,
                            name: None,
                            path: path.clone(),
                            disc: 0,
                        },
                        GameSource::Config,
                    );
                }
            }
            out.extend(merged.into_values().map(|(e, _)| e));
        }
        let games = Arc::new(out);
        let stamps = watched.into_iter().map(|p| {
            let t = stamp(&p);
            (p, t)
        });
        let mut cache = self
            .catalog_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // Checked under the lock `refresh_games` bumps it under: a stale build is not kept.
        if self.catalog_generation.load(Ordering::Acquire) == generation {
            *cache = Some(CatalogCache {
                generation,
                built: Instant::now(),
                stamps: stamps.collect(),
                games: Arc::clone(&games),
            });
        }
        Ok(games)
    }

    /// `lemusync games`.
    ///
    /// # Errors
    /// As [`Engine::games`].
    pub fn games_report(&self) -> Result<GamesReport, EngineError> {
        Ok(GamesReport {
            api_version: API_VERSION,
            games: self
                .games()?
                .into_iter()
                .map(|g| {
                    let target = format!("{}/{}", g.emulator, g.key);
                    let name = self.display_name(&g.emulator, &g.key, g.name);
                    GameInfo {
                        aliases: self
                            .config
                            .aliases
                            .iter()
                            .filter(|(_, t)| **t == target)
                            .map(|(a, _)| a.clone())
                            .collect(),
                        emulator: g.emulator,
                        key: g.key,
                        name,
                        path: g.path.map(|p| p.display().to_string()),
                        source: g.source,
                    }
                })
                .collect(),
        })
    }

    /// Names of the games this device knows, by (emulator, key); a custom name wins (D54).
    /// Only custom names when the catalog can't be read: names are cosmetic and never fail a
    /// command.
    #[must_use]
    pub fn game_names(&self) -> BTreeMap<(String, String), String> {
        self.with_custom_names(
            self.catalog()
                .unwrap_or_default()
                .iter()
                .filter_map(|g| Some(((g.emulator.clone(), g.key.clone()), g.name.clone()?)))
                .collect(),
        )
    }

    /// The name of one game, when known. The key is matched in any case (catalog keys are
    /// lowercase; stream keys come from the repo as written).
    #[must_use]
    pub fn game_name(&self, emulator: &str, game: &str) -> Option<String> {
        name_in(&self.game_names(), emulator, game)
    }
}

/// The name of the catalog game that owns `game` (`game_ref::owner`: the same key in any case,
/// or for a `stream_prefix` emulator the game whose key prefixes the stream key). For callers
/// that look up many.
#[must_use]
pub fn name_in(
    names: &BTreeMap<(String, String), String>,
    emulator: &str,
    game: &str,
) -> Option<String> {
    if let Some(n) = names.get(&(emulator.to_owned(), game.to_lowercase())) {
        return Some(n.clone());
    }
    if !stream_prefix(emulator) {
        return None;
    }
    let keys = names
        .range((emulator.to_owned(), String::new())..)
        .take_while(|((e, _), _)| e == emulator)
        .map(|((_, k), _)| k.as_str());
    let key = owner(keys, game, true)?;
    names.get(&(emulator.to_owned(), key.to_owned())).cloned()
}

/// The catalog game of `emulator` that owns the stream or key `game` ([`name_in`]'s rule).
#[must_use]
pub fn catalog_entry<'a>(
    games: &'a [GameEntry],
    emulator: &str,
    game: &str,
) -> Option<&'a GameEntry> {
    let keys = games
        .iter()
        .filter(|g| g.emulator == emulator)
        .map(|g| g.key.as_str());
    let key = owner(keys, game, stream_prefix(emulator))?;
    games
        .iter()
        .find(|g| g.emulator == emulator && g.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Locations;

    fn scan_rule() -> GameScan {
        GameScan {
            marker: "meta/meta.xml".into(),
            key: "menu/title_id".into(),
            key_last: Some(8),
            name: "menu/longname_en".into(),
        }
    }

    fn meta(dir: &Path, body: &str) {
        std::fs::create_dir_all(dir.join("meta")).unwrap();
        std::fs::write(dir.join("meta/meta.xml"), body).unwrap();
    }

    fn game(dir: &Path, id: &str, name: &str) {
        meta(
            dir,
            &format!(
                "<?xml version=\"1.0\"?><menu><title_id type=\"hexBinary\" length=\"8\">{id}</title_id><longname_en>{name}</longname_en></menu>"
            ),
        );
    }

    #[test]
    fn dirs_come_from_the_emulator_config_only_when_granted_and_absolute() {
        let dir = tempfile::tempdir().unwrap();
        let games = dir.path().join("games");
        std::fs::write(
            dir.path().join("settings.xml"),
            format!(
                "<content><GamePaths><Entry>{}</Entry><Entry>relative</Entry><Entry>/a/../b</Entry><Entry></Entry></GamePaths></content>",
                games.display()
            ),
        )
        .unwrap();
        let rule = xml_rule();
        assert_eq!(
            emulator_dirs(&rule, dir.path(), &|_| true),
            ListedDirs {
                dirs: vec![games],
                recursive: false
            }
        );
        assert_eq!(
            emulator_dirs(&rule, dir.path(), &|_| false),
            ListedDirs::default()
        );
    }

    fn xml_rule() -> GameDirs {
        GameDirs {
            file: "settings.xml".into(),
            format: None,
            key: "content/GamePaths/Entry".into(),
            count: None,
            recursive: None,
        }
    }

    fn ini_rule() -> GameDirs {
        crate::profiles::bundled()
            .unwrap()
            .remove(1)
            .games
            .unwrap()
            .dirs
            .unwrap()
    }

    #[test]
    fn ini_dirs_follow_the_count_skip_empty_values_and_read_the_recursive_flag() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("roms a");
        let b = dir.path().join("b");
        let ini = dir.path().join("Dolphin.ini");
        std::fs::write(
            &ini,
            format!(
                "[General]\r\nISOPaths = 4\r\nISOPath0 = {}\r\nISOPath1 = \r\nISOPath2 = relative\r\n\
                 ISOPath3 = {}\r\nISOPath4 = /beyond/the/count\r\nRecursiveISOPaths = True\r\n",
                a.display(),
                b.display()
            ),
        )
        .unwrap();
        let got = emulator_dirs(&ini_rule(), dir.path(), &|_| true);
        assert_eq!(got.dirs, vec![a.clone(), b]);
        assert!(got.recursive);
        std::fs::write(
            &ini,
            format!("[general]\nisopaths = 1\nisopath0 = {}\n", a.display()),
        )
        .unwrap();
        let got = emulator_dirs(&ini_rule(), dir.path(), &|_| true);
        assert_eq!(got.dirs, vec![a.clone()], "names match in any case");
        assert!(!got.recursive, "missing flag: Dolphin's default, false");
        std::fs::write(&ini, format!("[General]\nISOPath0 = {}\n", a.display())).unwrap();
        assert_eq!(
            emulator_dirs(&ini_rule(), dir.path(), &|_| true),
            ListedDirs::default(),
            "no count: no folders"
        );
        std::fs::write(
            &ini,
            format!(
                "[General]\nISOPaths = 99999999999\nISOPath0 = {}\n",
                a.display()
            ),
        )
        .unwrap();
        assert_eq!(
            emulator_dirs(&ini_rule(), dir.path(), &|_| true).dirs,
            vec![a]
        );
        assert_eq!(
            emulator_dirs(&ini_rule(), dir.path(), &|_| false),
            ListedDirs::default()
        );
        std::fs::write(
            &ini,
            format!("[General]\nISOPaths = 1\n{}", " ".repeat(1 << 20)),
        )
        .unwrap();
        assert_eq!(
            emulator_dirs(&ini_rule(), dir.path(), &|_| true),
            ListedDirs::default()
        );
    }

    /// A synthetic disc image: `prefix` bytes (a container header), then a disc header.
    fn disc(path: &Path, prefix: &[u8], id: &[u8], disc_no: u8, name: &str) {
        let mut h = vec![0u8; 0x80];
        h[..6].copy_from_slice(id);
        h[6] = disc_no;
        h[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        h[0x20..0x20 + name.len()].copy_from_slice(name.as_bytes());
        let mut f = prefix.to_vec();
        f.extend_from_slice(&h);
        f.resize(f.len() + 256, 0);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, f).unwrap();
    }

    fn rvz_prefix() -> Vec<u8> {
        let mut p = vec![0u8; 0x58];
        p[..4].copy_from_slice(b"RVZ\x01");
        p
    }

    fn files_rule() -> GameFiles {
        crate::profiles::bundled()
            .unwrap()
            .remove(1)
            .games
            .unwrap()
            .files
            .unwrap()
    }

    fn keys(found: &[Found]) -> Vec<(&str, Option<&str>, PathBuf)> {
        found
            .iter()
            .map(|f| (f.key.as_str(), f.name.as_deref(), f.path.clone()))
            .collect()
    }

    #[test]
    fn disc_images_of_every_container_are_found_by_suffix_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        disc(
            &d.join("Zelda.RVZ"),
            &rvz_prefix(),
            b"GZ2E01",
            0,
            "Zelda TP",
        );
        let mut wia = rvz_prefix();
        wia[..4].copy_from_slice(b"WIA\x01");
        disc(&d.join("sonic.wia"), &wia, b"GSAE8P", 0, "Sonic");
        disc(&d.join("melee.iso"), &[], b"GALE01", 0, "Melee");
        disc(&d.join("pikmin.nkit.iso"), &[], b"GPIE01", 0, "Pikmin");
        disc(&d.join("mario.gcm"), &[], b"GMSE01", 0, "Sunshine");
        let mut ciso = vec![0u8; 0x8000];
        ciso[..4].copy_from_slice(b"CISO");
        ciso[8] = 1;
        disc(&d.join("kart.ciso"), &ciso, b"GM4E01", 0, "Double Dash");
        // Not games: compressed .gcz, an unlisted suffix, a Wii disc, garbage, a folder.
        disc(&d.join("f-zero.gcz"), &[], b"GFZE01", 0, "F-Zero");
        disc(&d.join("notes.txt"), &[], b"GXXE01", 0, "x");
        let mut wii = vec![0u8; 0x80];
        wii[..6].copy_from_slice(b"RMGE01");
        wii[0x18..0x1C].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
        std::fs::write(d.join("galaxy.iso"), &wii).unwrap();
        std::fs::write(d.join("empty.iso"), b"").unwrap();
        std::fs::create_dir_all(d.join("folder.iso")).unwrap();
        let found = scan_files(&files_rule(), d, false);
        assert_eq!(
            keys(&found),
            [
                ("01-gale", Some("Melee"), d.join("melee.iso")),
                ("01-gm4e", Some("Double Dash"), d.join("kart.ciso")),
                ("01-gmse", Some("Sunshine"), d.join("mario.gcm")),
                ("01-gpie", Some("Pikmin"), d.join("pikmin.nkit.iso")),
                ("01-gz2e", Some("Zelda TP"), d.join("Zelda.RVZ")),
                ("8p-gsae", Some("Sonic"), d.join("sonic.wia")),
            ]
        );
        assert_eq!(
            scan_files(&files_rule(), Path::new("rel"), false),
            Vec::new()
        );
    }

    #[test]
    fn one_entry_per_game_the_first_disc_wins() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        disc(&d.join("a disc 2.iso"), &[], b"GXXE01", 1, "Two");
        disc(&d.join("b disc 1.iso"), &[], b"GXXE01", 0, "One");
        disc(&d.join("c copy.rvz"), &rvz_prefix(), b"GXXE01", 0, "Copy");
        let found = scan_files(&files_rule(), d, false);
        assert_eq!(
            keys(&found),
            [("01-gxxe", Some("One"), d.join("b disc 1.iso"))]
        );
    }

    #[test]
    fn recursion_only_when_asked_and_at_most_four_levels() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        disc(&d.join("top.iso"), &[], b"GAAE01", 0, "Top");
        disc(&d.join("1/2/3/4/four.iso"), &[], b"GBBE01", 0, "Four");
        disc(&d.join("1/2/3/4/5/five.iso"), &[], b"GCCE01", 0, "Five");
        let flat: Vec<String> = scan_files(&files_rule(), d, false)
            .into_iter()
            .map(|f| f.key)
            .collect();
        assert_eq!(flat, ["01-gaae"]);
        let deep: Vec<String> = scan_files(&files_rule(), d, true)
            .into_iter()
            .map(|f| f.key)
            .collect();
        assert_eq!(deep, ["01-gaae", "01-gbbe"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_file_scan_follows_no_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        disc(&outside.join("x.iso"), &[], b"GOUE01", 0, "Out");
        let roms = dir.path().join("roms");
        std::fs::create_dir_all(&roms).unwrap();
        std::os::unix::fs::symlink(outside.join("x.iso"), roms.join("link.iso")).unwrap();
        std::os::unix::fs::symlink(&outside, roms.join("linkdir")).unwrap();
        assert_eq!(scan_files(&files_rule(), &roms, true), Vec::new());
    }

    /// A FIFO named like a disc image: skipped by the scan, and never waited on even when it
    /// is opened directly (a file swapped after the folder listing).
    #[cfg(unix)]
    #[test]
    fn a_fifo_is_never_read_or_waited_on() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("x.iso");
        let made = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap();
        assert!(made.success());
        let (tx, rx) = std::sync::mpsc::channel();
        let (root, path) = (dir.path().to_path_buf(), fifo.clone());
        std::thread::spawn(move || {
            let direct = disc_in(&path);
            let scanned = scan_files(&files_rule(), &root, true);
            tx.send((direct, scanned)).unwrap();
        });
        let (direct, scanned) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("opening a FIFO must not block");
        assert_eq!(direct, None);
        assert_eq!(scanned, Vec::new());
    }

    #[test]
    fn across_folders_the_lowest_disc_wins_then_the_first_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        disc(&a.join("two.iso"), &[], b"GXXE01", 1, "Two");
        disc(&b.join("one.iso"), &[], b"GXXE01", 0, "One");
        disc(&a.join("p.iso"), &[], b"GPPE01", 0, "P");
        disc(&b.join("p.iso"), &[], b"GPPE01", 0, "P");
        let mut e = Engine::open(crate::tests::test_env(dir.path())).unwrap();
        e.config
            .emulators
            .entry("dolphin".into())
            .or_default()
            .game_dirs = vec![a.clone(), b.clone()];
        let games = e.games().unwrap();
        let path = |k: &str| games.iter().find(|g| g.key == k).unwrap().path.clone();
        assert_eq!(path("01-gxxe"), Some(b.join("one.iso")));
        assert_eq!(path("01-gppe"), Some(a.join("p.iso")));
    }

    #[test]
    fn lookups_reuse_the_catalog_until_the_config_changes() {
        let dir = tempfile::tempdir().unwrap();
        let listed = dir.path().join("listed");
        game(&listed.join("A"), "0005000010101C00", "Alpha");
        let mut e = cemu_engine(dir.path(), &listed);
        e.save_config().unwrap(); // `config_set` reloads the file: keep the grant in it.
        let before = e.catalog_builds();
        assert_eq!(e.game_name("cemu", "10101c00").as_deref(), Some("Alpha"));
        assert_eq!(e.game_name("cemu", "10101c00").as_deref(), Some("Alpha"));
        assert!(e.launch_argv("cemu", "10101c00", "80000001").is_err());
        assert_eq!(e.catalog_builds(), before + 1, "one scan for three lookups");
        // A config write invalidates it.
        e.config_set("emulators.cemu.exe", &["/usr/bin/cemu".into()])
            .unwrap();
        assert!(e.launch_argv("cemu", "10101c00", "80000001").is_ok());
        assert_eq!(e.catalog_builds(), before + 2);
        // So does an explicit refresh; `games()` always reads the disk.
        e.refresh_games();
        let _ = e.game_names();
        assert_eq!(e.catalog_builds(), before + 3);
        e.games().unwrap();
        assert_eq!(e.catalog_builds(), before + 4);
        let _ = e.game_names();
        assert_eq!(
            e.catalog_builds(),
            before + 4,
            "games() refreshed the cache"
        );
    }

    #[test]
    fn a_build_that_started_before_a_refresh_is_not_cached() {
        let dir = tempfile::tempdir().unwrap();
        let e = Engine::open(crate::tests::test_env(dir.path())).unwrap();
        let started = e.catalog_generation.load(Ordering::Acquire);
        e.refresh_games();
        e.build_catalog_at(started).unwrap();
        assert!(
            e.catalog_cache.lock().unwrap().is_none(),
            "stale build kept"
        );
        e.build_catalog().unwrap();
        assert!(e.catalog_cache.lock().unwrap().is_some());
    }

    #[test]
    fn a_doctype_or_an_oversized_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let rule = xml_rule();
        let file = dir.path().join("settings.xml");
        std::fs::write(
            &file,
            "<!DOCTYPE c [<!ENTITY x \"/etc\">]><content><GamePaths><Entry>&x;</Entry></GamePaths></content>",
        )
        .unwrap();
        assert_eq!(
            emulator_dirs(&rule, dir.path(), &|_| true),
            ListedDirs::default()
        );
        let pad = " ".repeat(1024 * 1024);
        std::fs::write(
            &file,
            format!("<content><GamePaths><Entry>/g</Entry></GamePaths>{pad}</content>"),
        )
        .unwrap();
        assert_eq!(
            emulator_dirs(&rule, dir.path(), &|_| true),
            ListedDirs::default()
        );
        let g = dir.path().join("g");
        meta(
            &g,
            "<!DOCTYPE menu><menu><title_id>0005000010101C00</title_id></menu>",
        );
        assert_eq!(scan_dir(&scan_rule(), dir.path()), Vec::<Found>::new());
    }

    #[test]
    fn scan_finds_unpacked_games_one_level_deep_with_name_and_folder() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("Game A");
        game(&a, "0005000010101C00", "  Game\tA\r\n ");
        std::fs::create_dir_all(a.join("code")).unwrap();
        std::fs::write(a.join("code/game.rpx"), b"").unwrap();
        let b = dir.path().join("B");
        game(&b, "00050000101DDD00", "");
        let deep = dir.path().join("C/inner");
        game(&deep, "00050000101EEE00", "Too deep");
        let found = scan_dir(&scan_rule(), dir.path());
        assert_eq!(
            found,
            vec![
                Found {
                    key: "10101c00".into(),
                    name: Some("Game A".into()),
                    path: a.clone(),
                    disc: 0,
                },
                Found {
                    key: "101ddd00".into(),
                    name: None,
                    path: b,
                    disc: 0,
                },
            ]
        );
        assert_eq!(scan_dir(&scan_rule(), &a).len(), 1, "the dir itself");
        assert_eq!(
            scan_dir(&scan_rule(), Path::new("relative")),
            Vec::<Found>::new()
        );
    }

    #[test]
    fn names_are_capped_and_bad_keys_dropped() {
        let dir = tempfile::tempdir().unwrap();
        game(
            &dir.path().join("a"),
            "0005000010101C00",
            &"n".repeat(1_000_000),
        );
        game(&dir.path().join("b"), "00050000../../x", "Bad");
        game(&dir.path().join("c"), "1C00", "Short");
        let found = scan_dir(&scan_rule(), dir.path());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.as_ref().unwrap().chars().count(), 200);
    }

    #[test]
    fn scan_stops_after_the_entry_cap() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..=MAX_ENTRIES {
            std::fs::create_dir(dir.path().join(format!("{i:05}"))).unwrap();
        }
        game(&dir.path().join("00000"), "0005000010101C00", "A");
        let n = scan_dir(&scan_rule(), dir.path()).len();
        assert!(n <= 1);
        // Every entry is a game: only MAX_ENTRIES are looked at.
        for i in 0..=MAX_ENTRIES {
            game(
                &dir.path().join(format!("{i:05}")),
                &format!("00050000{i:08x}"),
                "G",
            );
        }
        assert_eq!(scan_dir(&scan_rule(), dir.path()).len(), MAX_ENTRIES);
    }

    #[test]
    fn the_bundled_cemu_rule_reads_the_synthetic_fixture() {
        let profile = crate::profiles::bundled().unwrap().remove(0);
        let rule = profile.games.unwrap().scan.unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profiles/fixtures/cemu/games");
        let root = root.canonicalize().unwrap();
        let found = scan_dir(&rule, &root.join("games"));
        assert_eq!(
            found,
            vec![Found {
                key: "1fffff00".into(),
                name: Some("Synthetic Game".into()),
                // Joined part by part: under the `\\?\` prefix canonicalize gives on
                // Windows, `/` is not a separator.
                path: root.join("games").join("Synthetic Game"),
                disc: 0,
            }]
        );
    }

    /// A native Cemu install whose settings.xml lists `listed`, granted.
    fn cemu_engine(dir: &Path, listed: &Path) -> Engine {
        let mut e = Engine::open(crate::tests::test_env(dir)).unwrap();
        let loc = Locations::under(dir);
        std::fs::create_dir_all(loc.xdg_data.join("Cemu")).unwrap();
        let cfg = loc.xdg_config.join("Cemu");
        std::fs::create_dir_all(&cfg).unwrap();
        std::fs::write(
            cfg.join("settings.xml"),
            format!(
                "<content><GamePaths><Entry>{}</Entry></GamePaths></content>",
                listed.display()
            ),
        )
        .unwrap();
        e.config.grants.push(loc.home.canonicalize().unwrap());
        e
    }

    #[test]
    fn the_catalog_merges_sources_with_config_first() {
        let dir = tempfile::tempdir().unwrap();
        let listed = dir.path().join("listed");
        game(&listed.join("A"), "0005000010101C00", "Alpha");
        game(&listed.join("B"), "00050000101B0000", "Beta");
        let mine = dir.path().join("mine");
        game(&mine.join("A2"), "0005000010101C00", "Alpha (mine)");
        game(&mine.join("C"), "00050000101C0000", "Gamma");
        let mut e = cemu_engine(dir.path(), &listed);
        let s = e.config.emulators.entry("cemu".into()).or_default();
        s.game_dirs = vec![mine.clone()];
        s.games
            .insert("101B0000".into(), dir.path().join("override.wux"));
        let games = e.games().unwrap();
        let by = |k: &str| games.iter().find(|g| g.key == k).unwrap();
        assert_eq!(games.len(), 3);
        assert_eq!(by("10101c00").source, GameSource::Emulator);
        assert_eq!(
            by("10101c00").path.as_deref(),
            Some(listed.join("A").as_path())
        );
        assert_eq!(by("10101c00").name.as_deref(), Some("Alpha (mine)"));
        assert_eq!(by("101b0000").source, GameSource::Config);
        assert_eq!(
            by("101b0000").path.as_deref(),
            Some(dir.path().join("override.wux").as_path())
        );
        assert_eq!(by("101b0000").name.as_deref(), Some("Beta"));
        assert_eq!(by("101c0000").source, GameSource::Scan);
        assert_eq!(
            e.game_names()
                .get(&("cemu".to_owned(), "101c0000".to_owned()))
                .map(String::as_str),
            Some("Gamma")
        );
    }

    #[test]
    fn a_game_name_is_found_in_any_case_of_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let listed = dir.path().join("listed");
        game(&listed.join("A"), "0005000010101C00", "Alpha");
        let e = cemu_engine(dir.path(), &listed);
        // The catalog stores the key lowercase; stream keys arrive as written in the repo.
        assert!(
            e.game_names()
                .contains_key(&("cemu".to_owned(), "10101c00".to_owned()))
        );
        assert_eq!(e.game_name("cemu", "10101C00").as_deref(), Some("Alpha"));
        assert_eq!(
            name_in(&e.game_names(), "cemu", "10101C00").as_deref(),
            Some("Alpha")
        );
        assert_eq!(e.game_name("cemu", "10101d00"), None);
    }

    #[test]
    fn the_emulator_list_is_not_read_without_a_grant() {
        let dir = tempfile::tempdir().unwrap();
        let listed = dir.path().join("listed");
        game(&listed.join("A"), "0005000010101C00", "Alpha");
        let mut e = cemu_engine(dir.path(), &listed);
        e.config.grants.clear();
        assert_eq!(e.games().unwrap(), Vec::<GameEntry>::new());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_never_followed() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        game(&outside.join("g"), "0005000010101C00", "Out");
        let games = dir.path().join("games");
        std::fs::create_dir_all(&games).unwrap();
        std::os::unix::fs::symlink(outside.join("g"), games.join("link")).unwrap();
        let real = games.join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(outside.join("g/meta"), real.join("meta")).unwrap();
        assert_eq!(scan_dir(&scan_rule(), &games), Vec::<Found>::new());
    }
}
