//! DTOs for the setup calls (3c Task 9): what a scan found, what `init` returns and what
//! `accounts map` did. Same rules as `model`: no wire types, no serde. The one secret that
//! reaches Dart is [`InitDto::recovery_key`] (shown once, never stored by the app); its
//! `Debug` hides it. Folder paths are the user's own (scan results the user confirms as
//! grants). The tests destructure every struct without `..`, so a new field forces a review.

use std::fmt;

use lemusync_api::{AccountReport, InitReport, InstallReport, MapResult, SaveReport, ScanReport};

/// What `init` created.
#[derive(Clone, PartialEq, Eq)]
pub struct InitDto {
    /// This device's name.
    pub device: String,
    /// The recovery key, shown once.
    pub recovery_key: String,
}

impl InitDto {
    pub(crate) fn new(report: &InitReport, recovery_key: String) -> Self {
        InitDto {
            device: report.device.clone(),
            recovery_key,
        }
    }
}

impl fmt::Debug for InitDto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InitDto")
            .field("device", &self.device)
            .field("recovery_key", &"..")
            .finish()
    }
}

/// An emulator account a scan found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountDto {
    pub id: String,
    pub name: Option<String>,
    /// The player it is mapped to, if any.
    pub player: Option<String>,
}

impl From<&AccountReport> for AccountDto {
    fn from(a: &AccountReport) -> Self {
        AccountDto {
            id: a.id.clone(),
            name: a.name.clone(),
            player: a.player.clone(),
        }
    }
}

/// Save data a scan found for one game and account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveDto {
    pub game: String,
    pub account: String,
    /// No player uses this account.
    pub orphaned: bool,
    pub files: u32,
    pub bytes: u64,
}

impl From<&SaveReport> for SaveDto {
    fn from(s: &SaveReport) -> Self {
        SaveDto {
            game: s.game.clone(),
            account: s.account.clone(),
            orphaned: s.orphaned,
            files: s.files,
            bytes: s.bytes,
        }
    }
}

/// One emulator install a scan found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallDto {
    pub emulator: String,
    /// The install's base folder.
    pub base: String,
    /// The base folder is already granted.
    pub granted: bool,
    /// Folders that still need a grant; the user confirms each one.
    pub needs_grant: Vec<String>,
    pub accounts: Vec<AccountDto>,
    pub saves: Vec<SaveDto>,
}

impl From<&InstallReport> for InstallDto {
    fn from(i: &InstallReport) -> Self {
        InstallDto {
            emulator: i.emulator.clone(),
            base: i.base.clone(),
            granted: i.granted,
            needs_grant: i.needs_grant.clone(),
            accounts: i.accounts.iter().map(AccountDto::from).collect(),
            saves: i.saves.iter().map(SaveDto::from).collect(),
        }
    }
}

/// What `scan` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanDto {
    pub installs: Vec<InstallDto>,
}

impl From<&ScanReport> for ScanDto {
    fn from(r: &ScanReport) -> Self {
        ScanDto {
            installs: r.installs.iter().map(InstallDto::from).collect(),
        }
    }
}

/// What to do with files on both sides when mapping an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapChoiceDto {
    Ask,
    Keep,
    Replace,
}

/// What `accounts map` did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapOutcomeDto {
    Mapped,
    /// Both sides have files for these games: keep or replace?
    NeedsChoice {
        games: Vec<String>,
    },
}

impl From<&MapResult> for MapOutcomeDto {
    fn from(r: &MapResult) -> Self {
        match r {
            MapResult::Mapped => MapOutcomeDto::Mapped,
            MapResult::NeedsChoice { games } => MapOutcomeDto::NeedsChoice {
                games: games.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_debug_hides_the_recovery_key() {
        let dto = InitDto {
            device: "deck".into(),
            recovery_key: "ABCD-EFGH".into(),
        };
        let text = format!("{dto:?}");
        assert!(!text.contains("ABCD"), "{text}");
        assert!(text.contains("deck"));
    }

    #[test]
    fn a_scan_keeps_every_field_the_setup_screens_need() {
        let report = ScanReport {
            api_version: lemusync_api::API_VERSION,
            installs: vec![InstallReport {
                emulator: "cemu".into(),
                base: "/home/u/cemu".into(),
                granted: false,
                needs_grant: vec!["/home/u/cemu/mlc01".into()],
                accounts: vec![AccountReport {
                    id: "80000001".into(),
                    name: Some("Ana".into()),
                    player: None,
                }],
                saves: vec![SaveReport {
                    game: "aa".into(),
                    account: "80000001".into(),
                    orphaned: true,
                    files: 3,
                    bytes: 30,
                }],
            }],
            warnings: vec![],
        };
        let ScanDto { installs } = ScanDto::from(&report);
        let InstallDto {
            emulator,
            base,
            granted,
            needs_grant,
            accounts,
            saves,
        } = &installs[0];
        assert_eq!((emulator.as_str(), base.as_str()), ("cemu", "/home/u/cemu"));
        assert!(!granted);
        assert_eq!(needs_grant, &["/home/u/cemu/mlc01"]);
        let AccountDto { id, name, player } = &accounts[0];
        assert_eq!(id, "80000001");
        assert_eq!(name.as_deref(), Some("Ana"));
        assert!(player.is_none());
        let SaveDto {
            game,
            account,
            orphaned,
            files,
            bytes,
        } = &saves[0];
        assert_eq!((game.as_str(), account.as_str()), ("aa", "80000001"));
        assert!(*orphaned);
        assert_eq!((*files, *bytes), (3, 30));
    }

    #[test]
    fn map_outcomes_map_both_ways() {
        assert_eq!(
            MapOutcomeDto::from(&MapResult::Mapped),
            MapOutcomeDto::Mapped
        );
        assert_eq!(
            MapOutcomeDto::from(&MapResult::NeedsChoice {
                games: vec!["aa".into()]
            }),
            MapOutcomeDto::NeedsChoice {
                games: vec!["aa".into()]
            }
        );
    }
}
