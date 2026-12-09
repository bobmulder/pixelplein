//! Spaarpaden: een pad van opdrachten met niveaus. Elk gehaald niveau geeft
//! punten, en langs de balk liggen beloningen (Knopen of spul) die vanzelf
//! komen zodra je genoeg punten hebt.
//!
//! Er zijn twee soorten paden:
//!
//! - Het **Spaarpad** ([`Pad::Start`]) is er altijd en voor iedereen. Het
//!   werkt ook als rondleiding: het eerste niveau van elke opdracht is iets
//!   wat een nieuwe speler één keer moet doen, in de volgorde van het pad.
//! - Een **seizoenspad** is er alleen in zijn seizoen, met eigen
//!   seizoensspul dat niet op de Markt te koop is. Het eerste is het
//!   Winterpad van december ([`Pad::December`]); elk jaar begint het
//!   opnieuw, met een eigen sleutel per jaar.
//!
//! Wat telt, volgt uit de dagopdrachten: elke handeling die een dagopdracht
//! kan zijn ([`OpdrachtKind`]) telt ook op een pad, en elke gehaalde
//! dagopdracht telt als [`Teller::Dagopdracht`]. De tellers en de
//! beloningen bewaart de server; de paden zelf staan hier, zodat server en
//! client hetzelfde pad zien.

use serde::{Deserialize, Serialize};

use crate::dagopdracht::OpdrachtKind;
use pixelplein_tekst::{Tekst, tekst};

/// Wat een pad telt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Teller {
    /// Binnenkomen in een plek van een andere speler.
    BezoekPlek,
    /// Zwaaien met iemand erbij.
    Zwaai,
    /// Iets zeggen met iemand erbij.
    Praat,
    /// Dansen met iemand erbij.
    Dans,
    /// Een potje Kleurvlak uitspelen.
    Kleurvlak,
    /// Van de springplank springen.
    Duik,
    /// Spul uit je rugzak neerzetten.
    Inrichten,
    /// Iets kopen op de Markt.
    Markt,
    /// Het visitekaartje van een ander bekijken.
    Kaartje,
    /// Een dagopdracht halen.
    Dagopdracht,
}

impl Teller {
    /// Elke teller, in een vaste volgorde.
    pub const ALL: [Self; 10] = [
        Self::BezoekPlek,
        Self::Zwaai,
        Self::Praat,
        Self::Dans,
        Self::Kleurvlak,
        Self::Duik,
        Self::Inrichten,
        Self::Markt,
        Self::Kaartje,
        Self::Dagopdracht,
    ];

    /// De naam in de database.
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
            Self::Dagopdracht => "dagopdracht",
        }
    }

    /// De teller bij een [`key`](Self::key).
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// Wat de speler moet doen om dit `n` keer te doen, kort.
    pub fn tekst(self, n: u32) -> String {
        if n == 1 {
            return match self {
                Self::BezoekPlek => Tekst::OpdrachtBezoekPlek,
                Self::Zwaai => Tekst::OpdrachtZwaai,
                Self::Praat => Tekst::OpdrachtPraat,
                Self::Dans => Tekst::OpdrachtDans,
                Self::Kleurvlak => Tekst::OpdrachtKleurvlak,
                Self::Duik => Tekst::OpdrachtDuik,
                Self::Inrichten => Tekst::OpdrachtInrichten,
                Self::Markt => Tekst::OpdrachtMarkt,
                Self::Kaartje => Tekst::OpdrachtKaartje,
                Self::Dagopdracht => Tekst::PadEenDagopdracht,
            }
            .tekst()
            .to_owned();
        }
        match self {
            Self::BezoekPlek => tekst!(PadBezoekPlekken, n),
            Self::Zwaai => tekst!(PadZwaai, n),
            Self::Praat => tekst!(PadPraat, n),
            Self::Dans => tekst!(PadDans, n),
            Self::Kleurvlak => tekst!(PadKleurvlak, n),
            Self::Duik => tekst!(PadDuik, n),
            Self::Inrichten => tekst!(PadInrichten, n),
            Self::Markt => tekst!(PadMarkt, n),
            Self::Kaartje => tekst!(PadKaartjes, n),
            Self::Dagopdracht => tekst!(PadDagopdrachten, n),
        }
    }
}

