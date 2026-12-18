//! Bundled profiles (D8) and where an emulator is installed on this machine.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use lemusync_api::{Warning, WarningCode};
use lemusync_core::profile::{PLATFORM, Platform, Profile, expand};

use crate::{EngineError, Locations};

const BUNDLED: [&str; 2] = [
    include_str!("../../../profiles/cemu.toml"),
    include_str!("../../../profiles/dolphin.toml"),
];
const MAX_CONFIG_FILE: u64 = 1024 * 1024;

pub struct Install {
    pub emulator: String,
    pub base: PathBuf,
    pub config_dir: PathBuf,
    pub saves_root: PathBuf,
    pub accounts_root: Option<PathBuf>,
    pub warnings: Vec<Warning>,
    /// True when the emulator's config file exists but could not be read because it isn't
    /// granted, so the paths above come from profile defaults and may be stale. Sync must refuse
    /// provisional installs (Task 15); scan only reports them.
    pub provisional: bool,
    /// The Flatpak app id when the winning root is a `{flatpak:<id>}` template: without a
    /// user `exe`, `launch_argv` starts `flatpak run <id>` (D56).
    pub flatpak_app: Option<String>,
    /// `games.titles`, expanded (D57).
    pub title_dirs: TitleDirs,
}

/// The title metadata folders of `games.titles`, expanded for this install.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleDirs {
    pub saves: Option<PathBuf>,
    pub installed: Option<PathBuf>,
}

/// # Errors
/// `Config` if a bundled profile is invalid (a release bug).
pub fn bundled() -> Result<Vec<Profile>, EngineError> {
    BUNDLED
        .iter()
        .map(|t| Profile::from_toml(t).map_err(|e| EngineError::Config(e.to_string())))
        .collect()
}

/// The folder-relative subtrees an emulator's Android profile mirrors (D63).
///
/// # Errors
/// `Config` when there is no such bundled profile, it has no Android table or the table
/// mirrors nothing.
pub fn mirror_scope(emulator: &str) -> Result<Vec<String>, EngineError> {
    let profile = bundled()?
        .into_iter()
        .find(|p| p.id == emulator)
        .ok_or_else(|| EngineError::Config(format!("no profile {emulator}")))?;
    let scope = platform_for(&profile, "android")
        .map(|p| p.mirror.clone())
        .unwrap_or_default();
    if scope.is_empty() {
        return Err(EngineError::Config(format!(
            "{emulator} has no android mirror"
        )));
    }
    Ok(scope)
}

fn config_err(e: &impl ToString) -> EngineError {
    EngineError::Config(e.to_string())
}

/// The `<id>` of a root template that starts with `{flatpak:<id>}`.
fn flatpak_of(template: &str) -> Option<&str> {
    template
        .strip_prefix("{flatpak:")
        .and_then(|r| r.split('}').next())
}

