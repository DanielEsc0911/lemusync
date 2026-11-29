//! Game references: aliases and the resolver's candidates (config-and-cli §Game references).
//! Queries come from the command line and names from disk: both are data (B2).

use std::collections::{BTreeMap, BTreeSet};

use lemusync_api::{API_VERSION, AliasInfo, AliasesReport};
use lemusync_core::game_ref::{self, Candidate, RefError};

use crate::games::valid_key;
use crate::{Engine, EngineError, repo_config};

/// Characters of a user-typed query echoed back in an error.
const ECHO_MAX: usize = 100;
/// Candidates listed in an ambiguity error.
const LIST_MAX: usize = 20;

/// Control characters stripped and length capped.
pub(crate) fn echo(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(ECHO_MAX)
        .collect()
}

/// `^[a-z0-9][a-z0-9_-]{0,31}$`.
#[must_use]
pub fn valid_alias(alias: &str) -> bool {
    let b = alias.as_bytes();
    (1..=32).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
}

/// `"<emulator>/<game key>"`, both parts in the game-key alphabet.
#[must_use]
pub fn parse_target(target: &str) -> Option<(&str, &str)> {
    let (emu, key) = target.split_once('/')?;
    (valid_key(emu) && valid_key(key)).then_some((emu, key))
}

/// `id` is one of the bundled emulator profiles.
#[must_use]
pub fn is_emulator(id: &str) -> bool {
    crate::profiles::bundled().is_ok_and(|all| all.iter().any(|p| p.id == id))
}

fn label(c: &Candidate) -> String {
    let id = format!("{}/{}", c.emulator, c.key);
    match &c.name {
        Some(n) => format!("{} ({id})", echo(n)),
        None => id,
    }
}

/// The resolver's errors as usage errors: `game_unknown:<query>` or
/// `game_ambiguous:<every candidate>`.
fn usage(query: &str, e: &RefError<'_>) -> EngineError {
    match e {
        RefError::NotFound => EngineError::Usage(format!("game_unknown:{}", echo(query.trim()))),
        RefError::Ambiguous(list) => {
            let mut shown: Vec<String> = list.iter().take(LIST_MAX).map(|c| label(c)).collect();
            if list.len() > LIST_MAX {
                shown.push("…".into());
            }
            EngineError::Usage(format!("game_ambiguous:{}", shown.join("; ")))
        }
    }
}

/// Adds `(emulator, key, name)` to `out`, keeping the first name known.
fn add(
    out: &mut BTreeMap<(String, String), Option<String>>,
    emu: String,
    key: String,
    name: Option<String>,
) {
    let slot = out.entry((emu, key)).or_insert(None);
    if slot.is_none() {
        *slot = name;
    }
}

impl Engine {
    /// The candidates `games` (installed here) and the aliases give, without the repo.
    #[must_use]
    pub(crate) fn local_candidates(&self) -> Vec<Candidate> {
        let mut games = BTreeMap::new();
        for g in self.catalog().unwrap_or_default().iter() {
            add(
                &mut games,
                g.emulator.clone(),
                g.key.clone(),
                g.name.clone(),
            );
        }
        self.candidates_from(games)
    }

    fn candidates_from(
        &self,
        mut games: BTreeMap<(String, String), Option<String>>,
    ) -> Vec<Candidate> {
        for target in self.config.aliases.values() {
            if let Some((emu, key)) = parse_target(target) {
                add(&mut games, emu.to_owned(), key.to_owned(), None);
            }
        }
        // A custom name is a candidate too, and its name tier uses the custom name (D54).
        let custom = self.custom_names();
        for (emu, key) in custom.keys() {
            add(&mut games, emu.clone(), key.clone(), None);
        }
        games
            .into_iter()
            .map(|((emulator, key), name)| {
                let name = custom
                    .get(&(emulator.clone(), key.clone()))
                    .cloned()
                    .or(name);
                let target = format!("{emulator}/{key}");
                Candidate {
                    aliases: self
                        .config
                        .aliases
                        .iter()
                        .filter(|(_, t)| **t == target)
                        .map(|(a, _)| a.clone())
                        .collect(),
                    emulator,
                    key,
                    name,
                }
            })
            .collect()
    }

    /// Every game a command can name: installed here, aliased, or synced in the repo (when this
    /// device has one; those have no name).
    ///
    /// # Errors
    /// Storage errors while reading the repo config.
    pub async fn game_candidates(&mut self) -> Result<Vec<Candidate>, EngineError> {
        let mut games = BTreeMap::new();
        for g in self.catalog().unwrap_or_default().iter() {
            add(
                &mut games,
                g.emulator.clone(),
                g.key.clone(),
                g.name.clone(),
            );
        }
        if self.config.repo.is_some() {
            self.ensure_repo().await?;
            let config = repo_config::load(self.repo_ref()?, &self.state)
                .await?
                .config;
            for pid in config.players.keys() {
                for (emu, key) in config.games_of(*pid) {
                    if valid_key(&emu) && valid_key(&key) {
                        add(&mut games, emu, key, None);
                    }
                }
            }
        }
        Ok(self.candidates_from(games))
    }