impl From<OpdrachtKind> for Teller {
    fn from(kind: OpdrachtKind) -> Self {
        match kind {
            OpdrachtKind::BezoekPlek => Self::BezoekPlek,
            OpdrachtKind::Zwaai => Self::Zwaai,
            OpdrachtKind::Praat => Self::Praat,
            OpdrachtKind::Dans => Self::Dans,
            OpdrachtKind::Kleurvlak => Self::Kleurvlak,
            OpdrachtKind::Duik => Self::Duik,
            OpdrachtKind::Inrichten => Self::Inrichten,
            OpdrachtKind::Markt => Self::Markt,
            OpdrachtKind::Kaartje => Self::Kaartje,
        }
    }
}

/// Eén opdracht op een pad: een teller en de aantallen van zijn niveaus,
/// oplopend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadOpdracht {
    pub teller: Teller,
    pub niveaus: [u32; NIVEAUS],
}

/// Niveaus per opdracht.
pub const NIVEAUS: usize = 3;

/// Punten voor niveau 1, 2 en 3 van een opdracht.
pub const PUNTEN: [u32; NIVEAUS] = [10, 20, 30];

impl PadOpdracht {
    /// Hoeveel niveaus `aantal` haalt, van 0 tot [`NIVEAUS`].
    pub fn niveau(&self, aantal: u32) -> usize {
        self.niveaus.iter().filter(|&&n| aantal >= n).count()
    }

    /// Verder dan het laatste niveau telt niet.
    pub fn max(&self) -> u32 {
        self.niveaus[NIVEAUS - 1]
    }

    /// De punten die `aantal` oplevert.
    pub fn punten(&self, aantal: u32) -> u32 {
        PUNTEN[..self.niveau(aantal)].iter().sum()
    }
}

/// Wat een beloning geeft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prijs {
    Knopen(u32),
    /// Spul uit de catalogus, in de rugzak.
    Spul(&'static str),
}

/// Een beloning langs de balk: komt zodra je `punten` punten hebt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadBeloning {
    pub punten: u32,
    pub prijs: Prijs,
}

const fn op(teller: Teller, niveaus: [u32; NIVEAUS]) -> PadOpdracht {
    PadOpdracht { teller, niveaus }
}

const fn knopen(punten: u32, n: u32) -> PadBeloning {
    PadBeloning {
        punten,
        prijs: Prijs::Knopen(n),
    }
}

const fn spul(punten: u32, def: &'static str) -> PadBeloning {
    PadBeloning {
        punten,
        prijs: Prijs::Spul(def),
    }
}

/// Het Spaarpad, in de volgorde van de rondleiding: eerst praten en
/// zwaaien op het Plein, dan iets kopen en neerzetten, dan op bezoek en
/// samen spelen.
const START_OPDRACHTEN: [PadOpdracht; 10] = [
    op(Teller::Praat, [1, 10, 50]),
    op(Teller::Zwaai, [1, 5, 20]),
    op(Teller::Markt, [1, 3, 10]),
    op(Teller::Inrichten, [1, 10, 30]),
    op(Teller::BezoekPlek, [1, 5, 20]),
    op(Teller::Kaartje, [1, 5, 15]),
    op(Teller::Dans, [1, 5, 20]),
    op(Teller::Kleurvlak, [1, 3, 10]),
    op(Teller::Duik, [1, 3, 10]),
    op(Teller::Dagopdracht, [1, 10, 30]),
];

const START_BELONINGEN: [PadBeloning; 8] = [
    knopen(30, 50),
    spul(80, "plant"),
    knopen(150, 100),
    spul(250, "zitzak"),
    knopen(350, 150),
    spul(450, "lavalamp"),
    knopen(520, 200),
    spul(600, "pleinbeker"),
];

/// Het Winterpad: meer van hetzelfde, samen met anderen.
const DECEMBER_OPDRACHTEN: [PadOpdracht; 6] = [
    op(Teller::Praat, [5, 25, 100]),
    op(Teller::Zwaai, [5, 20, 50]),
    op(Teller::Dans, [3, 15, 40]),
    op(Teller::BezoekPlek, [3, 10, 30]),
    op(Teller::Kleurvlak, [2, 8, 20]),
    op(Teller::Dagopdracht, [3, 15, 40]),
];

const DECEMBER_BELONINGEN: [PadBeloning; 7] = [
    knopen(20, 25),
    spul(60, "sneeuwvlokkleed"),
    knopen(110, 50),
    spul(170, "sterrenlantaarn"),
    spul(240, "sneeuwbol"),
    knopen(300, 100),
    spul(360, "ijsbeer"),
];

/// Een pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pad {
    /// Het Spaarpad, altijd open.
    Start,
    /// Het Winterpad van december in dit jaar.
    December(i32),
}

