//! The argv that starts a game: the user's executable prefix, then the profile's `launch.args`
//! (emulator-profiles §Schema, config-and-cli §Config file). argv only, never a shell (B2).

use std::ffi::OsString;

use lemusync_core::profile::Profile;

use crate::{Engine, EngineError, games, grants, profiles};

impl Engine {
    /// `exe` from `[emulators.<emulator>]` (else `flatpak run <app id>` for a Flatpak install,
    /// D56), then the profile's `launch.args` with `{game_path}` set to the game's path from the
    /// catalog ([`Engine::games`]: `games."<title id>"` first, then the detected path) and
    /// `{account}` to the player's `account` on this device, each as one argument. Nothing is
    /// joined into a string. `game` may be a catalog key or a save stream key the catalog game
    /// owns (`game_ref::owns`).
    ///
    /// # Errors
    /// `Usage` for an unknown emulator or one whose profile can't launch, and
    /// `game_not_found:<config key>` when no source knows the game; `NotSetUp` without `exe`
    /// and without a Flatpak install; `Config` for an empty `exe` element or a relative game
    /// path (it could be read as an option).
    pub fn launch_argv(
        &self,
        emulator: &str,
        game: &str,
        account: &str,
    ) -> Result<Vec<OsString>, EngineError> {
        let profile = profiles::bundled()?
            .into_iter()
            .find(|p| p.id == emulator)
            .ok_or_else(|| EngineError::Usage(format!("unknown emulator {emulator}")))?;
        let settings = self.config.emulators.get(emulator);
        let exe = settings.map(|s| s.exe.as_slice()).unwrap_or_default();
        if exe.iter().any(String::is_empty) {
            return Err(EngineError::Config(format!(
                "emulators.{emulator}.exe has an empty element"
            )));
        }
        let prefix: Vec<OsString> = if exe.is_empty() {
            self.flatpak_run(&profile, settings.and_then(|s| s.root.as_deref()))?
        } else {
            exe.iter().map(OsString::from).collect()
        };
        let game = game.to_ascii_lowercase();
        let games = self.catalog_for(emulator, &game)?;
        let entry = games::catalog_entry(&games, emulator, &game);
        let key = entry.map_or(game.as_str(), |g| g.key.as_str());
        let path = entry.and_then(|g| g.path.clone()).ok_or_else(|| {
            EngineError::Usage(format!("game_not_found:emulators.{emulator}.games.{key}"))
        })?;
        if !path.is_absolute() {
            return Err(EngineError::Config(format!(
                "emulators.{emulator}.games.{key} must be an absolute path"
            )));
        }
        let args = profile
            .launch_args(path.as_os_str(), account)
            .ok_or_else(|| EngineError::Usage(format!("{emulator} can't launch games")))?;
        Ok(prefix.into_iter().chain(args).collect())
    }