    /// Resolves a game typed by the user to `(emulator, key)`.
    ///
    /// # Errors
    /// `Usage` (`game_unknown`, `game_ambiguous`); storage errors as [`Engine::game_candidates`].
    pub async fn resolve_game(
        &mut self,
        query: &str,
        emulator: Option<&str>,
    ) -> Result<(String, String), EngineError> {
        let candidates = self.game_candidates().await?;
        game_ref::resolve(query, emulator, &candidates)
            .map(|c| (c.emulator.clone(), c.key.clone()))
            .map_err(|e| usage(query, &e))
    }

    /// Checks that `alias` may point at `target`: valid syntax, a bundled emulator and a key in
    /// the game-key alphabet (the game needn't be installed or synced yet), not the key of
    /// another game in `known`, not taken by another game.
    pub(crate) fn check_alias(
        &self,
        alias: &str,
        target: &str,
        known: &[Candidate],
        replace: bool,
    ) -> Result<(), EngineError> {
        if !valid_alias(alias) {
            return Err(EngineError::Usage(format!("alias_invalid:{}", echo(alias))));
        }
        let Some((emu, key)) = parse_target(target) else {
            return Err(EngineError::Usage(format!(
                "config_bad_value:aliases.{alias}"
            )));
        };
        if !is_emulator(emu) {
            return Err(EngineError::Usage(format!(
                "config_unknown_emulator:{}",
                echo(emu)
            )));
        }
        if known
            .iter()
            .any(|c| c.key.eq_ignore_ascii_case(alias) && (c.emulator != emu || c.key != key))
        {
            return Err(EngineError::Usage(format!("alias_is_key:{alias}")));
        }
        if !replace && self.config.aliases.get(alias).is_some_and(|t| t != target) {
            return Err(EngineError::Usage(format!("alias_taken:{alias}")));
        }
        Ok(())
    }

    /// Resolves `query` like [`Engine::resolve_game`]; a game no candidate knows may be given
    /// as `<emulator>/<key>` or `--emu <id> <key>` (the targets `config set aliases.<alias>`
    /// takes). Also returns the candidates it looked at.
    pub(crate) async fn resolve_or_target(
        &mut self,
        query: &str,
        emulator: Option<&str>,
    ) -> Result<(String, String, Vec<Candidate>), EngineError> {
        let candidates = self.game_candidates().await?;
        let (emu, key) = match game_ref::resolve(query, emulator, &candidates) {
            Ok(c) => (c.emulator.clone(), c.key.clone()),
            Err(RefError::NotFound) => {
                let lower = query.trim().to_ascii_lowercase();
                let target = match emulator {
                    Some(e) if !lower.contains('/') => format!("{e}/{lower}"),
                    _ => lower,
                };
                match parse_target(&target) {
                    Some((e, k)) if emulator.is_none_or(|want| want == e) => {
                        (e.to_owned(), k.to_owned())
                    }
                    _ => return Err(usage(query, &RefError::NotFound)),
                }
            }
            Err(e) => return Err(usage(query, &e)),
        };
        Ok((emu, key, candidates))
    }

    /// `games alias <game> <alias>`: resolves `query` and stores the resolved
    /// `<emulator>/<key>`, never the query. Refuses an ambiguous game, and an alias another
    /// game already has (`alias_taken`).
    ///
    /// # Errors
    /// As [`Engine::resolve_game`] and [`Engine::config_set`].
    pub async fn alias_add(
        &mut self,
        query: &str,
        emulator: Option<&str>,
        alias: &str,
    ) -> Result<(String, String), EngineError> {
        self.alias_write(query, emulator, alias, false).await
    }

    /// `games alias <game> <alias> --replace`: as [`Engine::alias_add`], but an alias another
    /// game has is re-pointed. Still never another game's key.
    ///
    /// # Errors
    /// As [`Engine::alias_add`], without `alias_taken`.
    pub async fn alias_replace(
        &mut self,
        query: &str,
        emulator: Option<&str>,
        alias: &str,
    ) -> Result<(String, String), EngineError> {
        self.alias_write(query, emulator, alias, true).await
    }

    async fn alias_write(
        &mut self,
        query: &str,
        emulator: Option<&str>,
        alias: &str,
        replace: bool,
    ) -> Result<(String, String), EngineError> {
        let (emu, key, candidates) = self.resolve_or_target(query, emulator).await?;
        self.write_alias(alias, &format!("{emu}/{key}"), &candidates, replace)?;
        Ok((emu, key))
    }

