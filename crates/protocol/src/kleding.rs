//! Kleding: wat je in de Markt onder Kleding koopt en daarna draagt, uit
//! `assets/data/kleding.ron` (ingebouwd, zoals de catalogus).
//!
//! Een gekocht stuk is eerst spul: een paspop met het stuk erop, in je
//! rugzak. Wie het aantrekt (dubbelklik op de paspop in een plek, of
//! **Aantrekken** in de rugzak) ruilt het spul in voor een plek in de
//! kledingkast van het account; de paspop is dan weg. Wat in de kledingkast
//! zit, kies je in Uiterlijk zo vaak je wilt. Zo blijft kleding vóór het
//! aantrekken te ruilen, en kan één aankoop maar één keer gedragen worden.
//!
//! Wat iemand aanheeft, staat in [`Gedragen`]: per [`Vak`] hoogstens één
//! [`Stuk`] (een nummer en een kleur).

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::catalogue::{ItemDef, MAX_COLOURS, split_colour};
use crate::markt::MAX_KNOPEN;

/// Het kledingbestand, ingebouwd.
pub const KLEDING_RON: &str = include_str!("../../../assets/data/kleding.ron");

/// Waar de sleutel van het spul van een kledingstuk mee begint.
pub const PREFIX: &str = "kleding/";

/// Hoogstens zoveel stukken op een pagina van de Markt.
pub const PER_PAGINA: usize = 8;

/// Waar een stuk zit; per vak draag je er hoogstens één.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vak {
    Hoofd,
    Extra,
    Boven,
    Jas,
    Onder,
    Schoenen,
}

impl Vak {
    pub const ALL: [Self; 6] = [
        Self::Hoofd,
        Self::Extra,
        Self::Boven,
        Self::Jas,
        Self::Onder,
        Self::Schoenen,
    ];
}

/// Hoe een stuk eruitziet. De client tekent elk model; het bepaalt ook in
/// welk [`Vak`] het zit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum Model {
    Strohoed,
    HogeHoed,
    Feesthoedje,
    Haarband,
    Koksmuts,
    Bloemenkrans,
    Bril,
    Zonnebril,
    Sjaal,
    Strik,
    Ketting,
    Rugtas,
    Tshirt,
    Streepshirt,
    Sterrenshirt,
    Trui,
    Hoodie,
    Hemd,
    Jasje,
    Colbert,
    Regenjas,
    Bodywarmer,
    Spijkerbroek,
    KorteBroek,
    Joggingbroek,
    Tuinbroek,
    Rokje,
    Plooirok,
    Zomerjurk,
    Feestjurk,
    Gympen,
    Laarzen,
    Sandalen,
    Sloffen,
}

impl Model {
    pub fn vak(self) -> Vak {
        use Model::*;
        match self {
            Strohoed | HogeHoed | Feesthoedje | Haarband | Koksmuts | Bloemenkrans => Vak::Hoofd,
            Bril | Zonnebril | Sjaal | Strik | Ketting | Rugtas => Vak::Extra,
            Tshirt | Streepshirt | Sterrenshirt | Trui | Hoodie | Hemd => Vak::Boven,
            Jasje | Colbert | Regenjas | Bodywarmer => Vak::Jas,
            Spijkerbroek | KorteBroek | Joggingbroek | Tuinbroek | Rokje | Plooirok | Zomerjurk
            | Feestjurk => Vak::Onder,
            Gympen | Laarzen | Sandalen | Sloffen => Vak::Schoenen,
        }
    }

    /// Een jurk zit ook over het bovenlijf: wie hem draagt, heeft geen
    /// shirt eronder te zien.
    pub fn is_jurk(self) -> bool {
        matches!(self, Model::Zomerjurk | Model::Feestjurk)
    }
}

/// Eén kledingstuk zoals het te koop is.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Kledingstuk {
    /// Vast nummer, ook in de database.
    pub id: u16,
    /// Naam van het spul: `kleding/<key>`.
    pub key: String,
    /// Naam voor spelers.
    pub name: String,
    pub model: Model,
    /// De eigen kleur.
    pub kleur: (u8, u8, u8),
    /// In Knopen; 0 is een gratis basisstuk dat iedereen heeft.
    pub price: u32,
    /// In hoeveel andere kleuren het er is, zoals bij spul.
    #[serde(default)]
    pub colours: u8,
}

