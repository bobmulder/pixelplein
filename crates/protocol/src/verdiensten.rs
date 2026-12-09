//! Wat je verdiende: waar je Knopen vandaan komen, per bron, en wat er
//! laatst bij kwam of af ging.
//!
//! De server houdt elke verandering van een saldo bij in zijn logboek, met
//! een reden als `"aanwezig"`, `"dagopdracht:zwaai"` of `"markt:stoel"`.
//! [`Bron::van_reden`] deelt die redenen in bronnen in; de server telt per
//! bron op wat er vandaag en in totaal bij kwam, en stuurt dat met de
//! laatste regels van het logboek in [`ServerMsg::Verdiensten`]. Vandaag
//! begint om middernacht UTC, net als de dagbonus en de dagopdrachten.
//!
//! [`ServerMsg::Verdiensten`]: crate::ServerMsg::Verdiensten

use serde::{Deserialize, Serialize};

use crate::markt::{DAY_BONUS, PAY, PAYS_PER_DAY};
use crate::{dagopdracht, kleurvlak, quiz, stoelendans};
use pixelplein_tekst::Tekst;

/// Hoeveel regels van het logboek de server meestuurt.
pub const RECENT: usize = 12;

/// Waar Knopen vandaan komen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bron {
    /// Tijd doorgebracht in een plek.
    Aanwezig,
    /// De dagopdrachten, met wat je extra krijgt als je ze allemaal haalt.
    Dagopdrachten,
    /// Winnen in Kleurvlak, de Quiz of Stoelendans.
    Spellen,
    /// Pluimen die andere spelers je gaven.
    Pluimen,
    /// De dagbonus, de eerste keer per dag dat je inlogt.
    Dagelijks,
    /// Het welkomstcadeau, iets van de beheerder, en wat nog geen eigen
    /// bron heeft.
    Overig,
}

impl Bron {
    /// Elke bron, in de volgorde van het venster.
    pub const ALL: [Self; 6] = [
        Self::Aanwezig,
        Self::Dagopdrachten,
        Self::Spellen,
        Self::Pluimen,
        Self::Dagelijks,
        Self::Overig,
    ];

    /// De bron van een regel in het logboek met reden `reden`, als het
    /// iets is wat je kreeg. Wat je uitgaf (de Markt) heeft geen bron.
    pub fn van_reden(reden: &str) -> Option<Self> {
        let soort = reden.split(':').next().unwrap_or(reden);
        Some(match soort {
            "markt" => return None,
            "aanwezig" => Self::Aanwezig,
            "dagopdracht" | "dagopdrachten" => Self::Dagopdrachten,
            "kleurvlak" | "quiz" | "stoelendans" => Self::Spellen,
            "pluim" | "pluimen" => Self::Pluimen,
            "dagbonus" => Self::Dagelijks,
            _ => Self::Overig,
        })
    }

    /// De naam van de bron in het venster.
    pub fn tekst(self) -> &'static str {
        match self {
            Self::Aanwezig => Tekst::BronAanwezig,
            Self::Dagopdrachten => Tekst::Dagopdrachten,
            Self::Spellen => Tekst::BronSpellen,
            Self::Pluimen => Tekst::BronPluimen,
            Self::Dagelijks => Tekst::BronDagelijks,
            Self::Overig => Tekst::BronOverig,
        }
        .tekst()
    }

    /// Het meeste wat deze bron op één dag oplevert, als daar een grens
    /// aan zit.
    pub fn max_per_dag(self) -> Option<u32> {
        match self {
            Self::Aanwezig => Some(PAY * PAYS_PER_DAY),
            Self::Dagopdrachten => {
                Some(dagopdracht::BELONING * dagopdracht::PER_DAG as u32 + dagopdracht::ALLES_KLAAR)
            }
            Self::Spellen => Some(
                kleurvlak::REWARD * kleurvlak::REWARDS_PER_DAY
                    + quiz::REWARD * quiz::REWARDS_PER_DAY
                    + stoelendans::REWARD * stoelendans::REWARDS_PER_DAY,
            ),
            Self::Dagelijks => Some(DAY_BONUS),
            Self::Pluimen | Self::Overig => None,
        }
    }
}

/// Wat één bron opleverde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdienste {
    pub bron: Bron,
    /// Knopen vandaag (UTC).
    pub vandaag: u32,
    /// Knopen sinds het account bestaat.
    pub totaal: u32,
}

/// Eén regel uit het logboek van je Knopen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutatie {
    /// Wat erbij kwam (positief) of af ging (negatief).
    pub delta: i32,
    /// De reden in het logboek, zoals `"aanwezig"` of `"markt:stoel"`.
    pub reden: String,
    /// Wanneer, in seconden sinds 1970 (UTC).
    pub wanneer: i64,
}

impl Mutatie {
    /// Het spul dat je kocht, als dit een aankoop op de Markt was.
    pub fn gekocht(&self) -> Option<&str> {
        self.reden.strip_prefix("markt:")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redenen_vallen_onder_hun_bron() {
        let cases = [
            ("aanwezig", Some(Bron::Aanwezig)),
            ("dagopdracht:zwaai", Some(Bron::Dagopdrachten)),
            ("dagopdrachten:alle", Some(Bron::Dagopdrachten)),
            ("kleurvlak", Some(Bron::Spellen)),
            ("quiz", Some(Bron::Spellen)),
            ("stoelendans", Some(Bron::Spellen)),
            ("pluim:gekregen", Some(Bron::Pluimen)),
            ("dagbonus", Some(Bron::Dagelijks)),
            ("welkom", Some(Bron::Overig)),
            ("beheer", Some(Bron::Overig)),
            ("iets_nieuws", Some(Bron::Overig)),
            ("markt:stoel", None),
        ];
        for (reden, bron) in cases {
            assert_eq!(Bron::van_reden(reden), bron, "{reden}");
        }
    }

    #[test]
    fn grenzen_per_dag_volgen_de_regels() {
        assert_eq!(Bron::Dagopdrachten.max_per_dag(), Some(60));
        assert_eq!(Bron::Dagelijks.max_per_dag(), Some(DAY_BONUS));
        assert_eq!(Bron::Pluimen.max_per_dag(), None);
        assert!(Bron::Spellen.max_per_dag().is_some_and(|m| m > 0));
    }

    #[test]
    fn een_aankoop_noemt_het_spul() {
        let m = Mutatie {
            delta: -10,
            reden: "markt:stoel#2".into(),
            wanneer: 0,
        };
        assert_eq!(m.gekocht(), Some("stoel#2"));
    }
}
