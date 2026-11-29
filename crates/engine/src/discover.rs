//! Accounts, save folders and orphaned saves of one install (players-and-accounts §Discovery).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use lemusync_api::{Warning, WarningCode};
use lemusync_core::account::{decode_mii_name, key_value};
use lemusync_core::profile::{PatternPart, Profile, parse_pattern};

use crate::fsx::{SaveDir, Scope};
use crate::profiles::Install;
use crate::{EngineError, fsx};

const MAX_ACCOUNT_FILE: u64 = 64 * 1024;
const TITLE_ID: &str = "[0-9a-f]{8}";
/// Used when a profile has no `[accounts]`: any single path component.
const ANY_COMPONENT: &str = r"[^/\\]+";

pub struct Account {
    pub id: String,
    pub name: Option<String>,
}

pub struct SaveFolder {
    pub game: String,
    pub account: String,
    /// The save folder, or for `per_game_file` the folder holding the game's file.
    pub path: PathBuf,
    /// The game's file name (lowercase) when `path` is shared by many games.
    pub only: Option<String>,
    pub orphaned: bool,
}

impl SaveFolder {
    #[must_use]
    pub fn scope(&self) -> Scope<'_> {
        Scope {
            dir: &self.path,
            only: self.only.as_deref(),
        }
    }
}

/// The one account of an emulator without `[accounts]`: its whole install, on this device.
/// A player maps to it with `accounts map <player> <emulator> main` (D51).
pub const IMPLICIT_ACCOUNT: &str = "main";
const MAX_GAME_KEY: usize = 64;

/// A game key from a file stem: lowercase `a-z 0-9 - _`, the charset `config set` accepts.
fn file_game_key(stem: &str) -> Option<String> {
    let key = stem.to_lowercase();
    ((1..=MAX_GAME_KEY).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')))
    .then_some(key)
}

pub struct Discovery {
    pub accounts: Vec<Account>,
    pub saves: Vec<SaveFolder>,
    pub shared_not_empty: Vec<PathBuf>,
    /// Folders skipped because they are reached through a symlink (`UnreadableFolder`).
    pub warnings: Vec<Warning>,
}

/// Compiles `pattern` anchored, so it must match a whole folder name.
fn regex(pattern: &str) -> Result<regex::Regex, EngineError> {
    regex::Regex::new(&format!("^(?:{pattern})$"))
        .map_err(|_| EngineError::Config("invalid_regex".into()))
}

fn account_regex(profile: &Profile) -> Result<regex::Regex, EngineError> {
    regex(
        profile
            .accounts
            .as_ref()
            .map_or(ANY_COMPONENT, |a| a.id_regex.as_str()),
    )
}

fn safe_component(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\'])
}

fn dirs(path: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| safe_component(n))
        .collect();
    out.sort();
    out
}

/// Reads `name_file` if it is a small regular file (never through a symlink).
fn read_account_file(file: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(file).ok()?;
    if !meta.is_file() || meta.len() > MAX_ACCOUNT_FILE {
        return None;
    }
    std::fs::read_to_string(file).ok()
}

/// `(file name, game key)` of every regular file in `dir` named `<key><suffix>` (suffix matched
/// without case). Symlinks, other types and names that aren't a valid key are skipped.
fn game_files(dir: &Path, suffix: &str) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = entries
        .flatten()
        .filter(|e| {
            std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_file() && !m.is_symlink())
        })
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|name| {
            let cut = name.len().checked_sub(suffix.len())?;
            let stem = name.get(..cut)?;
            name.get(cut..)?
                .eq_ignore_ascii_case(suffix)
                .then(|| file_game_key(stem).map(|k| (name.clone(), k)))
                .flatten()
        })
        .collect();
    out.sort();
    out
}

/// One save per game file in the folders `found`; a game in two regions keeps the first.
fn file_saves(found: &[(PathBuf, BTreeMap<String, String>)], suffix: &str) -> Vec<SaveFolder> {
    let mut saves: Vec<SaveFolder> = Vec::new();
    for (dir, _) in found.iter().filter(|(p, _)| p.is_dir()) {
        for (name, game) in game_files(dir, suffix) {
            if saves.iter().any(|s| s.game == game) {
                continue;
            }
            saves.push(SaveFolder {
                only: Some(name.to_lowercase()),
                game,
                account: IMPLICIT_ACCOUNT.to_owned(),
                path: dir.clone(),
                orphaned: false,
            });
        }
    }
    saves
}

