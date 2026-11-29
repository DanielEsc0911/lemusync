//! A minimal INI reader with the rules of Dolphin's `Common::IniFile::Load` (2609b,
//! `Source/Core/Common/IniFile.cpp`). Pure: it takes text, never a path. Untrusted input (B2):
//! bounded to [`MAX_INI_BYTES`]. Spec: docs/specs/emulator-profiles.md (Game discovery, Dolphin).
//!
//! - `[name]` opens a section when `[` is the line's first byte; the name runs to the first `]`.
//!   A repeated section continues the first one. Section and key names match in any ASCII case.
//! - `key = value`: both trimmed of spaces, tabs, CR and LF; one pair of surrounding `"` is
//!   removed from the value. A repeated key keeps the last value.
//! - `#` at the start of a line is a comment (`;` is not). Lines before the first section, lines
//!   without `=`, and raw lines starting with `$`, `+` or `*` hold no key.
//! - A UTF-8 BOM at the start and a CR before each LF are dropped.

use std::collections::BTreeMap;

/// Largest INI text read (the same cap as every other emulator config file).
pub const MAX_INI_BYTES: usize = 1024 * 1024;

/// Parsed sections, names lowercased.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ini {
    sections: BTreeMap<String, BTreeMap<String, String>>,
}

fn strip_ws(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

/// Dolphin's `StripQuotes`: one surrounding pair of `"` (a lone `"` becomes empty).
fn strip_quotes(s: &str) -> &str {
    if s.starts_with('"') && s.ends_with('"') {
        s.get(1..s.len().saturating_sub(1)).unwrap_or("")
    } else {
        s
    }
}

impl Ini {
    /// `None` when `text` is over [`MAX_INI_BYTES`].
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > MAX_INI_BYTES {
            return None;
        }
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut ini = Self::default();
        let mut current: Option<String> = None;
        for line in text.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix('[') {
                if let Some(end) = rest.find(']') {
                    let name = rest[..end].to_ascii_lowercase();
                    ini.sections.entry(name.clone()).or_default();
                    current = Some(name);
                }
                continue;
            }
            let Some(section) = &current else { continue };
            if line.starts_with(['#', '$', '+', '*']) {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = strip_ws(key);
            let value = strip_quotes(strip_ws(value));
            if key.is_empty() && value.is_empty() {
                continue;
            }
            if let Some(s) = ini.sections.get_mut(section) {
                s.insert(key.to_ascii_lowercase(), value.to_owned());
            }
        }
        Some(ini)
    }

    /// The value of `key` in `section`, both matched in any ASCII case.
    #[must_use]
    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .get(&section.to_ascii_lowercase())?
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
    }

    /// A boolean as Dolphin's `TryParse(bool)` reads it: `true`/`false` in any case, or a
    /// number equal to 1 or 0. `None` for anything else or a missing key.
    #[must_use]
    pub fn get_bool(&self, section: &str, key: &str) -> Option<bool> {
        let v = self.get(section, key)?;
        let number = v.parse::<f64>().ok();
        if v.eq_ignore_ascii_case("true") || number == Some(1.0) {
            Some(true)
        } else if v.eq_ignore_ascii_case("false") || number == Some(0.0) {
            Some(false)
        } else {
            None
        }
    }

    /// A non-negative integer; a negative one is 0 (Dolphin saturates the path count to
    /// `size_t`). `None` when missing or not a number.
    #[must_use]
    pub fn get_count(&self, section: &str, key: &str) -> Option<u64> {
        let v = self.get(section, key)?;
        v.parse::<i64>().ok().map(|n| u64::try_from(n).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sections_keys_and_dolphin_quirks() {
        let text = "\u{feff}top = ignored\r\n[General]\r\nISOPaths = 2\r\nISOPath0 = /games/gc \r\n\
                    ISOPath1=\"/with quotes\"\r\n# comment = no\r\n; semi = yes\r\n$raw = no\r\n\
                    nokey\r\n[core]\nSlotA = 8\n[GENERAL]\nisopaths = 3\n";
        let ini = Ini::parse(text).unwrap();
        assert_eq!(ini.get("general", "ISOPATH0"), Some("/games/gc"));
        assert_eq!(ini.get("General", "ISOPath1"), Some("/with quotes"));
        assert_eq!(ini.get("General", "ISOPaths"), Some("3"), "last value wins");
        assert_eq!(
            ini.get("General", "; semi"),
            Some("yes"),
            "`;` is not a comment"
        );
        assert_eq!(ini.get("General", "# comment"), None);
        assert_eq!(ini.get("General", "$raw"), None);
        assert_eq!(ini.get("General", "top"), None);
        assert_eq!(ini.get("Core", "SlotA"), Some("8"));
        assert_eq!(ini.get("Nope", "x"), None);
    }

    #[test]
    fn a_section_needs_a_bracket_at_the_line_start() {
        let ini = Ini::parse(" [General]\nk = v\n[General\nk = w\n").unwrap();
        assert_eq!(ini.get("General", "k"), None);
        let ini = Ini::parse("[General]\n[Gen]eral]\nk = v\n").unwrap();
        assert_eq!(ini.get("Gen", "k"), Some("v"));
    }

    #[test]
    fn quotes_and_empty_values() {
        let ini = Ini::parse("[s]\na = \"\nb = \"\"\nc =\nd = \"x\n= v\n").unwrap();
        assert_eq!(ini.get("s", "a"), Some(""));
        assert_eq!(ini.get("s", "b"), Some(""));
        assert_eq!(ini.get("s", "c"), Some(""));
        assert_eq!(ini.get("s", "d"), Some("\"x"));
        assert_eq!(ini.get("s", ""), Some("v"));
    }

    #[test]
    fn booleans_and_counts_like_dolphin() {
        let ini = Ini::parse(
            "[s]\nt = True\nf = FALSE\none = 1\nzero = 0.0\nbad = yes\nn = -4\nc = 7\nx = 2x\n",
        )
        .unwrap();
        assert_eq!(ini.get_bool("s", "t"), Some(true));
        assert_eq!(ini.get_bool("s", "f"), Some(false));
        assert_eq!(ini.get_bool("s", "one"), Some(true));
        assert_eq!(ini.get_bool("s", "zero"), Some(false));
        assert_eq!(ini.get_bool("s", "bad"), None);
        assert_eq!(ini.get_bool("s", "missing"), None);
        assert_eq!(ini.get_count("s", "n"), Some(0));
        assert_eq!(ini.get_count("s", "c"), Some(7));
        assert_eq!(ini.get_count("s", "x"), None);
    }

    #[test]
    fn oversize_text_is_refused() {
        let big = format!("[s]\nk = v\n{}", " ".repeat(MAX_INI_BYTES));
        assert_eq!(Ini::parse(&big), None);
        assert!(Ini::parse(&big[..MAX_INI_BYTES]).is_some());
    }

    #[test]
    fn random_and_truncated_text_never_panics() {
        let base = "[General]\nISOPaths = 1\nISOPath0 = /g\n[Core]\nSlotA = 8\n";
        for cut in 0..=base.len() {
            let _ = Ini::parse(&base[..cut]);
        }
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        for _ in 0..2_000 {
            let len = usize::try_from(seed % 200).unwrap_or(0);
            let bytes: Vec<u8> = (0..len)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    b"[]=#\"\r\n ab$;\t"[usize::try_from(seed % 13).unwrap_or(0)]
                })
                .collect();
            let text = String::from_utf8_lossy(&bytes);
            if let Some(ini) = Ini::parse(&text) {
                let _ = ini.get("a", "b");
                let _ = ini.get_bool("a", "b");
            }
        }
    }
}
