//! Emulator profile schema (subset used in Phase 1), templates and save patterns.
//! Spec: docs/specs/emulator-profiles.md (Schema, Templates, Validation).

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};

use serde::Deserialize;

const CAPTURES: [&str; 3] = ["title_id", "account", "game"];
pub const ALLOWED_VARS: [&str; 9] = [
    "base",
    "mlc",
    "title_id",
    "account",
    "home",
    "xdg_data",
    "xdg_config",
    "exe_dir",
    "tree",
];
/// The key of this build's table in a profile's `[platforms.*]`. macOS and Windows still read
/// the `linux` table, as they do today (their tables come with their SP7 pass).
pub const PLATFORM: &str = if cfg!(target_os = "android") {
    "android"
} else {
    "linux"
};
const DEFAULT_MAX_FILE_MB: u32 = 64;
/// The variables `launch.args` may use; each is a whole argument, never part of one.
pub const GAME_PATH_VAR: &str = "{game_path}";
pub const ACCOUNT_VAR: &str = "{account}";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProfileError {
    #[error("profile TOML: {0}")]
    Toml(String),
    #[error("profile field is invalid: {0}")]
    Field(&'static str),
    #[error("profile uses an unsupported value: {0}")]
    Unsupported(String),
    #[error("unknown template variable `{0}`")]
    UnknownVar(String),
    #[error("template variable `{0}` has no value here")]
    MissingVar(String),
    #[error("malformed template or pattern")]
    Malformed,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub systems: Vec<String>,
    pub layout: String,
    pub requires_closed: bool,
    pub platforms: BTreeMap<String, Platform>,
    #[serde(default)]
    pub config_keys: Vec<ConfigKey>,
    pub saves: Saves,
    pub accounts: Option<Accounts>,
    pub game_key: GameKey,
    /// How to start a game. Arguments only: the executable is always the user's (config).
    pub launch: Option<Launch>,
    /// How the emulator lists its installed games (`[games]`, emulator-profiles §Game discovery).
    pub games: Option<Games>,
    /// Where to look up game art online (`[art]`, game-art spec). Identifiers only, never URLs.
    pub art: Option<ArtSpec>,
}

/// `[art]`: the names a profile gives to the two art sources (D71).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtSpec {
    /// The libretro-thumbnails repository for the system, `Nintendo_-_GameCube`.
    pub libretro_system: String,
    /// The `GameTDB` platform folder, `wii` or `wiiu`.
    pub gametdb_platform: String,
}

/// `[games]`: where the emulator keeps its game folders and how to read one game.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Games {
    pub dirs: Option<GameDirs>,
    pub scan: Option<GameScan>,
    /// Game files read by a built-in header reader (Dolphin's disc images, Wii U `.wud`/`.wux`/
    /// `.wua`).
    pub files: Option<GameFiles>,
    /// Which `scan` name element to prefer, from the emulator's language setting.
    pub language: Option<GameLanguage>,
    /// Folders of title metadata the emulator keeps (Cemu: saves and installed titles).
    pub titles: Option<GameTitles>,
    /// A save stream belongs to the catalog game whose key is its prefix up to a `-`
    /// (`game_ref::owns`; Dolphin: `01-gz2e` owns `01-gz2e-gczelda2`).
    #[serde(default)]
    pub stream_prefix: bool,
}

/// `games.dirs` format: XML, the default.
pub const DIRS_XML: &str = "xml";
/// `games.dirs` format: INI read with Dolphin's rules (`core::ini`).
pub const DIRS_INI: &str = "ini";
/// `games.files.reader`: the `GameCube` disc header reader (`core::gc_disc`).
pub const READER_GC_DISC: &str = "gc_disc";
/// `games.files.reader`: Wii U images: `.wud`/`.wux` by product code (`core::wiiu_disc`),
/// `.wua` by the `meta/meta.xml` inside (`core::zarchive`). Needs `games.scan`.
pub const READER_WIIU: &str = "wiiu";
/// The placeholder in `games.language.name` replaced by the language code.
pub const LANG_VAR: &str = "{lang}";

/// `games.dirs`: where the emulator's config lists its game folders.
/// XML: a repeated element whose text is one game folder (`key` is its element path).
/// INI: `key` is `Section/Prefix` and the folders are `Prefix0` … `Prefix<count - 1>`, with
/// `count` and the optional `recursive` flag as `Section/Key`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameDirs {
    /// File name in the config root, like `config_keys.file`.
    pub file: String,
    /// `xml` (default) or `ini`.
    pub format: Option<String>,
    /// XML: element path from the root element, `content/GamePaths/Entry`.
    /// INI: `General/ISOPath`.
    pub key: String,
    /// INI only: the number of folders, `General/ISOPaths`.
    pub count: Option<String>,
    /// INI only: a boolean that makes the scan recursive, `General/RecursiveISOPaths`.
    pub recursive: Option<String>,
}

impl GameDirs {
    #[must_use]
    pub fn is_ini(&self) -> bool {
        self.format.as_deref() == Some(DIRS_INI)
    }
}