/// An app id `flatpak run` may be given (D56): reverse-DNS, at least three dot-separated
/// elements of ASCII letters, digits, `_` and `-`, none starting with a digit or `-`, at most
/// 255 bytes. Stricter than [`valid_app_id`], which only keeps it a safe path component.
#[must_use]
pub fn valid_run_id(app: &str) -> bool {
    let parts: Vec<&str> = app.split('.').collect();
    app.len() <= 255
        && parts.len() >= 3
        && parts.iter().all(|p| {
            p.bytes()
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
}

/// A Flatpak app id is a path component built from reverse-DNS names: nothing else is allowed.
fn valid_app_id(app: &str) -> bool {
    !app.is_empty()
        && app != "."
        && app != ".."
        && app
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub(crate) fn platform_for<'a>(profile: &'a Profile, key: &str) -> Option<&'a Platform> {
    profile.platforms.get(key)
}

fn vars(
    profile: &Profile,
    loc: &Locations,
    key: &str,
) -> Result<BTreeMap<String, String>, EngineError> {
    let mut v = BTreeMap::new();
    v.insert("home".to_owned(), loc.home.display().to_string());
    v.insert("xdg_data".to_owned(), loc.xdg_data.display().to_string());
    v.insert(
        "xdg_config".to_owned(),
        loc.xdg_config.display().to_string(),
    );
    if let Some(trees) = &loc.trees_dir {
        let tree = trees.join(&profile.id);
        if std::fs::symlink_metadata(&tree).is_ok_and(|m| m.is_dir()) {
            v.insert("tree".to_owned(), tree.display().to_string());
        }
    }
    if let Some(platform) = platform_for(profile, key) {
        for t in platform
            .roots
            .iter()
            .chain(platform.config_roots.iter().flatten())
        {
            if let Some(app) = flatpak_of(t) {
                if !valid_app_id(app) {
                    return Err(EngineError::Config("invalid_flatpak_app_id".into()));
                }
                v.insert(
                    format!("flatpak:{app}"),
                    loc.home.join(".var/app").join(app).display().to_string(),
                );
            }
        }
    }
    Ok(v)
}

/// First existing root in the profile's order (or the user's override). `granted` gates every read.
/// A path read from the emulator's own config is never trusted as granted: callers check it again.
///
/// # Errors
/// `Config` for template errors in the profile.
pub fn resolve(
    profile: &Profile,
    loc: &Locations,
    override_root: Option<&Path>,
    granted: &dyn Fn(&Path) -> bool,
) -> Result<Option<Install>, EngineError> {
    // Locations with a trees folder are the Android host's (D62): its profiles read the
    // `android` table whatever the build target (this is what Linux tests run).
    let key = if loc.trees_dir.is_some() {
        "android"
    } else {
        PLATFORM
    };
    resolve_for(profile, loc, override_root, granted, key)
}

/// [`resolve`] against the `key` platform table (tests read the Android table on Linux).
pub(crate) fn resolve_for(
    profile: &Profile,
    loc: &Locations,
    override_root: Option<&Path>,
    granted: &dyn Fn(&Path) -> bool,
    key: &str,
) -> Result<Option<Install>, EngineError> {
    let Some(platform) = platform_for(profile, key) else {
        return Ok(None);
    };
    let mut vars = vars(profile, loc, key)?;
    let mut found = None;
    for (i, root) in platform.roots.iter().enumerate() {
        let Ok(base) = expand(root, &vars) else {
            continue;
        };
        let base = PathBuf::from(base);
        let wanted = override_root.is_none_or(|o| o == base);
        if wanted && base.is_dir() {
            let config = platform
                .config_roots
                .as_ref()
                .and_then(|c| c.get(i))
                .map_or(Ok(base.display().to_string()), |c| expand(c, &vars))
                .map_err(|e| config_err(&e))?;
            found = Some((base, PathBuf::from(config), flatpak_of(root)));
            break;
        }
    }
    if found.is_none()
        && let Some(o) = override_root.filter(|o| o.is_dir())
    {
        found = Some((o.to_path_buf(), o.to_path_buf(), None));
    }
    let Some((base, config_dir, flatpak_app)) = found else {
        return Ok(None);
    };
    vars.insert("base".to_owned(), base.display().to_string());
    let mut warnings = Vec::new();
    let mut provisional = false;
    for key in &profile.config_keys {
        let file = config_dir.join(&key.file);
        let value = if granted(&file) {
            read_xml_key(&file, &key.key)
        } else {
            if file.exists() {
                provisional = true;
                warnings.push(Warning {
                    code: WarningCode::NotGranted,
                    detail: config_dir.display().to_string(),
                });
            }
            None
        };
        let resolved = match value.filter(|v| Path::new(v).is_absolute()) {
            Some(v) => v,
            None => expand(&key.default, &vars).map_err(|e| config_err(&e))?,
        };
        vars.insert(key.var.clone(), resolved);
    }
    let saves_root = PathBuf::from(expand(&profile.saves.root, &vars).map_err(|e| config_err(&e))?);
    let accounts_root = profile
        .accounts
        .as_ref()
        .map(|a| expand(&a.root, &vars).map(PathBuf::from))
        .transpose()
        .map_err(|e| config_err(&e))?;
    let titles = profile.games.as_ref().and_then(|g| g.titles.as_ref());
    let title_dir = |t: &Option<String>| {
        t.as_deref()
            .map(|t| expand(t, &vars).map(PathBuf::from))
            .transpose()
            .map_err(|e| config_err(&e))
    };
    let title_dirs = TitleDirs {
        saves: titles.map(|t| title_dir(&t.saves)).transpose()?.flatten(),
        installed: titles
            .map(|t| title_dir(&t.installed))
            .transpose()?
            .flatten(),
    };
    Ok(Some(Install {
        emulator: profile.id.clone(),
        base,
        config_dir,
        saves_root,
        accounts_root,
        warnings,
        provisional,
        flatpak_app: flatpak_app.map(str::to_owned),
        title_dirs,
    }))
}

/// A small text file (at most 1 MiB), read with a bounded read: the size isn't trusted.
pub(crate) fn read_bounded(file: &Path) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(MAX_CONFIG_FILE + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= MAX_CONFIG_FILE).then_some(text)
}

