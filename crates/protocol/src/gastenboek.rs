//! Het gastenboek van een plek: bezoekers laten een korte boodschap achter
//! die de eigenaar (en wie er verder komt) leest. Alleen plekken van
//! spelers hebben er een; de plekken van Pixelplein zelf niet.
//!
//! - Wat je schrijft gaat door het woordfilter, net als de chat.
//! - Iedereen kan een boodschap melden bij de beheerders.
//! - De eigenaar (en een beheerder) wist elke boodschap; wie schreef, wist
//!   de eigen boodschap.
//! - Wie door de eigenaar is geblokkeerd, komt er niet in: het lijkt
//!   gelukt, maar niemand anders ziet het. Boodschappen van spelers die de
//!   eigenaar of jij hebt geblokkeerd, zie je niet.

use serde::{Deserialize, Serialize};

use crate::UserId;

/// Langste boodschap, in tekens.
pub const MAX_GASTENBOEK_CHARS: usize = 120;
/// Zoveel boodschappen bewaart een plek; de oudste gaan eruit.
pub const MAX_GASTENBOEK_ENTRIES: usize = 50;
/// Zoveel boodschappen schrijft één speler per dag in één gastenboek.
pub const MAX_PER_DAY: usize = 3;

/// Eén boodschap in een gastenboek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GastenboekEntry {
    pub id: u64,
    /// Wie hem schreef.
    pub user: UserId,
    pub name: String,
    pub text: String,
    /// Wanneer, in seconden sinds 1970 (UTC).
    pub at: i64,
}

/// `text` als boodschap: stuurtekens eruit, spaties eraf. `None` als er
/// niets overblijft of als hij langer is dan [`MAX_GASTENBOEK_CHARS`].
pub fn clean_entry(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim();
    (1..=MAX_GASTENBOEK_CHARS)
        .contains(&cleaned.chars().count())
        .then(|| cleaned.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_boodschap_is_niet_leeg_en_niet_te_lang() {
        assert_eq!(clean_entry("  Leuke plek!\n"), Some("Leuke plek!".into()));
        assert_eq!(clean_entry("   "), None);
        assert_eq!(clean_entry(""), None);
        assert!(clean_entry(&"a".repeat(MAX_GASTENBOEK_CHARS)).is_some());
        assert_eq!(clean_entry(&"a".repeat(MAX_GASTENBOEK_CHARS + 1)), None);
    }
}
