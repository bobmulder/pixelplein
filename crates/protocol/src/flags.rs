//! Feature flags: functies die een beheerder aan- en uitzet zonder nieuwe
//! uitrol.
//!
//! Elke [`Flag`] heeft een [`FlagStand`]: aan voor iedereen, uit voor
//! iedereen, of alleen voor beheerders (om een nieuwe functie eerst zelf
//! te proberen). De server bewaart de standen in de database en dwingt ze
//! af; een client hoort na het inloggen met [`ServerMsg::Flags`] welke
//! flags voor hem aan staan, en opnieuw bij elke wijziging. Een client die
//! een flag niet in de lijst ziet, behandelt hem als uit.
//!
//! Op de draad staan flags als tekst (`"gastenboek"`), zodat een nieuwe
//! flag het protocol niet breekt.
//!
//! Beheerders schakelen een flag met `/flag naam aan|uit|beheerders` in de
//! chat, met `pixelplein-server flag naam stand` op de server, of via
//! [`FLAGS_ZET_PATH`] (voor het beheerpaneel).
//!
//! [`ServerMsg::Flags`]: crate::ServerMsg::Flags

use std::collections::BTreeSet;

use pixelplein_tekst::Tekst;
use serde::{Deserialize, Serialize};

/// Alle flags met hun stand; alleen voor beheerders. Body: [`FlagsQuery`],
/// antwoord: [`FlagsLijst`].
pub const FLAGS_PATH: &str = "/api/beheer/flags";

/// Zet één flag; alleen voor beheerders. Body: [`ZetFlag`], antwoord:
/// [`FlagsLijst`] met de nieuwe standen.
pub const FLAGS_ZET_PATH: &str = "/api/beheer/flags/zet";

/// Een functie die aan en uit kan.
///
/// Een nieuwe functie krijgt hier een eigen flag (zie AGENTS.md). Zet hem
/// achteraan, met een sleutel in `snake_case` die nooit meer verandert: de
/// database onthoudt de stand onder die sleutel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Flag {
    /// Nieuwe accounts maken.
    Registreren,
    /// Kopen op de Markt.
    Markt,
    /// Ruilen met andere spelers.
    Ruilen,
    /// Privéberichten aan Buren sturen.
    PriveChat,
    /// Het gastenboek van plekken lezen en erin schrijven.
    Gastenboek,
    /// Tekenen op een whiteboard.
    Whiteboard,
    /// Rolpaden die spelers en spul verschuiven.
    Rolpad,
    /// Het spel Kleurvlak.
    Kleurvlak,
    /// Het spel Stoelendans.
    Stoelendans,
    /// De Quiz.
    Quiz,
    /// De springplank in het zwembad.
    Zwembad,
    /// Dagopdrachten met Knopen als beloning.
    Dagopdrachten,
    /// Een eigen plek maken.
    PlekMaken,
    /// Een eigen plattegrond tekenen.
    PlattegrondTekenen,
    /// Sterren zetten bij favoriete plekken.
    Favorieten,
    /// Een nieuw account krijgt meteen een ingerichte eerste plek.
    Startplek,
    /// Huisdieren kopen, meenemen, aaien, voeren en commando's geven.
    Huisdieren,
    /// Pluimen geven op het visitekaartje.
    Pluimen,
    /// Het venster "Wat is nieuw" (het cadeautje rechtsboven).
    WatIsNieuw,
    /// Behang, vloerpatronen en uitzichten kopen en kiezen.
    Patronen,
    /// Het Spaarpad en de seizoenspaden.
    Spaarpad,
    /// Dierenvoer kopen; voeren kost dan een portie. Uit is voeren gratis.
    Dierenvoer,
    /// Bots met een laadpaal die rondlopen, praten en groeten.
    Bots,
    /// Paarden kopen en erop rijden.
    Paarden,
    /// Een voetbal die wegrolt als je ertegenaan loopt; het doel telt goals.
    Voetbal,
    /// Bots antwoorden op trefwoorden die hun eigenaar instelde.
    BotTrefwoorden,
    /// Bots zwaaien terug, kijken naar wie praat, dansen bij muziek en
    /// dutten in als het stil is.
    BotGedrag,
    /// Schaatsijs waarop je doorglijdt.
    Schaatsen,
    /// Bots die snacks brengen als je erom vraagt.
    BotOber,
    /// Bots die vaste gasten herkennen en vertellen wie er langskwam.
    BotPortier,
    /// Bots die de weg wijzen naar andere plekken.
    BotGids,
    /// Bekers met een eigen opschrift.
    Bekers,
    /// Bots die een spelletje leiden: raad het getal en een quiz.
    BotSpelleider,
    /// Bots met regels van hun eigenaar: als dit gebeurt, dan doet hij dat.
    BotBlokjes,
}