/// The emulator's accounts, or its one implicit account when the profile has none.
fn read_accounts(profile: &Profile, install: &Install, account_re: &regex::Regex) -> Vec<Account> {
    let mut accounts = Vec::new();
    if let (Some(root), Some(acc)) = (&install.accounts_root, &profile.accounts) {
        for id in dirs(root).into_iter().filter(|d| account_re.is_match(d)) {
            let name = read_account_file(&root.join(&id).join(&acc.name_file))
                .and_then(|t| key_value(&t, &acc.name_key).and_then(decode_mii_name));
            accounts.push(Account { id, name });
        }
    } else if profile.accounts.is_none() {
        accounts.push(Account {
            id: IMPLICIT_ACCOUNT.to_owned(),
            name: None,
        });
    }
    accounts
}

fn unsupported_capture() -> EngineError {
    EngineError::Config("unsupported_capture".into())
}

/// # Errors
/// `Config` for an invalid `id_regex`, a bad pattern, or a capture the engine doesn't support.
pub fn discover(profile: &Profile, install: &Install) -> Result<Discovery, EngineError> {
    let account_re = account_regex(profile)?;
    let title_re = regex(TITLE_ID)?;
    let parts =
        parse_pattern(&profile.saves.pattern).map_err(|e| EngineError::Config(e.to_string()))?;
    let accounts = read_accounts(profile, install, &account_re);
    let mut found: Vec<(PathBuf, BTreeMap<String, String>)> =
        vec![(install.saves_root.clone(), BTreeMap::new())];
    for part in &parts {
        let mut next = Vec::new();
        for (path, bound) in found {
            match part {
                PatternPart::Literal(l) => next.push((path.join(l), bound)),
                PatternPart::AnyDir => {
                    for d in dirs(&path) {
                        next.push((path.join(&d), bound.clone()));
                    }
                }
                PatternPart::GameFile(_) => next.push((path, bound)),
                PatternPart::Var(v) => {
                    let re = match v.as_str() {
                        "title_id" => &title_re,
                        "account" => &account_re,
                        _ => return Err(unsupported_capture()),
                    };
                    for d in dirs(&path).into_iter().filter(|d| re.is_match(d)) {
                        let mut b = bound.clone();
                        b.insert(v.clone(), d.clone());
                        next.push((path.join(&d), b));
                    }
                }
            }
        }
        found = next;
    }
    let mut warnings = Vec::new();
    // Literal pattern components are followed by the file system; nothing below the saves root
    // may be a symlink, or discovery would report folders outside the grant (B2).
    let mut confined = |path: &Path| {
        let ok = fsx::ensure_no_symlinks(&install.saves_root, path).is_ok();
        if !ok {
            warnings.push(Warning {
                code: WarningCode::UnreadableFolder,
                detail: path.display().to_string(),
            });
        }
        ok
    };
    let mut found: Vec<_> = found.into_iter().filter(|(p, _)| confined(p)).collect();
    let known: Vec<&str> = accounts.iter().map(|a| a.id.as_str()).collect();
    let mut saves: Vec<SaveFolder> = Vec::new();
    if let Some(PatternPart::GameFile(suffix)) = parts.last() {
        saves = file_saves(&found, suffix);
        found = Vec::new();
    }
    saves.extend(
        found
            .into_iter()
            .filter(|(p, _)| p.is_dir())
            .filter_map(|(path, b)| {
                let game = b.get("title_id")?.to_lowercase();
                let account = b.get("account")?.clone();
                let orphaned =
                    install.accounts_root.is_some() && !known.contains(&account.as_str());
                Some(SaveFolder {
                    game,
                    account,
                    path,
                    only: None,
                    orphaned,
                })
            }),
    );
    saves.sort_by(|a, b| (&a.game, &a.account).cmp(&(&b.game, &b.account)));
    let mut shared_not_empty = Vec::new();
    for game in saves
        .iter()
        .map(|s| s.game.clone())
        .collect::<BTreeSet<_>>()
    {
        for shared in &profile.saves.shared {
            let rel = shared.replace("{title_id}", &game);
            let path = install.saves_root.join(rel);
            if confined(&path) && std::fs::read_dir(&path).is_ok_and(|mut d| d.next().is_some()) {
                shared_not_empty.push(path);
            }
        }
    }
    Ok(Discovery {
        accounts,
        saves,
        shared_not_empty,
        warnings,
    })
}

