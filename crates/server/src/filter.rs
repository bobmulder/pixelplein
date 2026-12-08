//! The word filter (milestone M15): words players may not use in chat,
//! private messages, names and Plekken.
//!
//! The list is `assets/data/woordfilter.txt`, built into the server; set
//! [`FILTER_ENV`] to a file to use another one. One word per line, `#`
//! starts a comment, and a word ending in `*` also catches every word that
//! starts with it. Matching ignores case, reads digits that look like
//! letters as those letters (`k4nk3r`) and treats a run of the same letter
//! as one (`kuttt`).

use std::collections::HashSet;
use std::path::Path;

/// The list that comes with Pixelplein.
pub const BUILTIN_LIST: &str = include_str!("../../../assets/data/woordfilter.txt");

/// Environment variable naming a file with another list.
pub const FILTER_ENV: &str = "PIXELPLEIN_WOORDFILTER";

/// Inside a name, a filtered word this long is caught even when it is
/// glued to other letters ("Kankerkop"). Shorter words would catch too
/// many innocent names.
const MIN_HIDDEN_CHARS: usize = 4;

/// A list of filtered words, ready to check text against.
#[derive(Debug, Clone, Default)]
pub struct WordFilter {
    exact: HashSet<String>,
    prefixes: Vec<String>,
}

impl WordFilter {
    /// Reads a list in the format described above.
    pub fn parse(list: &str) -> Self {
        let mut filter = Self::default();
        for line in list.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(prefix) = line.strip_suffix('*') {
                let prefix = normalize(prefix);
                if !prefix.is_empty() {
                    filter.prefixes.push(prefix);
                }
            } else {
                let word = normalize(line);
                if !word.is_empty() {
                    filter.exact.insert(word);
                }
            }
        }
        filter
    }

    /// The list that comes with Pixelplein.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN_LIST)
    }

    /// The list from the file in [`FILTER_ENV`], or the built-in one.
    pub fn from_env() -> std::io::Result<Self> {
        match std::env::var_os(FILTER_ENV) {
            Some(path) => Self::load(Path::new(&path)),
            None => Ok(Self::builtin()),
        }
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        Ok(Self::parse(&std::fs::read_to_string(path)?))
    }

    /// Number of words and prefixes in the list.
    pub fn len(&self) -> usize {
        self.exact.len() + self.prefixes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn matches(&self, word: &str) -> bool {
        let word = normalize(word);
        !word.is_empty()
            && (self.exact.contains(&word) || self.prefixes.iter().any(|p| word.starts_with(p)))
    }

    /// The text with every filtered word replaced by stars.
    pub fn censor(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut word = String::new();
        let flush = |word: &mut String, out: &mut String| {
            if self.matches(word) {
                out.extend(std::iter::repeat_n('*', word.chars().count()));
            } else {
                out.push_str(word);
            }
            word.clear();
        };
        for c in text.chars() {
            if is_word_char(c) {
                word.push(c);
            } else {
                flush(&mut word, &mut out);
                out.push(c);
            }
        }
        flush(&mut word, &mut out);
        out
    }

    /// Whether the text holds a filtered word.
    pub fn catches(&self, text: &str) -> bool {
        text.split(|c: char| !is_word_char(c))
            .any(|word| self.matches(word))
    }

    /// Whether a player's name, or a Plek's name, holds a filtered word,
    /// also one glued to other letters.
    pub fn catches_name(&self, name: &str) -> bool {
        if self.catches(name) {
            return true;
        }
        let whole = normalize(name);
        self.exact
            .iter()
            .chain(&self.prefixes)
            .filter(|w| w.chars().count() >= MIN_HIDDEN_CHARS)
            .any(|w| whole.contains(w.as_str()))
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '@' || c == '$'
}

/// Lower case, look-alike digits as letters, other signs left out, and a
/// run of one letter as one.
fn normalize(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars().flat_map(char::to_lowercase) {
        let c = match c {
            '0' => 'o',
            '1' | '!' => 'i',
            '3' => 'e',
            '4' | '@' => 'a',
            '5' | '$' => 's',
            '7' => 't',
            c if c.is_alphanumeric() => c,
            _ => continue,
        };
        if out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter() -> WordFilter {
        WordFilter::parse("# test\nkut\nkanker*\n\nrot op\n")
    }

    #[test]
    fn filtered_words_become_stars() {
        let f = filter();
        assert_eq!(f.censor("wat een kut spel"), "wat een *** spel");
        assert_eq!(f.censor("KANKERLIJER!"), "***********!");
        assert_eq!(f.censor("k4nk3r en kuttt"), "****** en *****");
        assert_eq!(f.censor("kutje? nee, kut."), "kutje? nee, ***.");
        assert_eq!(f.censor("hallo allemaal"), "hallo allemaal");
        assert_eq!(f.censor(""), "");
    }

    #[test]
    fn whole_words_only_in_chat() {
        let f = filter();
        assert!(!f.catches("Ik heb een kutsmoes"), "kut is not a prefix");
        assert!(f.catches("kut"));
        assert!(!f.catches("kat"));
    }

    #[test]
    fn names_are_checked_glued_too() {
        let f = filter();
        assert!(f.catches_name("Kut_Kop"));
        assert!(f.catches_name("DeKankerKoning"));
        assert!(
            !f.catches_name("Kutkop"),
            "three letters is too short to look for inside a name"
        );
        assert!(!f.catches_name("Tegelfan"));
    }

    #[test]
    fn the_builtin_list_reads() {
        let f = WordFilter::builtin();
        assert!(f.len() > 20);
        assert!(f.catches("fuck"));
        assert!(!f.catches("hoera, gewonnen"));
    }
}