impl Flag {
    /// Alle flags, in de volgorde van het beheerpaneel.
    pub const ALLE: [Flag; 34] = [
        Flag::Registreren,
        Flag::Markt,
        Flag::Ruilen,
        Flag::PriveChat,
        Flag::Gastenboek,
        Flag::Whiteboard,
        Flag::Rolpad,
        Flag::Kleurvlak,
        Flag::Stoelendans,
        Flag::Quiz,
        Flag::Zwembad,
        Flag::Dagopdrachten,
        Flag::PlekMaken,
        Flag::PlattegrondTekenen,
        Flag::Favorieten,
        Flag::Startplek,
        Flag::Huisdieren,
        Flag::Pluimen,
        Flag::WatIsNieuw,
        Flag::Patronen,
        Flag::Spaarpad,
        Flag::Dierenvoer,
        Flag::Bots,
        Flag::Paarden,
        Flag::Voetbal,
        Flag::BotTrefwoorden,
        Flag::BotGedrag,
        Flag::Schaatsen,
        Flag::BotOber,
        Flag::BotPortier,
        Flag::BotGids,
        Flag::Bekers,
        Flag::BotSpelleider,
        Flag::BotBlokjes,
    ];

    /// De vaste sleutel, op de draad en in de database.
    pub fn key(self) -> &'static str {
        match self {
            Flag::Registreren => "registreren",
            Flag::Markt => "markt",
            Flag::Ruilen => "ruilen",
            Flag::PriveChat => "prive_chat",
            Flag::Gastenboek => "gastenboek",
            Flag::Whiteboard => "whiteboard",
            Flag::Rolpad => "rolpad",
            Flag::Kleurvlak => "kleurvlak",
            Flag::Stoelendans => "stoelendans",
            Flag::Quiz => "quiz",
            Flag::Zwembad => "zwembad",
            Flag::Dagopdrachten => "dagopdrachten",
            Flag::PlekMaken => "plek_maken",
            Flag::PlattegrondTekenen => "plattegrond_tekenen",
            Flag::Favorieten => "favorieten",
            Flag::Startplek => "startplek",
            Flag::Huisdieren => "huisdieren",
            Flag::Pluimen => "pluimen",
            Flag::WatIsNieuw => "wat_is_nieuw",
            Flag::Patronen => "patronen",
            Flag::Spaarpad => "spaarpad",
            Flag::Dierenvoer => "dierenvoer",
            Flag::Bots => "bots",
            Flag::Paarden => "paarden",
            Flag::Voetbal => "voetbal",
            Flag::BotTrefwoorden => "bot_trefwoorden",
            Flag::BotGedrag => "bot_gedrag",
            Flag::Schaatsen => "schaatsen",
            Flag::BotOber => "bot_ober",
            Flag::BotPortier => "bot_portier",
            Flag::BotGids => "bot_gids",
            Flag::Bekers => "bekers",
            Flag::BotSpelleider => "bot_spelleider",
            Flag::BotBlokjes => "bot_blokjes",
        }
    }

    /// De flag bij een sleutel; hoofdletters en `-` in plaats van `_`
    /// mogen ook.
    pub fn uit_key(key: &str) -> Option<Flag> {
        let key = key.trim().replace('-', "_");
        Flag::ALLE
            .into_iter()
            .find(|f| f.key().eq_ignore_ascii_case(&key))
    }

    /// De naam die spelers en beheerders zien.
    pub fn naam(self) -> &'static str {
        match self {
            Flag::Registreren => Tekst::FlagRegistreren,
            Flag::Markt => Tekst::FlagMarkt,
            Flag::Ruilen => Tekst::FlagRuilen,
            Flag::PriveChat => Tekst::FlagPriveChat,
            Flag::Gastenboek => Tekst::FlagGastenboek,
            Flag::Whiteboard => Tekst::FlagWhiteboard,
            Flag::Rolpad => Tekst::FlagRolpad,
            Flag::Kleurvlak => Tekst::FlagKleurvlak,
            Flag::Stoelendans => Tekst::FlagStoelendans,
            Flag::Quiz => Tekst::FlagQuiz,
            Flag::Zwembad => Tekst::FlagZwembad,
            Flag::Dagopdrachten => Tekst::Dagopdrachten,
            Flag::PlekMaken => Tekst::FlagPlekMaken,
            Flag::PlattegrondTekenen => Tekst::FlagPlattegrondTekenen,
            Flag::Favorieten => Tekst::Favorieten,
            Flag::Startplek => Tekst::FlagStartplek,
            Flag::Huisdieren => Tekst::FlagHuisdieren,
            Flag::Pluimen => Tekst::FlagPluimen,
            Flag::WatIsNieuw => Tekst::WatIsNieuw,
            Flag::Patronen => Tekst::FlagPatronen,
            Flag::Spaarpad => Tekst::Spaarpad,
            Flag::Dierenvoer => Tekst::Dierenvoer,
            Flag::Bots => Tekst::FlagBots,
            Flag::Paarden => Tekst::Paarden,
            Flag::Voetbal => Tekst::FlagVoetbal,
            Flag::BotTrefwoorden => Tekst::FlagBotTrefwoorden,
            Flag::BotGedrag => Tekst::FlagBotGedrag,
            Flag::Schaatsen => Tekst::FlagSchaatsen,
            Flag::BotOber => Tekst::FlagBotOber,
            Flag::BotPortier => Tekst::FlagBotPortier,
            Flag::BotGids => Tekst::FlagBotGids,
            Flag::Bekers => Tekst::FlagBekers,
            Flag::BotSpelleider => Tekst::FlagBotSpelleider,
            Flag::BotBlokjes => Tekst::FlagBotBlokjes,
        }
        .tekst()
    }

    /// Wat de flag aan- en uitzet, voor het beheerpaneel.
    pub fn omschrijving(self) -> &'static str {
        match self {
            Flag::Registreren => Tekst::FlagUitlegRegistreren,
            Flag::Markt => Tekst::FlagUitlegMarkt,
            Flag::Ruilen => Tekst::FlagUitlegRuilen,
            Flag::PriveChat => Tekst::FlagUitlegPriveChat,
            Flag::Gastenboek => Tekst::FlagUitlegGastenboek,
            Flag::Whiteboard => Tekst::FlagUitlegWhiteboard,
            Flag::Rolpad => Tekst::FlagUitlegRolpad,
            Flag::Kleurvlak => Tekst::FlagUitlegKleurvlak,
            Flag::Stoelendans => Tekst::FlagUitlegStoelendans,
            Flag::Quiz => Tekst::FlagUitlegQuiz,
            Flag::Zwembad => Tekst::FlagUitlegZwembad,
            Flag::Dagopdrachten => Tekst::FlagUitlegDagopdrachten,
            Flag::PlekMaken => Tekst::FlagUitlegPlekMaken,
            Flag::PlattegrondTekenen => Tekst::FlagUitlegPlattegrondTekenen,
            Flag::Favorieten => Tekst::FlagUitlegFavorieten,
            Flag::Startplek => Tekst::FlagUitlegStartplek,
            Flag::Huisdieren => Tekst::FlagUitlegHuisdieren,
            Flag::Pluimen => Tekst::FlagUitlegPluimen,
            Flag::WatIsNieuw => Tekst::FlagUitlegWatIsNieuw,
            Flag::Patronen => Tekst::FlagUitlegPatronen,
            Flag::Spaarpad => Tekst::FlagUitlegSpaarpad,
            Flag::Dierenvoer => Tekst::FlagUitlegDierenvoer,
            Flag::Bots => Tekst::FlagUitlegBots,
            Flag::Paarden => Tekst::FlagUitlegPaarden,
            Flag::Voetbal => Tekst::FlagUitlegVoetbal,
            Flag::BotTrefwoorden => Tekst::FlagUitlegBotTrefwoorden,
            Flag::BotGedrag => Tekst::FlagUitlegBotGedrag,
            Flag::Schaatsen => Tekst::FlagUitlegSchaatsen,
            Flag::BotOber => Tekst::FlagUitlegBotOber,
            Flag::BotPortier => Tekst::FlagUitlegBotPortier,
            Flag::BotGids => Tekst::FlagUitlegBotGids,
            Flag::Bekers => Tekst::FlagUitlegBekers,
            Flag::BotSpelleider => Tekst::FlagUitlegBotSpelleider,
            Flag::BotBlokjes => Tekst::FlagUitlegBotBlokjes,
        }
        .tekst()
    }

    /// De stand zolang niemand de flag heeft gezet.
    pub fn standaard(self) -> FlagStand {
        match self {
            // Bob wil eerst zelf kijken of spelers dit moeten zien.
            Flag::WatIsNieuw => FlagStand::Beheerders,
            // Nieuw: eerst laten proberen door beheerders op de testserver.
            Flag::Paarden
            | Flag::BotTrefwoorden
            | Flag::BotGedrag
            | Flag::BotOber
            | Flag::BotPortier
            | Flag::BotGids
            | Flag::BotSpelleider
            | Flag::BotBlokjes => FlagStand::Beheerders,
            _ => FlagStand::Aan,
        }
    }
}

