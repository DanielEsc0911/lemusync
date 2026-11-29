//! `lemusync games` and its alias and name subcommands, and game names for every other output
//! (config-and-cli §Commands).
//! Local and offline: the engine's game catalog, never the store.

use lemusync_api::{AliasesReport, GameSource, GamesReport};
use lemusync_engine::EngineError;

use crate::GamesCmd;
use crate::daemon_client::Api;
use crate::i18n::{I18n, s};
use crate::output;

/// Characters of a name or path shown at most.
const SHOWN_MAX: usize = 300;

/// Control characters stripped and length capped: names and paths come from disk (B2).
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(SHOWN_MAX)
        .collect()
}

/// "Name (key)" when a name is known, else the key.
pub fn label(name: Option<&str>, key: &str) -> String {
    match name {
        Some(name) => format!("{} ({})", clean(name), clean(key)),
        None => clean(key),
    }
}

/// [`label`] with the name from the engine's catalog on this device.
pub fn label_of(
    names: &std::collections::BTreeMap<(String, String), String>,
    emulator: &str,
    key: &str,
) -> String {
    let key = key.to_lowercase();
    label(
        names
            .get(&(emulator.to_owned(), key.clone()))
            .map(String::as_str),
        &key,
    )
}

fn source_key(source: GameSource) -> &'static str {
    match source {
        GameSource::Config => "games-source-config",
        GameSource::Emulator => "games-source-emulator",
        GameSource::Scan => "games-source-scan",
    }
}

pub fn print(t: &I18n, r: &GamesReport) {
    if r.games.is_empty() {
        output::line(t, "games-none", &[]);
    }
    let no_path = t.t("games-no-path", &[]);
    for g in &r.games {
        let line = t.t(
            "games-line",
            &[
                ("emulator", s(g.emulator.clone())),
                ("name", s(clean(g.name.as_deref().unwrap_or(&g.key)))),
                ("key", s(clean(&g.key))),
                (
                    "path",
                    s(g.path.as_deref().map_or_else(|| no_path.clone(), clean)),
                ),
                ("source", s(t.t(source_key(g.source), &[]))),
            ],
        );
        if g.aliases.is_empty() {
            println!("{line}");
        } else {
            output::line(
                t,
                "games-line-aliases",
                &[
                    ("line", s(line)),
                    ("aliases", s(clean(&g.aliases.join(", ")))),
                ],
            );
        }
    }
}

/// `<emulator>/<key>`, with the name in front when known: "Name (cemu/101c9400)".
fn target_label(name: Option<&str>, emulator: &str, key: &str) -> String {
    label(name, &format!("{emulator}/{key}"))
}

fn print_aliases(t: &I18n, r: &AliasesReport) {
    if r.aliases.is_empty() {
        output::line(t, "games-aliases-none", &[]);
    }
    for a in &r.aliases {
        let msg = if a.stale {
            "games-aliases-stale"
        } else {
            "games-aliases-line"
        };
        output::line(
            t,
            msg,
            &[
                ("alias", s(clean(&a.alias))),
                (
                    "game",
                    s(target_label(a.name.as_deref(), &a.emulator, &a.key)),
                ),
            ],
        );
    }
}

/// `games <subcommand>`: aliases and custom names (config-and-cli §Game references, D54).
/// Each step is one request, so it works the same with the daemon and without (D35).
#[allow(clippy::too_many_lines)] // one match arm per subcommand, each a few lines
pub async fn run(api: &mut Api, cmd: &GamesCmd, t: &I18n, json: bool) -> Result<(), EngineError> {
    let v = lemusync_api::API_VERSION;
    match cmd {
        GamesCmd::Alias {
            game,
            alias,
            emu,
            replace,
        } => {
            let (emulator, key) = api.alias_add(game, emu.as_deref(), alias, *replace).await?;
            let names = api.game_names().await;
            if json {
                output::json(&serde_json::json!({
                    "api_version": v, "alias": alias, "emulator": emulator, "key": key,
                }));
            } else {
                output::line(
                    t,
                    "games-alias-done",
                    &[
                        ("alias", s(alias.clone())),
                        ("game", s(label_of(&names, &emulator, &key))),
                    ],
                );
            }
        }
        GamesCmd::Unalias { alias } => {
            api.alias_remove(alias).await?;
            if json {
                output::json(&serde_json::json!({ "api_version": v, "removed": alias }));
            } else {
                output::line(t, "games-unalias-done", &[("alias", s(alias.clone()))]);
            }
        }
        GamesCmd::RenameAlias { old, new } => {
            let (emulator, key) = api.alias_rename(old, new).await?;
            let names = api.game_names().await;
            if json {
                output::json(&serde_json::json!({
                    "api_version": v, "alias": new, "old": old, "emulator": emulator, "key": key,
                }));
            } else {
                output::line(
                    t,
                    "games-rename-alias-done",
                    &[
                        ("old", s(old.clone())),
                        ("new", s(new.clone())),
                        ("game", s(label_of(&names, &emulator, &key))),
                    ],
                );
            }
        }
        GamesCmd::Aliases => {
            let report = api.aliases().await?;
            if json {
                output::json(&report);
            } else {
                print_aliases(t, &report);
            }
        }
        GamesCmd::Name { game, name, emu } => {
            let (emulator, key) = api.name_set(game, emu.as_deref(), &name.join(" ")).await?;
            let names = api.game_names().await;
            let shown = names
                .get(&(emulator.clone(), key.clone()))
                .cloned()
                .unwrap_or_default();
            if json {
                output::json(&serde_json::json!({
                    "api_version": v, "emulator": emulator, "key": key, "name": shown,
                }));
            } else {
                output::line(
                    t,
                    "games-name-done",
                    &[
                        ("game", s(target_label(None, &emulator, &key))),
                        ("name", s(clean(&shown))),
                    ],
                );
            }
        }
        GamesCmd::Unname { game, emu } => {
            let (emulator, key) = api.name_remove(game, emu.as_deref()).await?;
            let names = api.game_names().await;
            if json {
                output::json(&serde_json::json!({
                    "api_version": v, "emulator": emulator, "key": key,
                    "name": names.get(&(emulator.clone(), key.clone())),
                }));
            } else {
                output::line(
                    t,
                    "games-unname-done",
                    &[("game", s(label_of(&names, &emulator, &key)))],
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_show_the_name_and_key_or_just_the_key() {
        assert_eq!(
            label(Some("Some\u{1b}[2J Game"), "101c9400"),
            "Some [2J Game (101c9400)"
        );
        assert_eq!(label(None, "101c9500"), "101c9500");
    }
}
