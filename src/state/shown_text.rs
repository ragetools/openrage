//! How a count and a long path read in a sentence a person sees.

/// `n` with its thousands grouped by commas.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `s` cut to `max` characters by an ellipsis in its middle, so both ends stay readable.
pub fn elide_middle(s: &str, max: usize) -> String {
    let len = s.chars().count();
    if len <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(1) / 2;
    let prefix: String = s.chars().take(keep).collect();
    let suffix_skip = len.saturating_sub(keep);
    let suffix: String = s.chars().skip(suffix_skip).collect();
    format!("{prefix}…{suffix}")
}