impl std::fmt::Display for Flag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.key())
    }
}

/// Voor wie een flag aan staat.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlagStand {
    /// Voor iedereen.
    #[default]
    Aan,
    /// Voor niemand.
    Uit,
    /// Alleen voor beheerders. Wat de hele plek raakt (zoals rolpaden),
    /// staat dan uit.
    Beheerders,
}

impl FlagStand {
    pub const ALLE: [FlagStand; 3] = [FlagStand::Aan, FlagStand::Uit, FlagStand::Beheerders];

    /// De sleutel, op de draad en in de database.
    pub fn key(self) -> &'static str {
        match self {
            FlagStand::Aan => "aan",
            FlagStand::Uit => "uit",
            FlagStand::Beheerders => "beheerders",
        }
    }

    /// De naam in het venster van beheerders.
    pub fn naam(self) -> &'static str {
        match self {
            FlagStand::Aan => Tekst::Aan,
            FlagStand::Uit => Tekst::Uit,
            FlagStand::Beheerders => Tekst::AlleenBeheerders,
        }
        .tekst()
    }

    /// De stand bij een sleutel; ook `on`, `off` en `admin`.
    pub fn uit_key(key: &str) -> Option<FlagStand> {
        match key.trim().to_ascii_lowercase().as_str() {
            "aan" | "on" => Some(FlagStand::Aan),
            "uit" | "off" => Some(FlagStand::Uit),
            "beheerders" | "beheerder" | "admin" | "admins" => Some(FlagStand::Beheerders),
            _ => None,
        }
    }

    /// Of de functie aan staat voor een speler, of een beheerder.
    pub fn aan_voor(self, admin: bool) -> bool {
        match self {
            FlagStand::Aan => true,
            FlagStand::Uit => false,
            FlagStand::Beheerders => admin,
        }
    }
}