impl Kledingstuk {
    /// De sleutel van het spul: `kleding/pet`.
    pub fn def_key(&self) -> String {
        format!("{PREFIX}{}", self.key)
    }

    pub fn vak(&self) -> Vak {
        self.model.vak()
    }

    /// Een basisstuk dat iedereen heeft, in elke kleur.
    pub fn is_gratis(&self) -> bool {
        self.price == 0
    }
}

/// Een pagina van Kleding in de Markt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct KledingPagina {
    pub name: String,
    pub stukken: Vec<Kledingstuk>,
}

/// Een stuk in een kleur: wat je hebt en wat je draagt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stuk {
    pub id: u16,
    /// 0 is de eigen kleur van het stuk, 1 tot 4 de andere.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kleur: u8,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Wat iemand aanheeft: per vak hoogstens één stuk. Leeg voor wie niets
/// uit de Markt draagt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Gedragen {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hoofd: Option<Stuk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Stuk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boven: Option<Stuk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jas: Option<Stuk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onder: Option<Stuk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schoenen: Option<Stuk>,
}

impl Gedragen {
    pub fn is_leeg(&self) -> bool {
        *self == Self::default()
    }

    pub fn get(&self, vak: Vak) -> Option<Stuk> {
        match vak {
            Vak::Hoofd => self.hoofd,
            Vak::Extra => self.extra,
            Vak::Boven => self.boven,
            Vak::Jas => self.jas,
            Vak::Onder => self.onder,
            Vak::Schoenen => self.schoenen,
        }
    }

    pub fn set(&mut self, vak: Vak, stuk: Option<Stuk>) {
        let plek = match vak {
            Vak::Hoofd => &mut self.hoofd,
            Vak::Extra => &mut self.extra,
            Vak::Boven => &mut self.boven,
            Vak::Jas => &mut self.jas,
            Vak::Onder => &mut self.onder,
            Vak::Schoenen => &mut self.schoenen,
        };
        *plek = stuk;
    }

    /// Elk gedragen stuk.
    pub fn stukken(&self) -> impl Iterator<Item = Stuk> + '_ {
        Vak::ALL.into_iter().filter_map(|vak| self.get(vak))
    }

    /// Of elk stuk bestaat, in die kleur, en in het goede vak zit.
    pub fn is_valid(&self) -> bool {
        let lijst = kleding();
        Vak::ALL.into_iter().all(|vak| {
            self.get(vak).is_none_or(|stuk| {
                lijst
                    .get(stuk.id)
                    .is_some_and(|k| k.vak() == vak && stuk.kleur <= k.colours)
            })
        })
    }

    /// Alleen de gratis stukken en die waarvoor `heeft` ja zegt; de rest
    /// gaat uit.
    pub fn alleen(&self, heeft: impl Fn(Stuk) -> bool) -> Self {
        let lijst = kleding();
        let mag = |s: Stuk| lijst.get(s.id).is_some_and(|k| k.is_gratis()) || heeft(s);
        let mut uit = *self;
        for vak in Vak::ALL {
            if self.get(vak).is_some_and(|s| !mag(s)) {
                uit.set(vak, None);
            }
        }
        uit
    }
}

/// Alle kleding, per pagina.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kleding {
    paginas: Vec<KledingPagina>,
}

