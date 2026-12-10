//! Bots: een poppetje met een laadpaal dat je op de Markt koopt. Zet je
//! de laadpaal neer, dan staat de bot erop; hij loopt een stukje rond,
//! zegt zijn zinnen en groet wie binnenkomt. De eigenaar geeft hem een
//! naam en zinnen (dubbelklik op de laadpaal).

use serde::{Deserialize, Serialize};

use crate::Snack;

/// Zoveel zinnen kent een bot hoogstens.
pub const BOT_ZINNEN: usize = 5;
/// Zo lang is een zin van een bot hoogstens, in tekens.
pub const BOT_ZIN_LENGTE: usize = 80;
/// Zo lang is de naam van een bot hoogstens, in tekens.
pub const BOT_NAAM_LENGTE: usize = 16;
/// Zoveel trefwoorden met een antwoord kent een bot hoogstens.
pub const BOT_ANTWOORDEN: usize = 6;
/// Zo lang is een trefwoord hoogstens, in tekens.
pub const BOT_WOORD_LENGTE: usize = 24;
/// Zoveel quizvragen kent een bot hoogstens.
pub const BOT_VRAGEN: usize = 6;

/// Wat in een zin van een bot vervangen wordt: de naam van wie hij
/// antwoordt of groet.
pub const INVUL_NAAM: &str = "{naam}";
/// ... de naam van de plek.
pub const INVUL_PLEK: &str = "{plek}";
/// ... hoeveel spelers er in de plek zijn.
pub const INVUL_AANTAL: &str = "{aantal}";

/// Een trefwoord en wat de bot dan zegt: valt het woord in de chat vlak
/// bij hem, of noemt iemand zijn naam erbij, dan antwoordt hij.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotAntwoord {
    /// Een woord of een paar woorden, zoals `wc` of `hoe laat`.
    pub woord: String,
    pub antwoord: String,
}

/// Een quizvraag met het goede antwoord, voor een bot die spelleider is
/// (flag `bot_spelleider`). Het antwoord is kort: een woord of een paar.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BotVraag {
    pub vraag: String,
    pub antwoord: String,
}

impl BotVraag {
    /// Of `gezegd` het goede antwoord bevat.
    pub fn klopt(&self, gezegd: &str) -> bool {
        bevat(&woorden(gezegd), &woorden(&self.antwoord))
    }
}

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
    /// Trefwoorden met hun antwoord (flag `bot_trefwoorden`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub antwoorden: Vec<BotAntwoord>,
    /// Brengt snacks als iemand erom vraagt (flag `bot_ober`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub ober: bool,
    /// Quizvragen voor als iemand "quiz" zegt (flag `bot_spelleider`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vragen: Vec<BotVraag>,
}

fn is_false(b: &bool) -> bool {
    !*b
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
        let antwoorden = self
            .antwoorden
            .iter()
            .map(|a| BotAntwoord {
                woord: kort(&a.woord, BOT_WOORD_LENGTE).trim().to_owned(),
                antwoord: kort(&a.antwoord, BOT_ZIN_LENGTE).trim().to_owned(),
            })
            .filter(|a| !woorden(&a.woord).is_empty() && !a.antwoord.is_empty())
            .take(BOT_ANTWOORDEN)
            .collect();
        Some(Self {
            naam: naam.trim().to_owned(),
            zinnen,
            rondlopen: self.rondlopen,
            groeten: self.groeten,
            antwoorden,
            ober: self.ober,
            vragen: self
                .vragen
                .iter()
                .map(|v| BotVraag {
                    vraag: kort(&v.vraag, BOT_ZIN_LENGTE).trim().to_owned(),
                    antwoord: kort(&v.antwoord, BOT_WOORD_LENGTE).trim().to_owned(),
                })
                .filter(|v| !v.vraag.is_empty() && !woorden(&v.antwoord).is_empty())
                .take(BOT_VRAGEN)
                .collect(),
        })
    }

    /// Het antwoord bij het eerste trefwoord dat in `tekst` staat.
    pub fn antwoord_op(&self, tekst: &str) -> Option<&str> {
        let gezegd = woorden(tekst);
        self.antwoorden
            .iter()
            .find(|a| bevat(&gezegd, &woorden(&a.woord)))
            .map(|a| a.antwoord.as_str())
    }
}

/// De snack waar `tekst` om vraagt, als er een in staat: "een cola
/// graag", "mag ik een ijsje?".
pub fn bestelling(tekst: &str) -> Option<Snack> {
    woorden(tekst).iter().find_map(|w| {
        Some(match w.as_str() {
            "cola" | "colaatje" => Snack::Cola,
            "appelsap" | "appelsapje" | "sap" | "sapje" => Snack::Appelsap,
            "ijs" | "ijsje" | "ijsjes" => Snack::Ijsje,
            "kaas" | "kaasje" | "kaasjes" => Snack::Kaas,
            "appel" | "appels" | "appeltje" => Snack::Appel,
            _ => return None,
        })
    })
}

