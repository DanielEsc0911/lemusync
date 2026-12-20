//! Which images a game can have, where to fetch them, and which URLs may be fetched at all.
//! Pure (B1): no I/O, no async. The caller (CLI or app process) does the network work, and
//! `url_allowed` is its gate (D71). Spec: docs/specs/ui/game-art.md (Candidates).

use std::fmt::Write;

use crate::profile::ArtSpec;

const GAMETDB: &str = "https://art.gametdb.com/";
const LIBRETRO: &str = "https://raw.githubusercontent.com/libretro-thumbnails/";
/// libretro-thumbnails replaces these in a file name with `_`.
const LIBRETRO_BAD: &str = "&*/:\\`<>?|\"";
/// At most this many names are tried per libretro kind.
const MAX_NAMES: usize = 3;

/// What is known about a game that art can be looked up by.
#[derive(Clone, Copy, Debug)]
pub struct ArtInput<'a> {
    pub art: &'a ArtSpec,
    /// The `GameTDB` disc ID (`GZ2E01`), from [`gametdb_id_from_gc_key`] or [`gametdb_id_from_wiiu`].
    pub disc_id: Option<&'a str>,
    /// The game file's name without the extension, the libretro name of a well-named ROM.
    pub file_stem: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

/// One image a game can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// `libretro-title`, `libretro-snap`, `libretro-boxart`, `gametdb-cover` or `gametdb-coverfull`.
    pub id: &'static str,
    pub orientation: Orientation,
    /// Whether the automatic choice may pick it.
    pub automatic: bool,
    /// Alternative URLs for the same image, tried in order; all pass [`url_allowed`].
    pub urls: Vec<String>,
}

fn alnum_upper(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
}

/// A Dolphin `GameCube` key `01-gz2e` (maker, game code) as the disc ID `GZ2E01`.
#[must_use]
pub fn gametdb_id_from_gc_key(key: &str) -> Option<String> {
    let (maker, code) = key.split_once('-')?;
    let (maker, code) = (maker.to_ascii_uppercase(), code.to_ascii_uppercase());
    (alnum_upper(&maker, 2) && alnum_upper(&code, 4)).then(|| format!("{code}{maker}"))
}

/// A Wii U product code `WUP-P-ALZE` and a company code `0001` as the disc ID `ALZE01`. An
/// absent or malformed company code means maker `01`; a wrong guess is only a 404.
#[must_use]
pub fn gametdb_id_from_wiiu(product_code: &str, company_code: Option<&str>) -> Option<String> {
    let rest = product_code.strip_prefix("WUP-")?;
    let (kind, code) = rest.split_once('-')?;
    if !(kind.len() == 1 && kind.as_bytes()[0].is_ascii_uppercase() && alnum_upper(code, 4)) {
        return None;
    }
    let maker = company_code
        .filter(|c| c.len() == 4 && c.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map_or("01", |c| &c[2..]);
    Some(format!("{code}{}", maker.to_ascii_uppercase()))
}

/// The `GameTDB` region folder: the disc ID's 4th char `E` is `US`, `J` is `JA`, anything else `EN`.
#[must_use]
pub fn gametdb_region(id: &str) -> &'static str {
    match id.as_bytes().get(3) {
        Some(b'E') => "US",
        Some(b'J') => "JA",
        _ => "EN",
    }
}

/// libretro's file naming: the reserved characters become `_`.
fn libretro_name(s: &str) -> String {
    s.chars()
        .map(|c| if LIBRETRO_BAD.contains(c) { '_' } else { c })
        .collect()
}

/// Percent-encodes one path segment: everything outside `A-Za-z0-9-._~` becomes `%XX`.
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Is `inner` (the text inside a trailing `(...)`) a revision or disc marker?
fn is_revision(inner: &str) -> bool {
    let num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = inner.strip_prefix("Rev ") {
        return !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric());
    }
    if let Some(n) = inner.strip_prefix("Disc ") {
        return num(n);
    }
    inner
        .strip_prefix('v')
        .is_some_and(|v| v.split('.').all(num))
}