impl Kleding {
    /// Leest kleding in de vorm van `kleding.ron`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let paginas: Vec<KledingPagina> = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut ids = Vec::new();
        let mut keys = Vec::new();
        for pagina in &paginas {
            if pagina.stukken.is_empty() || pagina.stukken.len() > PER_PAGINA {
                return Err(format!("page {} has an odd length", pagina.name));
            }
            for stuk in &pagina.stukken {
                if stuk.id == 0 || ids.contains(&stuk.id) {
                    return Err(format!("{} has an odd or duplicate id", stuk.key));
                }
                if stuk.key.is_empty()
                    || keys.contains(&stuk.key.as_str())
                    || !stuk
                        .key
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                {
                    return Err(format!("{} has an odd or duplicate key", stuk.key));
                }
                if stuk.price > MAX_KNOPEN {
                    return Err(format!("{} has an odd price", stuk.key));
                }
                if stuk.colours > MAX_COLOURS {
                    return Err(format!("{} has too many colours", stuk.key));
                }
                ids.push(stuk.id);
                keys.push(stuk.key.as_str());
            }
        }
        Ok(Self { paginas })
    }

    /// De ingebouwde kleding.
    pub fn builtin() -> Self {
        match Self::parse(KLEDING_RON) {
            Ok(kleding) => kleding,
            // Een test controleert het bestand; dit gebeurt nooit in een
            // build die die test haalde.
            Err(err) => panic!("assets/data/kleding.ron klopt niet: {err}"),
        }
    }

    pub fn paginas(&self) -> &[KledingPagina] {
        &self.paginas
    }

    /// Elk stuk, in de volgorde van de Markt.
    pub fn iter(&self) -> impl Iterator<Item = &Kledingstuk> + '_ {
        self.paginas.iter().flat_map(|p| &p.stukken)
    }

    /// Stuk nummer `id`.
    pub fn get(&self, id: u16) -> Option<&Kledingstuk> {
        self.iter().find(|k| k.id == id)
    }

    /// Het stuk dat spul `def` is, zoals `kleding/pet#2`: welk en in welke
    /// kleur. `None` voor ander spul.
    pub fn van_spul(&self, def: &str) -> Option<(&Kledingstuk, Stuk)> {
        let (base, kleur) = split_colour(def);
        let key = base.strip_prefix(PREFIX)?;
        let stuk = self.iter().find(|k| k.key == key && !k.is_gratis())?;
        (kleur <= stuk.colours).then_some((stuk, Stuk { id: stuk.id, kleur }))
    }

    /// De stukken die iedereen heeft, in elke kleur.
    pub fn gratis(&self) -> impl Iterator<Item = Stuk> + '_ {
        self.iter()
            .filter(|k| k.is_gratis())
            .flat_map(|k| (0..=k.colours).map(|kleur| Stuk { id: k.id, kleur }))
    }

    /// Het spul van elk stuk dat te koop is, voor de catalogus: een paspop
    /// van één tegel.
    pub fn spul(&self) -> Vec<ItemDef> {
        self.iter()
            .filter(|k| !k.is_gratis())
            .map(|k| ItemDef {
                key: k.def_key(),
                name: k.name.clone(),
                width: 1,
                length: 1,
                height: 6,
                sittable: false,
                walkable: false,
                stackable: false,
                interaction: crate::catalogue::Interaction::Aantrekken,
                wall: false,
                colours: k.colours,
                pool_only: false,
                pad_only: false,
                one_way: false,
            })
            .collect()
    }
}

/// De ingebouwde kleding, één keer gelezen.
pub fn kleding() -> &'static Kleding {
    static KLEDING: OnceLock<Kleding> = OnceLock::new();
    KLEDING.get_or_init(Kleding::builtin)
}

