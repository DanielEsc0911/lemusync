//! Game art on the engine side (ui/game-art, D71-D73): the plan the service answers, the
//! local cache layout, the listing of what is cached, and the import of a user's own image.
//!
//! The service only ever calls [`Engine::art_plan`] (no network, no writes) and
//! [`art_path_for`] (stat only). Downloads ([`fetch_plan`]), [`listing`] and [`import_custom`]
//! are library functions that take the art root and run in the caller's process (CLI or app
//! bridge), so a slow host can never delay a sync (B3).

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use lemusync_core::art::{
    ArtInput, Candidate, candidates, gametdb_id_from_gc_key, gametdb_id_from_wiiu,
};
use lemusync_core::image_sniff::{ImageError, MAX_BYTES, extension, sniff};
use lemusync_core::profile::ArtSpec;

pub use lemusync_core::art::Orientation;

pub use crate::art_fetch::{
    ArtFailure, ArtFetchReport, ArtFetcher, ArtRef, FetchFuture, FetchMode, HttpFetcher, fetch_plan,
};
use crate::games::{self, GameEntry};
use crate::{Engine, EngineError, fsx, profiles};

/// Every candidate id (`core::art::candidates`), in the automatic order first.
pub const CANDIDATE_IDS: [&str; 5] = [
    "libretro-title",
    "libretro-snap",
    "libretro-boxart",
    "gametdb-cover",
    "gametdb-coverfull",
];
/// The ids the automatic choice may pick, in order.
const AUTOMATIC: [&str; 4] = [
    "libretro-title",
    "libretro-snap",
    "libretro-boxart",
    "gametdb-cover",
];
/// The cache file extensions, from [`lemusync_core::image_sniff::extension`].
const EXTS: [&str; 3] = ["png", "jpg", "webp"];

/// What went wrong with a game's art. The code is stable and localized by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArtCode {
    /// `art.download` isn't `true`.
    DownloadOff,
    NotFound,
    TooLarge,
    BadImage,
    Network,
    /// An unknown emulator, or a game key that isn't one.
    BadGame,
    /// The cache could not be written.
    Io,
}

impl ArtCode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DownloadOff => "art_download_off",
            Self::NotFound => "art_not_found",
            Self::TooLarge => "art_too_large",
            Self::BadImage => "art_bad_image",
            Self::Network => "art_network",
            Self::BadGame => "art_bad_game",
            Self::Io => "art_io",
        }
    }

    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        [
            Self::DownloadOff,
            Self::NotFound,
            Self::TooLarge,
            Self::BadImage,
            Self::Network,
            Self::BadGame,
            Self::Io,
        ]
        .into_iter()
        .find(|c| c.as_str() == code)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtError {
    pub code: ArtCode,
    /// Data only (never translated, never a secret): a short reason or a name.
    pub detail: String,
}

impl ArtError {
    #[must_use]
    pub fn new(code: ArtCode, detail: &str) -> Self {
        Self {
            code,
            detail: detail.to_owned(),
        }
    }
}

impl std::fmt::Display for ArtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.detail)
    }
}

impl std::error::Error for ArtError {}

impl From<ArtError> for EngineError {
    fn from(e: ArtError) -> Self {
        Self::Art(e)
    }
}

/// What a caller needs to fetch art: the setting, where the cache is, each game's candidates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtPlan {
    /// `art.download`: `None` = not asked yet.
    pub download: Option<bool>,
    /// `<data_dir>/art`.
    pub root: PathBuf,
    pub games: Vec<ArtGamePlan>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtGamePlan {
    pub emulator: String,
    pub key: String,
    /// `art.choice.<emulator>.<game>`: a candidate id or `custom`.
    pub choice: Option<String>,
    /// `art.banner.<emulator>.<game>`: a candidate id, `custom` or `none`; absent means the
    /// banner follows the card (D78).
    pub banner_choice: Option<String>,
    pub candidates: Vec<Candidate>,
}

/// Is `value` a legal `art.choice.*` value?
#[must_use]
pub fn valid_choice(value: &str) -> bool {
    value == "custom" || CANDIDATE_IDS.contains(&value)
}

/// Is `value` a legal `art.banner.*` value? As [`valid_choice`], plus `none`.
#[must_use]
pub fn valid_banner_choice(value: &str) -> bool {
    value == "none" || valid_choice(value)
}

fn bundled_ids() -> &'static [String] {
    static IDS: OnceLock<Vec<String>> = OnceLock::new();
    IDS.get_or_init(|| {
        profiles::bundled()
            .map(|p| p.into_iter().map(|p| p.id).collect())
            .unwrap_or_default()
    })
}