/// `content/mlc_path`-style element path in a small XML file; `None` when missing, empty or
/// unreadable. The file is untrusted: the read is bounded, not just the metadata.
fn read_xml_key(file: &Path, key: &str) -> Option<String> {
    let text = read_bounded(file)?;
    let doc = roxmltree::Document::parse(&text).ok()?;
    let mut node = doc.root_element();
    let mut parts = key.split('/');
    if parts.next()? != node.tag_name().name() {
        return None;
    }
    for part in parts {
        node = node.children().find(|n| n.has_tag_name(part))?;
    }
    let value = node.text().unwrap_or("").trim().to_owned();
    (!value.is_empty()).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn locations_without_trees_resolve_the_linux_table() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        assert!(loc.trees_dir.is_none());
        write(
            &dir.path()
                .join("trees/dolphin/GC/USA/Card A/01-GZ2E-gczelda2.gci"),
            "x",
        );
        let dolphin = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "dolphin")
            .unwrap();
        let all = |_: &Path| true;
        assert!(resolve(&dolphin, &loc, None, &all).unwrap().is_none());
        assert!(!vars(&dolphin, &loc, PLATFORM).unwrap().contains_key("tree"));
    }

    #[test]
    fn android_tree_expands_only_when_its_folder_exists_and_finds_the_gci() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        let loc = Locations::android(&files);
        let dolphin = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "dolphin")
            .unwrap();
        let all = |_: &Path| true;
        assert!(
            resolve_for(&dolphin, &loc, None, &all, "android")
                .unwrap()
                .is_none()
        );
        write(
            &files.join("trees/dolphin/GC/USA/Card A/01-GZ2E-gczelda2.gci"),
            "x",
        );
        let i = resolve_for(&dolphin, &loc, None, &all, "android")
            .unwrap()
            .unwrap();
        assert_eq!(i.base, files.join("trees/dolphin"));
        assert_eq!(i.saves_root, files.join("trees/dolphin/GC"));
        let d = crate::discover::discover(&dolphin, &i).unwrap();
        assert_eq!(d.saves.len(), 1);
        assert_eq!(d.saves[0].game, "01-gz2e-gczelda2");
    }

    #[test]
    fn the_platform_key_selects_the_table() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        let dolphin = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "dolphin")
            .unwrap();
        assert!(
            resolve_for(&dolphin, &loc, None, &|_| true, "android")
                .unwrap()
                .is_none()
        );
        assert!(
            resolve_for(&dolphin, &loc, None, &|_| true, "nope")
                .unwrap()
                .is_none()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_tree_folder_is_not_a_tree() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(files.join("trees")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, files.join("trees/dolphin")).unwrap();
        let loc = Locations::android(&files);
        let dolphin = bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "dolphin")
            .unwrap();
        let v = vars(&dolphin, &loc, "android").unwrap();
        assert!(!v.contains_key("tree"));
    }

    fn cemu() -> Profile {
        bundled().unwrap().remove(0)
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn flatpak_wins_over_native_when_both_exist_and_native_is_used_alone() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        let native = loc.xdg_data.join("Cemu");
        std::fs::create_dir_all(&native).unwrap();
        let i = resolve(&cemu(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.base, native);
        assert_eq!(i.config_dir, loc.xdg_config.join("Cemu"));
        assert_eq!(i.saves_root, native.join("mlc01/usr/save"));
        let flat = loc.home.join(".var/app/info.cemu.Cemu/data/Cemu");
        std::fs::create_dir_all(&flat).unwrap();
        let i = resolve(&cemu(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.base, flat);
        assert_eq!(
            i.config_dir,
            loc.home.join(".var/app/info.cemu.Cemu/config/Cemu")
        );
    }

    fn dolphin() -> Profile {
        bundled()
            .unwrap()
            .into_iter()
            .find(|p| p.id == "dolphin")
            .unwrap()
    }

    #[test]
    fn dolphin_is_bundled_and_found_in_the_flatpak_data_folder() {
        assert_eq!(dolphin().id, "dolphin");
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        assert!(
            resolve(&dolphin(), &loc, None, &|_| true)
                .unwrap()
                .is_none()
        );
        let native = loc.xdg_data.join("dolphin-emu");
        std::fs::create_dir_all(&native).unwrap();
        let i = resolve(&dolphin(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.saves_root, native.join("GC"));
        let flat = loc
            .home
            .join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu");
        std::fs::create_dir_all(&flat).unwrap();
        let i = resolve(&dolphin(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.base, flat);
        assert_eq!(i.saves_root, flat.join("GC"));
        assert!(i.accounts_root.is_none() && !i.provisional);
    }

    #[test]
    fn the_flatpak_app_is_known_only_when_the_flatpak_root_wins() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        let native = loc.xdg_data.join("dolphin-emu");
        std::fs::create_dir_all(&native).unwrap();
        let i = resolve(&dolphin(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.flatpak_app, None);
        assert_eq!(i.config_dir, loc.xdg_config.join("dolphin-emu"));
        let app = loc.home.join(".var/app/org.DolphinEmu.dolphin-emu");
        std::fs::create_dir_all(app.join("data/dolphin-emu")).unwrap();
        let i = resolve(&dolphin(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.flatpak_app.as_deref(), Some("org.DolphinEmu.dolphin-emu"));
        assert_eq!(i.config_dir, app.join("config/dolphin-emu"));
        // A legacy ~/.dolphin-emu wins over both and keeps Dolphin.ini in its Config folder.
        let legacy = loc.home.join(".dolphin-emu");
        std::fs::create_dir_all(&legacy).unwrap();
        let i = resolve(&dolphin(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.flatpak_app, None);
        assert_eq!(i.config_dir, legacy.join("Config"));
        // A user root override on the Flatpak folder is still the Flatpak install.
        let i = resolve(
            &dolphin(),
            &loc,
            Some(&app.join("data/dolphin-emu")),
            &|_| true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(i.flatpak_app.as_deref(), Some("org.DolphinEmu.dolphin-emu"));
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let i = resolve(&dolphin(), &loc, Some(&elsewhere), &|_| true)
            .unwrap()
            .unwrap();
        assert_eq!(i.flatpak_app, None);
    }

    #[test]
    fn run_ids_are_reverse_dns() {
        for ok in ["org.DolphinEmu.dolphin-emu", "info.cemu.Cemu", "a.b._c"] {
            assert!(valid_run_id(ok), "{ok}");
        }
        for bad in [
            "",
            "info.cemu",
            "a..b",
            ".a.b.c",
            "a.b.1c",
            "a.b.-c",
            "a.b.c d",
            "--user.a.b",
            "a.b/c.d",
            &format!("a.b.{}", "c".repeat(260)),
        ] {
            assert!(!valid_run_id(bad), "{bad}");
        }
    }

    #[test]
    fn nothing_installed_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        assert!(resolve(&cemu(), &loc, None, &|_| true).unwrap().is_none());
    }

    #[test]
    fn settings_xml_mlc_path_is_used_only_when_granted_and_absolute() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        let native = loc.xdg_data.join("Cemu");
        std::fs::create_dir_all(&native).unwrap();
        let settings = loc.xdg_config.join("Cemu/settings.xml");
        // Built from the tempdir so it is absolute on every OS (`/x` has no drive on Windows).
        let elsewhere = dir.path().join("elsewhere/mlc");
        write(
            &settings,
            &format!(
                "<content><mlc_path>{}</mlc_path></content>",
                elsewhere.display()
            ),
        );
        let i = resolve(&cemu(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.saves_root, elsewhere.join("usr/save"));
        let i = resolve(&cemu(), &loc, None, &|_| false).unwrap().unwrap();
        assert_eq!(i.saves_root, native.join("mlc01/usr/save"));
        assert_eq!(i.warnings.len(), 1);
        write(
            &settings,
            "<content><mlc_path>relative/mlc</mlc_path></content>",
        );
        let i = resolve(&cemu(), &loc, None, &|_| true).unwrap().unwrap();
        assert_eq!(i.saves_root, native.join("mlc01/usr/save"));
    }

    #[test]
    fn an_oversized_or_broken_settings_file_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.xml");
        let pad = " ".repeat(usize::try_from(MAX_CONFIG_FILE).unwrap());
        write(
            &file,
            &format!("<content><mlc_path>/x</mlc_path>{pad}</content>"),
        );
        assert_eq!(read_xml_key(&file, "content/mlc_path"), None);
        write(&file, "<content><mlc_path>/x</mlc_path>");
        assert_eq!(read_xml_key(&file, "content/mlc_path"), None);
        write(&file, "<content><mlc_path>/x</mlc_path></content>");
        assert_eq!(
            read_xml_key(&file, "content/mlc_path").as_deref(),
            Some("/x")
        );
    }

    #[test]
    fn an_install_is_provisional_only_when_the_config_exists_but_is_not_granted() {
        let dir = tempfile::tempdir().unwrap();
        let loc = Locations::under(dir.path());
        std::fs::create_dir_all(loc.xdg_data.join("Cemu")).unwrap();
        let none = resolve(&cemu(), &loc, None, &|_| false).unwrap().unwrap();
        assert!(
            !none.provisional,
            "no settings.xml: the default is the answer"
        );
        write(
            &loc.xdg_config.join("Cemu/settings.xml"),
            "<content></content>",
        );
        let denied = resolve(&cemu(), &loc, None, &|_| false).unwrap().unwrap();
        assert!(denied.provisional);
        let granted = resolve(&cemu(), &loc, None, &|_| true).unwrap().unwrap();
        assert!(!granted.provisional);
    }

    #[test]
    fn flatpak_app_ids_are_validated() {
        for ok in ["info.cemu.Cemu", "a-b_c.D1"] {
            assert!(valid_app_id(ok), "{ok}");
        }
        for bad in ["", "..", ".", "a/b", "a\\b", "a b", "../x", "a:b", "é"] {
            assert!(!valid_app_id(bad), "{bad}");
        }
    }
}
