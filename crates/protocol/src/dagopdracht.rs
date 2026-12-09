//! Dagopdrachten: elke dag drie kleine opdrachten die Knopen geven, zoals
//! een plek van een ander bezoeken of naar iemand zwaaien. Wie alle drie
//! haalt, krijgt er nog iets bij.
//!
//! Welke drie het zijn, volgt vast uit het account en de dag (UTC): de
//! server rekent ze uit met [`van_vandaag`] en hoeft niets te bewaren
//! behalve wat al gedaan is. Een nieuwe dag begint om middernacht UTC, net
//! als de dagbonus.

use serde::{Deserialize, Serialize};

use crate::UserId;
use pixelplein_tekst::Tekst;

/// Opdrachten per dag.
pub const PER_DAG: usize = 3;

/// Knopen voor één gehaalde opdracht.
pub const BELONING: u32 = 15;

/// Knopen extra wie op een dag alle [`PER_DAG`] opdrachten haalt: samen
/// dus 60 Knopen per dag.
pub const ALLES_KLAAR: u32 = 15;

/// Eén soort opdracht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpdrachtKind {
    /// Kom binnen in een plek van een andere speler.
    BezoekPlek,
    /// Zwaai terwijl er nog iemand in de plek is.
    Zwaai,
    /// Zeg iets terwijl er nog iemand in de plek is.
    Praat,
    /// Dans terwijl er nog iemand in de plek is.
    Dans,
    /// Speel een potje Kleurvlak uit.
    Kleurvlak,
    /// Spring van de springplank in het zwembad.
    Duik,
    /// Zet spul uit je rugzak neer.
    Inrichten,
    /// Koop iets op de Markt.
    Markt,
    /// Bekijk het visitekaartje van een ander.
    Kaartje,
}

impl OpdrachtKind {
    /// Elke opdracht, in een vaste volgorde.
    pub const ALL: [Self; 9] = [
        Self::BezoekPlek,
        Self::Zwaai,
        Self::Praat,
        Self::Dans,
        Self::Kleurvlak,
        Self::Duik,
        Self::Inrichten,
        Self::Markt,
        Self::Kaartje,
    ];

    /// De naam in de database en in het logboek van Knopen.
    pub fn key(self) -> &'static str {
        match self {
            Self::BezoekPlek => "bezoek_plek",
            Self::Zwaai => "zwaai",
            Self::Praat => "praat",
            Self::Dans => "dans",
            Self::Kleurvlak => "kleurvlak",
            Self::Duik => "duik",
            Self::Inrichten => "inrichten",
            Self::Markt => "markt",
            Self::Kaartje => "kaartje",
        }
    }

    /// De opdracht bij een [`key`](Self::key).
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    /// Wat de speler moet doen, kort.
    pub fn tekst(self) -> &'static str {
        match self {
            Self::BezoekPlek => Tekst::OpdrachtBezoekPlek,
            Self::Zwaai => Tekst::OpdrachtZwaai,
            Self::Praat => Tekst::OpdrachtPraat,
            Self::Dans => Tekst::OpdrachtDans,
            Self::Kleurvlak => Tekst::OpdrachtKleurvlak,
            Self::Duik => Tekst::OpdrachtDuik,
            Self::Inrichten => Tekst::OpdrachtInrichten,
            Self::Markt => Tekst::OpdrachtMarkt,
            Self::Kaartje => Tekst::OpdrachtKaartje,
        }
        .tekst()
    }
}

/// Eén opdracht van vandaag en of hij al gehaald is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dagopdracht {
    pub kind: OpdrachtKind,
    #[serde(default, skip_serializing_if = "is_false")]
    pub done: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// De [`PER_DAG`] opdrachten van `user` op `day` (dagen sinds 1970-01-01,
/// UTC): steeds dezelfde voor dezelfde dag, en elke dag andere.
pub fn van_vandaag(user: UserId, day: i64) -> [OpdrachtKind; PER_DAG] {
    let mut seed = user
        .0
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(u64::from_ne_bytes(day.to_ne_bytes()));
    let mut pool = OpdrachtKind::ALL.to_vec();
    let mut out = [OpdrachtKind::BezoekPlek; PER_DAG];
    for slot in &mut out {
        seed = splitmix(seed);
        let len = u64::try_from(pool.len()).unwrap_or(1);
        let i = usize::try_from(seed % len).unwrap_or(0);
        *slot = pool.remove(i);
    }
    out
}

/// Een stap van SplitMix64: goed genoeg verspreid voor een keuze per dag.
fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drie_verschillende_per_dag_en_steeds_dezelfde() {
        for user in 1..50 {
            for day in 20_000..20_030 {
                let vandaag = van_vandaag(UserId(user), day);
                assert_eq!(vandaag, van_vandaag(UserId(user), day));
                for (i, a) in vandaag.iter().enumerate() {
                    assert!(!vandaag[i + 1..].contains(a), "{vandaag:?}");
                }
            }
        }
    }

    #[test]
    fn elke_opdracht_komt_voor_en_de_dagen_verschillen() {
        let mut gezien = std::collections::HashSet::new();
        let mut anders = 0;
        for day in 20_000..20_100 {
            let vandaag = van_vandaag(UserId(7), day);
            gezien.extend(vandaag);
            if vandaag != van_vandaag(UserId(7), day + 1) {
                anders += 1;
            }
        }
        assert_eq!(gezien.len(), OpdrachtKind::ALL.len());
        assert!(anders > 90, "bijna elke dag iets anders: {anders}");
    }

    #[test]
    fn sleutels_heen_en_terug() {
        for kind in OpdrachtKind::ALL {
            assert_eq!(OpdrachtKind::from_key(kind.key()), Some(kind));
            assert!(!kind.tekst().is_empty());
        }
        assert_eq!(OpdrachtKind::from_key("vliegen"), None);
    }
}
