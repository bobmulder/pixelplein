//! Behang, vloerpatronen en uitzichten (FEATURES 3.8): naast een kleur
//! kiest de eigenaar van een plek een patroon voor de muur en de vloer en
//! wat je door de ramen ziet. Patronen koop je één keer op de Markt; daarna
//! zijn ze van je account en kies je ze in Plek aanpassen voor al je
//! plekken. Nummer 0 van elke soort is gratis: de effen muur, de vloer met
//! ruitjes zoals altijd en een blauwe lucht achter het raam.
//!
//! In een plek staat een patroon als nummer (zoals de kleuren); in de
//! database en in berichten over kopen als sleutel, zoals `behang:strepen`.
//! Nieuwe patronen komen daarom altijd achteraan in hun soort.

use pixelplein_tekst::Tekst;

/// Wat een patroon bekleedt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Soort {
    /// De muren.
    Behang,
    /// De vloer.
    Vloer,
    /// Wat je door elk raam in de plek ziet.
    Uitzicht,
}

impl Soort {
    pub const ALL: [Soort; 3] = [Soort::Behang, Soort::Vloer, Soort::Uitzicht];

    /// Hoeveel patronen van deze soort er zijn, de gratis eerste erbij.
    pub fn aantal(self) -> u8 {
        match self {
            Soort::Behang => BEHANGEN,
            Soort::Vloer => VLOEREN,
            Soort::Uitzicht => UITZICHTEN,
        }
    }

    fn voorvoegsel(self) -> &'static str {
        match self {
            Soort::Behang => "behang",
            Soort::Vloer => "vloer",
            Soort::Uitzicht => "uitzicht",
        }
    }
}

/// Eén patroon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patroon {
    pub soort: Soort,
    /// Het nummer in een plek; 0 is gratis.
    pub nr: u8,
    /// Vaste naam na de soort, zoals `strepen`.
    pub naam_key: &'static str,
    pub naam: Tekst,
    /// In Knopen; 0 voor de gratis patronen.
    pub prijs: u32,
}

impl Patroon {
    /// De sleutel in de database en in berichten: `behang:strepen`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.soort.voorvoegsel(), self.naam_key)
    }

    pub fn gratis(&self) -> bool {
        self.prijs == 0
    }
}

/// Wat een behang kost.
pub const PRIJS_BEHANG: u32 = 45;
/// Wat een vloerpatroon kost.
pub const PRIJS_VLOER: u32 = 45;
/// Wat een uitzicht kost.
pub const PRIJS_UITZICHT: u32 = 35;

const fn p(soort: Soort, nr: u8, naam_key: &'static str, naam: Tekst) -> Patroon {
    let prijs = if nr == 0 {
        0
    } else {
        match soort {
            Soort::Behang => PRIJS_BEHANG,
            Soort::Vloer => PRIJS_VLOER,
            Soort::Uitzicht => PRIJS_UITZICHT,
        }
    };
    Patroon {
        soort,
        nr,
        naam_key,
        naam,
        prijs,
    }
}

/// Alle behangen, op nummer.
pub const BEHANG: [Patroon; 8] = [
    p(Soort::Behang, 0, "effen", Tekst::PatroonEffen),
    p(Soort::Behang, 1, "strepen", Tekst::PatroonStrepen),
    p(Soort::Behang, 2, "bakstenen", Tekst::PatroonBakstenen),
    p(Soort::Behang, 3, "planken", Tekst::PatroonPlanken),
    p(Soort::Behang, 4, "tegels", Tekst::PatroonTegels),
    p(Soort::Behang, 5, "stippen", Tekst::PatroonStippen),
    p(Soort::Behang, 6, "ruiten", Tekst::PatroonRuiten),
    p(Soort::Behang, 7, "lambrisering", Tekst::PatroonLambrisering),
];

/// Alle vloerpatronen, op nummer.
pub const VLOER: [Patroon; 7] = [
    p(Soort::Vloer, 0, "ruitjes", Tekst::PatroonRuitjes),
    p(Soort::Vloer, 1, "planken", Tekst::PatroonPlanken),
    p(Soort::Vloer, 2, "tegels", Tekst::PatroonTegels),
    p(Soort::Vloer, 3, "schaakbord", Tekst::PatroonSchaakbord),
    p(Soort::Vloer, 4, "mozaiek", Tekst::PatroonMozaiek),
    p(Soort::Vloer, 5, "terrazzo", Tekst::PatroonTerrazzo),
    p(Soort::Vloer, 6, "parket", Tekst::PatroonParket),
];

