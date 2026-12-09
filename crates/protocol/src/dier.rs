//! Huisdieren: een hond of kat die je op de Markt van Dieren koopt, met
//! een eigen kleur en naam. Eén dier gaat met je mee: het loopt achter je
//! aan, door elke plek waar je komt. Iedereen kan het aaien; alleen jij
//! voert het en geeft het commando's, met een knop op het kaartje van het
//! dier of in de chat ("Bello, zit").
//!
//! - Een dier krijgt honger en wordt moe, maar gaat nooit dood. Met honger
//!   of zonder energie luistert het niet; voeren en wachten helpen.
//! - Elk commando dat het uitvoert, is ervaring. Met meer ervaring stijgt
//!   het niveau, en luistert het beter naar moeilijkere commando's.
//! - Ruilen kan niet: een dier blijft bij wie het kocht.

use serde::{Deserialize, Serialize};

use crate::types::Direction;
use crate::{AvatarId, RoomId, TilePos, UserId};

/// Zoveel dieren heeft één account hoogstens.
pub const MAX_DIEREN: usize = 10;
/// Zoveel dieren wonen hoogstens in één plek.
pub const MAX_DIEREN_IN_PLEK: usize = 5;
/// Langste naam van een dier, in tekens.
pub const MAX_DIER_NAAM: usize = 16;
/// Zoveel kleuren heeft elke soort; [`DierLook::kleur`] ligt eronder.
pub const DIER_KLEUREN: u8 = 10;
/// Het hoogste niveau.
pub const MAX_NIVEAU: u8 = 10;
/// Ervaring die nodig is voor elk niveau: niveau 1 vanaf 0, niveau 2 vanaf
/// 5, enzovoort.
pub const NIVEAUS: [u32; MAX_NIVEAU as usize] = [0, 5, 15, 30, 50, 80, 120, 170, 230, 300];
/// Onder zoveel energie of verzadiging luistert een dier niet meer.
pub const TE_WEINIG: u8 = 10;
/// Boven zoveel verzadiging heeft een dier geen honger: voeren hoeft niet.
pub const GEEN_HONGER: u8 = 80;

/// Wat voor dier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Soort {
    Hond,
    Kat,
    Konijn,
    /// Een paard: groot genoeg om op te rijden (flag `paarden`).
    Paard,
}

impl Soort {
    pub const ALL: [Self; 4] = [Self::Hond, Self::Kat, Self::Konijn, Self::Paard];

    /// Wat een dier van deze soort kost, in Knopen.
    pub fn prijs(self) -> u32 {
        match self {
            Self::Hond | Self::Kat => 100,
            Self::Konijn => 60,
            Self::Paard => 250,
        }
    }

    /// Hoeveel rassen deze soort heeft; [`DierLook::ras`] ligt eronder.
    /// Hond: straathond, tekkel, herder, poedel, mopshond. Kat: huiskat,
    /// langhaar, siamees, lynx. Konijn: staoor, hangoor. Paard: rijpaard,
    /// pony, trekpaard.
    pub fn rassen(self) -> u8 {
        match self {
            Self::Hond => 5,
            Self::Kat => 4,
            Self::Konijn => 2,
            Self::Paard => 3,
        }
    }

    /// Of je erop kunt rijden.
    pub fn rijdbaar(self) -> bool {
        self == Self::Paard
    }
}

/// Eten voor je dieren, te koop in het venster Dieren. Een dier voeren
/// kost een portie uit je voerbak (als de flag `dierenvoer` aan staat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Voer {
    /// Gewoon eten: daarna is het dier helemaal vol.
    #[default]
    Brokjes,
    /// Een lekkernij: een beetje eten, en het dier leert er wat van
    /// (ervaring). Mag ook als het dier geen honger heeft.
    Lekkernij,
}

impl Voer {
    pub const ALL: [Self; 2] = [Self::Brokjes, Self::Lekkernij];

    /// Wat [`VOER_PER_KEER`] porties kosten, in Knopen.
    pub fn prijs(self) -> u32 {
        match self {
            Self::Brokjes => 15,
            Self::Lekkernij => 25,
        }
    }

    /// Hoeveel procent buik een portie vult.
    pub fn vult(self) -> u8 {
        match self {
            Self::Brokjes => 100,
            Self::Lekkernij => 25,
        }
    }

    /// Hoeveel ervaring een portie geeft.
    pub fn ervaring(self) -> u32 {
        match self {
            Self::Brokjes => 0,
            Self::Lekkernij => 3,
        }
    }
}

/// Zoveel porties koop je in één keer.
pub const VOER_PER_KEER: u16 = 5;
/// Zoveel porties van één soort passen hoogstens in je voerbak.
pub const MAX_VOER: u16 = 99;
/// Zoveel porties brokjes krijg je bij elk dier dat je koopt.
pub const START_VOER: u16 = 3;

/// Wat er in je voerbak zit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Voerbak {
    pub brokjes: u16,
    pub lekkernij: u16,
}