/// `games.files`: a file whose name ends with one of `suffixes` (ASCII case ignored) is read
/// by `reader`; a game it recognises is one catalog game with that file as its `{game_path}`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameFiles {
    pub suffixes: Vec<String>,
    pub reader: String,
}

/// `games.scan`: a folder holding `marker` is one game, and that folder is its `{game_path}`;
/// `key` and `name` are element paths in the marker.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameScan {
    /// Relative file path, `meta/meta.xml`.
    pub marker: String,
    pub key: String,
    /// Keep only the last N characters of the key (Cemu: the low 8 hex digits of the title id).
    pub key_last: Option<usize>,
    /// The fallback name element (the preferred one is `games.language.name`).
    pub name: String,
    /// Only a title whose id (lowercase) starts with this gives a launch path; others give a
    /// name only (Cemu: `00050000`, a base game; updates and DLC are not). The id is `app_key`
    /// in `app` when that file reads, else the full `key` before `key_last`.
    pub base: Option<String>,
    /// Relative file holding the title's own id (Cemu: `code/app.xml`; an update's
    /// `meta.xml` keeps the base game's `title_id`, its `app.xml` does not).
    pub app: Option<String>,
    /// Element path of that id (`app/title_id`).
    pub app_key: Option<String>,
    /// Element path of the product code a `.wud`/`.wux` is matched by (`menu/product_code`).
    pub product: Option<String>,
    /// Element path of the company code (`menu/company_code`), the maker of the game's art ID.
    pub company: Option<String>,
}

/// `games.language`: the emulator's language setting picks the name element.
/// `codes[n]` is the code for the setting's value `n`; `name` holds `{lang}`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameLanguage {
    /// File name in the config root (`settings.xml`).
    pub file: String,
    /// XML element path of the numeric setting (`content/console_language`).
    pub key: String,
    pub codes: Vec<String>,
    /// `menu/longname_{lang}`.
    pub name: String,
}

impl GameLanguage {
    /// The name element for the setting's raw value, when it is a known index.
    #[must_use]
    pub fn element(&self, value: &str) -> Option<String> {
        let code = self.codes.get(value.trim().parse::<usize>().ok()?)?;
        Some(self.name.replace(LANG_VAR, code))
    }
}

/// `games.titles`: path templates (like `saves.root`) of folders whose subfolders each hold
/// `games.scan.marker`. `saves`: every title there is a catalog game, with a name and no path
/// unless a game folder or file gives one. `installed`: only matched against game files.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameTitles {
    pub saves: Option<String>,
    pub installed: Option<String>,
}

/// `a/b/c`: non-empty components of ASCII letters, digits, `_`, `-`, `.`, never `.` or `..`.
fn check_rel(path: &str) -> bool {
    path.len() <= 200
        && path.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        })
}

impl Games {
    fn validate(&self) -> Result<(), ProfileError> {
        let bad = || ProfileError::Field("games");
        if let Some(d) = &self.dirs {
            let two = |k: &str| check_rel(k) && k.split('/').count() == 2;
            let shape = if d.is_ini() {
                two(&d.key)
                    && d.count.as_deref().is_some_and(two)
                    && d.recursive.as_deref().is_none_or(two)
            } else {
                d.format.as_deref().is_none_or(|f| f == DIRS_XML)
                    && check_rel(&d.key)
                    && d.count.is_none()
                    && d.recursive.is_none()
            };
            if !shape || !check_rel(&d.file) || d.file.contains('/') || d.file.starts_with('.') {
                return Err(bad());
            }
        }
        if let Some(f) = &self.files {
            let suffix_ok = |s: &String| {
                (2..=16).contains(&s.len())
                    && s.starts_with('.')
                    && s[1..]
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.')
            };
            let reader_ok = f.reader == READER_GC_DISC
                || (f.reader == READER_WIIU
                    && self.scan.as_ref().is_some_and(|s| s.product.is_some()));
            if !reader_ok
                || f.suffixes.is_empty()
                || f.suffixes.len() > 16
                || !f.suffixes.iter().all(suffix_ok)
            {
                return Err(bad());
            }
        }
        if let Some(s) = &self.scan {
            let ok = check_rel(&s.marker)
                && check_rel(&s.key)
                && check_rel(&s.name)
                && s.key_last.is_none_or(|n| (1..=64).contains(&n))
                && s.base.as_deref().is_none_or(|b| {
                    (1..=16).contains(&b.len())
                        && b.bytes()
                            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                })
                && s.product.as_deref().is_none_or(check_rel)
                && s.app.is_some() == s.app_key.is_some()
                && s.app.as_deref().is_none_or(check_rel)
                && s.app_key.as_deref().is_none_or(check_rel);
            if !ok {
                return Err(bad());
            }
        }
        if let Some(l) = &self.language {
            let code_ok = |c: &String| {
                (1..=8).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_lowercase())
            };
            let ok = self.scan.is_some()
                && check_rel(&l.file)
                && !l.file.contains('/')
                && !l.file.starts_with('.')
                && check_rel(&l.key)
                && (1..=32).contains(&l.codes.len())
                && l.codes.iter().all(code_ok)
                && l.name.matches(LANG_VAR).count() == 1
                && check_rel(&l.name.replace(LANG_VAR, "en"));
            if !ok {
                return Err(bad());
            }
        }
        if let Some(t) = &self.titles {
            if self.scan.is_none() {
                return Err(bad());
            }
            for template in t.saves.iter().chain(&t.installed) {
                check_template(template)?;
            }
        }
        Ok(())
    }
}

