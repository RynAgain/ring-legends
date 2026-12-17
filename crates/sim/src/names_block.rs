//! Words no generated name may contain, so no slur ever comes out of the
//! name generators (see 12). The list is kept encoded so it never shows up in
//! the source, in a diff or in test output. Matching ignores case, spaces and
//! anything that is not a letter, so a word cannot hide across a join.

use std::sync::OnceLock;

const ENCODED: &str = concat!(
    "YWJvCmFyc2Vob2xlCmFzc2hvbGUKYmFzdGFyZApiZWFuZXIKYmltYm8KYml0Y2gKYm9jaGUKYm9s",
    "bG9jawpjYW1lbGpvY2tleQpjaGluYW1hbgpjaGluYwpjaGluZwpjaGluawpjaG9uZwpjaHJpc3Rr",
    "aWxsZXIKY29jawpjb29saWUKY29vbgpjcmFja2VyCmNyaXBwbGUKY3VudApjdXJyeQpkYWdvCmRh",
    "cmtleQpkYXJraWUKZGFya3kKZGljawpkaWtlCmR5a2UKZXNraW1vCmZhZwpmYWdnb3QKZmFnb3QK",
    "ZmFpcnkKZnVjawpnaW1wCmdvbGxpd29nCmdvb2sKZ3JlYXNlYmFsbApncmVhc2VyCmdyaW5nbwpn",
    "dWlkbwpndWluZWEKZ3lwCmd5cHBvCmd5cHN5CmhhamkKaGViZQpoZWViCmhlaWwKaGlsbGJpbGx5",
    "CmhpdGxlcgpob2UKaG9sb2NhdXN0CmhvbW8KaG9ua3kKaG90dGVudG90Cmh1bgpodXNzeQpoeW1p",
    "ZQppZGlvdAppbWJlY2lsZQppbmp1bgpqYXAKamV3Cmpld2JveQpqZXdlc3MKamlnYWJvbwprYWYK",
    "a2FmZmlyCmthZmlyCmtpZGRpZQpraWtlCmtub2IKa3JhdXQKa3lrZQpsYWR5Ym95Cmxlc2JvCmx1",
    "bmF0aWMKbHluY2gKbWljawptb2hhbW1lZGFuCm1vbGVzdAptb25nCm1vbmdvbG9pZAptb3Jvbgpu",
    "YW5jeQpuYXppCm5lZ3IKbmVncm8KbmlnZXIKbmlnZwpuaWdnYQpuaWdnZXIKbmlncgpuaXAKbmlw",
    "cG9uCm9mYXkKcGFkZHkKcGFlZG8KcGFraQpwYW5zeQpwZWNrZXJ3b29kCnBlZG8KcGlrZXkKcG9s",
    "YWNrCnBvb2YKcG9vZnRlcgpwb3JjaG1vbmtleQpwcmljawpwc3ljaG8KcHVzc3kKcXVlZXIKcmFn",
    "aGVhZApyYXBlCnJhcGlzdApyZWRtYW4KcmVkbmVjawpyZWRza2luCnJlaWNoCnJldGFyZApyZXRh",
    "cmRlZApzYW1ibwpzYW5kbmlnZ2VyCnNhdmFnZQpzaGVtYWxlCnNoaXQKc2h5bG9jawpzaXNzeQpz",
    "a2FuawpzbGFnCnNsYW50CnNsb3BlCnNsdXQKc29kb21pdGUKc3Bhc3RpYwpzcGF6CnNwYXp6CnNw",
    "aWMKc3BpY2sKc3Bvb2sKc3F1YXcKdGFpZwp0YXJkCnRob3QKdGlua2VyCnRvc3Nlcgp0b3dlbGhl",
    "YWQKdHJhbXAKdHJhbm5pZQp0cmFubnkKdHdhdAp3YWdvbmJ1cm5lcgp3YW5rCndlbmNoCndldGJh",
    "Y2sKd2hpdGV5Cndob3JlCndvcAp5aWQKemlwcGVyaGVhZA==",
);

fn decode(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut have) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = (bits << 6) | u32::from(v);
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    out
}

fn terms() -> &'static [String] {
    static TERMS: OnceLock<Vec<String>> = OnceLock::new();
    TERMS.get_or_init(|| {
        String::from_utf8(decode(ENCODED))
            .expect("the list is text")
            .split('\n')
            .map(str::to_owned)
            .collect()
    })
}

/// The terms by their first letter, so a name is read once along its length.
fn by_letter() -> &'static [Vec<&'static [u8]>; 26] {
    static BUCKETS: OnceLock<[Vec<&'static [u8]>; 26]> = OnceLock::new();
    BUCKETS.get_or_init(|| {
        let mut out: [Vec<&'static [u8]>; 26] = std::array::from_fn(|_| Vec::new());
        for t in terms().iter().filter(|t| !t.is_empty()) {
            out[usize::from(t.as_bytes()[0] - b'a')].push(t.as_bytes());
        }
        out
    })
}

/// Whether `name` holds a blocked term anywhere in it.
pub(crate) fn blocked(name: &str) -> bool {
    let letters: Vec<u8> = name
        .bytes()
        .filter(u8::is_ascii_alphabetic)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let buckets = by_letter();
    (0..letters.len()).any(|i| {
        buckets[usize::from(letters[i] - b'a')]
            .iter()
            .any(|t| letters[i..].starts_with(t))
    })
}

/// How many terms the list holds.
#[cfg(test)]
pub(crate) fn count() -> usize {
    terms().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::{CODAS, ONSETS, VOWELS};

    #[test]
    fn the_list_decodes_and_is_broad() {
        assert!(count() >= 100, "the list holds only {} terms", count());
        assert!(terms().iter().all(|t| t.len() >= 3 && t.is_ascii()));
    }

    #[test]
    fn a_term_is_found_in_any_case_and_across_spaces_and_joins() {
        let term = terms()[count() / 2].clone();
        let (head, tail) = term.split_at(2);
        assert!(blocked(&term.to_uppercase()));
        assert!(blocked(&format!("Xa {head} {tail} y")));
        assert!(blocked(&format!("{head}{tail}")));
        assert!(!blocked("Kalen Dorith"));
        assert!(!blocked(""));
    }

    /// Every syllable the generators build with (onset, vowel, coda), as
    /// each of one to three would be joined.
    fn syllables() -> Vec<String> {
        let mut out = Vec::new();
        for o in ONSETS {
            for v in VOWELS {
                for c in CODAS {
                    out.push(format!("{o}{v}{c}"));
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    #[test]
    fn the_list_catches_some_but_not_most_of_what_the_tables_can_spell() {
        let all = syllables();
        let mut spelled = 0usize;
        let mut caught = 0usize;
        for a in &all {
            for b in &all {
                spelled += 1;
                caught += usize::from(blocked(&format!("{a}{b}")));
            }
        }
        assert!(caught > 0, "nothing in the tables spells a blocked term");
        assert!(
            caught * 20 < spelled,
            "{caught} of {spelled} two syllable words are blocked"
        );
    }

    #[test]
    fn three_syllables_joined_are_checked_across_every_boundary() {
        let all = syllables();
        let short: Vec<&String> = all.iter().filter(|s| s.len() <= 3).collect();
        for a in &short {
            for b in &short {
                for c in &short {
                    let joined = format!("{a}{b}{c}");
                    let naive = terms().iter().any(|t| joined.contains(t.as_str()));
                    assert_eq!(blocked(&joined), naive);
                }
            }
        }
    }
}