/// The stem without trailing `(Rev N)`, `(vN.N)` and `(Disc N)` groups.
fn without_revisions(stem: &str) -> String {
    let mut s = stem.trim_end();
    while let Some(body) = s.strip_suffix(')') {
        let Some(open) = body.rfind('(') else { break };
        if !is_revision(&body[open + 1..]) {
            break;
        }
        s = body[..open].trim_end();
    }
    s.to_string()
}

/// The stem without any parenthesised group.
fn without_parens(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in stem.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The libretro names to try for a game, most likely first.
fn libretro_names(stem: &str, disc_id: Option<&str>) -> Vec<String> {
    let mut names = vec![stem.to_string(), without_revisions(stem)];
    if disc_id.is_some_and(|id| gametdb_region(id) == "US") {
        let bare = without_parens(stem);
        if !bare.is_empty() {
            names.push(format!("{bare} (USA)"));
        }
    }
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if !n.is_empty() && !out.contains(&n) && out.len() < MAX_NAMES {
            out.push(n);
        }
    }
    out
}

/// The images a game can have: the automatic ones first, in order (libretro title screen,
/// in-game snap, box art, `GameTDB` cover), then `GameTDB`'s full cover (back, spine and front),
/// which crops badly and is only ever picked by the user.
#[must_use]
pub fn candidates(input: &ArtInput) -> Vec<Candidate> {
    let mut out = Vec::new();
    if let Some(stem) = input.file_stem.filter(|s| !s.is_empty()) {
        let names = libretro_names(stem, input.disc_id);
        for (id, folder, orientation) in [
            ("libretro-title", "Named_Titles", Orientation::Horizontal),
            ("libretro-snap", "Named_Snaps", Orientation::Horizontal),
            ("libretro-boxart", "Named_Boxarts", Orientation::Vertical),
        ] {
            let urls = names
                .iter()
                .map(|n| {
                    format!(
                        "{LIBRETRO}{}/master/{folder}/{}.png",
                        input.art.libretro_system,
                        encode_segment(&libretro_name(n))
                    )
                })
                .collect();
            out.push(Candidate {
                id,
                orientation,
                automatic: true,
                urls,
            });
        }
    }
    if let Some(id) = input.disc_id.filter(|i| alnum_upper(i, 6)) {
        let region = gametdb_region(id);
        let platform = &input.art.gametdb_platform;
        // wii serves PNG, wiiu JPEG; an unknown platform gets both guesses.
        let exts: &[&str] = match platform.as_str() {
            "wii" => &["png"],
            "wiiu" => &["jpg"],
            _ => &["png", "jpg"],
        };
        // `kinds` in order of preference; wii has no `coverHQ` for every game, so `cover` follows.
        let urls = |kinds: &[&str]| {
            kinds
                .iter()
                .flat_map(|k| {
                    exts.iter()
                        .map(move |e| format!("{GAMETDB}{platform}/{k}/{region}/{id}.{e}"))
                })
                .collect::<Vec<_>>()
        };
        out.push(Candidate {
            id: "gametdb-cover",
            orientation: Orientation::Vertical,
            automatic: true,
            urls: urls(&["coverHQ", "cover"]),
        });
        out.push(Candidate {
            id: "gametdb-coverfull",
            orientation: Orientation::Horizontal,
            automatic: false,
            urls: urls(&["coverfullHQ"]),
        });
    }
    out
}