/// The emulator must be a bundled profile id and the game a game key, before any path is
/// built from them (D72, B2).
pub(crate) fn check_target(emulator: &str, key: &str) -> Result<(), ArtError> {
    if bundled_ids().iter().any(|i| i == emulator) && games::valid_key(key) {
        Ok(())
    } else {
        Err(ArtError::new(ArtCode::BadGame, "emulator or game"))
    }
}

pub(crate) fn cache_dir(root: &Path, emulator: &str, key: &str) -> PathBuf {
    root.join("cache").join(emulator).join(key)
}

pub(crate) fn cache_file(root: &Path, emulator: &str, key: &str, id: &str, ext: &str) -> PathBuf {
    cache_dir(root, emulator, key).join(format!("{id}.{ext}"))
}

fn custom_file(root: &Path, emulator: &str, key: &str, ext: &str) -> PathBuf {
    root.join("custom")
        .join(emulator)
        .join(format!("{key}.{ext}"))
}

fn banner_file(root: &Path, emulator: &str, key: &str, ext: &str) -> PathBuf {
    root.join("banner")
        .join(emulator)
        .join(format!("{key}.{ext}"))
}

fn is_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// The cached file of candidate `id`, whatever its extension.
pub(crate) fn cached(root: &Path, emulator: &str, key: &str, id: &str) -> Option<PathBuf> {
    EXTS.iter()
        .map(|e| cache_file(root, emulator, key, id, e))
        .find(|p| is_file(p))
}

fn custom(root: &Path, emulator: &str, key: &str) -> Option<PathBuf> {
    EXTS.iter()
        .map(|e| custom_file(root, emulator, key, e))
        .find(|p| is_file(p))
}

fn banner_custom(root: &Path, emulator: &str, key: &str) -> Option<PathBuf> {
    EXTS.iter()
        .map(|e| banner_file(root, emulator, key, e))
        .find(|p| is_file(p))
}

/// The local image to show as a game's page banner, by `stat` only (D78). Unset follows the
/// card (`card_choice`, as [`art_path_for`]); `none` is `None`; a candidate id or `custom` is
/// that file, or `None` when it is missing, never the card's.
#[must_use]
pub fn banner_path_for(
    root: &Path,
    emulator: &str,
    key: &str,
    banner_choice: Option<&str>,
    card_choice: Option<&str>,
) -> Option<PathBuf> {
    check_target(emulator, key).ok()?;
    let found = match banner_choice {
        Some("custom") => banner_custom(root, emulator, key),
        Some("none") => return None,
        Some(id) if CANDIDATE_IDS.contains(&id) => cached(root, emulator, key, id),
        // Unset, unknown or hand-edited: follow the card.
        _ => return art_path_for(root, emulator, key, card_choice),
    }?;
    fsx::ensure_no_symlinks(root, &found).ok()?;
    Some(found)
}