/// De woorden van `tekst`: kleine letters, zonder accenten en leestekens.
pub fn woorden(tekst: &str) -> Vec<String> {
    tekst
        .chars()
        .map(|c| zonder_accent(c.to_lowercase().next().unwrap_or(c)))
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn zonder_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

/// Of het woord `gezegd` het trefwoord `woord` is: precies, of met een
/// meervoud of verkleinwoord erachter (`snack` past op `snacks`, `ijs` op
/// `ijsje`), zolang het trefwoord minstens drie letters heeft.
pub fn zelfde_woord(gezegd: &str, woord: &str) -> bool {
    if gezegd == woord {
        return true;
    }
    let extra = gezegd.chars().count().saturating_sub(woord.chars().count());
    woord.chars().count() >= 3 && (1..=3).contains(&extra) && gezegd.starts_with(woord) && {
        let staart = &gezegd[woord.len()..];
        ["s", "en", "n", "je", "jes", "tje", "tjes", "es"].contains(&staart)
    }
}

/// Of de woorden van `trefwoord` achter elkaar in `gezegd` staan.
fn bevat(gezegd: &[String], trefwoord: &[String]) -> bool {
    !trefwoord.is_empty()
        && gezegd
            .windows(trefwoord.len())
            .any(|stuk| stuk.iter().zip(trefwoord).all(|(g, w)| zelfde_woord(g, w)))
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
            antwoorden: vec![
                BotAntwoord {
                    woord: "  WC ".into(),
                    antwoord: " Achter het podium. ".into(),
                },
                BotAntwoord {
                    woord: "?!".into(),
                    antwoord: "Geen woord, dus weg".into(),
                },
                BotAntwoord {
                    woord: "koffie".into(),
                    antwoord: "  ".into(),
                },
            ],
            ober: true,
            vragen: Vec::new(),
        };
        let schoon = ruw.opgeschoond().expect("een naam blijft over");
        assert_eq!(
            schoon.naam, "Bram de bot met",
            "ingekort, zonder spatie erachter"
        );
        assert_eq!(schoon.zinnen.len(), BOT_ZINNEN);
        assert_eq!(schoon.zinnen[0], "hoi");
        assert_eq!(schoon.zinnen[1].chars().count(), BOT_ZIN_LENGTE);
        assert_eq!(
            schoon.antwoorden,
            [BotAntwoord {
                woord: "WC".into(),
                antwoord: "Achter het podium.".into(),
            }],
            "zonder leeg woord of leeg antwoord"
        );
        let leeg = BotInstellingen {
            naam: "   ".into(),
            ..ruw
        };
        assert_eq!(leeg.opgeschoond(), None);
    }

    #[test]
    fn een_trefwoord_vinden() {
        let bot = BotInstellingen {
            antwoorden: vec![
                BotAntwoord {
                    woord: "hoe laat".into(),
                    antwoord: "Om acht uur.".into(),
                },
                BotAntwoord {
                    woord: "WC".into(),
                    antwoord: "Links.".into(),
                },
                BotAntwoord {
                    woord: "ijsje".into(),
                    antwoord: "In de vriezer.".into(),
                },
                BotAntwoord {
                    woord: "café".into(),
                    antwoord: "Hiernaast.".into(),
                },
            ],
            ..BotInstellingen::default()
        };
        assert_eq!(
            bot.antwoord_op("Hoe laat begint het?"),
            Some("Om acht uur.")
        );
        assert_eq!(bot.antwoord_op("waar is de wc!!"), Some("Links."));
        assert_eq!(bot.antwoord_op("zijn er ijsjes?"), Some("In de vriezer."));
        assert_eq!(bot.antwoord_op("naar het cafe"), Some("Hiernaast."));
        assert_eq!(bot.antwoord_op("laat maar, hoe dan"), None, "op volgorde");
        assert_eq!(bot.antwoord_op("wcpapier"), None, "een heel woord");
        assert_eq!(bot.antwoord_op(""), None);
    }

    #[test]
    fn een_antwoord_op_een_quizvraag() {
        let v = BotVraag {
            vraag: "Hoe heet de hoofdstad?".into(),
            antwoord: "Den Haag".into(),
        };
        assert!(v.klopt("den haag!"));
        assert!(v.klopt("ik denk Den Haag"));
        assert!(!v.klopt("Amsterdam"));
        assert!(!v.klopt("haag"));
    }

    #[test]
    fn een_bestelling_herkennen() {
        assert_eq!(bestelling("Mag ik een COLA?"), Some(Snack::Cola));
        assert_eq!(bestelling("een appelsap graag"), Some(Snack::Appelsap));
        assert_eq!(bestelling("ijsjes!"), Some(Snack::Ijsje));
        assert_eq!(bestelling("een appeltje"), Some(Snack::Appel));
        assert_eq!(bestelling("ik ben moe"), None);
    }
}
