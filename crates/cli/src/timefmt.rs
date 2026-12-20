//! Relative-time helper shared by the commands that print "N units ago".

/// Seconds as the largest whole unit: `s`, `min`, `h` or `d` (the same symbols in en and es).
pub fn ago(secs: u64) -> (u64, &'static str) {
    match secs {
        0..60 => (secs, "s"),
        60..3_600 => (secs / 60, "min"),
        3_600..86_400 => (secs / 3_600, "h"),
        _ => (secs / 86_400, "d"),
    }
}
