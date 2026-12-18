//! Where `LemuSync` keeps its files (config-and-cli §Locations).

use std::path::{Path, PathBuf};

use crate::EngineError;

#[derive(Clone, Debug)]
pub struct Locations {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub home: PathBuf,
    pub xdg_data: PathBuf,
    pub xdg_config: PathBuf,
    /// Absolute paths where the `flatpak` program is looked for, first existing wins (D56).
    /// Never a `PATH` lookup.
    pub flatpak: Vec<PathBuf>,
    /// Android: the app-private mirrors of emulator folders, `<files>/trees` (D63). `None` elsewhere.
    pub trees_dir: Option<PathBuf>,
}

/// Where `flatpak` lives on a Linux system (D56).
/// `is_file` follows symlinks and the exe bit isn't checked: a non-executable file fails at
/// spawn with a clear error.
pub const FLATPAK_PATHS: [&str; 4] = [
    "/usr/bin/flatpak",
    "/bin/flatpak",
    "/usr/local/bin/flatpak",
    "/run/current-system/sw/bin/flatpak", // NixOS
];

impl Locations {
    /// # Errors
    /// `Config` when the OS reports no home directory.
    pub fn from_os() -> Result<Self, EngineError> {
        let project = directories::ProjectDirs::from("", "", "lemusync")
            .ok_or_else(|| EngineError::Config("no_home_dir".into()))?;
        let base = directories::BaseDirs::new()
            .ok_or_else(|| EngineError::Config("no_home_dir".into()))?;
        Ok(Self {
            config_dir: project.config_dir().to_path_buf(),
            data_dir: project.data_dir().to_path_buf(),
            home: base.home_dir().to_path_buf(),
            xdg_data: base.data_dir().to_path_buf(),
            xdg_config: base.config_dir().to_path_buf(),
            flatpak: FLATPAK_PATHS.iter().map(PathBuf::from).collect(),
            trees_dir: None,
        })
    }

    /// Everything under one folder, for tests and the two-device simulation. `flatpak` is
    /// `<root>/bin/flatpak`, present only if a test creates it.
    #[must_use]
    pub fn under(root: &Path) -> Self {
        let home = root.join("home");
        Self {
            config_dir: root.join("config/lemusync"),
            data_dir: root.join("data/lemusync"),
            xdg_data: home.join(".local/share"),
            xdg_config: home.join(".config"),
            flatpak: vec![root.join("bin/flatpak")],
            trees_dir: None,
            home,
        }
    }

    /// The app's private files folder on Android; every path stays under `files_dir` (D62).
    #[must_use]
    pub fn android(files_dir: &Path) -> Self {
        debug_assert!(files_dir.is_absolute());
        let home = files_dir.join("home");
        Self {
            config_dir: files_dir.join("config/lemusync"),
            data_dir: files_dir.join("data/lemusync"),
            xdg_data: home.join(".local/share"),
            xdg_config: home.join(".config"),
            flatpak: Vec::new(),
            trees_dir: Some(files_dir.join("trees")),
            home,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_locations_stay_under_files_dir() {
        let dir = tempfile::tempdir().unwrap();
        let files = dir.path().join("files");
        let files = files.as_path();
        let l = Locations::android(files);
        for p in [
            &l.config_dir,
            &l.data_dir,
            &l.home,
            &l.xdg_data,
            &l.xdg_config,
        ] {
            assert!(p.starts_with(files), "{p:?}");
        }
        assert_eq!(l.trees_dir.as_deref(), Some(files.join("trees").as_path()));
        assert_eq!(l.flatpak, Vec::<PathBuf>::new());
        assert!(Locations::under(files).trees_dir.is_none());
    }
}
