//! Custom game display names: `[names.<emulator>] "<key>" = "<name>"` in `config.toml`
//! (config-and-cli §Game names, D54). Local to this device and never synced (D34). A custom
//! name wins over every detected one wherever names show; it is typed by the user, so it is
//! cleaned like a detected name (B2).

use std::collections::BTreeMap;

use crate::game_refs::echo;
use crate::games::clean_name;
use crate::{Engine, EngineError};

/// Every `(emulator, key)` → name of `names`, cleaned; empty names dropped.
fn cleaned(
    names: &BTreeMap<String, BTreeMap<String, String>>,
) -> BTreeMap<(String, String), String> {
    names
        .iter()
        .flat_map(|(emu, games)| {
            games.iter().filter_map(move |(key, name)| {
                Some(((emu.clone(), key.to_lowercase()), clean_name(name)?))
            })
        })
        .collect()
}

impl Engine {
    /// Every custom name on this device, by `(emulator, key)`.
    #[must_use]
    pub(crate) fn custom_names(&self) -> BTreeMap<(String, String), String> {
        cleaned(&self.config.names)
    }

    /// The name to show for `(emulator, key)`: the custom one, else `detected`.
    #[must_use]
    pub(crate) fn display_name(
        &self,
        emulator: &str,
        key: &str,
        detected: Option<String>,
    ) -> Option<String> {
        self.config
            .names
            .get(emulator)
            .and_then(|games| games.get(&key.to_lowercase()))
            .and_then(|n| clean_name(n))
            .or(detected)
    }

    /// `detected` with every custom name over it, including games the catalog doesn't know
    /// (a synced game not installed here still shows its custom name).
    #[must_use]
    pub(crate) fn with_custom_names(
        &self,
        mut detected: BTreeMap<(String, String), String>,
    ) -> BTreeMap<(String, String), String> {
        detected.extend(self.custom_names());
        detected
    }

    /// `games name <game> <name>`: resolves `query` (as `games alias` does, so a game not
    /// installed here may be given as `<emulator>/<key>`) and stores the name under its key.
    ///
    /// # Errors
    /// `Usage`: `name_invalid` when nothing is left after cleaning; as
    /// [`Engine::resolve_game`] and [`Engine::config_set`].
    pub async fn name_set(
        &mut self,
        query: &str,
        emulator: Option<&str>,
        name: &str,
    ) -> Result<(String, String), EngineError> {
        let Some(name) = clean_name(name) else {
            return Err(EngineError::Usage("name_invalid".into()));
        };
        let (emu, key, _) = self.resolve_or_target(query, emulator).await?;
        self.config_set(&format!("names.{emu}.{key}"), &[name])?;
        Ok((emu, key))
    }

    /// `games unname <game>`: back to the detected name.
    ///
    /// # Errors
    /// `Usage`: `name_unknown` when the game has no custom name; as [`Engine::resolve_game`]
    /// and [`Engine::config_unset`].
    pub async fn name_remove(
        &mut self,
        query: &str,
        emulator: Option<&str>,
    ) -> Result<(String, String), EngineError> {
        let (emu, key) = self.resolve_game(query, emulator).await?;
        if !self
            .config
            .names
            .get(&emu)
            .is_some_and(|games| games.contains_key(&key))
        {
            return Err(EngineError::Usage(format!(
                "name_unknown:{}",
                echo(query.trim())
            )));
        }
        self.config_unset(&format!("names.{emu}.{key}"))?;
        Ok((emu, key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_names_are_cleaned_and_keyed_in_lowercase() {
        let names = BTreeMap::from([(
            "cemu".to_owned(),
            BTreeMap::from([
                ("101c9400".to_owned(), " A\u{1b}B ".to_owned()),
                ("1fffff00".to_owned(), "\u{7}".to_owned()),
                ("1fffff01".to_owned(), "x".repeat(300)),
            ]),
        )]);
        let got = cleaned(&names);
        assert_eq!(got[&("cemu".into(), "101c9400".into())], "A B");
        assert!(!got.contains_key(&("cemu".into(), "1fffff00".into())));
        assert_eq!(
            got[&("cemu".into(), "1fffff01".into())].chars().count(),
            crate::games::MAX_NAME_CHARS
        );
    }

    #[test]
    fn invisible_format_characters_are_cleaned() {
        assert_eq!(clean_name("\u{202E}evil").as_deref(), Some("evil"));
        assert_eq!(
            clean_name("a\u{200B}b\u{2066}c\u{FEFF}d\u{061C}e").as_deref(),
            Some("a b c d e")
        );
        assert_eq!(clean_name("\u{200F}\u{202A}\u{2069}"), None);
    }
}