/// `[launch]`. `deny_unknown_fields` keeps a profile from naming an executable or a shell.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launch {
    pub args: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    pub roots: Vec<String>,
    pub config_roots: Option<Vec<String>>,
    #[serde(default)]
    pub process: Vec<String>,
    /// Subtrees of the emulator's folder the Android host mirrors (D63): relative,
    /// `/`-separated. Empty on desktop.
    #[serde(default)]
    pub mirror: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigKey {
    pub file: String,
    pub format: String,
    pub key: String,
    pub var: String,
    pub default: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saves {
    pub root: String,
    pub pattern: String,
    #[serde(default)]
    pub shared: Vec<String>,
    pub max_file_mb: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    pub root: String,
    pub id_regex: String,
    pub name_file: String,
    pub name_key: String,
    /// How to write a new account (`[accounts.create]`, D32).
    pub create: Option<crate::account_template::CreateTemplate>,
}

impl ArtSpec {
    fn validate(&self) -> Result<(), ProfileError> {
        let ident = |s: &str| {
            (1..=64).contains(&s.len())
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        };
        if ident(&self.libretro_system) && ident(&self.gametdb_platform) {
            Ok(())
        } else {
            Err(ProfileError::Field("art"))
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameKey {
    pub from: String,
    pub normalize: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternPart {
    Literal(String),
    Var(String),
    /// `*`: any one folder at this level (Dolphin's region folder: USA, EUR, JAP).
    AnyDir,
    /// `{game}<suffix>`, the last component of a `per_game_file` pattern: a file whose name
    /// without the suffix is the game key (`{game}.gci`).
    GameFile(String),
}

/// A profile's layout: one folder per game and account, or one file per game.
pub const LAYOUT_DIR: &str = "per_game_user_dir";
pub const LAYOUT_FILE: &str = "per_game_file";

impl Profile {
    /// # Errors
    /// `Toml` for syntax or unknown fields, else the first validation rule broken.
    pub fn from_toml(text: &str) -> Result<Self, ProfileError> {
        let p: Self = toml::from_str(text).map_err(|e| ProfileError::Toml(e.to_string()))?;
        p.validate()?;
        Ok(p)
    }

    /// True when a catalog game owns every save stream whose key starts with `<key>-`
    /// (`[games] stream_prefix`).
    #[must_use]
    pub fn stream_prefix(&self) -> bool {
        self.games.as_ref().is_some_and(|g| g.stream_prefix)
    }

    /// True for `per_game_file`: each game is one file in a folder shared by all games.
    #[must_use]
    pub fn is_file_layout(&self) -> bool {
        self.layout == LAYOUT_FILE
    }

    #[must_use]
    pub fn max_file_bytes(&self) -> u64 {
        u64::from(self.saves.max_file_mb.unwrap_or(DEFAULT_MAX_FILE_MB)) * 1024 * 1024
    }

    fn validate_pattern(&self) -> Result<(), ProfileError> {
        let parts = parse_pattern(&self.saves.pattern)?;
        if self.is_file_layout() {
            // One file per game, no accounts: `*/Card A/{game}.gci`.
            let last_only = matches!(parts.last(), Some(PatternPart::GameFile(_)))
                && parts
                    .iter()
                    .filter(|p| matches!(p, PatternPart::GameFile(_) | PatternPart::Var(_)))
                    .count()
                    == 1;
            if !last_only || self.accounts.is_some() {
                return Err(ProfileError::Field("saves.pattern"));
            }
        } else {
            for needed in ["title_id", "account"] {
                if !parts.contains(&PatternPart::Var(needed.into())) {
                    return Err(ProfileError::Field("saves.pattern"));
                }
            }
            if parts
                .iter()
                .any(|p| matches!(p, PatternPart::AnyDir | PatternPart::GameFile(_)))
            {
                return Err(ProfileError::Field("saves.pattern"));
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), ProfileError> {
        if self.schema != 1 {
            return Err(ProfileError::Unsupported(format!("schema {}", self.schema)));
        }
        if self.id.is_empty()
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err(ProfileError::Field("id"));
        }
        if self.layout != LAYOUT_DIR && self.layout != LAYOUT_FILE {
            return Err(ProfileError::Unsupported(self.layout.clone()));
        }
        if self
            .saves
            .max_file_mb
            .is_some_and(|mb| mb == 0 || mb > 4096)
        {
            return Err(ProfileError::Field("saves.max_file_mb"));
        }
        for (key, platform) in &self.platforms {
            for t in platform
                .roots
                .iter()
                .chain(platform.config_roots.iter().flatten())
            {
                check_template(t)?;
            }
            if platform
                .config_roots
                .as_ref()
                .is_some_and(|c| c.len() != platform.roots.len())
            {
                return Err(ProfileError::Field("config_roots"));
            }
            if platform
                .process
                .iter()
                .any(|p| p.is_empty() || p.contains(['/', '\\']))
            {
                return Err(ProfileError::Field("process"));
            }
            let android = key == "android";
            if platform.process.is_empty() && !android {
                return Err(ProfileError::Field("process"));
            }
            if (!android && !platform.mirror.is_empty())
                || !platform.mirror.iter().all(|m| valid_mirror(m))
                || mirror_overlaps(&platform.mirror)
            {
                return Err(ProfileError::Field("mirror"));
            }
        }
        for key in &self.config_keys {
            check_template(&key.default)?;
            if key.format != "xml" || key.file.contains(['/', '\\']) || key.file.starts_with('.') {
                return Err(ProfileError::Field("config_keys"));
            }
        }
        check_template(&self.saves.root)?;
        self.validate_pattern()?;
        for shared in &self.saves.shared {
            parse_pattern(shared)?;
        }
        if let Some(acc) = &self.accounts {
            check_template(&acc.root)?;
            if acc.id_regex.len() > 200 || acc.name_file.contains(['/', '\\']) {
                return Err(ProfileError::Field("accounts"));
            }
            if let Some(create) = &acc.create {
                use crate::account_template::TemplateError;
                create.validate().map_err(|e| match e {
                    TemplateError::Unknown(name) => ProfileError::UnknownVar(name),
                    _ => ProfileError::Field("accounts.create"),
                })?;
            }
        }
        let key_from = if self.is_file_layout() {
            "game"
        } else {
            "title_id"
        };
        if self.game_key.from != key_from
            || self.game_key.normalize.iter().any(|n| n != "lowercase")
        {
            return Err(ProfileError::Field("game_key"));
        }
        if let Some(launch) = &self.launch {
            check_launch(&launch.args)?;
        }
        if let Some(games) = &self.games {
            games.validate()?;
        }
        if let Some(art) = &self.art {
            art.validate()?;
        }
        Ok(())
    }

    /// The profile's launch arguments with `{game_path}` replaced by `game_path` and `{account}`
    /// by the player's `account`, each one argument whatever it contains (spaces, quotes, `;`).
    /// `None` when the profile can't launch.
    #[must_use]
    pub fn launch_args(&self, game_path: &OsStr, account: &str) -> Option<Vec<OsString>> {
        let launch = self.launch.as_ref()?;
        Some(
            launch
                .args
                .iter()
                .map(|a| {
                    if a == GAME_PATH_VAR {
                        game_path.to_owned()
                    } else if a == ACCOUNT_VAR {
                        OsString::from(account)
                    } else {
                        OsString::from(a)
                    }
                })
                .collect(),
        )
    }
}

/// Each argument is `{game_path}` or `{account}` exactly, or a literal without braces or NUL.
fn check_launch(args: &[String]) -> Result<(), ProfileError> {
    for a in args
        .iter()
        .filter(|a| *a != GAME_PATH_VAR && *a != ACCOUNT_VAR)
    {
        if let Some(start) = a.find('{') {
            let name = a[start + 1..].split('}').next().unwrap_or_default();
            return Err(ProfileError::UnknownVar(name.to_owned()));
        }
        if a.is_empty() || a.contains(['}', '\0']) || a.len() > 256 {
            return Err(ProfileError::Field("launch.args"));
        }
    }
    if args.len() > 32 || !args.iter().any(|a| a == GAME_PATH_VAR) {
        return Err(ProfileError::Field("launch.args"));
    }
    Ok(())
}

fn valid_mirror(m: &str) -> bool {
    !m.contains(['\\', '\0']) && m.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

/// True when two entries are equal or one contains the other (`GC` and `GC/USA`).
fn mirror_overlaps(mirror: &[String]) -> bool {
    mirror.iter().enumerate().any(|(i, a)| {
        mirror.iter().skip(i + 1).any(|b| {
            a == b
                || b.strip_prefix(a.as_str())
                    .is_some_and(|r| r.starts_with('/'))
                || a.strip_prefix(b.as_str())
                    .is_some_and(|r| r.starts_with('/'))
        })
    })
}

fn is_allowed(name: &str) -> bool {
    ALLOWED_VARS.contains(&name)
        || name.strip_prefix("flatpak:").is_some_and(|app| {
            !app.is_empty()
                && app
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

fn check_template(t: &str) -> Result<(), ProfileError> {
    expand_with(t, |_| Ok(String::new())).map(|_| ())
}

/// Replaces every `{name}` in `template` with its value from `vars`.
///
/// # Errors
/// `UnknownVar` for a name outside `ALLOWED_VARS` and `flatpak:<app id>`,
/// `MissingVar` when `vars` has no value, `Malformed` for unbalanced braces.
pub fn expand(template: &str, vars: &BTreeMap<String, String>) -> Result<String, ProfileError> {
    expand_with(template, |name| {
        vars.get(name)
            .cloned()
            .ok_or_else(|| ProfileError::MissingVar(name.to_owned()))
    })
}

fn expand_with(
    template: &str,
    mut value: impl FnMut(&str) -> Result<String, ProfileError>,
) -> Result<String, ProfileError> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find('}').ok_or(ProfileError::Malformed)?;
        let name = &after[..end];
        if name.contains('{') {
            return Err(ProfileError::Malformed);
        }
        if !is_allowed(name) {
            return Err(ProfileError::UnknownVar(name.to_owned()));
        }
        out.push_str(&value(name)?);
        rest = &after[end + 1..];
    }
    if rest.contains('}') {
        return Err(ProfileError::Malformed);
    }
    out.push_str(rest);
    Ok(out)
}

/// Splits a relative save pattern into literal and `{var}` components.
///
/// # Errors
/// `Malformed` for absolute paths, `..`, empty components or a variable that isn't a whole component,
/// `UnknownVar` for a variable that is not a capture (`title_id`, `account`, `game`): path variables
/// such as `{home}` expand to absolute paths and would escape the save root.
pub fn parse_pattern(pattern: &str) -> Result<Vec<PatternPart>, ProfileError> {
    pattern
        .split('/')
        .map(|c| {
            if let Some(name) = c.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
                if CAPTURES.contains(&name) {
                    Ok(PatternPart::Var(name.to_owned()))
                } else {
                    Err(ProfileError::UnknownVar(name.to_owned()))
                }
            } else if c == "*" {
                Ok(PatternPart::AnyDir)
            } else if let Some(suffix) = c.strip_prefix("{game}") {
                let ok = !suffix.is_empty()
                    && suffix.len() <= 16
                    && suffix.starts_with('.')
                    && suffix[1..].bytes().all(|b| b.is_ascii_alphanumeric());
                if ok {
                    Ok(PatternPart::GameFile(suffix.to_owned()))
                } else {
                    Err(ProfileError::Malformed)
                }
            } else if c.is_empty() || c == "." || c == ".." || c.contains(['{', '}', '\\', ':']) {
                Err(ProfileError::Malformed)
            } else {
                Ok(PatternPart::Literal(c.to_owned()))
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_entries_must_be_clean_relative_paths() {
        let with = |m: &str| {
            let base = include_str!("../../../profiles/dolphin.toml");
            let t = base.replace("mirror = [\"GC\"]", &format!("mirror = [{m}]"));
            assert_ne!(t, base);
            Profile::from_toml(&t)
        };
        assert!(with("\"GC\", \"a/b\"").is_ok());
        for bad in [
            "../x",
            "/x",
            "a//b",
            "a\\\\b",
            "",
            ".",
            "a/./b",
            "a/../b",
            "a\\u0000b",
        ] {
            assert!(with(&format!("\"{bad}\"")).is_err(), "{bad:?}");
        }
        assert!(with("\"GC\", \"GC\"").is_err());
        assert!(with("\"GC\", \"GC/USA\"").is_err());
        assert!(with("\"GC/USA\", \"GC\"").is_err());
        assert!(with("\"GC\", \"GCX\"").is_ok());
    }

    #[test]
    fn process_is_required_except_on_android_and_mirror_only_on_android() {
        let base = include_str!("../../../profiles/dolphin.toml");
        let no_process = base.replace("process = [\"dolphin-emu\"]\n", "");
        assert_ne!(no_process, base);
        assert!(matches!(
            Profile::from_toml(&no_process),
            Err(ProfileError::Field("process"))
        ));
        assert!(Profile::from_toml(base).is_ok());
        let linux_mirror = base.replace(
            "process = [\"dolphin-emu\"]",
            "process = [\"dolphin-emu\"]\nmirror = [\"GC\"]",
        );
        assert_ne!(linux_mirror, base);
        assert!(matches!(
            Profile::from_toml(&linux_mirror),
            Err(ProfileError::Field("mirror"))
        ));
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_host_platform_key_is_linux_off_android() {
        assert_eq!(PLATFORM, "linux");
    }

    const CEMU: &str = include_str!("../../../profiles/cemu.toml");
    const LAUNCH: &str = "[launch]\nargs = [\"-g\", \"{game_path}\", \"-a\", \"{account}\"]\n";

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn the_bundled_cemu_profile_is_valid() {
        let p = Profile::from_toml(CEMU).unwrap();
        assert_eq!(p.id, "cemu");
        let linux = &p.platforms["linux"];
        assert_eq!(
            linux.roots.len(),
            linux.config_roots.as_ref().unwrap().len()
        );
        assert!(linux.process.contains(&"cemu".to_owned()));
        assert_eq!(p.max_file_bytes(), 64 * 1024 * 1024);
    }

    const DOLPHIN: &str = include_str!("../../../profiles/dolphin.toml");

    #[test]
    fn the_bundled_dolphin_profile_is_valid_and_has_no_accounts() {
        let p = Profile::from_toml(DOLPHIN).unwrap();
        assert_eq!(p.id, "dolphin");
        assert!(p.is_file_layout() && p.accounts.is_none() && p.stream_prefix());
        let linux = &p.platforms["linux"];
        assert!(linux.process.contains(&"dolphin-emu".to_owned()));
        assert_eq!(
            linux.config_roots.as_deref().unwrap(),
            [
                "{exe_dir}/user/Config",
                "{home}/.dolphin-emu/Config",
                "{flatpak:org.DolphinEmu.dolphin-emu}/config/dolphin-emu",
                "{xdg_config}/dolphin-emu"
            ]
        );
        let games = p.games.as_ref().unwrap();
        let dirs = games.dirs.as_ref().unwrap();
        assert!(dirs.is_ini() && dirs.key == "General/ISOPath");
        assert_eq!(dirs.count.as_deref(), Some("General/ISOPaths"));
        assert_eq!(dirs.recursive.as_deref(), Some("General/RecursiveISOPaths"));
        let files = games.files.as_ref().unwrap();
        assert_eq!(files.reader, READER_GC_DISC);
        assert_eq!(files.suffixes, [".iso", ".gcm", ".ciso", ".rvz", ".wia"]);
        assert_eq!(
            p.launch_args(OsStr::new("/g/Zelda TP.rvz"), "main")
                .unwrap(),
            ["-b", "-e", "/g/Zelda TP.rvz"]
        );
        assert_eq!(
            parse_pattern(&p.saves.pattern).unwrap(),
            [
                PatternPart::AnyDir,
                PatternPart::Literal("Card A".into()),
                PatternPart::GameFile(".gci".into())
            ]
        );
    }

    #[test]
    fn a_file_layout_needs_one_game_file_pattern_and_no_accounts() {
        for (from, to) in [
            ("*/Card A/{game}.gci", "*/Card A/{game}"),
            ("*/Card A/{game}.gci", "{game}.gci/Card A"),
            ("*/Card A/{game}.gci", "*/Card A/{game}.g ci"),
            ("*/Card A/{game}.gci", "*/Card A/*"),
            ("from = \"game\"", "from = \"title_id\""),
        ] {
            let text = DOLPHIN.replace(from, to);
            assert!(Profile::from_toml(&text).is_err(), "{to}");
        }
        let with_accounts = format!(
            "{DOLPHIN}\n[accounts]\nroot = \"{{base}}/x\"\nid_regex = \"a\"\nname_file = \"n\"\nname_key = \"k\"\n"
        );
        assert!(Profile::from_toml(&with_accounts).is_err());
        // The folder layout keeps refusing file patterns.
        let text = CEMU.replace("{title_id}/user/{account}", "*/{account}/{game}.sav");
        assert!(Profile::from_toml(&text).is_err());
    }

    #[test]
    fn cemu_launch_args_put_the_game_path_in_one_argument() {
        let p = Profile::from_toml(CEMU).unwrap();
        let args = p
            .launch_args(OsStr::new("/g/My Game; rm -rf ~/x.wux"), "80000001")
            .unwrap();
        assert_eq!(
            args,
            vec![
                OsString::from("-g"),
                OsString::from("/g/My Game; rm -rf ~/x.wux"),
                OsString::from("-a"),
                OsString::from("80000001")
            ]
        );
    }

    #[test]
    fn launch_rejects_other_variables_and_any_executable() {
        let with = |launch: &str| CEMU.to_owned() + "\n" + launch;
        for (launch, want) in [
            (
                "[launch]\nargs = [\"-g\", \"{home}/x\"]",
                ProfileError::UnknownVar("home".into()),
            ),
            (
                "[launch]\nargs = [\"--path={game_path}\"]",
                ProfileError::UnknownVar("game_path".into()),
            ),
            (
                "[launch]\nargs = [\"-a{account}\", \"{game_path}\"]",
                ProfileError::UnknownVar("account".into()),
            ),
            (
                "[launch]\nargs = [\"-g\"]",
                ProfileError::Field("launch.args"),
            ),
            (
                "[launch]\nargs = [\"-a\", \"{account}\"]",
                ProfileError::Field("launch.args"),
            ),
        ] {
            let text = with(launch).replace(LAUNCH, "");
            assert_eq!(Profile::from_toml(&text).unwrap_err(), want, "{launch}");
        }
        for field in ["exe", "command", "shell", "program"] {
            let text = CEMU.replace(
                "[launch]\n",
                &format!("[launch]\n{field} = [\"/bin/sh\", \"-c\"]\n"),
            );
            assert!(
                matches!(Profile::from_toml(&text), Err(ProfileError::Toml(_))),
                "{field}"
            );
        }
    }

    #[test]
    fn a_profile_without_launch_cannot_launch() {
        let text = CEMU.replace(LAUNCH, "");
        assert!(
            Profile::from_toml(&text)
                .unwrap()
                .launch_args(OsStr::new("g"), "80000001")
                .is_none()
        );
    }

    #[test]
    fn expands_known_variables_only() {
        let v = vars(&[
            ("xdg_data", "/home/u/.local/share"),
            ("flatpak:info.cemu.Cemu", "/home/u/.var/app/info.cemu.Cemu"),
        ]);
        assert_eq!(
            expand("{xdg_data}/Cemu", &v).unwrap(),
            "/home/u/.local/share/Cemu"
        );
        assert_eq!(
            expand("{flatpak:info.cemu.Cemu}/data/Cemu", &v).unwrap(),
            "/home/u/.var/app/info.cemu.Cemu/data/Cemu"
        );
        assert_eq!(
            expand("{exe_dir}/portable", &v),
            Err(ProfileError::MissingVar("exe_dir".into()))
        );
        assert_eq!(
            expand("{nope}/x", &v),
            Err(ProfileError::UnknownVar("nope".into()))
        );
        assert!(expand("{xdg_data", &v).is_err());
    }

    #[test]
    fn expands_home_when_supplied() {
        let v = vars(&[("home", "/home/u")]);
        assert_eq!(expand("{home}/x", &v).unwrap(), "/home/u/x");
    }

    #[test]
    fn rejects_a_bad_size_limit() {
        for bad in ["0", "4097"] {
            let text = CEMU.replace("max_file_mb = 64", &format!("max_file_mb = {bad}"));
            assert_eq!(
                Profile::from_toml(&text).unwrap_err(),
                ProfileError::Field("saves.max_file_mb")
            );
        }
        let none = CEMU.replace("max_file_mb = 64\n", "");
        assert_eq!(
            Profile::from_toml(&none).unwrap().max_file_bytes(),
            64 * 1024 * 1024
        );
    }

    #[test]
    fn patterns_only_allow_captures() {
        assert_eq!(
            parse_pattern("{home}/x"),
            Err(ProfileError::UnknownVar("home".into()))
        );
        assert_eq!(
            parse_pattern("00050000/{mlc}/user/{account}"),
            Err(ProfileError::UnknownVar("mlc".into()))
        );
        assert!(parse_pattern("{game}/{account}").is_ok());
        let bad_shared = CEMU.replace("00050000/{title_id}/user/common", "{exe_dir}");
        assert_eq!(
            Profile::from_toml(&bad_shared).unwrap_err(),
            ProfileError::UnknownVar("exe_dir".into())
        );
        let bad_pattern = CEMU.replace(
            "00050000/{title_id}/user/{account}",
            "{home}/{title_id}/{account}",
        );
        assert!(matches!(
            Profile::from_toml(&bad_pattern),
            Err(ProfileError::UnknownVar(_))
        ));
    }

    #[test]
    fn parses_save_patterns() {
        assert_eq!(
            parse_pattern("00050000/{title_id}/user/{account}").unwrap(),
            vec![
                PatternPart::Literal("00050000".into()),
                PatternPart::Var("title_id".into()),
                PatternPart::Literal("user".into()),
                PatternPart::Var("account".into()),
            ]
        );
        assert!(parse_pattern("../{account}").is_err());
        assert!(parse_pattern("/abs/{account}").is_err());
        assert!(
            parse_pattern("a{account}").is_err(),
            "a variable must be a whole component"
        );
    }

    #[test]
    fn games_section_is_optional_and_checked() {
        let p = Profile::from_toml(CEMU).unwrap();
        let g = p.games.unwrap();
        assert_eq!(g.dirs.unwrap().key, "content/GamePaths/Entry");
        assert_eq!(g.scan.unwrap().key_last, Some(8));
        let start = CEMU.find("[games]").unwrap();
        let end = start + CEMU[start..].find("\n\n").unwrap();
        let without = format!("{}{}", &CEMU[..start], &CEMU[end..]);
        assert!(Profile::from_toml(&without).unwrap().games.is_none());
        for (from, to) in [
            ("{ file = \"settings.xml\"", "{ file = \"../settings.xml\""),
            ("{ file = \"settings.xml\"", "{ file = \"a/settings.xml\""),
            ("marker = \"meta/meta.xml\"", "marker = \"../meta.xml\""),
            ("marker = \"meta/meta.xml\"", "marker = \"/etc/passwd\""),
            ("key_last = 8", "key_last = 0"),
            ("name = \"menu/longname_en\"", "name = \"menu/../x\""),
        ] {
            let text = CEMU.replace(from, to);
            assert_ne!(text, CEMU, "{from}");
            assert_eq!(
                Profile::from_toml(&text).unwrap_err(),
                ProfileError::Field("games"),
                "{to}"
            );
        }
        let exe = CEMU.replace("[games]\n", "[games]\nexe = \"/bin/sh\"\n");
        assert!(matches!(
            Profile::from_toml(&exe),
            Err(ProfileError::Toml(_))
        ));
    }

    #[test]
    fn ini_dirs_and_file_rules_are_checked() {
        let ok = Profile::from_toml(DOLPHIN).unwrap();
        assert!(!Profile::from_toml(CEMU).unwrap().stream_prefix());
        assert!(ok.games.unwrap().dirs.unwrap().format.is_some());
        for (from, to) in [
            ("format = \"ini\"", "format = \"json\""),
            ("key = \"General/ISOPath\"", "key = \"ISOPath\""),
            ("key = \"General/ISOPath\"", "key = \"General/ISOPath/x\""),
            ("count = \"General/ISOPaths\", ", ""),
            ("count = \"General/ISOPaths\"", "count = \"General/../x\""),
            (
                "recursive = \"General/RecursiveISOPaths\"",
                "recursive = \"Recursive\"",
            ),
            ("reader = \"gc_disc\"", "reader = \"exec\""),
            ("\".iso\", ", "\"iso\", "),
            ("\".iso\", ", "\"./iso\", "),
            ("\".iso\", ", "\".i so\", "),
            (
                "suffixes = [\".iso\", \".gcm\", \".ciso\", \".rvz\", \".wia\"]",
                "suffixes = []",
            ),
        ] {
            let text = DOLPHIN.replace(from, to);
            assert_ne!(text, DOLPHIN, "{from}");
            assert_eq!(
                Profile::from_toml(&text).unwrap_err(),
                ProfileError::Field("games"),
                "{to}"
            );
        }
        // XML dirs take no INI fields.
        let text = CEMU.replace(
            "key = \"content/GamePaths/Entry\" }",
            "key = \"content/GamePaths/Entry\", count = \"a/b\" }",
        );
        assert_ne!(text, CEMU);
        assert_eq!(
            Profile::from_toml(&text).unwrap_err(),
            ProfileError::Field("games")
        );
        let text = DOLPHIN.replace("stream_prefix = true", "stream_prefix = \"yes\"");
        assert!(matches!(
            Profile::from_toml(&text),
            Err(ProfileError::Toml(_))
        ));
    }

    #[test]
    fn the_cemu_title_rules_are_read_and_checked() {
        let p = Profile::from_toml(CEMU).unwrap();
        let games = p.games.as_ref().unwrap();
        let scan = games.scan.as_ref().unwrap();
        assert_eq!(scan.base.as_deref(), Some("00050000"));
        assert_eq!(scan.app.as_deref(), Some("code/app.xml"));
        assert_eq!(scan.product.as_deref(), Some("menu/product_code"));
        assert_eq!(games.files.as_ref().unwrap().reader, READER_WIIU);
        let lang = games.language.as_ref().unwrap();
        assert_eq!(lang.element("5").as_deref(), Some("menu/longname_es"));
        assert_eq!(lang.element(" 11 ").as_deref(), Some("menu/longname_zht"));
        assert_eq!(lang.element("12"), None);
        assert_eq!(lang.element("-1"), None);
        assert_eq!(lang.element(""), None);
        let titles = games.titles.as_ref().unwrap();
        assert_eq!(titles.saves.as_deref(), Some("{mlc}/usr/save/00050000"));
        for (from, to) in [
            ("base = \"00050000\"", "base = \"0005000G\""),
            ("base = \"00050000\"", "base = \"\""),
            ("app_key = \"app/title_id\", ", ""),
            ("app = \"code/app.xml\"", "app = \"../app.xml\""),
            ("product = \"menu/product_code\"", "product = \"/x\""),
            (
                "name = \"menu/longname_{lang}\"",
                "name = \"menu/longname_es\"",
            ),
            (
                "name = \"menu/longname_{lang}\"",
                "name = \"menu/{lang}{lang}\"",
            ),
            ("codes = [\"ja\", ", "codes = [\"JA\", "),
            (
                "file = \"settings.xml\", key = \"content/console_language\"",
                "file = \"a/settings.xml\", key = \"content/console_language\"",
            ),
            // The Wii U reader needs the product code element.
            (", product = \"menu/product_code\"", ""),
        ] {
            let text = CEMU.replace(from, to);
            assert_ne!(text, CEMU, "{from}");
            assert_eq!(
                Profile::from_toml(&text).unwrap_err(),
                ProfileError::Field("games"),
                "{to}"
            );
        }
        let text = CEMU.replace("{mlc}/usr/title", "{nope}/usr/title");
        assert!(matches!(
            Profile::from_toml(&text),
            Err(ProfileError::UnknownVar(_))
        ));
    }

    #[test]
    fn rejects_profiles_that_break_the_rules() {
        let bad_layout = CEMU.replace("per_game_user_dir", "container");
        assert!(matches!(
            Profile::from_toml(&bad_layout),
            Err(ProfileError::Unsupported(_))
        ));
        let bad_var = CEMU.replace("{xdg_data}/Cemu", "{nope}/Cemu");
        assert!(matches!(
            Profile::from_toml(&bad_var),
            Err(ProfileError::UnknownVar(_))
        ));
        let extra = format!("{CEMU}\nrun = \"/bin/sh\"\n");
        assert!(
            matches!(Profile::from_toml(&extra), Err(ProfileError::Toml(_))),
            "no unknown fields"
        );
        let bad_process = CEMU.replace("\"cemu\"]", "\"/usr/bin/cemu\"]");
        assert!(matches!(
            Profile::from_toml(&bad_process),
            Err(ProfileError::Field(_))
        ));
    }
}
