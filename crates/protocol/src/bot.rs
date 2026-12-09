//! Bots: een poppetje met een laadpaal dat je op de Markt koopt. Zet je
//! de laadpaal neer, dan staat de bot erop; hij loopt een stukje rond,
//! zegt zijn zinnen en groet wie binnenkomt. De eigenaar geeft hem een
//! naam en zinnen (dubbelklik op de laadpaal).

use serde::{Deserialize, Serialize};

/// Zoveel zinnen kent een bot hoogstens.
pub const BOT_ZINNEN: usize = 5;
/// Zo lang is een zin van een bot hoogstens, in tekens.
pub const BOT_ZIN_LENGTE: usize = 80;
/// Zo lang is de naam van een bot hoogstens, in tekens.
pub const BOT_NAAM_LENGTE: usize = 16;

/// Wat de eigenaar van een bot instelt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotInstellingen {
    pub naam: String,
    /// Wat hij af en toe zegt, en als iemand zijn naam noemt.
    pub zinnen: Vec<String>,
    /// Loopt een stukje rond zijn laadpaal; anders blijft hij erop staan.
    pub rondlopen: bool,
    /// Zegt hallo tegen wie binnenkomt.
    pub groeten: bool,
}

impl BotInstellingen {
    /// Zonder witruimte eromheen, lege zinnen weg en alles ingekort tot
    /// de grenzen. `None` als de naam dan leeg is.
    pub fn opgeschoond(&self) -> Option<Self> {
        let kort = |s: &str, max: usize| s.trim().chars().take(max).collect::<String>();
        let naam = kort(&self.naam, BOT_NAAM_LENGTE);
        if naam.trim().is_empty() {
            return None;
        }
        let zinnen = self
            .zinnen
            .iter()
            .map(|z| kort(z, BOT_ZIN_LENGTE))
            .filter(|z| !z.trim().is_empty())
            .take(BOT_ZINNEN)
            .collect();
        Some(Self {
            naam: naam.trim().to_owned(),
            zinnen,
            rondlopen: self.rondlopen,
            groeten: self.groeten,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instellingen_worden_opgeschoond() {
        let lang = "x".repeat(200);
        let ruw = BotInstellingen {
            naam: "  Bram de bot met een hele lange naam ".into(),
            zinnen: vec![
                " hoi ".into(),
                "   ".into(),
                lang,
                "a".into(),
                "b".into(),
                "c".into(),
                "d".into(),
            ],
            rondlopen: true,
            groeten: false,
        };
        let schoon = ruw.opgeschoond().expect("een naam blijft over");
        assert_eq!(
            schoon.naam, "Bram de bot met",
            "ingekort, zonder spatie erachter"
        );
        assert_eq!(schoon.zinnen.len(), BOT_ZINNEN);
        assert_eq!(schoon.zinnen[0], "hoi");
        assert_eq!(schoon.zinnen[1].chars().count(), BOT_ZIN_LENGTE);
        let leeg = BotInstellingen {
            naam: "   ".into(),
            ..ruw
        };
        assert_eq!(leeg.opgeschoond(), None);
    }
}