/// Alle uitzichten, op nummer.
pub const UITZICHT: [Patroon; 7] = [
    p(Soort::Uitzicht, 0, "lucht", Tekst::UitzichtLucht),
    p(Soort::Uitzicht, 1, "stad", Tekst::UitzichtStad),
    p(Soort::Uitzicht, 2, "zee", Tekst::Zee),
    p(Soort::Uitzicht, 3, "bos", Tekst::UitzichtBos),
    p(Soort::Uitzicht, 4, "sterren", Tekst::UitzichtSterren),
    p(Soort::Uitzicht, 5, "bergen", Tekst::UitzichtBergen),
    p(
        Soort::Uitzicht,
        6,
        "zonsondergang",
        Tekst::UitzichtZonsondergang,
    ),
];

/// Aantal behangen, het gratis effen erbij.
pub const BEHANGEN: u8 = BEHANG.len() as u8;
/// Aantal vloerpatronen, de gratis ruitjes erbij.
pub const VLOEREN: u8 = VLOER.len() as u8;
/// Aantal uitzichten, de gratis lucht erbij.
pub const UITZICHTEN: u8 = UITZICHT.len() as u8;

/// Alle patronen van `soort`, op nummer.
pub fn van(soort: Soort) -> &'static [Patroon] {
    match soort {
        Soort::Behang => &BEHANG,
        Soort::Vloer => &VLOER,
        Soort::Uitzicht => &UITZICHT,
    }
}

/// Patroon `nr` van `soort`.
pub fn patroon(soort: Soort, nr: u8) -> Option<&'static Patroon> {
    van(soort).get(usize::from(nr))
}

/// Het patroon met sleutel `key`, zoals `behang:strepen`.
pub fn met_key(key: &str) -> Option<&'static Patroon> {
    let (voor, naam) = key.split_once(':')?;
    let soort = Soort::ALL.into_iter().find(|s| s.voorvoegsel() == voor)?;
    van(soort).iter().find(|p| p.naam_key == naam)
}

/// Alles wat te koop is, per soort op nummer.
pub fn te_koop() -> impl Iterator<Item = &'static Patroon> {
    Soort::ALL.into_iter().flat_map(van).filter(|p| !p.gratis())
}

/// Of een speler met de patronen `eigen` (sleutels) patroon `nr` van
/// `soort` mag kiezen: gratis, of gekocht.
pub fn mag_kiezen(soort: Soort, nr: u8, eigen: &[String]) -> bool {
    match patroon(soort, nr) {
        Some(p) => p.gratis() || eigen.iter().any(|k| *k == p.key()),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nummers_kloppen_en_alleen_de_eerste_is_gratis() {
        for soort in Soort::ALL {
            let lijst = van(soort);
            assert_eq!(lijst.len(), usize::from(soort.aantal()));
            for (i, p) in lijst.iter().enumerate() {
                assert_eq!(usize::from(p.nr), i, "{}", p.key());
                assert_eq!(p.soort, soort);
                assert_eq!(p.gratis(), i == 0, "{}", p.key());
                assert!(p.naam_key.is_ascii() && !p.naam_key.contains(':'));
            }
        }
    }

    #[test]
    fn sleutels_zijn_uniek_en_terug_te_vinden() {
        let mut gezien = Vec::new();
        for soort in Soort::ALL {
            for p in van(soort) {
                let key = p.key();
                assert_eq!(met_key(&key), Some(p));
                assert!(!gezien.contains(&key), "{key} dubbel");
                gezien.push(key);
            }
        }
        assert_eq!(met_key("behang:strepen").map(|p| p.nr), Some(1));
        assert_eq!(met_key("vloer:strepen"), None);
        assert_eq!(met_key("strepen"), None);
        assert_eq!(te_koop().count(), gezien.len() - 3);
    }

    #[test]
    fn kiezen_mag_gratis_of_gekocht() {
        let eigen = vec!["vloer:planken".to_owned()];
        assert!(mag_kiezen(Soort::Behang, 0, &[]));
        assert!(!mag_kiezen(Soort::Behang, 1, &eigen));
        assert!(mag_kiezen(Soort::Vloer, 1, &eigen));
        assert!(!mag_kiezen(Soort::Vloer, VLOEREN, &eigen));
    }
}