/// May this URL be fetched? Exactly the two art hosts over `https`, and nothing that could
/// change the host or the path: no `@`, `\`, `?`, `#`, port, control or non-ASCII character,
/// `.` or `..` segment, or `%2e` (any case) (D71, B2).
#[must_use]
pub fn url_allowed(url: &str) -> bool {
    let Some(path) = url
        .strip_prefix(GAMETDB)
        .or_else(|| url.strip_prefix(LIBRETRO))
    else {
        return false;
    };
    if path.is_empty()
        || !url.bytes().all(|b| b.is_ascii_graphic())
        || url.contains(['@', '\\', '?', '#'])
    {
        return false;
    }
    let low = path.to_ascii_lowercase();
    if ["%2e", "%2f", "%5c", "%00"].iter().any(|p| low.contains(p)) {
        return false;
    }
    path.split('/')
        .all(|seg| !seg.is_empty() && seg != ".." && seg != ".")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Profile, ProfileError};

    const DOLPHIN: &str = include_str!("../../../profiles/dolphin.toml");
    const CEMU: &str = include_str!("../../../profiles/cemu.toml");

    fn gc() -> ArtSpec {
        Profile::from_toml(DOLPHIN).unwrap().art.unwrap()
    }
    fn wiiu() -> ArtSpec {
        Profile::from_toml(CEMU).unwrap().art.unwrap()
    }

    #[test]
    fn bundled_profiles_carry_art() {
        assert_eq!(gc().libretro_system, "Nintendo_-_GameCube");
        assert_eq!(gc().gametdb_platform, "wii");
        assert_eq!(wiiu().libretro_system, "Nintendo_-_Wii_U");
        assert_eq!(wiiu().gametdb_platform, "wiiu");
    }

    #[test]
    fn gc_disc_ids() {
        assert_eq!(gametdb_id_from_gc_key("01-gz2e").as_deref(), Some("GZ2E01"));
        assert_eq!(gametdb_id_from_gc_key("08-gm8e").as_deref(), Some("GM8E08"));
        for bad in [
            "", "01-gz2", "01-gz2e1", "0-gz2e", "01_gz2e", "01-gz/e", "../x", "01-gz2é",
        ] {
            assert_eq!(gametdb_id_from_gc_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn wiiu_ids() {
        let id = |p, c| gametdb_id_from_wiiu(p, c);
        assert_eq!(id("WUP-P-ALZE", Some("0001")).as_deref(), Some("ALZE01"));
        assert_eq!(id("WUP-P-ALZE", None).as_deref(), Some("ALZE01"));
        assert_eq!(id("WUP-P-ARPE", Some("0008")).as_deref(), Some("ARPE08"));
        assert_eq!(id("WUP-P-ALZE", Some("zz/")).as_deref(), Some("ALZE01"));
        for bad in [
            "",
            "WUP-P-ALZ",
            "WUP-P-ALZE1",
            "XUP-P-ALZE",
            "WUP-P-AL/E",
            "WUP-P-alze",
        ] {
            assert_eq!(id(bad, None), None, "{bad}");
        }
    }

    #[test]
    fn regions() {
        assert_eq!(gametdb_region("GZ2E01"), "US");
        assert_eq!(gametdb_region("GZ2J01"), "JA");
        assert_eq!(gametdb_region("GZ2P01"), "EN");
        assert_eq!(gametdb_region("GZ2D01"), "EN");
        assert_eq!(gametdb_region("GZ"), "EN");
    }

    fn by_id<'a>(c: &'a [Candidate], id: &str) -> &'a Candidate {
        c.iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn twilight_princess() {
        let art = gc();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: Some("GZ2E01"),
            file_stem: Some("Legend of Zelda, The - Twilight Princess (USA)"),
        });
        let ids: Vec<_> = c.iter().map(|c| (c.id, c.automatic)).collect();
        assert_eq!(
            ids,
            [
                ("libretro-title", true),
                ("libretro-snap", true),
                ("libretro-boxart", true),
                ("gametdb-cover", true),
                ("gametdb-coverfull", false),
            ]
        );
        assert_eq!(
            by_id(&c, "libretro-title").urls,
            [
                "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_GameCube/master/Named_Titles/Legend%20of%20Zelda%2C%20The%20-%20Twilight%20Princess%20%28USA%29.png"
            ]
        );
        assert_eq!(
            by_id(&c, "libretro-title").orientation,
            Orientation::Horizontal
        );
        assert_eq!(
            by_id(&c, "libretro-snap").orientation,
            Orientation::Horizontal
        );
        assert_eq!(
            by_id(&c, "libretro-boxart").orientation,
            Orientation::Vertical
        );
        assert_eq!(
            by_id(&c, "gametdb-cover").orientation,
            Orientation::Vertical
        );
        assert_eq!(
            by_id(&c, "gametdb-coverfull").orientation,
            Orientation::Horizontal
        );
        assert_eq!(
            by_id(&c, "gametdb-cover").urls,
            [
                "https://art.gametdb.com/wii/coverHQ/US/GZ2E01.png",
                "https://art.gametdb.com/wii/cover/US/GZ2E01.png"
            ]
        );
        assert_eq!(
            by_id(&c, "gametdb-coverfull").urls,
            ["https://art.gametdb.com/wii/coverfullHQ/US/GZ2E01.png"]
        );
        assert!(c.iter().all(|c| c.urls.iter().all(|u| url_allowed(u))));
    }

    #[test]
    fn botw() {
        let art = wiiu();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: Some("ALZE01"),
            file_stem: Some("Legend of Zelda, The - Breath of the Wild (USA) (En,Fr,Es)"),
        });
        assert_eq!(c.len(), 5);
        let t = by_id(&c, "libretro-title");
        assert!(t.urls[0].contains("/Nintendo_-_Wii_U/master/Named_Titles/"));
        assert!(t.urls[0].ends_with("%20%28USA%29%20%28En%2CFr%2CEs%29.png"));
        assert_eq!(
            by_id(&c, "gametdb-coverfull").urls,
            ["https://art.gametdb.com/wiiu/coverfullHQ/US/ALZE01.jpg"]
        );
        assert!(c.iter().all(|c| c.urls.iter().all(|u| url_allowed(u))));
    }

    #[test]
    fn mario_kart_drops_the_revision() {
        let art = wiiu();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: Some("AMKE01"),
            file_stem: Some("Mario Kart 8 (USA) (En,Fr,Es) (Rev 5)"),
        });
        let u = &by_id(&c, "libretro-snap").urls;
        assert_eq!(u.len(), 3);
        assert!(
            u[0].ends_with(
                "/Mario%20Kart%208%20%28USA%29%20%28En%2CFr%2CEs%29%20%28Rev%205%29.png"
            )
        );
        assert!(u[1].ends_with("/Mario%20Kart%208%20%28USA%29%20%28En%2CFr%2CEs%29.png"));
        assert!(u[2].ends_with("/Mario%20Kart%208%20%28USA%29.png"));
    }

    #[test]
    fn region_guess_only_for_us_ids() {
        let art = wiiu();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: Some("AMKP01"),
            file_stem: Some("Mario Kart 8 (Europe) (Rev 1)"),
        });
        let u = &by_id(&c, "libretro-title").urls;
        assert_eq!(u.len(), 2);
        assert!(
            u.iter()
                .all(|u| !u.ends_with("Mario%20Kart%208%20%28USA%29.png"))
        );
    }

    #[test]
    fn game_without_a_path_gets_gametdb_only() {
        let art = wiiu();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: Some("ALZE01"),
            file_stem: None,
        });
        let ids: Vec<_> = c.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["gametdb-cover", "gametdb-coverfull"]);
        let none = candidates(&ArtInput {
            art: &art,
            disc_id: None,
            file_stem: None,
        });
        assert_eq!(none, Vec::<Candidate>::new());
    }

    #[test]
    fn game_without_a_disc_id_gets_libretro_only() {
        let art = gc();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: None,
            file_stem: Some("Game (USA)"),
        });
        let ids: Vec<_> = c.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["libretro-title", "libretro-snap", "libretro-boxart"]);
    }

    #[test]
    fn libretro_sanitizing_and_encoding() {
        assert_eq!(libretro_name("A: B?"), "A_ B_");
        assert_eq!(
            libretro_name("a&b*c/d:e\\f`g<h>i?j|k\"l"),
            "a_b_c_d_e_f_g_h_i_j_k_l"
        );
        assert_eq!(encode_segment("aZ09-._~"), "aZ09-._~");
        assert_eq!(encode_segment("a b,(é)"), "a%20b%2C%28%C3%A9%29");
        let art = gc();
        let c = candidates(&ArtInput {
            art: &art,
            disc_id: None,
            file_stem: Some("../A: B?/#x%"),
        });
        for cand in &c {
            for u in &cand.urls {
                assert!(url_allowed(u), "{u}");
            }
        }
    }

    #[test]
    fn allowlist() {
        let ok = [
            "https://art.gametdb.com/wii/cover/US/GZ2E01.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Wii/master/Named_Snaps/A.png",
        ];
        for u in ok {
            assert!(url_allowed(u), "{u}");
        }
        let bad = [
            "http://art.gametdb.com/wii/cover/US/GZ2E01.png",
            "https://evil.com/art.gametdb.com/",
            "https://art.gametdb.com.evil.com/x",
            "https://raw.githubusercontent.com/evil/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/../evil",
            "https://raw.githubusercontent.com/libretro-thumbnails/a/../../evil",
            "https://raw.githubusercontent.com/libretro-thumbnails/%2e%2e/evil",
            "https://raw.githubusercontent.com/libretro-thumbnails/%2E%2E/evil",
            "https://raw.githubusercontent.com/libretro-thumbnails/..%2f..%2fevil/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/..%2F..%2Fevil/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/a%5Cb/x.png",
            "https://raw.githubusercontent.com/libretro-thumbnails/a%00b/x.png",
            "https://art.gametdb.com//x",
            "https://art.gametdb.com@evil.com/",
            "https://art.gametdb.com:444/x",
            "https://art.gametdb.com/x?y=1",
            "https://art.gametdb.com/x#y",
            "https://art.gametdb.com/x\\y",
            "https://art.gametdb.com/x y",
            "https://art.gametdb.com/x\ny",
            "https://art.gametdb.com/é",
            "https://art.gametdb.com",
            "https://art.gametdb.com/wii/../x",
            "HTTPS://art.gametdb.com/x",
            "",
        ];
        for u in bad {
            assert!(!url_allowed(u), "{u:?}");
        }
    }

    #[test]
    fn profile_art_is_validated() {
        let with = |s: &str| {
            let t = DOLPHIN.replace("gametdb_platform = \"wii\"", s);
            assert!(s.contains("gametdb_platform"));
            Profile::from_toml(&t)
        };
        assert!(with("gametdb_platform = \"wii\"").is_ok());
        for bad in [
            "gametdb_platform = \"../x\"",
            "gametdb_platform = \"https://evil.com/\"",
            "gametdb_platform = \"\"",
            "gametdb_platform = \"a/b\"",
            "gametdb_platform = \"a b\"",
            &format!("gametdb_platform = \"{}\"", "a".repeat(65)),
        ] {
            assert!(
                matches!(with(bad), Err(ProfileError::Field("art"))),
                "{bad}"
            );
        }
        let t = DOLPHIN.replace(
            "libretro_system = \"Nintendo_-_GameCube\"",
            "libretro_system = \"a.b\"",
        );
        assert_ne!(t, DOLPHIN);
        assert!(matches!(
            Profile::from_toml(&t),
            Err(ProfileError::Field("art"))
        ));
        let t = DOLPHIN.replace("[art]", "[art]\nextra = 1");
        assert!(Profile::from_toml(&t).is_err());
    }
}