impl Voerbak {
    /// Hoeveel porties `voer` er zijn.
    pub fn van(&self, voer: Voer) -> u16 {
        match voer {
            Voer::Brokjes => self.brokjes,
            Voer::Lekkernij => self.lekkernij,
        }
    }

    pub fn zet(&mut self, voer: Voer, aantal: u16) {
        match voer {
            Voer::Brokjes => self.brokjes = aantal,
            Voer::Lekkernij => self.lekkernij = aantal,
        }
    }
}

/// Hoe een dier eruitziet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DierLook {
    pub soort: Soort,
    /// De vacht, onder [`DIER_KLEUREN`].
    pub kleur: u8,
    /// Het ras, onder [`Soort::rassen`]; 0 is het gewone ras.
    #[serde(default, skip_serializing_if = "is_nul")]
    pub ras: u8,
}

fn is_nul(n: &u8) -> bool {
    *n == 0
}

impl DierLook {
    pub fn is_valid(&self) -> bool {
        self.kleur < DIER_KLEUREN && self.ras < self.soort.rassen()
    }
}

/// Wat een dier laat zien. Zitten, liggen en slapen duren tot het weer
/// loopt; de rest is zo voorbij.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DierActie {
    Zit,
    Lig,
    Slaap,
    Spring,
    Draai,
    /// Geaaid: een hartje.
    Blij,
    /// Gevoerd: het eet uit een bakje.
    Eet,
    /// Het wil niet: een vraagteken.
    Nee,
}

impl DierActie {
    /// Duurt tot het dier weer loopt.
    pub fn is_lasting(self) -> bool {
        matches!(self, Self::Zit | Self::Lig | Self::Slaap)
    }
}

/// Een commando van de baas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Commando {
    /// Kom hier en loop weer mee.
    Kom,
    /// Blijf staan waar je bent (en ga zitten).
    Blijf,
    Zit,
    Lig,
    Slaap,
    Spring,
    Draai,
}

impl Commando {
    /// Alle commando's, in de volgorde van de knoppen.
    pub const ALL: [Self; 7] = [
        Self::Kom,
        Self::Blijf,
        Self::Zit,
        Self::Lig,
        Self::Slaap,
        Self::Spring,
        Self::Draai,
    ];

    /// Vanaf dit niveau luistert een dier er bijna altijd naar; eerder
    /// soms.
    pub fn niveau(self) -> u8 {
        match self {
            Self::Kom | Self::Blijf | Self::Zit | Self::Slaap => 1,
            Self::Lig => 2,
            Self::Spring => 3,
            Self::Draai => 5,
        }
    }

    /// Wat het dier laat zien als het luistert; `Kom` loopt alleen.
    pub fn actie(self) -> Option<DierActie> {
        match self {
            Self::Kom => None,
            Self::Blijf | Self::Zit => Some(DierActie::Zit),
            Self::Lig => Some(DierActie::Lig),
            Self::Slaap => Some(DierActie::Slaap),
            Self::Spring => Some(DierActie::Spring),
            Self::Draai => Some(DierActie::Draai),
        }
    }

    /// Hoeveel energie het kost.
    pub fn energie(self) -> u8 {
        match self {
            Self::Kom | Self::Blijf | Self::Slaap => 0,
            Self::Zit | Self::Lig => 2,
            Self::Spring | Self::Draai => 5,
        }
    }

    /// Het woord in de chat, en wat ook mag.
    pub fn woorden(self) -> &'static [&'static str] {
        match self {
            Self::Kom => &["kom", "hier", "volg"],
            Self::Blijf => &["blijf", "wacht", "stop"],
            Self::Zit => &["zit"],
            Self::Lig => &["lig", "af"],
            Self::Slaap => &["slaap", "slapen", "mand"],
            Self::Spring => &["spring", "hup"],
            Self::Draai => &["draai", "rondje"],
        }
    }

    /// Het commando in een chatregel aan dier `naam`: "Bello zit", "bello,
    /// spring!" of "Bello: kom hier". `None` als de regel niet met de naam
    /// begint of er geen commando op volgt.
    pub fn uit_chat(naam: &str, text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let naam = naam.trim().to_lowercase();
        if naam.is_empty() {
            return None;
        }
        let rest = text.strip_prefix(&naam)?;
        // De naam moet heel zijn: "Bellotje zit" is niet voor Bello.
        if rest.chars().next().is_some_and(char::is_alphanumeric) {
            return None;
        }
        let woord: String = rest
            .trim_start_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .collect();
        Self::ALL
            .into_iter()
            .find(|c| c.woorden().contains(&woord.as_str()))
    }
}

/// Het niveau bij `ervaring`, van 1 tot [`MAX_NIVEAU`].
pub fn niveau(ervaring: u32) -> u8 {
    let behaald = NIVEAUS.iter().filter(|&&nodig| ervaring >= nodig).count();
    u8::try_from(behaald).unwrap_or(MAX_NIVEAU).max(1)
}