/// De flags die voor één speler aan staan, zoals de client ze kent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActieveFlags(BTreeSet<Flag>);

impl Default for ActieveFlags {
    /// Alles aan: zo werkt de client zonder server (offline) en voordat
    /// [`ServerMsg::Flags`](crate::ServerMsg::Flags) binnen is.
    fn default() -> Self {
        Self(Flag::ALLE.into_iter().collect())
    }
}

impl ActieveFlags {
    /// Uit de sleutels van [`ServerMsg::Flags`](crate::ServerMsg::Flags);
    /// onbekende sleutels vallen weg.
    pub fn uit_keys<S: AsRef<str>>(aan: &[S]) -> Self {
        Self(
            aan.iter()
                .filter_map(|k| Flag::uit_key(k.as_ref()))
                .collect(),
        )
    }

    pub fn aan(&self, flag: Flag) -> bool {
        self.0.contains(&flag)
    }

    /// De sleutels, voor [`ServerMsg::Flags`](crate::ServerMsg::Flags).
    pub fn keys(&self) -> Vec<String> {
        self.0.iter().map(|f| f.key().to_owned()).collect()
    }
}

/// Vraagt de flags op; alleen voor beheerders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagsQuery {
    pub token: String,
}

/// Zet `flag` (een sleutel als `gastenboek`) op `stand`; alleen voor
/// beheerders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZetFlag {
    pub token: String,
    pub flag: String,
    pub stand: FlagStand,
}

