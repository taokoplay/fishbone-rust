//! Version ordering ported from `src/shared/version-order.ts`.

use std::cmp::Ordering;

/// Compare dot-separated numeric version segments segment by segment.
/// `0.10.0` is greater than `0.1.10`; non-numeric fragments count as 0.
pub fn compare_version_numbers(left: &str, right: &str) -> Ordering {
    let a: Vec<i64> = left
        .split('.')
        .map(|p| p.parse::<i64>().unwrap_or(0))
        .collect();
    let b: Vec<i64> = right
        .split('.')
        .map(|p| p.parse::<i64>().unwrap_or(0))
        .collect();
    let length = a.len().max(b.len());
    for index in 0..length {
        let av = a.get(index).copied().unwrap_or(0);
        let bv = b.get(index).copied().unwrap_or(0);
        match av.cmp(&bv) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_multi_digit_segments() {
        assert_eq!(
            compare_version_numbers("0.10.0", "0.1.10"),
            Ordering::Greater
        );
        assert_eq!(
            compare_version_numbers("0.26.0", "0.9.0"),
            Ordering::Greater
        );
        assert_eq!(compare_version_numbers("1.0", "1.0.0"), Ordering::Equal);
        // Mirrors JS parseInt: a leading `v` yields NaN, which becomes 0.
        assert_eq!(compare_version_numbers("v1.2.3", "1.2.3"), Ordering::Less);
    }
}

/// Strip an optional leading `v` and validate the old client's three numeric
/// segment version format. Returns `None` for anything else.
pub fn normalize_version_input(raw: &str) -> Option<String> {
    let version = raw.trim();
    let version = version
        .strip_prefix('v')
        .or_else(|| version.strip_prefix('V'))
        .unwrap_or(version);
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
    {
        Some(version.to_string())
    } else {
        None
    }
}