/// De ervaring die nodig is voor het niveau na `niveau`, als dat er is.
pub fn volgend_niveau(niveau: u8) -> Option<u32> {
    NIVEAUS.get(usize::from(niveau)).copied()
}

/// Een dier zoals de baas het ziet, in de lijst van eigen dieren.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Huisdier {
    pub id: u64,
    pub naam: String,
    pub look: DierLook,
    pub ervaring: u32,
    /// Verzadigd, van 0 (honger) tot 100 (vol).
    pub vol: u8,
    /// Van 0 (moe) tot 100 (fit).
    pub energie: u8,
    /// Gaat met de baas mee.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mee: bool,
    /// De plek waar het woont, als het in een plek van de baas woont.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plek: Option<RoomId>,
    /// De naam van die plek.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plek_naam: Option<String>,
}

impl Huisdier {
    pub fn niveau(&self) -> u8 {
        niveau(self.ervaring)
    }
}

/// Een dier in een plek, zoals iedereen daar het ziet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DierState {
    pub id: u64,
    /// Van wie het is.
    pub baas: UserId,
    pub baas_naam: String,
    pub naam: String,
    pub look: DierLook,
    pub niveau: u8,
    pub pos: TilePos,
    /// Hoogte in halve stappen.
    pub z: i16,
    pub dir: Direction,
    /// Zitten, liggen of slapen, als het dat doet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<DierActie>,
    /// Wie erop rijdt (de baas, op een paard).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rijder: Option<AvatarId>,
}

/// Eén stap van een dier in een tik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DierStap {
    pub id: u64,
    pub pos: TilePos,
    pub z: i16,
    pub dir: Direction,
}

/// `naam` als naam voor een dier: spaties eraf, alleen letters, cijfers,
/// spaties, `-` en `'`, en 1 tot [`MAX_DIER_NAAM`] tekens. `None` als dat
/// niet lukt.
pub fn clean_naam(naam: &str) -> Option<String> {
    let naam = naam.split_whitespace().collect::<Vec<_>>().join(" ");
    let mag = naam
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '\'');
    let lengte = naam.chars().count();
    (mag && (1..=MAX_DIER_NAAM).contains(&lengte) && naam.chars().any(char::is_alphabetic))
        .then_some(naam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commando_uit_de_chat() {
        assert_eq!(
            Commando::uit_chat("Bello", "Bello zit"),
            Some(Commando::Zit)
        );
        assert_eq!(
            Commando::uit_chat("Bello", "bello, spring!"),
            Some(Commando::Spring)
        );
        assert_eq!(
            Commando::uit_chat("Bello", "  BELLO: kom hier"),
            Some(Commando::Kom)
        );
        assert_eq!(
            Commando::uit_chat("Mr Snuf", "mr snuf lig"),
            Some(Commando::Lig)
        );
        assert_eq!(Commando::uit_chat("Bello", "Bellotje zit"), None);
        assert_eq!(Commando::uit_chat("Bello", "zit Bello"), None);
        assert_eq!(Commando::uit_chat("Bello", "Bello is lief"), None);
        assert_eq!(Commando::uit_chat("Bello", "Bello"), None);
        assert_eq!(Commando::uit_chat("", "zit"), None);
    }

    #[test]
    fn niveaus_lopen_op() {
        assert_eq!(niveau(0), 1);
        assert_eq!(niveau(4), 1);
        assert_eq!(niveau(5), 2);
        assert_eq!(niveau(299), 9);
        assert_eq!(niveau(300), MAX_NIVEAU);
        assert_eq!(niveau(u32::MAX), MAX_NIVEAU);
        assert_eq!(volgend_niveau(1), Some(5));
        assert_eq!(volgend_niveau(MAX_NIVEAU), None);
        for c in Commando::ALL {
            assert!((1..=MAX_NIVEAU).contains(&c.niveau()));
        }
    }

    #[test]
    fn een_naam_is_kort_en_netjes() {
        assert_eq!(clean_naam("  Bello  "), Some("Bello".into()));
        assert_eq!(clean_naam("Mr  Snuf"), Some("Mr Snuf".into()));
        assert_eq!(clean_naam("Kees-Jan"), Some("Kees-Jan".into()));
        assert_eq!(clean_naam(""), None);
        assert_eq!(clean_naam("123"), None);
        assert_eq!(clean_naam("<b>"), None);
        assert_eq!(clean_naam(&"a".repeat(MAX_DIER_NAAM + 1)), None);
        assert!(clean_naam(&"a".repeat(MAX_DIER_NAAM)).is_some());
    }

    #[test]
    fn woorden_horen_bij_een_commando() {
        let mut alle: Vec<&str> = Commando::ALL
            .iter()
            .flat_map(|c| c.woorden().iter().copied())
            .collect();
        let n = alle.len();
        alle.sort_unstable();
        alle.dedup();
        assert_eq!(alle.len(), n, "een woord hoort bij één commando");
    }
}