/// Eén flag zoals het beheerpaneel hem toont.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagInfo {
    /// De sleutel, zoals `gastenboek`.
    pub flag: String,
    pub naam: String,
    pub omschrijving: String,
    pub stand: FlagStand,
    pub standaard: FlagStand,
    /// Wie hem het laatst zette; leeg als hij op de standaard staat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<String>,
    /// Wanneer, in seconden sinds 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<i64>,
}

/// Alle flags, in de volgorde van [`Flag::ALLE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlagsLijst {
    pub flags: Vec<FlagInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleutels_zijn_uniek_en_gaan_heen_en_terug() {
        let mut gezien = BTreeSet::new();
        for flag in Flag::ALLE {
            assert!(gezien.insert(flag.key()), "dubbel: {flag}");
            assert_eq!(Flag::uit_key(flag.key()), Some(flag));
            assert!(!flag.naam().is_empty());
            assert!(!flag.omschrijving().is_empty());
        }
        assert_eq!(Flag::uit_key("Prive-Chat"), Some(Flag::PriveChat));
        assert_eq!(Flag::uit_key("bestaat_niet"), None);
    }

    #[test]
    fn standen() {
        for stand in FlagStand::ALLE {
            assert_eq!(FlagStand::uit_key(stand.key()), Some(stand));
        }
        assert!(FlagStand::Beheerders.aan_voor(true));
        assert!(!FlagStand::Beheerders.aan_voor(false));
        assert!(!FlagStand::Uit.aan_voor(true));
        assert_eq!(
            serde_json::to_string(&FlagStand::Beheerders).expect("test"),
            "\"beheerders\""
        );
    }

    #[test]
    fn actieve_flags_vergeten_onbekende_sleutels() {
        let flags = ActieveFlags::uit_keys(&["markt", "nieuw_ding"]);
        assert!(flags.aan(Flag::Markt));
        assert!(!flags.aan(Flag::Gastenboek));
        assert_eq!(flags.keys(), vec!["markt".to_owned()]);
        assert!(ActieveFlags::default().aan(Flag::Rolpad));
    }
}