impl Pad {
    /// De sleutel in de database en op de lijn: `start`, `december-2026`.
    pub fn key(self) -> String {
        match self {
            Self::Start => "start".to_owned(),
            Self::December(jaar) => format!("december-{jaar}"),
        }
    }

    /// Het pad bij een [`key`](Self::key).
    pub fn from_key(key: &str) -> Option<Self> {
        if key == "start" {
            return Some(Self::Start);
        }
        let jaar: i32 = key.strip_prefix("december-")?.parse().ok()?;
        (1970..=9999)
            .contains(&jaar)
            .then_some(Self::December(jaar))
    }

    /// De naam boven het pad.
    pub fn naam(self) -> &'static str {
        match self {
            Self::Start => Tekst::Spaarpad.tekst(),
            Self::December(_) => Tekst::Winterpad.tekst(),
        }
    }

    /// Of dit een seizoenspad is.
    pub fn seizoen(self) -> bool {
        !matches!(self, Self::Start)
    }

    pub fn opdrachten(self) -> &'static [PadOpdracht] {
        match self {
            Self::Start => &START_OPDRACHTEN,
            Self::December(_) => &DECEMBER_OPDRACHTEN,
        }
    }

    pub fn beloningen(self) -> &'static [PadBeloning] {
        match self {
            Self::Start => &START_BELONINGEN,
            Self::December(_) => &DECEMBER_BELONINGEN,
        }
    }

    /// De opdracht van dit pad die `teller` telt, als die er is.
    pub fn opdracht(self, teller: Teller) -> Option<&'static PadOpdracht> {
        self.opdrachten().iter().find(|o| o.teller == teller)
    }

    /// Alle punten die op dit pad te halen zijn.
    pub fn max_punten(self) -> u32 {
        let per_opdracht: u32 = PUNTEN.iter().sum();
        per_opdracht * u32::try_from(self.opdrachten().len()).unwrap_or(0)
    }

    /// De punten bij deze tellerstanden.
    pub fn punten(self, tellers: &[TellerStand]) -> u32 {
        self.opdrachten()
            .iter()
            .map(|o| o.punten(aantal(tellers, o.teller)))
            .sum()
    }

    /// De dagen (sinds 1970-01-01, UTC) waarop het pad open is: van de
    /// eerste tot vóór de tweede. `None` voor het Spaarpad, dat altijd
    /// open is.
    pub fn dagen(self) -> Option<(i64, i64)> {
        match self {
            Self::Start => None,
            Self::December(jaar) => Some((dag(jaar, 12, 1), dag(jaar + 1, 1, 1))),
        }
    }

    /// Of het pad op `day` telt.
    pub fn open_op(self, day: i64) -> bool {
        self.dagen()
            .is_none_or(|(van, tot)| (van..tot).contains(&day))
    }

    /// De eerste opdracht waarvan niveau 1 nog niet gehaald is: de volgende
    /// stap van de rondleiding.
    pub fn volgende_stap(self, tellers: &[TellerStand]) -> Option<&'static PadOpdracht> {
        self.opdrachten()
            .iter()
            .find(|o| o.niveau(aantal(tellers, o.teller)) == 0)
    }
}

/// De paden die op `day` open zijn: altijd het Spaarpad, en het
/// seizoenspad als er een is.
pub fn open_paden(day: i64) -> Vec<Pad> {
    let (jaar, maand, _) = datum(day);
    let mut paden = vec![Pad::Start];
    if maand == 12 {
        paden.push(Pad::December(jaar));
    }
    paden
}

/// Hoe ver een speler op één teller van een pad is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TellerStand {
    pub teller: Teller,
    pub aantal: u32,
}

/// Het aantal van `teller` in `tellers`; 0 als het er niet in staat.
pub fn aantal(tellers: &[TellerStand], teller: Teller) -> u32 {
    tellers
        .iter()
        .find(|t| t.teller == teller)
        .map_or(0, |t| t.aantal)
}

/// Hoe ver een speler op een pad is; de punten en beloningen volgen
/// daaruit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadStand {
    /// De [`Pad::key`].
    pub pad: String,
    pub tellers: Vec<TellerStand>,
}