/// Where a (game, account) save lives, whether or not it exists yet: a folder, or for
/// `per_game_file` the shared folder plus the game's file name. For the region glob (`*`) the
/// folder already holding the game wins, else the first existing one.
///
/// # Errors
/// `Config` for an invalid pattern or regex, or an unsupported capture; `Usage` for a game or
/// account id the profile rejects, or `save_location_unknown` when no folder exists yet to put
/// a file game in.
pub fn save_folder(
    profile: &Profile,
    install: &Install,
    game: &str,
    account: &str,
) -> Result<SaveDir, EngineError> {
    let account_re = account_regex(profile)?;
    let game_ok = if profile.is_file_layout() {
        file_game_key(game).as_deref() == Some(game)
    } else {
        regex(TITLE_ID)?.is_match(game)
    };
    let account_ok = account_re.is_match(account)
        && safe_component(account)
        && (profile.accounts.is_some() || account == IMPLICIT_ACCOUNT);
    if !game_ok || !account_ok {
        return Err(EngineError::Usage("invalid_game_or_account".into()));
    }
    let parts =
        parse_pattern(&profile.saves.pattern).map_err(|e| EngineError::Config(e.to_string()))?;
    let mut paths = vec![install.saves_root.clone()];
    let mut only = None;
    for part in &parts {
        match part {
            PatternPart::Literal(l) => paths.iter_mut().for_each(|p| p.push(l)),
            PatternPart::Var(v) if v == "title_id" => paths.iter_mut().for_each(|p| p.push(game)),
            PatternPart::Var(v) if v == "account" => {
                for p in &mut paths {
                    p.push(account);
                }
            }
            PatternPart::Var(_) => return Err(unsupported_capture()),
            PatternPart::AnyDir => {
                paths = paths
                    .iter()
                    .flat_map(|p| dirs(p).into_iter().map(|d| p.join(d)))
                    .collect();
            }
            PatternPart::GameFile(suffix) => only = Some(format!("{game}{suffix}").to_lowercase()),
        }
    }
    let dir = match &only {
        Some(name) => paths
            .iter()
            .find(|p| {
                Scope {
                    dir: p,
                    only: Some(name),
                }
                .list()
                .is_ok_and(|l| !l.is_empty())
            })
            .or_else(|| paths.iter().find(|p| p.is_dir()))
            .cloned()
            .ok_or_else(|| EngineError::Usage("save_location_unknown".into()))?,
        None => paths.into_iter().next().unwrap_or_default(),
    };
    Ok(SaveDir { dir, only })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{TitleDirs, bundled};

    fn cemu() -> Profile {
        bundled().unwrap().remove(0)
    }

    fn install(root: &Path) -> Install {
        Install {
            emulator: "cemu".into(),
            base: root.to_path_buf(),
            config_dir: root.to_path_buf(),
            saves_root: root.join("mlc01/usr/save"),
            accounts_root: Some(root.join("mlc01/usr/save/system/act")),
            warnings: Vec::new(),
            provisional: false,
            flatpak_app: None,
            title_dirs: TitleDirs::default(),
        }
    }

    fn with_pattern(pattern: &str) -> Profile {
        let text = include_str!("../../../profiles/cemu.toml")
            .replace("00050000/{title_id}/user/{account}", pattern);
        Profile::from_toml(&text).unwrap()
    }

    fn dolphin_install(root: &Path) -> (Profile, Install) {
        let profile = crate::profiles::bundled().unwrap().remove(1);
        let mut i = install(root);
        i.emulator = "dolphin".into();
        i.saves_root = root.join("GC");
        i.accounts_root = None;
        (profile, i)
    }

    #[test]
    fn a_gci_file_maps_to_a_stable_game_key_on_the_implicit_account() {
        let dir = tempfile::tempdir().unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../profiles/fixtures/dolphin/flatpak-gci-default/data/dolphin-emu");
        fsx::copy_tree(&fixture, dir.path()).unwrap();
        let (profile, i) = dolphin_install(dir.path());
        let card = dir.path().join("GC/USA/Card A");
        // Not games: another extension, a name that isn't a key, a symlink.
        std::fs::write(card.join("notes.txt"), b"x").unwrap();
        std::fs::write(card.join("Has Space.gci"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(card.join("notes.txt"), card.join("link.gci")).unwrap();
        let d = discover(&profile, &i).unwrap();
        assert_eq!(d.accounts.len(), 1);
        assert_eq!(d.accounts[0].id, IMPLICIT_ACCOUNT);
        let found: Vec<(&str, &str)> = d
            .saves
            .iter()
            .map(|s| (s.game.as_str(), s.account.as_str()))
            .collect();
        assert_eq!(
            found,
            [("01-gz2e-gczelda2", "main"), ("8p-gsae-sonicadv", "main")]
        );
        assert!(d.saves.iter().all(|s| !s.orphaned && s.path == card));
        let want = save_folder(&profile, &i, "01-gz2e-gczelda2", "main").unwrap();
        assert_eq!(want.dir, card);
        assert_eq!(want.only.as_deref(), Some("01-gz2e-gczelda2.gci"));
        assert_eq!(
            discover(&profile, &i).unwrap().saves[0].game,
            "01-gz2e-gczelda2",
            "rediscovery gives the same key"
        );
    }

    #[test]
    fn save_folder_needs_an_existing_card_folder_and_the_implicit_account() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, i) = dolphin_install(dir.path());
        assert!(matches!(
            save_folder(&profile, &i, "01-gz2e-gczelda2", "main"),
            Err(EngineError::Usage(m)) if m == "save_location_unknown"
        ));
        std::fs::create_dir_all(dir.path().join("GC/EUR/Card A")).unwrap();
        let p = save_folder(&profile, &i, "01-gz2e-gczelda2", "main").unwrap();
        assert_eq!(p.dir, dir.path().join("GC/EUR/Card A"));
        for (g, a) in [("01-GZ2E-x", "main"), ("a/b", "main"), ("ok", "other")] {
            assert!(save_folder(&profile, &i, g, a).is_err(), "{g} {a}");
        }
    }

    #[test]
    fn two_regions_with_one_game_key_are_deterministic_and_a_symlinked_card_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, i) = dolphin_install(dir.path());
        for r in ["USA", "EUR"] {
            std::fs::create_dir_all(dir.path().join(format!("GC/{r}/Card A"))).unwrap();
            std::fs::write(dir.path().join(format!("GC/{r}/Card A/g.gci")), r).unwrap();
        }
        let first = discover(&profile, &i).unwrap();
        assert_eq!(first.saves.len(), 1, "one stream per key, no merge");
        let again = discover(&profile, &i).unwrap();
        assert_eq!(first.saves[0].path, again.saves[0].path);
        let found = save_folder(&profile, &i, "g", "main").unwrap();
        assert_eq!(found.dir, first.saves[0].path, "discover and restore agree");
        // A symlinked region folder pointing outside is not listed.
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(outside.path().join("Card A")).unwrap();
        std::fs::write(outside.path().join("Card A/evil.gci"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), dir.path().join("GC/JAP")).unwrap();
        let d = discover(&profile, &i).unwrap();
        assert!(d.saves.iter().all(|s| s.game != "evil"));
    }

    #[test]
    fn save_folder_builds_the_cemu_path() {
        let i = install(Path::new("/b"));
        let p = save_folder(&cemu(), &i, "101c9400", "80000001").unwrap();
        assert_eq!(
            p.dir,
            Path::new("/b/mlc01/usr/save/00050000/101c9400/user/80000001")
        );
        assert_eq!(p.only, None);
    }

    #[test]
    fn save_folder_rejects_ids_the_profile_does_not_allow() {
        let i = install(Path::new("/b"));
        for (g, a) in [
            ("101c9400", ".."),
            ("101c9400", ""),
            ("101c9400", "80000001/x"),
            ("101c9400", "x80000001"),
            ("101c9400", "800000011"),
            ("../c9400", "80000001"),
        ] {
            assert!(
                matches!(save_folder(&cemu(), &i, g, a), Err(EngineError::Usage(_))),
                "{g}/{a}"
            );
        }
    }

    #[test]
    fn an_unsupported_capture_is_a_config_error_not_a_guess() {
        let dir = tempfile::tempdir().unwrap();
        let p = with_pattern("00050000/{title_id}/{game}/{account}");
        let i = install(dir.path());
        std::fs::create_dir_all(i.saves_root.join("00050000/101c9400/user/80000001")).unwrap();
        let key = |e: Option<EngineError>| match e {
            Some(EngineError::Config(k)) => k,
            _ => String::new(),
        };
        let a = save_folder(&p, &i, "101c9400", "80000001").err();
        assert_eq!(key(a), "unsupported_capture");
        assert_eq!(key(discover(&p, &i).err()), "unsupported_capture");
    }

    #[test]
    fn an_invalid_account_regex_is_a_config_error() {
        let dir = tempfile::tempdir().unwrap();
        let text = include_str!("../../../profiles/cemu.toml")
            .replace(r#"id_regex = "^8[0-9a-f]{7}$""#, r#"id_regex = "8[""#);
        let p = Profile::from_toml(&text).unwrap();
        let i = install(dir.path());
        assert!(matches!(discover(&p, &i), Err(EngineError::Config(k)) if k == "invalid_regex"));
    }

    #[test]
    fn account_ids_must_match_the_whole_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let text = include_str!("../../../profiles/cemu.toml").replace(
            r#"id_regex = "^8[0-9a-f]{7}$""#,
            r#"id_regex = "8[0-9a-f]{7}""#,
        );
        let p = Profile::from_toml(&text).unwrap();
        let i = install(dir.path());
        let act = i.accounts_root.clone().unwrap();
        std::fs::create_dir_all(act.join("80000001")).unwrap();
        std::fs::create_dir_all(act.join("x80000001")).unwrap();
        std::fs::create_dir_all(act.join("800000011")).unwrap();
        let d = discover(&p, &i).unwrap();
        let ids: Vec<&str> = d.accounts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["80000001"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_account_file_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let i = install(dir.path());
        let acct = i.accounts_root.clone().unwrap().join("80000001");
        std::fs::create_dir_all(&acct).unwrap();
        let outside = dir.path().join("outside.dat");
        std::fs::write(&outside, "MiiName=00500061\n").unwrap();
        std::os::unix::fs::symlink(&outside, acct.join("account.dat")).unwrap();
        let d = discover(&cemu(), &i).unwrap();
        assert_eq!(d.accounts.len(), 1);
        assert_eq!(d.accounts[0].name, None);
    }

    #[test]
    fn an_account_folder_without_account_dat_is_known_and_not_orphaned() {
        let dir = tempfile::tempdir().unwrap();
        let i = install(dir.path());
        std::fs::create_dir_all(i.accounts_root.clone().unwrap().join("80000001")).unwrap();
        std::fs::create_dir_all(i.saves_root.join("00050000/101c9400/user/80000001")).unwrap();
        let d = discover(&cemu(), &i).unwrap();
        assert_eq!(d.accounts.len(), 1);
        assert_eq!(d.accounts[0].name, None);
        assert_eq!(d.saves.len(), 1);
        assert!(!d.saves[0].orphaned);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_literal_component_hides_the_saves_behind_it() {
        let dir = tempfile::tempdir().unwrap();
        let i = install(dir.path());
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(outside.join("101c9400/user/80000001")).unwrap();
        std::fs::create_dir_all(outside.join("101c9400/user/common")).unwrap();
        std::fs::write(outside.join("101c9400/user/common/x"), "x").unwrap();
        std::fs::create_dir_all(&i.saves_root).unwrap();
        std::os::unix::fs::symlink(&outside, i.saves_root.join("00050000")).unwrap();
        let d = discover(&cemu(), &i).unwrap();
        assert_eq!(d.saves.len(), 0);
        assert_eq!(d.shared_not_empty.len(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_literal_below_the_game_is_dropped_with_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let i = install(dir.path());
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(outside.join("80000001")).unwrap();
        let game = i.saves_root.join("00050000/101c9400");
        std::fs::create_dir_all(&game).unwrap();
        std::os::unix::fs::symlink(&outside, game.join("user")).unwrap();
        let d = discover(&cemu(), &i).unwrap();
        assert_eq!(d.saves.len(), 0);
        assert_eq!(d.warnings.len(), 1);
        assert_eq!(
            d.warnings[0].code,
            lemusync_api::WarningCode::UnreadableFolder
        );
    }
}
