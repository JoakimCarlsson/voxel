//! Fuzzy matching of a typed query against names and paths.

/// The score added for each character that directly follows the previous match.
const SUBSTRING_BONUS: f32 = 2.0;
/// The score added when the first match is the first character.
const PREFIX_BONUS: f32 = 1.0;
/// The score added for each match at the start of a word.
const WORD_START_BONUS: f32 = 0.5;
/// The score taken off per character of the target.
const LENGTH_PENALTY: f32 = 0.1;

/// Whether `index` begins a word in `target`: the start, or after a path
/// separator, underscore, hyphen, space or dot.
fn is_word_start(target: &[u8], index: usize) -> bool {
    index == 0
        || index
            .checked_sub(1)
            .and_then(|previous| target.get(previous))
            .is_some_and(|byte| matches!(byte, b'/' | b'\\' | b'_' | b'-' | b' ' | b'.'))
}

/// Scores how well `query` matches `target` as a case-insensitive subsequence.
///
/// The score is higher for consecutive, prefix and word-start matches and
/// shorter targets. `None` means `query` is not a subsequence; an empty query
/// scores 1.
pub fn subsequence_score(query: &str, target: &str) -> Option<f32> {
    if query.is_empty() {
        return Some(1.0);
    }
    if target.is_empty() {
        return None;
    }
    let bytes = target.as_bytes();
    let mut score = 0.0_f32;
    let mut cursor = 0_usize;
    let mut previous_match = 0_usize;
    let mut first = true;
    for wanted in query.bytes() {
        let needle = wanted.to_ascii_lowercase();
        while bytes
            .get(cursor)
            .is_some_and(|byte| byte.to_ascii_lowercase() != needle)
        {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return None;
        }
        if first {
            if cursor == 0 {
                score += PREFIX_BONUS;
            }
            first = false;
        } else if cursor == previous_match + 1 {
            score += SUBSTRING_BONUS;
        }
        if is_word_start(bytes, cursor) {
            score += WORD_START_BONUS;
        }
        previous_match = cursor;
        cursor += 1;
    }
    score -= bytes.len() as f32 * LENGTH_PENALTY;
    Some(score)
}

/// Whether `query` is a case-insensitive subsequence of `target`.
pub fn matches_query(query: &str, target: &str) -> bool {
    subsequence_score(query, target).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Subsequences match regardless of case; others do not.
    #[test]
    fn matches_subsequences() {
        assert!(subsequence_score("", "anything").is_some());
        assert!(subsequence_score("a", "").is_none());
        assert!(matches_query("lamp", "vox/lamppost.vox"));
        assert!(matches_query("vlp", "vox/lamppost.vox"));
        assert!(!matches_query("zzz", "vox/lamppost.vox"));
        assert!(matches_query("LAMP", "vox/lamppost.vox"));
    }

    /// Contiguous, shorter and word-start matches score higher.
    #[test]
    fn ranks_better_matches_higher() {
        let contiguous = subsequence_score("lamp", "lamppost.vox");
        let scattered = subsequence_score("lamp", "loud_amplifier.vox");
        assert!(matches!((contiguous, scattered), (Some(a), Some(b)) if a > b));

        let shortest = subsequence_score("crate", "crate.vox");
        let longest = subsequence_score("crate", "props/wooden/crate_large.vox");
        assert!(matches!((shortest, longest), (Some(a), Some(b)) if a > b));

        let word_start = subsequence_score("c", "props/crate.vox");
        let mid_word = subsequence_score("c", "props/barrack.vox");
        assert!(matches!((word_start, mid_word), (Some(a), Some(b)) if a > b));
    }
}