/// The local image to show for a game, by `stat` only: the chosen candidate or the custom
/// file, then the automatic candidates in order. `None` for a bad game or nothing cached.
#[must_use]
pub fn art_path_for(
    root: &Path,
    emulator: &str,
    key: &str,
    choice: Option<&str>,
) -> Option<PathBuf> {
    check_target(emulator, key).ok()?;
    let chosen = match choice {
        Some("custom") => custom(root, emulator, key),
        Some(id) if CANDIDATE_IDS.contains(&id) => cached(root, emulator, key, id),
        _ => None,
    };
    let found = chosen.or_else(|| {
        AUTOMATIC
            .iter()
            .find_map(|id| cached(root, emulator, key, id))
    })?;
    fsx::ensure_no_symlinks(root, &found).ok()?;
    Some(found)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtItem {
    /// A candidate id, or `custom`.
    pub id: String,
    pub orientation: Orientation,
    pub width: u32,
    pub height: u32,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtListing {
    pub selected: Option<String>,
    /// Horizontal images first; `custom` first within its orientation.
    pub items: Vec<ArtItem>,
}

/// Reads at most [`MAX_BYTES`] + 1 bytes of a regular file, never following a symlink.
fn read_image(path: &Path) -> io::Result<Vec<u8>> {
    let file = open_regular(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn item(root: &Path, id: &str, path: PathBuf) -> Option<ArtItem> {
    fsx::ensure_no_symlinks(root, &path).ok()?;
    let info = sniff(&read_image(&path).ok()?).ok()?;
    Some(ArtItem {
        id: id.to_owned(),
        orientation: if info.width >= info.height {
            Orientation::Horizontal
        } else {
            Orientation::Vertical
        },
        width: info.width,
        height: info.height,
        path,
    })
}

/// What is on disk for a game: cached candidates and the custom image, sizes read from their
/// headers. No network. A game that fails the path checks lists nothing.
#[must_use]
pub fn listing(root: &Path, game: &ArtGamePlan) -> ArtListing {
    listing_of(root, game, false)
}

/// [`listing`] for the banner: `custom` is the `banner/` file and `selected` the banner choice.
#[must_use]
pub fn listing_banner(root: &Path, game: &ArtGamePlan) -> ArtListing {
    listing_of(root, game, true)
}

fn listing_of(root: &Path, game: &ArtGamePlan, banner: bool) -> ArtListing {
    let mut items = Vec::new();
    if check_target(&game.emulator, &game.key).is_ok() {
        let own = if banner {
            banner_custom(root, &game.emulator, &game.key)
        } else {
            custom(root, &game.emulator, &game.key)
        };
        items.extend(own.and_then(|p| item(root, "custom", p)));
        for c in &game.candidates {
            items.extend(
                cached(root, &game.emulator, &game.key, c.id).and_then(|p| item(root, c.id, p)),
            );
        }
        items.retain(|i| fsx::ensure_no_symlinks(root, &i.path).is_ok());
    }
    // Stable: the order above is kept inside each orientation.
    items.sort_by_key(|i| i.orientation == Orientation::Vertical);
    ArtListing {
        selected: if banner {
            game.banner_choice.clone()
        } else {
            game.choice.clone()
        },
        items,
    }
}

/// Opens a regular file without following a symlink, checked on the open handle (D73). Unix:
/// `O_NOFOLLOW | O_NONBLOCK` (so a FIFO never blocks), then `fstat`. Elsewhere: `lstat` with a
/// reparse-point check first, accepting the narrow race.
#[cfg(unix)]
fn open_regular(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let flags = (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits();
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(i32::try_from(flags).map_err(io::Error::other)?)
        .open(path)?;
    require_file(file)
}

#[cfg(not(unix))]
fn open_regular(path: &Path) -> io::Result<File> {
    let meta = std::fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    if reparse || meta.file_type().is_symlink() || !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    require_file(File::open(path)?)
}

fn require_file(file: File) -> io::Result<File> {
    if file.metadata()?.is_file() {
        Ok(file)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ))
    }
}

pub(crate) fn sniff_error(e: ImageError) -> ArtError {
    match e {
        ImageError::TooLarge => ArtError::new(ArtCode::TooLarge, "image"),
        _ => ArtError::new(ArtCode::BadImage, "image"),
    }
}

/// Imports the user's own image as `custom/<emulator>/<game>.<ext>` and removes an older
/// custom file with another extension. It doesn't touch the config: the caller then sets
/// `art.choice.<emulator>.<game>` to `custom`.
///
/// # Errors
/// `art_bad_game`; `art_not_found` for a missing source; `art_bad_image` for a symlink, a
/// directory, another special file or something that isn't a PNG, JPEG or WebP; `art_too_large`
/// over 8 MiB or 4096 px; `Io` for write errors.
pub fn import_custom(
    root: &Path,
    emulator: &str,
    key: &str,
    src: &Path,
) -> Result<PathBuf, EngineError> {
    import_to(root, emulator, key, src, custom_file)
}

/// [`import_custom`] for the page banner: `banner/<emulator>/<game>.<ext>` (D78). It never
/// touches `custom/`; the caller then sets `art.banner.<emulator>.<game>` to `custom`.
///
/// # Errors
/// As [`import_custom`].
pub fn import_banner(
    root: &Path,
    emulator: &str,
    key: &str,
    src: &Path,
) -> Result<PathBuf, EngineError> {
    import_to(root, emulator, key, src, banner_file)
}

fn import_to(
    root: &Path,
    emulator: &str,
    key: &str,
    src: &Path,
    file_of: fn(&Path, &str, &str, &str) -> PathBuf,
) -> Result<PathBuf, EngineError> {
    check_target(emulator, key)?;
    let bytes = read_image(src).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => EngineError::from(ArtError::new(ArtCode::NotFound, "source")),
        io::ErrorKind::PermissionDenied => EngineError::Io("art source is not readable".into()),
        _ => EngineError::from(ArtError::new(ArtCode::BadImage, "not a regular file")),
    })?;
    if bytes.len() > MAX_BYTES {
        return Err(ArtError::new(ArtCode::TooLarge, "bytes").into());
    }
    let info = sniff(&bytes).map_err(sniff_error)?;
    let ext = extension(info.format);
    let dest = file_of(root, emulator, key, ext);
    fsx::ensure_no_symlinks(root, &dest)?;
    fsx::write_atomic(&dest, &bytes)?;
    for other in EXTS.iter().filter(|e| **e != ext) {
        let old = file_of(root, emulator, key, other);
        if is_file(&old) {
            // The import already succeeded; a stale file we can't remove is harmless.
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(dest)
}

/// The art ID inputs of one catalog game.
fn disc_id(art: &ArtSpec, game: &GameEntry) -> Option<String> {
    match art.gametdb_platform.as_str() {
        "wiiu" => game
            .product_code
            .as_deref()
            .and_then(|p| gametdb_id_from_wiiu(p, game.company_code.as_deref())),
        _ => gametdb_id_from_gc_key(&game.key),
    }
}

/// `<data_dir>/art` (D72): the one place the art root is computed.
#[must_use]
pub fn art_root_of(locations: &crate::Locations) -> PathBuf {
    locations.data_dir.join("art")
}

impl Engine {
    /// `<data_dir>/art` (D72).
    pub(crate) fn art_root(&self) -> PathBuf {
        art_root_of(&self.env.locations)
    }

    pub(crate) fn art_choice(&self, emulator: &str, key: &str) -> Option<&str> {
        self.config
            .art
            .choice
            .get(emulator)?
            .get(key)
            .map(String::as_str)
    }

    pub(crate) fn banner_choice(&self, emulator: &str, key: &str) -> Option<&str> {
        self.config
            .art
            .banner
            .get(emulator)?
            .get(key)
            .map(String::as_str)
    }

    /// The download setting, the art root and the candidates of one game (`game` is the
    /// emulator and the key) or of every catalog game whose emulator has art. Local and
    /// fast: no network, no writes, no directory created.
    ///
    /// # Errors
    /// `art_bad_game` for an unknown emulator, a malformed key or a game not in the catalog;
    /// `Config` for an invalid bundled profile.
    pub fn art_plan(&self, game: Option<(String, String)>) -> Result<ArtPlan, EngineError> {
        let profiles = profiles::bundled()?;
        let catalog = self.catalog()?;
        let plan_of = |g: &GameEntry| {
            let art = profiles
                .iter()
                .find(|p| p.id == g.emulator)
                .and_then(|p| p.art.as_ref());
            let disc = art.and_then(|a| disc_id(a, g));
            ArtGamePlan {
                emulator: g.emulator.clone(),
                key: g.key.clone(),
                choice: self.art_choice(&g.emulator, &g.key).map(str::to_owned),
                banner_choice: self.banner_choice(&g.emulator, &g.key).map(str::to_owned),
                candidates: art
                    .map(|art| {
                        candidates(&ArtInput {
                            art,
                            disc_id: disc.as_deref(),
                            file_stem: g.file_stem.as_deref(),
                        })
                    })
                    .unwrap_or_default(),
            }
        };
        let games = match game {
            Some((emulator, key)) => {
                check_target(&emulator, &key)?;
                let entry = catalog
                    .iter()
                    .find(|g| g.emulator == emulator && g.key == key)
                    .ok_or_else(|| ArtError::new(ArtCode::BadGame, "unknown game"))?;
                vec![plan_of(entry)]
            }
            None => catalog
                .iter()
                .filter(|g| {
                    profiles
                        .iter()
                        .any(|p| p.id == g.emulator && p.art.is_some())
                })
                .map(plan_of)
                .collect(),
        };
        Ok(ArtPlan {
            download: self.config.art.download,
            root: self.art_root(),
            games,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_candidate_id_is_known_and_the_automatic_ones_come_first() {
        let spec = ArtSpec {
            libretro_system: "Nintendo_-_GameCube".into(),
            gametdb_platform: "wii".into(),
        };
        let all = candidates(&ArtInput {
            art: &spec,
            disc_id: Some("GZ2E01"),
            file_stem: Some("x"),
        });
        let ids: Vec<_> = all.iter().map(|c| c.id).collect();
        assert_eq!(ids, CANDIDATE_IDS);
        let auto: Vec<_> = all.iter().filter(|c| c.automatic).map(|c| c.id).collect();
        assert_eq!(auto, AUTOMATIC);
    }

    #[test]
    fn codes_round_trip() {
        for c in [
            ArtCode::DownloadOff,
            ArtCode::NotFound,
            ArtCode::TooLarge,
            ArtCode::BadImage,
            ArtCode::Network,
            ArtCode::BadGame,
            ArtCode::Io,
        ] {
            assert_eq!(ArtCode::from_code(c.as_str()), Some(c));
        }
        assert_eq!(ArtCode::from_code("usage"), None);
    }
}