/// De datum (jaar, maand 1–12, dag 1–31) van `day`, dagen sinds
/// 1970-01-01. Naar het algoritme `civil_from_days` van Howard Hinnant.
pub fn datum(day: i64) -> (i32, u32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        i32::try_from(y).unwrap_or(1970),
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

/// De dag (sinds 1970-01-01) van een datum; het omgekeerde van [`datum`].
pub fn dag(jaar: i32, maand: u32, dag: u32) -> i64 {
    let y = i64::from(jaar) - i64::from(maand <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m = i64::from(maand);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + i64::from(dag) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Catalogue;

    #[test]
    fn datums_heen_en_terug() {
        assert_eq!(datum(0), (1970, 1, 1));
        assert_eq!(dag(1970, 1, 1), 0);
        // 9 december 2026.
        assert_eq!(dag(2026, 12, 9), 20_796);
        assert_eq!(datum(20_796), (2026, 12, 9));
        assert_eq!(datum(dag(2028, 2, 29)), (2028, 2, 29));
        for d in 19_000..22_000 {
            let (j, m, t) = datum(d);
            assert_eq!(dag(j, m, t), d);
        }
    }

    #[test]
    fn december_heeft_een_winterpad_en_de_rest_van_het_jaar_niet() {
        assert_eq!(
            open_paden(dag(2026, 12, 9)),
            vec![Pad::Start, Pad::December(2026)]
        );
        assert_eq!(open_paden(dag(2026, 11, 30)), vec![Pad::Start]);
        assert_eq!(open_paden(dag(2027, 1, 1)), vec![Pad::Start]);
        assert_eq!(
            open_paden(dag(2026, 12, 31)),
            vec![Pad::Start, Pad::December(2026)]
        );
        let winter = Pad::December(2026);
        assert!(winter.open_op(dag(2026, 12, 1)));
        assert!(!winter.open_op(dag(2027, 1, 1)));
        assert!(Pad::Start.open_op(0));
    }

    #[test]
    fn sleutels_heen_en_terug() {
        for pad in [Pad::Start, Pad::December(2026)] {
            assert_eq!(Pad::from_key(&pad.key()), Some(pad));
        }
        for fout in ["", "december-", "december-x", "juni-2026", "december-99999"] {
            assert_eq!(Pad::from_key(fout), None, "{fout}");
        }
        for teller in Teller::ALL {
            assert_eq!(Teller::from_key(teller.key()), Some(teller));
            assert!(!teller.tekst(1).is_empty());
            assert!(teller.tekst(5).contains('5'), "{}", teller.tekst(5));
        }
        // Elke dagopdracht telt ook op een pad.
        for kind in OpdrachtKind::ALL {
            assert_eq!(Teller::from(kind).key(), kind.key());
        }
    }

    #[test]
    fn paden_kloppen() {
        let catalogue = Catalogue::builtin();
        for pad in [Pad::Start, Pad::December(2026)] {
            let opdrachten = pad.opdrachten();
            for (i, o) in opdrachten.iter().enumerate() {
                assert!(o.niveaus.windows(2).all(|w| w[0] < w[1]), "{o:?}");
                assert!(o.niveaus[0] > 0);
                assert!(
                    !opdrachten[i + 1..].iter().any(|p| p.teller == o.teller),
                    "{:?} staat er twee keer op",
                    o.teller
                );
            }
            let beloningen = pad.beloningen();
            assert!(beloningen.windows(2).all(|w| w[0].punten < w[1].punten));
            assert_eq!(
                beloningen.last().map(|b| b.punten),
                Some(pad.max_punten()),
                "de laatste beloning ligt aan het eind"
            );
            for b in beloningen {
                if let Prijs::Spul(def) = b.prijs {
                    let def = catalogue.get(def).expect("spul bestaat");
                    // Seizoensspul is alleen op het seizoenspad te krijgen.
                    assert_eq!(def.pad_only, pad.seizoen() || def.key == "pleinbeker");
                }
            }
        }
    }

    #[test]
    fn punten_en_de_volgende_stap() {
        let pad = Pad::Start;
        let mut tellers = Vec::new();
        assert_eq!(pad.punten(&tellers), 0);
        assert_eq!(
            pad.volgende_stap(&tellers).map(|o| o.teller),
            Some(Teller::Praat)
        );
        tellers.push(TellerStand {
            teller: Teller::Praat,
            aantal: 12,
        });
        assert_eq!(pad.punten(&tellers), 30);
        assert_eq!(
            pad.volgende_stap(&tellers).map(|o| o.teller),
            Some(Teller::Zwaai)
        );
        let alles: Vec<TellerStand> = pad
            .opdrachten()
            .iter()
            .map(|o| TellerStand {
                teller: o.teller,
                aantal: o.max() + 5,
            })
            .collect();
        assert_eq!(pad.punten(&alles), pad.max_punten());
        assert_eq!(pad.volgende_stap(&alles), None);
    }
}
