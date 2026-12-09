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
use std::sync::{Arc, RwLock};

/// The list that comes with Pixelplein.
pub const BUILTIN_LIST: &str = include_str!("../../../assets/data/woordfilter.txt");

/// Environment variable naming a file with another list.
pub const FILTER_ENV: &str = "PIXELPLEIN_WOORDFILTER";

/// Inside a name, a filtered word this long is caught even when it is
/// glued to other letters ("Kankerkop"). Shorter words would catch too
/// many innocent names.
const MIN_HIDDEN_CHARS: usize = 4;

/// A list of filtered words, ready to check text against.
///
/// Beheerders passen de lijst aan zonder uitrol: woorden erbij en woorden
/// van de vaste lijst uit (zie [`WordFilter::pas_aan`]). Die aanpassing
/// zit achter een slot dat alle klonen van dit filter delen.
#[derive(Debug, Clone, Default)]
pub struct WordFilter {
    exact: HashSet<String>,
    prefixes: Vec<String>,
    aanpassing: Arc<RwLock<Aanpassing>>,
}

/// Wat beheerders aan de vaste lijst veranderden, genormaliseerd.
#[derive(Debug, Default)]
struct Aanpassing {
    /// Woorden erbij, in het formaat van de lijst (`woord` of `begin*`).
    erbij: Vec<String>,
    erbij_exact: HashSet<String>,
    erbij_prefixes: Vec<String>,
    /// Regels van de vaste lijst die uit staan (`woord` of `begin*`).
    uit: HashSet<String>,
}

/// Eén regel van de lijst genormaliseerd, met `*` erachter voor een begin;
/// `None` als er niets van overblijft.
pub fn lijstregel(regel: &str) -> Option<String> {
    let regel = regel.trim();
    let (kern, ster) = match regel.strip_suffix('*') {
        Some(kern) => (kern, "*"),
        None => (regel, ""),
    };
    let kern = normalize(kern);
    (!kern.is_empty()).then(|| format!("{kern}{ster}"))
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
        if word.is_empty() {
            return false;
        }
        let a = self.aanpassing.read().unwrap_or_else(|e| e.into_inner());
        (self.exact.contains(&word) && !a.uit.contains(&word))
            || self
                .prefixes
                .iter()
                .any(|p| word.starts_with(p.as_str()) && !a.uit.contains(&format!("{p}*")))
            || a.erbij_exact.contains(&word)
            || a.erbij_prefixes
                .iter()
                .any(|p| word.starts_with(p.as_str()))
    }

    /// Zet de aanpassing van beheerders: `erbij` zijn woorden bovenop de
    /// vaste lijst, `uit` zijn regels van de vaste lijst die niet meer
    /// gelden. Beide in het formaat van de lijst; een `*` achteraan maakt
    /// er een begin van.
    pub fn pas_aan(&self, erbij: &[String], uit: &[String]) {
        let mut nieuw = Aanpassing::default();
        for regel in erbij.iter().filter_map(|r| lijstregel(r)) {
            match regel.strip_suffix('*') {
                Some(begin) => nieuw.erbij_prefixes.push(begin.to_owned()),
                None => {
                    nieuw.erbij_exact.insert(regel.clone());
                }
            }
            nieuw.erbij.push(regel);
        }
        nieuw.uit = uit.iter().filter_map(|r| lijstregel(r)).collect();
        *self.aanpassing.write().unwrap_or_else(|e| e.into_inner()) = nieuw;
    }

    /// De regels van de vaste lijst, genormaliseerd en gesorteerd, met
    /// `*` achter een begin.
    pub fn vaste_regels(&self) -> Vec<String> {
        let mut regels: Vec<String> = self
            .exact
            .iter()
            .cloned()
            .chain(self.prefixes.iter().map(|p| format!("{p}*")))
            .collect();
        regels.sort();
        regels
    }

    /// Of een regel (`woord` of `begin*`) in de vaste lijst staat.
    pub fn in_vaste_lijst(&self, regel: &str) -> bool {
        match regel.strip_suffix('*') {
            Some(begin) => self.prefixes.iter().any(|p| p == begin),
            None => self.exact.contains(regel),
        }
    }

    /// Welk woord in de tekst het filter raakt, als er een is: voor de
    /// testknop in het beheerpaneel.
    pub fn eerste_treffer(&self, text: &str) -> Option<String> {
        text.split(|c: char| !is_word_char(c))
            .find(|word| self.matches(word))
            .map(str::to_owned)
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
        let a = self.aanpassing.read().unwrap_or_else(|e| e.into_inner());
        let vast = self.exact.iter().filter(|w| !a.uit.contains(*w)).chain(
            self.prefixes
                .iter()
                .filter(|p| !a.uit.contains(&format!("{p}*"))),
        );
        vast.chain(&a.erbij_exact)
            .chain(&a.erbij_prefixes)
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
    fn beheerders_passen_de_lijst_aan() {
        let f = filter();
        let kloon = f.clone();
        f.pas_aan(&["sukkel".into(), "Domkop*".into()], &["kut".into()]);
        assert!(
            kloon.catches("wat een sukkel"),
            "klonen delen de aanpassing"
        );
        assert!(f.catches("domkoppen"));
        assert!(!f.catches("kut"), "uitgezet");
        assert!(f.catches("kanker"), "de rest van de vaste lijst blijft");
        assert!(f.catches_name("DeDomkopKoning"));
        assert_eq!(f.eerste_treffer("hoi sukkel"), Some("sukkel".into()));
        f.pas_aan(&[], &["kanker*".into()]);
        assert!(!f.catches("kankerlijer"));
        assert!(f.catches("kut"), "weer aan");
        assert!(f.in_vaste_lijst("kanker*") && !f.in_vaste_lijst("sukkel"));
        assert_eq!(lijstregel(" K4nk3r* "), Some("kanker*".into()));
        assert_eq!(lijstregel("!!"), Some("i".into()));
        assert_eq!(lijstregel("--"), None);
    }

    #[test]
    fn the_builtin_list_reads() {
        let f = WordFilter::builtin();
        assert!(f.len() > 20);
        assert!(f.catches("fuck"));
        assert!(!f.catches("hoera, gewonnen"));
    }
}