/// Of spul `def` een kledingstuk is.
pub fn is_kleding(def: &str) -> bool {
    def.starts_with(PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_ingebouwde_kleding_klopt() {
        let kleding = Kleding::parse(KLEDING_RON).expect("kleding.ron klopt");
        assert!(kleding.iter().count() >= 30);
        for vak in Vak::ALL {
            assert!(
                kleding.iter().any(|k| k.vak() == vak),
                "er is kleding voor {vak:?}"
            );
        }
        assert!(
            kleding.iter().all(|k| k.name.is_ascii()),
            "het lettertype heeft geen accenten"
        );
        for vak in [Vak::Boven, Vak::Onder, Vak::Schoenen] {
            assert!(
                kleding.iter().any(|k| k.vak() == vak && k.is_gratis()),
                "iedereen kan iets kiezen voor {vak:?}"
            );
        }
        assert!(kleding.spul().iter().all(|d| d.is_kleding()));
        assert!(
            kleding
                .paginas()
                .iter()
                .all(|p| p.stukken.iter().any(|k| !k.is_gratis()))
        );
    }

    #[test]
    fn rare_kleding_wordt_geweigerd() {
        let dubbel = r#"[(name: "A", stukken: [
            (id: 1, key: "a", name: "A", model: Bril, kleur: (1, 2, 3), price: 5),
            (id: 1, key: "b", name: "B", model: Bril, kleur: (1, 2, 3), price: 5)])]"#;
        assert!(Kleding::parse(dubbel).is_err());
        let kleuren = r#"[(name: "A", stukken: [
            (id: 1, key: "a", name: "A", model: Bril, kleur: (1, 2, 3), price: 5, colours: 9)])]"#;
        assert!(Kleding::parse(kleuren).is_err());
        let kleurloos = r#"[(name: "A", stukken: [
            (id: 1, key: "a", name: "A", model: Bril, price: 5)])]"#;
        assert!(Kleding::parse(kleurloos).is_err());
        let hekje = r#"[(name: "A", stukken: [
            (id: 1, key: "a#1", name: "A", model: Bril, kleur: (1, 2, 3), price: 5)])]"#;
        assert!(Kleding::parse(hekje).is_err());
    }

    #[test]
    fn spul_wordt_een_stuk_in_een_kleur() {
        let kleding = kleding();
        let bril = kleding
            .iter()
            .find(|k| k.model == Model::Bril)
            .expect("bril");
        let (stuk, gekozen) = kleding
            .van_spul(&format!("{}#2", bril.def_key()))
            .expect("een bril in kleur 2");
        assert_eq!((stuk.id, gekozen.kleur), (bril.id, 2));
        assert!(kleding.van_spul("stoel").is_none());
        assert!(kleding.van_spul("kleding/bestaat-niet").is_none());
        let ketting = kleding.iter().find(|k| k.colours == 0).expect("een kleur");
        assert!(
            kleding
                .van_spul(&format!("{}#1", ketting.def_key()))
                .is_none()
        );
    }

    #[test]
    fn alleen_wat_bestaat_en_past_mag_aan() {
        let kleding = kleding();
        let hoed = kleding
            .iter()
            .find(|k| k.vak() == Vak::Hoofd)
            .expect("hoed");
        let mut aan = Gedragen::default();
        assert!(aan.is_valid() && aan.is_leeg());
        aan.set(
            Vak::Hoofd,
            Some(Stuk {
                id: hoed.id,
                kleur: 0,
            }),
        );
        assert!(aan.is_valid());
        let mut verkeerd = Gedragen::default();
        verkeerd.set(
            Vak::Schoenen,
            Some(Stuk {
                id: hoed.id,
                kleur: 0,
            }),
        );
        assert!(!verkeerd.is_valid(), "een hoed is geen schoen");
        let mut te_bont = Gedragen::default();
        te_bont.set(
            Vak::Hoofd,
            Some(Stuk {
                id: hoed.id,
                kleur: 9,
            }),
        );
        assert!(!te_bont.is_valid());
        let mut onbekend = Gedragen::default();
        onbekend.set(Vak::Hoofd, Some(Stuk { id: 9999, kleur: 0 }));
        assert!(!onbekend.is_valid());
        assert!(aan.alleen(|_| false).is_leeg());
        assert_eq!(aan.alleen(|_| true), aan);
        let shirt = kleding.gratis().next().expect("een gratis stuk");
        let mut gratis = Gedragen::default();
        gratis.set(kleding.get(shirt.id).expect("stuk").vak(), Some(shirt));
        assert_eq!(gratis.alleen(|_| false), gratis, "gratis mag altijd");
        assert!(
            kleding.van_spul(&format!("{PREFIX}t-shirt")).is_none(),
            "gratis is geen spul"
        );
        assert_eq!(aan.stukken().count(), 1);
    }

    #[test]
    fn gedragen_kleding_is_kort_in_json() {
        let mut aan = Gedragen::default();
        assert_eq!(serde_json::to_string(&aan).expect("json"), "{}");
        aan.set(Vak::Jas, Some(Stuk { id: 80, kleur: 0 }));
        assert_eq!(
            serde_json::to_string(&aan).expect("json"),
            r#"{"jas":{"id":80}}"#
        );
        let terug: Gedragen = serde_json::from_str(r#"{"jas":{"id":80}}"#).expect("terug");
        assert_eq!(terug, aan);
    }
}