    /// `games rename-alias <old> <new>`: the same target under a new alias, in one config
    /// write. Renaming an alias to itself changes nothing.
    ///
    /// # Errors
    /// `Usage`: `alias_unknown` for `old`; `alias_invalid`, `alias_is_key` or `alias_taken`
    /// for `new`. Storage errors as [`Engine::game_candidates`].
    pub async fn alias_rename(
        &mut self,
        old: &str,
        new: &str,
    ) -> Result<(String, String), EngineError> {
        let Some(target) = self.config.aliases.get(old).cloned() else {
            return Err(EngineError::Usage(format!("alias_unknown:{}", echo(old))));
        };
        let Some((emu, key)) = parse_target(&target).map(|(e, k)| (e.to_owned(), k.to_owned()))
        else {
            return Err(EngineError::Usage(format!(
                "config_bad_value:aliases.{old}"
            )));
        };
        if old != new {
            let known = self.game_candidates().await?;
            self.check_alias(new, &target, &known, false)?;
            // Checked again on the file as read for the write, so an alias another writer
            // just gave `new` is never overwritten.
            let mut taken = false;
            let wrote = self.edit_config(&format!("aliases.{new}"), |doc| {
                let now = doc
                    .get("aliases")
                    .and_then(|a| a.get(new))
                    .and_then(toml_edit::Item::as_str);
                if now.is_some_and(|t| t != target) {
                    taken = true;
                    return false;
                }
                let root = doc.as_table_mut();
                let set = crate::config_keys::set_in(
                    root,
                    &["aliases"],
                    new,
                    toml_edit::value(target.as_str()),
                );
                crate::config_keys::unset_in(root, &["aliases"], old);
                set.is_some()
            });
            if taken {
                return Err(EngineError::Usage(format!("alias_taken:{new}")));
            }
            wrote?;
        }
        Ok((emu, key))
    }

    /// `games aliases`: every alias, its target, the game's name when known, and whether the
    /// target is missing from this device's catalog.
    #[must_use]
    pub fn aliases_report(&self) -> AliasesReport {
        // When the catalog can't be read, nothing is called stale: a read error isn't
        // evidence that the game is gone.
        let here: Option<BTreeSet<(String, String)>> = self
            .games()
            .ok()
            .map(|games| games.into_iter().map(|g| (g.emulator, g.key)).collect());
        let names = self.game_names();
        let aliases = self
            .config
            .aliases
            .iter()
            .filter_map(|(alias, target)| {
                let (emu, key) = parse_target(target)?;
                let id = (emu.to_owned(), key.to_owned());
                Some(AliasInfo {
                    alias: alias.clone(),
                    name: names.get(&id).cloned(),
                    stale: here.as_ref().is_some_and(|h| !h.contains(&id)),
                    emulator: id.0,
                    key: id.1,
                })
            })
            .collect();
        AliasesReport {
            api_version: API_VERSION,
            aliases,
        }
    }

    /// `games unalias <alias>`.
    ///
    /// # Errors
    /// `Usage` (`alias_unknown`) when there's no such alias; as [`Engine::config_unset`].
    pub fn alias_remove(&mut self, alias: &str) -> Result<(), EngineError> {
        if !self.config.aliases.contains_key(alias) {
            return Err(EngineError::Usage(format!("alias_unknown:{}", echo(alias))));
        }
        self.config_unset(&format!("aliases.{alias}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_syntax() {
        for ok in ["botw", "a", "9", "mk8-dx_2", &"a".repeat(32)] {
            assert!(valid_alias(ok), "{ok}");
        }
        for bad in ["", "-a", "_a", "Botw", "a b", "a.b", "ñ", &"a".repeat(33)] {
            assert!(!valid_alias(bad), "{bad}");
        }
    }

    #[test]
    fn targets_are_emulator_slash_key() {
        assert_eq!(parse_target("cemu/101c9400"), Some(("cemu", "101c9400")));
        for bad in [
            "cemu",
            "cemu/",
            "/101c9400",
            "cemu/a/b",
            "cemu/../x",
            "Cemu/1",
        ] {
            assert_eq!(parse_target(bad), None, "{bad}");
        }
    }

    #[test]
    fn ambiguity_lists_every_candidate() {
        let c = |key: &str, name: Option<&str>| Candidate {
            emulator: "dolphin".into(),
            key: key.into(),
            name: name.map(Into::into),
            aliases: vec![],
        };
        let all = [c("gale01", Some("Melee (USA)")), c("galp01", None)];
        let EngineError::Usage(text) = usage("melee", &RefError::Ambiguous(all.iter().collect()))
        else {
            panic!()
        };
        assert_eq!(
            text,
            "game_ambiguous:Melee (USA) (dolphin/gale01); dolphin/galp01"
        );
        let EngineError::Usage(text) = usage(" x\u{1b} ", &RefError::NotFound) else {
            panic!()
        };
        assert_eq!(text, "game_unknown:x");
    }
}