    /// D56: with no `exe`, a Flatpak install (its winning root is `{flatpak:<id>}`) starts as
    /// `<flatpak> run <id>`, `<flatpak>` the first of [`crate::Locations::flatpak`] that is a
    /// file. Nothing else is looked up: no `PATH` search, for `flatpak` or for a profile's
    /// process names (B2: profiles are data).
    ///
    /// # Errors
    /// `NotSetUp` when the install isn't a Flatpak; `Usage("flatpak_app_invalid:<emulator>")`
    /// for an app id `flatpak run` must not get; `Usage("flatpak_not_found:<emulator>")` when
    /// no `flatpak` program is found.
    fn flatpak_run(
        &self,
        profile: &Profile,
        override_root: Option<&std::path::Path>,
    ) -> Result<Vec<OsString>, EngineError> {
        let grants = &self.config.grants;
        let granted = |p: &std::path::Path| grants::is_granted(grants, p);
        let app = profiles::resolve(profile, &self.env.locations, override_root, &granted)?
            .and_then(|i| i.flatpak_app)
            .ok_or(EngineError::NotSetUp(
                "emulator executable ([emulators.<id>] exe)",
            ))?;
        if !profiles::valid_run_id(&app) {
            return Err(EngineError::Usage(format!(
                "flatpak_app_invalid:{}",
                profile.id
            )));
        }
        let flatpak = self
            .env
            .locations
            .flatpak
            .iter()
            .find(|p| p.is_absolute() && p.is_file())
            .ok_or_else(|| EngineError::Usage(format!("flatpak_not_found:{}", profile.id)))?;
        Ok(vec![
            flatpak.clone().into_os_string(),
            OsString::from("run"),
            OsString::from(app),
        ])
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::tests::test_env;
    use crate::{EmulatorOverride, Engine, EngineError};

    fn engine(dir: &std::path::Path, exe: &[&str], games: &[(&str, &str)]) -> Engine {
        let mut e = Engine::open(test_env(dir)).unwrap();
        e.config.emulators.insert(
            "cemu".into(),
            EmulatorOverride {
                root: None,
                exe: exe.iter().map(|s| (*s).to_owned()).collect(),
                games: games
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), PathBuf::from(v)))
                    .collect(),
                game_dirs: Vec::new(),
            },
        );
        e
    }

    #[test]
    fn builds_argv_with_the_game_path_as_one_element() {
        let dir = tempfile::tempdir().unwrap();
        // Absolute on every OS: a Unix-style `/games/…` isn't absolute on Windows.
        let game = dir.path().join("Zelda BotW; echo pwned").join("game.wux");
        let game = game.to_str().unwrap();
        let e = engine(
            dir.path(),
            &["flatpak", "run", "info.cemu.Cemu"],
            &[("101c9500", game)],
        );
        let argv = e.launch_argv("cemu", "101C9500", "80000002").unwrap();
        assert_eq!(
            argv,
            [
                "flatpak",
                "run",
                "info.cemu.Cemu",
                "-g",
                game,
                "-a",
                "80000002"
            ]
        );
    }

    #[test]
    fn refuses_a_missing_or_empty_exe_and_a_missing_or_relative_game() {
        let dir = tempfile::tempdir().unwrap();
        let games = [("101c9500", "/g/game.wux"), ("101c9400", "-h")];
        let none = engine(dir.path(), &[], &games);
        assert!(matches!(
            none.launch_argv("cemu", "101c9500", "80000001"),
            Err(EngineError::NotSetUp(_))
        ));
        drop(none);
        let blank = engine(dir.path(), &[""], &games);
        assert!(matches!(
            blank.launch_argv("cemu", "101c9500", "80000001"),
            Err(EngineError::Config(_))
        ));
        drop(blank);
        let e = engine(dir.path(), &["/usr/bin/cemu"], &games);
        assert!(matches!(
            e.launch_argv("cemu", "101c9300", "80000001"),
            Err(EngineError::Usage(d)) if d == "game_not_found:emulators.cemu.games.101c9300"
        ));
        assert!(matches!(
            e.launch_argv("cemu", "101c9400", "80000001"),
            Err(EngineError::Config(_))
        ));
        assert!(matches!(
            e.launch_argv("nonesuch", "x", "80000001"),
            Err(EngineError::Usage(_))
        ));
    }

    #[test]
    fn a_flatpak_cemu_without_exe_starts_with_flatpak_run() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path().join("g.wux");
        let game_s = game.to_str().unwrap();
        let e = engine(dir.path(), &[], &[("101c9500", game_s)]);
        assert!(matches!(
            e.launch_argv("cemu", "101c9500", "80000001"),
            Err(EngineError::NotSetUp(_))
        ));
        drop(e);
        let loc = crate::Locations::under(dir.path());
        std::fs::create_dir_all(loc.home.join(".var/app/info.cemu.Cemu/data/Cemu")).unwrap();
        // No `flatpak` program at any of the absolute paths: a dedicated error, no PATH search.
        let e = engine(dir.path(), &[], &[("101c9500", game_s)]);
        assert!(matches!(
            e.launch_argv("cemu", "101c9500", "80000001"),
            Err(EngineError::Usage(d)) if d == "flatpak_not_found:cemu"
        ));
        drop(e);
        let flatpak = loc.flatpak[0].clone();
        std::fs::create_dir_all(flatpak.parent().unwrap()).unwrap();
        std::fs::write(&flatpak, b"").unwrap();
        let e = engine(dir.path(), &[], &[("101c9500", game_s)]);
        assert_eq!(
            e.launch_argv("cemu", "101c9500", "80000001").unwrap(),
            [
                flatpak.to_str().unwrap(),
                "run",
                "info.cemu.Cemu",
                "-g",
                game_s,
                "-a",
                "80000001"
            ]
        );
        drop(e);
        // A user exe always wins over the Flatpak default.
        let e = engine(dir.path(), &["/usr/bin/cemu"], &[("101c9500", game_s)]);
        assert_eq!(
            e.launch_argv("cemu", "101c9500", "80000001").unwrap()[0],
            "/usr/bin/cemu"
        );
    }

    #[test]
    fn a_flatpak_id_flatpak_run_must_not_get_is_its_own_error() {
        let dir = tempfile::tempdir().unwrap();
        let text =
            include_str!("../../../profiles/cemu.toml").replace("info.cemu.Cemu", "cemu.Cemu");
        let profile = lemusync_core::profile::Profile::from_toml(&text).unwrap();
        let loc = crate::Locations::under(dir.path());
        std::fs::create_dir_all(loc.home.join(".var/app/cemu.Cemu/data/Cemu")).unwrap();
        let e = engine(dir.path(), &[], &[]);
        assert!(matches!(
            e.flatpak_run(&profile, None),
            Err(EngineError::Usage(d)) if d == "flatpak_app_invalid:cemu"
        ));
    }

    fn meta(dir: &Path, id: &str) {
        std::fs::create_dir_all(dir.join("meta")).unwrap();
        std::fs::create_dir_all(dir.join("code")).unwrap();
        std::fs::write(
            dir.join("meta/meta.xml"),
            format!("<menu><title_id>{id}</title_id><longname_en>G</longname_en></menu>"),
        )
        .unwrap();
        std::fs::write(dir.join("code/g.rpx"), b"").unwrap();
    }

    #[test]
    fn a_detected_game_launches_without_config_and_the_override_still_wins() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("mine");
        meta(&mine.join("G"), "000500001010AA00");
        let mut e = engine(dir.path(), &["/usr/bin/cemu"], &[]);
        assert!(matches!(
            e.launch_argv("cemu", "1010aa00", "80000001"),
            Err(EngineError::Usage(_))
        ));
        e.config.emulators.get_mut("cemu").unwrap().game_dirs = vec![mine.clone()];
        e.config_changed();
        let argv = e.launch_argv("cemu", "1010AA00", "80000001").unwrap();
        assert_eq!(argv[2], mine.join("G").as_os_str());
        let other = dir.path().join("other.wux");
        e.config
            .emulators
            .get_mut("cemu")
            .unwrap()
            .games
            .insert("1010aa00".into(), other.clone());
        e.config_changed();
        let argv = e.launch_argv("cemu", "1010aa00", "80000001").unwrap();
        assert_eq!(argv[2], other.as_os_str());
    }

    #[test]
    fn a_game_added_inside_a_watched_folder_launches_without_waiting_for_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let mine = dir.path().join("mine");
        // The game folder exists when the catalog is cached; its metadata comes later, so no
        // watched folder changes its modification time.
        std::fs::create_dir_all(mine.join("G")).unwrap();
        let mut e = engine(dir.path(), &["/usr/bin/cemu"], &[]);
        e.config.emulators.get_mut("cemu").unwrap().game_dirs = vec![mine.clone()];
        e.config_changed();
        assert!(e.game_name("cemu", "1010aa00").is_none());
        let before = e.catalog_builds();
        meta(&mine.join("G"), "000500001010AA00");
        let argv = e.launch_argv("cemu", "1010aa00", "80000001").unwrap();
        assert_eq!(argv[2], mine.join("G").as_os_str());
        assert_eq!(e.catalog_builds(), before + 1, "one read again on the miss");
    }
}
