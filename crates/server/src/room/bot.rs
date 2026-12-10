//! Bots in een plek: bij elke laadpaal (spul met [`Interaction::Bot`])
//! staat een bot. Hij is een avatar zonder speler: hij loopt een stukje
//! rond zijn laadpaal, zegt af en toe een van zijn zinnen, groet wie
//! binnenkomt en antwoordt als iemand zijn naam noemt. Wie in de plek mag
//! bouwen, geeft hem een naam en zinnen (dubbelklik op de laadpaal); die
//! staan in de tabel `bots`, bij de laadpaal.
//!
//! Met de flag `bots` uit staan de laadpalen er nog, zonder bot.
//!
//! Met de flag `bot_gedrag` is hij levendiger: hij zwaait terug, kijkt naar
//! wie tegen hem praat, danst als er muziek aan staat en dut in als het
//! lang stil is. Daarvoor zegt hij niets nieuws: alleen gebaren.

use std::collections::{BTreeMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::time::Instant;

use pixelplein_protocol::BotVraag;
use pixelplein_protocol::bot::{BotAls, BotDoe};
use pixelplein_protocol::bot::{
    BotInstellingen, INVUL_AANTAL, INVUL_NAAM, INVUL_PLEK, bestelling, woorden, zelfde_woord,
};
use pixelplein_protocol::{
    Appearance, AvatarId, AvatarState, AvatarStep, ChatMode, Direction, ErrorCode, Eyes, Flag,
    GestureKind, Hat, Interaction, Pattern, RoomId, ServerMsg, Snack, TilePos, UserId,
    split_colour,
};
use pixelplein_tekst::{Tekst, tekst};

use pixelplein_world::Terrain;

use super::{HOLD_TIME, RoomActor, facing};
use crate::plein::{self, builtin_room};

/// Zo ver loopt een bot van zijn laadpaal, in tegels.
const AFSTAND: i16 = 3;
/// Ticks (van een halve seconde) tussen twee zinnen: tussen de 25 en de
/// 60 seconden.
const PRAAT: (u16, u16) = (50, 120);
/// Ticks tussen twee wandelingetjes.
const WANDEL: (u16, u16) = (8, 30);
/// Ticks voor een bot antwoordt of groet: even nadenken.
const BEDENKTIJD: u16 = 3;
/// Ticks dat een bot na een antwoord niet nog eens antwoordt.
const RUST: u16 = 8;
/// Zo dichtbij (in tegels) moet je staan voor een bot je trefwoord hoort,
/// als je zijn naam niet noemt en niet roept.
const OREN: i16 = 5;
/// Ticks zonder dat iemand iets zegt, binnenkomt of zwaait voor een bot
/// indut: drie minuten.
const SLAAP: u16 = 360;
/// Ticks dat een ober probeert bij je te komen: twintig seconden.
const OBER_GEDULD: u16 = 40;
/// Ticks zonder gok voor een spelleider stopt met raad het getal: drie
/// minuten.
const SPEL_STIL: u16 = 360;
/// Ticks om een quizvraag te beantwoorden: twintig seconden.
const VRAAG_TIJD: u16 = 40;
/// Ticks tussen twee quizvragen.
const VRAAG_PAUZE: u16 = 5;
/// Zo lang blijft een gids bij de mat staan: tien seconden.
const GIDS_WACHT: u16 = 20;
/// Zoveel drukke plekken noemt een gids.
const GIDS_DRUK: usize = 3;
/// Zo lang onthoudt een portier wie er kwam: dertig dagen, in seconden.
const ONTHOUDEN: i64 = 30 * 24 * 3600;
/// Wie binnen een uur terugkomt, is gewoon even weg geweest.
const EVEN_WEG: i64 = 3600;
/// "Wie was er?" gaat over de laatste dag.
const BEZOEK_DAG: i64 = 24 * 3600;
/// Zoveel namen noemt een portier hoogstens.
const BEZOEK_NAMEN: usize = 8;
/// Ticks dat een bot na een regel geen nieuwe regel begint: vijf
/// seconden. Samen met "één regel tegelijk" de rem tegen lussen.
const REGEL_RUST: u16 = 10;
/// Ticks in een minuut, voor regels met de klok.
const MINUUT: u32 = 120;
/// Ticks tussen twee dingen van een regel.
const REGEL_STAP: u16 = 2;

/// Spul waarop muziek speelt zolang het aan staat: dan danst een bot.
const MUZIEK: [&str; 2] = ["jukebox", "platenspeler"];

/// Een bot in de plek.
pub(super) struct BotInPlek {
    /// Zijn laadpaal.
    pub item: u64,
    pub inst: BotInstellingen,
    /// Het soort bot en de kleur, van de laadpaal.
    soort: String,
    kleur: u8,
    pub dir: Direction,
    praat: u16,
    wandel: u16,
    rust: u16,
    /// Wat hij straks zegt, met de ticks tot het zover is.
    straks: Vec<(u16, String)>,
    /// Een gebaar dat blijft: dansen.
    gesture: Option<GestureKind>,
    asleep: bool,
    /// Ticks dat het al stil is om hem heen.
    stil: u16,
    /// Ticks tot hij terugzwaait; 0 als hij dat niet gaat doen.
    zwaai: u16,
    /// Wat hij als ober gaat brengen.
    bestelling: Option<Bestelling>,
    /// De mat waar hij als gids heen loopt, met de ticks onderweg.
    gids_naar: Option<(TilePos, u16)>,
    /// Ticks dat hij als gids nog bij de mat blijft.
    blijf: u16,
    /// Het spelletje dat hij leidt.
    spel: Option<Spel>,
    /// De regel die hij nu volgt.
    regel: Regelwerk,
}

/// Een regel die een bot volgt (flag `bot_blokjes`): wat hij nog doet en
/// voor wie.
#[derive(Debug, Default)]
pub(super) struct Regelwerk {
    rij: VecDeque<BotDoe>,
    /// Wie de regel liet gaan, en zijn naam voor {naam}.
    voor: Option<AvatarId>,
    naam: String,
    /// Ticks tot het volgende ding.
    wacht: u16,
    /// Ticks dat hij al loopt; `None` als hij niet loopt.
    onderweg: Option<u16>,
    /// Ticks tot hij weer een regel begint.
    rust: u16,
    /// Ticks sinds hij er is, voor de klok.
    klok: u32,
}

impl Regelwerk {
    fn bezig(&self) -> bool {
        !self.rij.is_empty() || self.wacht > 0 || self.onderweg.is_some()
    }

    /// Begint de eerste regel van `inst` waarvoor `past`, als hij niet al
    /// met een regel bezig is of nog rust. `true` als er een begint.
    fn begin(
        &mut self,
        inst: &BotInstellingen,
        past: impl Fn(&BotAls) -> bool,
        voor: Option<AvatarId>,
        naam: &str,
    ) -> bool {
        if self.bezig() || self.rust > 0 {
            return false;
        }
        let Some(regel) = inst.regels.iter().find(|r| past(&r.als)) else {
            return false;
        };
        self.rij = regel.dan.iter().cloned().collect();
        self.voor = voor;
        self.naam = naam.to_owned();
        self.wacht = BEDENKTIJD;
        self.rust = REGEL_RUST;
        true
    }

    fn stop(&mut self) {
        self.rij.clear();
        self.wacht = 0;
        self.onderweg = None;
    }
}

/// Een spelletje dat een bot leidt (flag `bot_spelleider`).
#[derive(Debug)]
pub(super) enum Spel {
    /// Raad het getal: hij zegt hoger of lager.
    Getal { getal: u8, beurten: u16, stil: u16 },
    /// Een quiz met de vragen van de eigenaar.
    Quiz {
        vragen: Vec<BotVraag>,
        /// De vraag die nu aan de beurt is.
        nu: usize,
        /// Of de vraag gesteld is en nog open staat.
        open: bool,
        /// Ticks tot de volgende stap.
        wacht: u16,
        punten: BTreeMap<UserId, (String, u16)>,
    },
}

/// Een snack die een ober-bot naar iemand brengt.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bestelling {
    voor: AvatarId,
    snack: Snack,
    /// Ticks dat hij al onderweg is.
    onderweg: u16,
}

impl BotInPlek {
    /// De naam boven zijn wolkjes: altijd met "(bot)" erachter, zodat
    /// niemand denkt dat er een speler praat.
    pub fn getoonde_naam(&self) -> String {
        let naam = &self.inst.naam;
        tekst!(BotNaam, naam)
    }

    fn uiterlijk(&self) -> Appearance {
        // De kleur van de laadpaal is de kleur van zijn kleren.
        const KLEREN: [u8; 5] = [5, 1, 3, 7, 9];
        let body = KLEREN[usize::from(self.kleur) % KLEREN.len()];
        if self.soort == "butlerbot" {
            Appearance {
                skin: 1,
                body,
                pattern: Pattern::Plain,
                hat: Hat::None,
                eyes: Eyes::Dots,
                ..Appearance::default()
            }
        } else {
            Appearance {
                skin: 3,
                body,
                pattern: Pattern::Stripes,
                hat: Hat::Headphones,
                eyes: Eyes::Round,
                ..Appearance::default()
            }
        }
    }
}

/// Wat een nieuwe bot van soort `soort` zegt en doet.
pub(super) fn standaard(soort: &str) -> BotInstellingen {
    let butler = soort == "butlerbot";
    let zinnen = if butler {
        [Tekst::BotButler1, Tekst::BotButler2, Tekst::BotButler3]
    } else {
        [Tekst::BotPlein1, Tekst::BotPlein2, Tekst::BotPlein3]
    };
    BotInstellingen {
        naam: if butler {
            Tekst::BotButlerNaam
        } else {
            Tekst::BotPleinNaam
        }
        .tekst()
        .to_owned(),
        zinnen: zinnen.iter().map(|t| t.tekst().to_owned()).collect(),
        rondlopen: !butler,
        groeten: true,
        antwoorden: Vec::new(),
        // Een butler brengt je wat; met de flag `bot_ober` uit niet.
        ober: butler,
        vragen: Vec::new(),
        regels: Vec::new(),
    }
}

/// De uitslag van een quiz.
fn quiz_uitslag(punten: &BTreeMap<UserId, (String, u16)>) -> String {
    let punten_max = punten.values().map(|(_, p)| *p).max().unwrap_or(0);
    if punten_max == 0 {
        return Tekst::BotQuizGeenWinnaar.tekst().to_owned();
    }
    let winnaars: Vec<&str> = punten
        .values()
        .filter(|(_, p)| *p == punten_max)
        .map(|(n, _)| n.as_str())
        .collect();
    let punten = punten_max;
    if let [naam] = winnaars.as_slice() {
        tekst!(BotQuizWinnaar, naam, punten)
    } else {
        let namen = winnaars.join(", ");
        tekst!(BotQuizGelijk, namen, punten)
    }
}

/// Of `text` (tegen de bot, met zijn naam) een spelletje begint; wat hij
/// dan zegt. Het spel staat daarna klaar in `bot.spel`.
fn spel_begint(bot: &mut BotInPlek, text: &str) -> Option<String> {
    let w = woorden(text);
    let heeft = |opties: &[&str]| w.iter().any(|w| opties.contains(&w.as_str()));
    if heeft(&["getal"]) && heeft(&["raad", "raden", "spel", "spelletje", "spelen"]) {
        let getal = tussen((1, 101)) as u8;
        bot.spel = Some(Spel::Getal {
            getal,
            beurten: 0,
            stil: 0,
        });
        return Some(Tekst::BotGetalStart.tekst().to_owned());
    }
    if heeft(&["quiz", "quizje"]) {
        if bot.inst.vragen.is_empty() {
            return Some(Tekst::BotQuizGeenVragen.tekst().to_owned());
        }
        let aantal = bot.inst.vragen.len();
        bot.spel = Some(Spel::Quiz {
            vragen: bot.inst.vragen.clone(),
            nu: 0,
            open: false,
            wacht: VRAAG_PAUZE,
            punten: BTreeMap::new(),
        });
        return Some(tekst!(BotQuizStart, aantal));
    }
    None
}

/// Wat een spelleider zegt op `text` van `speler` (met naam `naam`) als
/// het bij zijn spel hoort: een gok of een antwoord.
fn spel_hoort(
    bot: &mut BotInPlek,
    speler: Option<UserId>,
    naam: &str,
    text: &str,
) -> Option<String> {
    match bot.spel.as_mut()? {
        Spel::Getal {
            getal,
            beurten,
            stil,
        } => {
            let gok: u8 = woorden(text)
                .iter()
                .find_map(|w| w.parse().ok().filter(|g| (1..=100).contains(g)))?;
            *beurten += 1;
            *stil = 0;
            Some(match gok.cmp(getal) {
                std::cmp::Ordering::Less => Tekst::BotGetalHoger.tekst().to_owned(),
                std::cmp::Ordering::Greater => Tekst::BotGetalLager.tekst().to_owned(),
                std::cmp::Ordering::Equal => {
                    let (getal, beurten) = (*getal, *beurten);
                    bot.spel = None;
                    tekst!(BotGetalGoed, naam, getal, beurten)
                }
            })
        }
        Spel::Quiz {
            vragen,
            nu,
            open,
            wacht,
            punten,
        } => {
            if !*open || !vragen.get(*nu).is_some_and(|v| v.klopt(text)) {
                return None;
            }
            let antwoord = vragen[*nu].antwoord.clone();
            if let Some(speler) = speler {
                punten.entry(speler).or_insert((naam.to_owned(), 0)).1 += 1;
            }
            *open = false;
            *nu += 1;
            *wacht = VRAAG_PAUZE;
            Some(tekst!(BotQuizGoed, naam, antwoord))
        }
    }
}

/// Andere woorden waarop een gids een Pleinplek kent.
fn bijnamen(id: RoomId) -> &'static [&'static str] {
    match id {
        plein::CAFE_ID => &["cafe", "koffie", "kopje", "koffiehuis"],
        plein::PARK_ID => &["park", "stadspark"],
        plein::SPEELHAL_ID => &["speelhal", "spelletjes", "spellen"],
        plein::LEESZAAL_ID => &["leeszaal", "boeken", "lezen", "bieb"],
        plein::ZWEMBAD_ID => &["zwembad", "zwemmen", "buitenbad", "plons"],
        _ => &[],
    }
}

/// Of de vraag `gevraagd` (al in woorden) over plek `naam` gaat.
fn gaat_over(gevraagd: &[String], id: RoomId, naam: &str) -> bool {
    let mut namen: Vec<String> = woorden(naam)
        .into_iter()
        .filter(|w| w.chars().count() >= 3 && !matches!(w.as_str(), "het" | "een"))
        .collect();
    namen.extend(bijnamen(id).iter().map(|w| (*w).to_owned()));
    gevraagd
        .iter()
        .any(|g| namen.iter().any(|n| zelfde_woord(g, n)))
}

/// Of `w` (woorden) vraagt waar iets is: "waar is", "hoe kom ik bij".
fn vraagt_weg(w: &[String]) -> bool {
    w.windows(2).any(|d| {
        d[0] == "waar" && matches!(d[1].as_str(), "is" | "zit" | "ligt" | "vind" | "staat")
    }) || w
        .windows(3)
        .any(|d| d[0] == "hoe" && d[1] == "kom" && d[2] == "ik")
}

/// Of `w` (woorden) vraagt waar het druk is.
fn vraagt_druk(w: &[String]) -> bool {
    w.iter()
        .any(|w| matches!(w.as_str(), "druk" | "drukst" | "drukste" | "gezellig"))
        && w.iter()
            .any(|w| matches!(w.as_str(), "waar" | "welke" | "wat"))
}

/// Wat portier-bots weten van wie er kwam (flag `bot_portier`).
#[derive(Debug, Default)]
pub(super) struct Portier {
    /// Of de bezoeken al uit de database kwamen.
    geladen: bool,
    /// Wie er kwam, met naam en wanneer (seconden sinds 1970).
    gasten: BTreeMap<UserId, (String, i64)>,
    /// Wie net binnenkwam en nog gegroet moet worden.
    nieuw: Vec<(UserId, String)>,
}

fn nu() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Of `tekst` vraagt wie er langskwam: "wie was er?", "bezoek?".
pub(super) fn vraagt_bezoek(tekst: &str) -> bool {
    let w = woorden(tekst);
    w.iter()
        .any(|w| matches!(w.as_str(), "bezoek" | "bezoekers" | "bezoekje"))
        || w.windows(3)
            .any(|d| d[0] == "wie" && matches!(d[1].as_str(), "was" | "waren") && d[2] == "er")
}

/// `namen` als één zin: "Noor, Sem en 4 anderen".
fn namen_zin(namen: &[String], meer: usize) -> String {
    let namen = namen.join(", ");
    if meer == 0 {
        namen
    } else {
        tekst!(BotBezoekEnMeer, namen, meer)
    }
}

/// `zin` met {naam}, {plek} en {aantal} ingevuld. Wat erin komt, ging al
/// door het woordfilter: spelersnamen en de naam van de plek.
pub(super) fn vul_in(zin: &str, naam: &str, plek: &str, aantal: usize) -> String {
    if !zin.contains('{') {
        return zin.to_owned();
    }
    zin.replace(INVUL_NAAM, naam)
        .replace(INVUL_PLEK, plek)
        .replace(INVUL_AANTAL, &aantal.to_string())
}

/// Een willekeurig getal tussen `van` en `tot`.
fn tussen((van, tot): (u16, u16)) -> u16 {
    let mut bytes = [0u8; 2];
    if getrandom::fill(&mut bytes).is_err() || tot <= van {
        return van;
    }
    van + u16::from_le_bytes(bytes) % (tot - van)
}

/// Of `tekst` het woord `naam` bevat, zonder op hoofdletters te letten.
pub(super) fn noemt(tekst: &str, naam: &str) -> bool {
    let naam = naam.to_lowercase();
    !naam.is_empty()
        && tekst
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|woord| woord == naam)
}

impl RoomActor {
    /// De bot bij laadpaal `item`.
    fn bot_bij(&self, item: u64) -> Option<AvatarId> {
        self.bots
            .iter()
            .find(|(_, b)| b.item == item)
            .map(|(&id, _)| id)
    }

    pub(super) fn bot_state(&self, id: AvatarId) -> Option<AvatarState> {
        let bot = self.bots.get(&id)?;
        let avatar = self.room.avatar(id)?;
        Some(AvatarState {
            id,
            user: pixelplein_protocol::UserId(0),
            name: bot.getoonde_naam(),
            pos: avatar.pos(),
            z: avatar.z(),
            dir: bot.dir,
            gesture: bot.gesture,
            asleep: bot.asleep,
            appearance: bot.uiterlijk(),
            bot: Some(bot.item),
        })
    }

    /// Een bot gaat weg, of zijn laadpaal is opgepakt.
    fn bot_weg(&mut self, id: AvatarId) {
        if self.bots.remove(&id).is_some() {
            self.room.remove_avatar(id);
            self.broadcast(&ServerMsg::AvatarLeft { id });
        }
    }

    /// Zet een bot op laadpaal `item`, met zijn instellingen uit de
    /// database. Staat er iemand op de laadpaal, dan de volgende tick.
    async fn bot_komt(&mut self, item: u64) {
        let Some((pos, def)) = self
            .room
            .furniture()
            .get(item)
            .map(|i| i.pos)
            .zip(self.items.get(&item).map(|p| p.def.clone()))
        else {
            return;
        };
        let (soort, kleur) = split_colour(&def);
        let soort = soort.to_owned();
        let inst = match &self.store {
            Some(db) => match db.bot_instellingen(item).await {
                Ok(inst) => inst,
                Err(err) => {
                    tracing::error!(room_id = %self.info.id, %err, "bot laden mislukt");
                    None
                }
            },
            None => None,
        }
        .unwrap_or_else(|| standaard(&soort));
        let id = AvatarId(self.next_avatar);
        if self.room.add_avatar(id).is_err() {
            return;
        }
        if self.room.place_avatar(id, pos).is_err() {
            self.room.remove_avatar(id);
            return;
        }
        self.next_avatar = self.next_avatar.wrapping_add(1).max(1);
        self.bots.insert(
            id,
            BotInPlek {
                item,
                inst,
                soort,
                kleur,
                dir: Direction::default(),
                praat: tussen(PRAAT),
                wandel: tussen(WANDEL),
                rust: 0,
                straks: Vec::new(),
                gesture: None,
                asleep: false,
                stil: 0,
                zwaai: 0,
                bestelling: None,
                gids_naar: None,
                blijf: 0,
                spel: None,
                regel: Regelwerk::default(),
            },
        );
        if let Some(avatar) = self.bot_state(id) {
            self.broadcast(&ServerMsg::AvatarJoined { avatar });
        }
    }

    /// Eén tick van de bots: komen, gaan, lopen en praten.
    pub(super) async fn bots_tick(&mut self) {
        let aan = self.flags.voor_iedereen(Flag::Bots);
        // Bots zonder laadpaal (of met de flag uit) gaan weg.
        let weg: Vec<AvatarId> = self
            .bots
            .iter()
            .filter(|(_, b)| !aan || !self.items.contains_key(&b.item))
            .map(|(&id, _)| id)
            .collect();
        for id in weg {
            self.bot_weg(id);
        }
        if !aan {
            return;
        }
        let nieuw: Vec<u64> = self
            .items
            .iter()
            .filter(|(_, p)| p.interaction == Interaction::Bot)
            .map(|(&item, _)| item)
            .filter(|&item| self.bot_bij(item).is_none())
            .collect();
        for item in nieuw {
            self.bot_komt(item).await;
        }
        self.portier_tick().await;
        let mensen = !self.members.is_empty();
        let gedrag = self.flags.voor_iedereen(Flag::BotGedrag);
        let muziek = gedrag
            && self
                .items
                .values()
                .any(|p| p.state > 0 && MUZIEK.contains(&split_colour(&p.def).0));
        let ober = self.flags.voor_iedereen(Flag::BotOber);
        let gids = self.flags.voor_iedereen(Flag::BotGids);
        let spelleider = self.flags.voor_iedereen(Flag::BotSpelleider);
        let blokjes = self.flags.voor_iedereen(Flag::BotBlokjes);
        let ids: Vec<AvatarId> = self.bots.keys().copied().collect();
        for id in ids {
            if self.bot_volgt(id, blokjes, mensen)
                || self.bot_bedient(id, ober)
                || self.bot_gidst(id, gids)
                || self.bot_speelt(id, spelleider)
            {
                self.bot_doet(id, false, true);
                continue;
            }
            let bezig = self.bot_leeft(id, gedrag, muziek);
            self.bot_doet(id, mensen && !bezig, bezig);
        }
    }

    /// Er gebeurde iets waar een regel op kan gaan (flag `bot_blokjes`):
    /// elke bot met zo'n regel begint eraan. `voor` is wie het deed.
    pub(super) fn bots_regel(&mut self, past: impl Fn(&BotAls) -> bool, voor: Option<AvatarId>) {
        if self.bots.is_empty() || !self.flags.voor_iedereen(Flag::BotBlokjes) {
            return;
        }
        let naam = voor.and_then(|v| self.members.get(&v)).map_or_else(
            || Tekst::BotIedereen.tekst().to_owned(),
            |m| m.user.name.clone(),
        );
        for bot in self.bots.values_mut() {
            bot.regel.begin(&bot.inst, &past, voor, &naam);
        }
    }

    /// Een bot volgt zijn regel: het volgende ding doen, of wachten tot
    /// het vorige klaar is. `true` zolang hij met een regel bezig is.
    fn bot_volgt(&mut self, id: AvatarId, blokjes: bool, mensen: bool) -> bool {
        let iedereen = Tekst::BotIedereen.tekst();
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        let w = &mut bot.regel;
        if !blokjes {
            w.stop();
            return false;
        }
        w.klok = w.klok.wrapping_add(1);
        if !w.bezig() {
            w.rust = w.rust.saturating_sub(1);
            let klok = w.klok;
            if mensen {
                w.begin(
                    &bot.inst,
                    |als| {
                        matches!(als, BotAls::Klok { minuten }
                            if klok % (u32::from(*minuten).max(1) * MINUUT) == 0)
                    },
                    None,
                    iedereen,
                );
            }
            if !w.bezig() {
                return false;
            }
        }
        let loopt = self.room.avatar(id).is_some_and(|a| a.is_walking());
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        let w = &mut bot.regel;
        if let Some(onderweg) = w.onderweg {
            if loopt && onderweg < OBER_GEDULD {
                w.onderweg = Some(onderweg + 1);
                return true;
            }
            w.onderweg = None;
            w.wacht = REGEL_STAP;
        }
        if w.wacht > 0 {
            w.wacht -= 1;
            return true;
        }
        let Some(doe) = w.rij.pop_front() else {
            return false;
        };
        w.wacht = REGEL_STAP;
        let (voor, naam) = (w.voor, w.naam.clone());
        // Een regel maakt hem wakker.
        if bot.asleep {
            bot.asleep = false;
            bot.stil = 0;
            let kind = bot.gesture;
            self.broadcast(&ServerMsg::AvatarGesture { id, kind });
        }
        match doe {
            BotDoe::Zeg { zin } => {
                let plek = self.info.name.clone();
                let zin = vul_in(&zin, &naam, &plek, self.members.len());
                self.bot_zegt(id, zin);
            }
            BotDoe::Gebaar { gebaar } => {
                self.broadcast(&ServerMsg::AvatarGesture {
                    id,
                    kind: Some(gebaar),
                });
            }
            BotDoe::Wacht { seconden } => {
                if let Some(bot) = self.bots.get_mut(&id) {
                    bot.regel.wacht = u16::from(seconden) * 2;
                }
            }
            BotDoe::Loop { tegel } => {
                let gelukt = self.room.walk_to(id, tegel).is_ok();
                self.regel_loopt(id, gelukt);
            }
            BotDoe::Thuis => {
                let paal = self
                    .bots
                    .get(&id)
                    .and_then(|b| self.room.furniture().get(b.item))
                    .map(|i| i.pos);
                let gelukt = paal.is_some_and(|p| self.room.walk_to(id, p).is_ok());
                self.regel_loopt(id, gelukt);
            }
            BotDoe::KomBij => {
                let doel = voor.and_then(|v| self.room.avatar(v)).map(|a| a.pos());
                let gelukt = doel.is_some_and(|d| self.loop_naast(id, d));
                self.regel_loopt(id, gelukt);
            }
        }
        true
    }

    /// Of een bot met een regel op weg is.
    fn regel_loopt(&mut self, id: AvatarId, gelukt: bool) {
        if gelukt && let Some(bot) = self.bots.get_mut(&id) {
            bot.regel.onderweg = Some(0);
        }
    }

    /// Bot `id` loopt naar een tegel naast `doel`, de dichtstbijzijnde
    /// eerst. `true` als hij gaat lopen (of er al staat).
    fn loop_naast(&mut self, id: AvatarId, doel: TilePos) -> bool {
        let Some(staat) = self.room.avatar(id).map(|a| a.pos()) else {
            return false;
        };
        if (staat.x - doel.x).abs().max((staat.y - doel.y).abs()) <= 1 && staat != doel {
            return true;
        }
        let mut naast: Vec<TilePos> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dy)| TilePos::new(doel.x + dx, doel.y + dy))
            .collect();
        naast.sort_by_key(|t| (t.x - staat.x).abs().max((t.y - staat.y).abs()));
        naast
            .into_iter()
            .any(|tegel| self.room.walk_to(id, tegel).is_ok())
    }

    /// Wat een levendige bot uit zichzelf doet: terugzwaaien, dansen bij
    /// muziek, indutten als het stil is. `true` als hij slaapt of danst:
    /// dan loopt hij niet en begint hij niet uit zichzelf te praten.
    fn bot_leeft(&mut self, id: AvatarId, gedrag: bool, muziek: bool) -> bool {
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        let mut gebaar = None;
        if !gedrag {
            // De flag ging uit: wakker en niet meer dansen.
            bot.zwaai = 0;
            bot.stil = 0;
            if bot.asleep || bot.gesture.is_some() {
                bot.asleep = false;
                bot.gesture = None;
                gebaar = Some(None);
            }
        } else {
            if bot.zwaai > 0 {
                bot.zwaai -= 1;
                if bot.zwaai == 0 {
                    gebaar = Some(Some(GestureKind::Wave));
                }
            }
            let danst = bot.gesture == Some(GestureKind::Dance);
            bot.stil = bot.stil.saturating_add(1);
            if muziek && !danst {
                bot.gesture = Some(GestureKind::Dance);
                bot.asleep = false;
                gebaar = Some(bot.gesture);
            } else if !muziek && danst {
                bot.gesture = None;
                gebaar = Some(None);
            } else if !danst && !bot.asleep && bot.stil >= SLAAP && bot.straks.is_empty() {
                bot.asleep = true;
                gebaar = Some(Some(GestureKind::Sleep));
            }
        }
        let stil = bot.asleep || bot.gesture.is_some();
        if stil {
            let _ = self.room.stop(id);
        }
        if let Some(kind) = gebaar {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind });
        }
        stil
    }

    /// Wat een gids antwoordt op `text`, en de mat waar hij heen loopt.
    fn gids_antwoord(&self, text: &str) -> Option<(String, Option<TilePos>)> {
        let w = woorden(text);
        if vraagt_druk(&w) {
            let druk: Vec<String> = self
                .registry
                .busiest()
                .into_iter()
                .filter_map(|(id, n)| builtin_room(id).map(|d| format!("{} ({n})", d.info.name)))
                .take(GIDS_DRUK)
                .collect();
            if druk.is_empty() {
                return Some((Tekst::BotGidsRustig.tekst().to_owned(), None));
            }
            let plekken = druk.join(", ");
            return Some((tekst!(BotGidsDruk, plekken), None));
        }
        if !vraagt_weg(&w) {
            return None;
        }
        // Pleinplekken hebben lage nummers; de eerste die past.
        let (id, plek) = (1..100).map(RoomId).find_map(|id| {
            builtin_room(id)
                .filter(|d| gaat_over(&w, id, &d.info.name))
                .map(|d| (id, d.info.name))
        })?;
        if id == self.info.id {
            return Some((tekst!(BotGidsHierAl, plek), None));
        }
        let mat = self
            .items
            .iter()
            .filter(|(_, p)| p.target == Some(id) || p.link.is_some_and(|(r, _)| r == id))
            .find_map(|(item, _)| self.room.furniture().get(*item).map(|i| i.pos));
        Some(match mat {
            Some(pos) => (tekst!(BotGidsLoopMee, plek), Some(pos)),
            None => (tekst!(BotGidsPlattegrond, plek), None),
        })
    }

    /// Een gids loopt naar de mat en blijft daar even staan. `true` zolang
    /// hij daarmee bezig is.
    fn bot_gidst(&mut self, id: AvatarId, gids: bool) -> bool {
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        if !gids {
            bot.gids_naar = None;
            bot.blijf = 0;
            return false;
        }
        if bot.blijf > 0 {
            bot.blijf -= 1;
            return true;
        }
        let Some((mat, onderweg)) = bot.gids_naar else {
            return false;
        };
        let Some((staat, loopt)) = self.room.avatar(id).map(|a| (a.pos(), a.is_walking())) else {
            return false;
        };
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        if loopt {
            bot.gids_naar = Some((mat, onderweg + 1));
            return true;
        }
        if (staat.x - mat.x).abs().max((staat.y - mat.y).abs()) <= 1 || onderweg > OBER_GEDULD {
            bot.gids_naar = None;
            bot.blijf = GIDS_WACHT;
            return true;
        }
        bot.gids_naar = Some((mat, onderweg + 1));
        // Naast de mat, niet erop: anders gaat hij zelf mee.
        let mut naast: Vec<TilePos> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dy)| TilePos::new(mat.x + dx, mat.y + dy))
            .collect();
        naast.sort_by_key(|t| (t.x - staat.x).abs().max((t.y - staat.y).abs()));
        for tegel in naast {
            if self.room.walk_to(id, tegel).is_ok() {
                break;
            }
        }
        true
    }

    /// Een spelleider houdt de tijd bij: een quizvraag stellen of sluiten,
    /// stoppen als niemand meer raadt. `true` zolang er een spel is.
    fn bot_speelt(&mut self, id: AvatarId, spelleider: bool) -> bool {
        let Some(bot) = self.bots.get_mut(&id) else {
            return false;
        };
        if !spelleider {
            bot.spel = None;
            return false;
        }
        let mut zeg = None;
        let mut klaar = false;
        match &mut bot.spel {
            None => return false,
            Some(Spel::Getal { getal, stil, .. }) => {
                *stil += 1;
                if *stil > SPEL_STIL {
                    let getal = *getal;
                    zeg = Some(tekst!(BotGetalOp, getal));
                    klaar = true;
                }
            }
            Some(Spel::Quiz {
                vragen,
                nu,
                open,
                wacht,
                punten,
            }) => {
                *wacht = wacht.saturating_sub(1);
                if *wacht == 0 {
                    if *open {
                        let antwoord = &vragen[*nu].antwoord;
                        zeg = Some(tekst!(BotQuizNiemand, antwoord));
                        *open = false;
                        *nu += 1;
                        *wacht = VRAAG_PAUZE;
                    } else if let Some(v) = vragen.get(*nu) {
                        let (nr, vraag) = (*nu + 1, &v.vraag);
                        zeg = Some(tekst!(BotQuizVraag, nr, vraag));
                        *open = true;
                        *wacht = VRAAG_TIJD;
                    } else {
                        zeg = Some(quiz_uitslag(punten));
                        klaar = true;
                    }
                }
            }
        }
        if klaar {
            bot.spel = None;
        }
        if let Some(zin) = zeg {
            self.bot_zegt(id, zin);
        }
        true
    }

    /// Portiers groeten wie net binnenkwam: vaste gasten anders dan
    /// nieuwe. Wie er kwam, onthouden ze (ook in de database).
    async fn portier_tick(&mut self) {
        if self.portier.nieuw.is_empty() {
            return;
        }
        if !self.flags.voor_iedereen(Flag::BotPortier) {
            self.portier.nieuw.clear();
            return;
        }
        let nu = nu();
        if !self.portier.geladen {
            self.portier.geladen = true;
            if let Some(db) = &self.store {
                match db.bot_bezoek(self.info.id, nu - ONTHOUDEN, 2000).await {
                    Ok(rijen) => {
                        for (user, naam, laatst) in rijen {
                            self.portier.gasten.entry(user).or_insert((naam, laatst));
                        }
                    }
                    Err(err) => {
                        tracing::error!(room_id = %self.info.id, %err, "bezoek laden mislukt");
                    }
                }
            }
        }
        for (user, naam) in std::mem::take(&mut self.portier.nieuw) {
            let groet = match self.portier.gasten.get(&user) {
                None => tekst!(BotWelkomEersteKeer, naam),
                Some((_, laatst)) if nu - laatst >= EVEN_WEG => tekst!(BotWelkomTerug, naam),
                Some(_) => tekst!(BotGroet, naam),
            };
            for bot in self.bots.values_mut() {
                if bot.inst.groeten {
                    bot.straks.push((BEDENKTIJD, groet.clone()));
                }
            }
            self.portier.gasten.insert(user, (naam, nu));
            if let Some(db) = self.store.clone() {
                let room = self.info.id;
                tokio::spawn(async move {
                    if let Err(err) = db.bewaar_bot_bezoek(room, user, nu).await {
                        tracing::error!(room_id = %room, %err, "bezoek bewaren mislukt");
                    }
                });
            }
        }
    }

    /// Wie er de laatste dag kwam, behalve `behalve`: voor "wie was er?".
    fn bezoek_zin(&self, behalve: UserId) -> String {
        let sinds = nu() - BEZOEK_DAG;
        let mut gasten: Vec<&(String, i64)> = self
            .portier
            .gasten
            .iter()
            .filter(|(u, (_, t))| **u != behalve && *t >= sinds)
            .map(|(_, g)| g)
            .collect();
        if gasten.is_empty() {
            return Tekst::BotBezoekNiemand.tekst().to_owned();
        }
        gasten.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
        let meer = gasten.len().saturating_sub(BEZOEK_NAMEN);
        let namen: Vec<String> = gasten
            .iter()
            .take(BEZOEK_NAMEN)
            .map(|(n, _)| n.clone())
            .collect();
        let namen = namen_zin(&namen, meer);
        tekst!(BotBezoek, namen)
    }

    /// Bot `id` fluistert `text` tegen `tegen`: niemand anders hoort het.
    fn bot_fluistert(&mut self, id: AvatarId, tegen: AvatarId, text: String) {
        let mode = ChatMode::Whisper { target: tegen };
        self.remember_chat(id, &text, mode);
        self.send_to(
            tegen,
            ServerMsg::ChatMessage {
                from: id,
                text,
                mode,
            },
        );
    }

    /// Een ober-bot brengt wat besteld is: naar je toe lopen en het je
    /// geven. `true` zolang hij daarmee bezig is.
    fn bot_bedient(&mut self, id: AvatarId, ober: bool) -> bool {
        let Some(mut b) = self.bots.get(&id).and_then(|b| b.bestelling) else {
            return false;
        };
        let doel = self.room.avatar(b.voor).map(|a| a.pos());
        let naam = self.members.get(&b.voor).map(|m| m.user.name.clone());
        let (Some(doel), Some(naam), true) = (doel, naam, ober) else {
            // Weg, of de flag ging uit.
            if let Some(bot) = self.bots.get_mut(&id) {
                bot.bestelling = None;
            }
            return false;
        };
        let Some((staat, loopt)) = self.room.avatar(id).map(|a| (a.pos(), a.is_walking())) else {
            return false;
        };
        b.onderweg += 1;
        // Eerst zegt hij dat het eraan komt, dan geeft hij het.
        let naast = (staat.x - doel.x).abs().max((staat.y - doel.y).abs()) <= 1;
        if !loopt && naast && b.onderweg > BEDENKTIJD {
            if let Some(bot) = self.bots.get_mut(&id) {
                bot.bestelling = None;
            }
            if let Some(member) = self.members.get_mut(&b.voor) {
                member.holding = Some((b.snack, Instant::now() + HOLD_TIME));
            }
            self.broadcast(&ServerMsg::AvatarHolds {
                id: b.voor,
                snack: Some(b.snack),
            });
            self.bot_kijkt(id, doel);
            let snack = b.snack.met_lidwoord();
            self.bot_zegt(id, tekst!(BotOberAlsjeblieft, snack));
            return true;
        }
        if b.onderweg > OBER_GEDULD {
            if let Some(bot) = self.bots.get_mut(&id) {
                bot.bestelling = None;
            }
            self.bot_zegt(id, tekst!(BotOberKanNiet, naam));
            return false;
        }
        if let Some(bot) = self.bots.get_mut(&id) {
            bot.bestelling = Some(b);
        }
        if !loopt && !naast {
            self.loop_naast(id, doel);
        }
        true
    }

    /// Er gebeurt iets in de plek: slapende bots worden wakker.
    fn bots_wakker(&mut self) {
        let mut wakker = Vec::new();
        for (&id, bot) in &mut self.bots {
            bot.stil = 0;
            if bot.asleep {
                bot.asleep = false;
                wakker.push((id, bot.gesture));
            }
        }
        for (id, kind) in wakker {
            self.broadcast(&ServerMsg::AvatarGesture { id, kind });
        }
    }

    /// Bot `id` draait zich naar `pos`, als hij stilstaat.
    fn bot_kijkt(&mut self, id: AvatarId, pos: TilePos) {
        let Some(avatar) = self.room.avatar(id) else {
            return;
        };
        if avatar.is_walking() || avatar.pos() == pos {
            return;
        }
        let (staat, z) = (avatar.pos(), avatar.z());
        let dir = facing(staat, pos);
        let Some(bot) = self.bots.get_mut(&id) else {
            return;
        };
        if bot.dir == dir {
            return;
        }
        bot.dir = dir;
        self.broadcast(&ServerMsg::AvatarMoves {
            moves: vec![AvatarStep {
                id,
                pos: staat,
                z,
                dir,
                rolled: false,
            }],
        });
    }

    /// `van` zwaaide: levendige bots vlakbij zwaaien terug en kijken hem
    /// aan.
    pub(super) fn bots_zien_zwaaien(&mut self, van: AvatarId) {
        if self.bots.is_empty() || !self.flags.voor_iedereen(Flag::BotGedrag) {
            return;
        }
        self.bots_wakker();
        let Some(waar) = self.room.avatar(van).map(|a| a.pos()) else {
            return;
        };
        let dichtbij = self.bots_bij(waar, false);
        for id in dichtbij {
            if let Some(bot) = self.bots.get_mut(&id)
                && bot.zwaai == 0
            {
                bot.zwaai = BEDENKTIJD;
            }
            self.bot_kijkt(id, waar);
        }
    }

    /// De bots die iemand op `waar` hoort: binnen [`OREN`] tegels, of
    /// allemaal als hij roept.
    fn bots_bij(&self, waar: TilePos, roept: bool) -> Vec<AvatarId> {
        self.bots
            .keys()
            .copied()
            .filter(|&id| {
                roept
                    || self.room.avatar(id).is_some_and(|a| {
                        let b = a.pos();
                        (waar.x - b.x).abs().max((waar.y - b.y).abs()) <= OREN
                    })
            })
            .collect()
    }

    /// Praten en lopen. `mensen`: er is iemand om naar te luisteren;
    /// `bezig`: hij danst of slaapt en blijft staan.
    fn bot_doet(&mut self, id: AvatarId, mensen: bool, bezig: bool) {
        let invullen = self.flags.voor_iedereen(Flag::BotTrefwoorden);
        let plek = self.info.name.clone();
        let aantal = self.members.len();
        let Some(paal) = self
            .bots
            .get(&id)
            .and_then(|b| self.room.furniture().get(b.item))
            .map(|i| i.pos)
        else {
            return;
        };
        let loopt = self.room.avatar(id).is_some_and(|a| a.is_walking());
        let staat = self.room.avatar(id).map(|a| a.pos());
        let Some(bot) = self.bots.get_mut(&id) else {
            return;
        };
        bot.rust = bot.rust.saturating_sub(1);
        // Wat hij straks zou zeggen.
        let mut zeg = Vec::new();
        bot.straks.retain_mut(|(over, tekst)| {
            *over = over.saturating_sub(1);
            if *over == 0 {
                zeg.push(std::mem::take(tekst));
                false
            } else {
                true
            }
        });
        // Af en toe een zin, als er iemand is om naar te luisteren.
        bot.praat = bot.praat.saturating_sub(1);
        if bot.praat == 0 {
            bot.praat = tussen(PRAAT);
            if mensen && !bot.inst.zinnen.is_empty() {
                let n = usize::from(tussen((0, bot.inst.zinnen.len() as u16)));
                let zin = &bot.inst.zinnen[n];
                zeg.push(if invullen {
                    vul_in(zin, Tekst::BotIedereen.tekst(), &plek, aantal)
                } else {
                    zin.clone()
                });
            }
        }
        // Rondlopen, of terug naar de laadpaal.
        let mut doel = None;
        if !loopt && !bezig {
            if bot.inst.rondlopen {
                bot.wandel = bot.wandel.saturating_sub(1);
                if bot.wandel == 0 {
                    bot.wandel = tussen(WANDEL);
                    doel = Some(None);
                }
            } else if staat.is_some_and(|p| p != paal) {
                doel = Some(Some(paal));
            }
        }
        for tekst in zeg {
            self.bot_zegt(id, tekst);
        }
        match doel {
            Some(Some(pos)) => {
                let _ = self.room.walk_to(id, pos);
            }
            Some(None) => self.bot_wandelt(id, paal),
            None => {}
        }
    }

    /// Een stukje lopen, naar een tegel vlak bij de laadpaal.
    fn bot_wandelt(&mut self, id: AvatarId, paal: TilePos) {
        for _ in 0..6 {
            let stap = |n: u16| n as i16 - AFSTAND;
            let span = (AFSTAND * 2 + 1) as u16;
            let doel = TilePos::new(
                paal.x + stap(tussen((0, span))),
                paal.y + stap(tussen((0, span))),
            );
            if self.room.layout().is_water(doel) || self.room.floor().height(doel).is_none() {
                continue;
            }
            if self.room.walk_to(id, doel).is_ok() {
                return;
            }
        }
    }

    fn bot_zegt(&mut self, id: AvatarId, text: String) {
        if text.is_empty() {
            return;
        }
        self.remember_chat(id, &text, ChatMode::Say);
        self.broadcast(&ServerMsg::ChatMessage {
            from: id,
            text,
            mode: ChatMode::Say,
        });
    }

    /// Iemand zei iets. Een bot die een van zijn trefwoorden hoort (vlak
    /// bij hem, met zijn naam erbij of geroepen) antwoordt daarop; noemt
    /// iemand alleen zijn naam, dan zegt hij een van zijn zinnen.
    pub(super) fn bots_horen(&mut self, from: AvatarId, text: &str, mode: ChatMode) {
        let trefwoorden = self.flags.voor_iedereen(Flag::BotTrefwoorden);
        let wie = self
            .members
            .get(&from)
            .map(|m| m.user.name.clone())
            .unwrap_or_default();
        let waar = self.room.avatar(from).map(|a| a.pos());
        let plek = self.info.name.clone();
        let aantal = self.members.len();
        let dichtbij = match waar {
            Some(waar) => self.bots_bij(waar, matches!(mode, ChatMode::Shout)),
            None => Vec::new(),
        };
        let gedrag = self.flags.voor_iedereen(Flag::BotGedrag);
        if gedrag {
            self.bots_wakker();
        }
        let besteld = self
            .flags
            .voor_iedereen(Flag::BotOber)
            .then(|| bestelling(text))
            .flatten();
        let voorraad: Vec<Snack> = self
            .items
            .values()
            .flat_map(|p| p.interaction.treats())
            .copied()
            .collect();
        // "Wie was er?" van wie mag bouwen: een portier fluistert het.
        let gever = self.members.get(&from).map(|m| m.user.id);
        let bezoek = (self.flags.voor_iedereen(Flag::BotPortier)
            && vraagt_bezoek(text)
            && gever.is_some_and(|u| self.access().may_build(u)))
        .then(|| self.bezoek_zin(gever.unwrap_or(UserId(0))));
        // Een gids: één bot wijst de weg.
        let mut gids = self
            .flags
            .voor_iedereen(Flag::BotGids)
            .then(|| self.gids_antwoord(text))
            .flatten();
        let spelleider = self.flags.voor_iedereen(Flag::BotSpelleider);
        let blokjes = self.flags.voor_iedereen(Flag::BotBlokjes);
        let speler = gever;
        let mut fluister = Vec::new();
        let mut kijken = Vec::new();
        for (id, bot) in &mut self.bots {
            // Wie meespeelt, krijgt altijd antwoord: ook zonder naam en
            // zonder dat de bot even rust.
            if spelleider && let Some(zin) = spel_hoort(bot, speler, &wie, text) {
                bot.straks.push((1, zin));
                continue;
            }
            if bot.rust > 0 {
                continue;
            }
            let genoemd = noemt(text, &bot.inst.naam);
            if spelleider
                && genoemd
                && bot.spel.is_none()
                && let Some(zin) = spel_begint(bot, text)
            {
                bot.rust = RUST;
                bot.straks.push((BEDENKTIJD, zin));
                kijken.push(*id);
                continue;
            }
            if blokjes
                && (genoemd || dichtbij.contains(id))
                && bot
                    .regel
                    .begin(&bot.inst, |als| als.hoort(text), Some(from), &wie)
            {
                bot.rust = RUST;
                kijken.push(*id);
                continue;
            }
            if let Some(zin) = bezoek.as_ref().filter(|_| genoemd && fluister.is_empty()) {
                bot.rust = RUST;
                fluister.push((*id, zin.clone()));
                kijken.push(*id);
                continue;
            }
            if (genoemd || dichtbij.contains(id))
                && bot.gids_naar.is_none()
                && let Some((zin, mat)) = gids.take()
            {
                if let Some(mat) = mat {
                    bot.gids_naar = Some((mat, 0));
                    bot.blijf = 0;
                }
                bot.rust = RUST;
                bot.straks.push((BEDENKTIJD, zin));
                kijken.push(*id);
                continue;
            }
            if let Some(snack) = besteld.filter(|_| {
                bot.inst.ober && bot.bestelling.is_none() && (genoemd || dichtbij.contains(id))
            }) {
                let naam = &wie;
                let antwoord = if voorraad.contains(&snack) {
                    bot.bestelling = Some(Bestelling {
                        voor: from,
                        snack,
                        onderweg: 0,
                    });
                    tekst!(BotOberKomt, naam)
                } else {
                    tekst!(BotOberGeenKoelkast, naam)
                };
                bot.rust = RUST;
                bot.straks.push((BEDENKTIJD, antwoord));
                kijken.push(*id);
                continue;
            }
            let op_woord = trefwoorden
                .then(|| bot.inst.antwoord_op(text))
                .flatten()
                .filter(|_| genoemd || dichtbij.contains(id));
            let antwoord = match op_woord {
                Some(antwoord) => vul_in(antwoord, &wie, &plek, aantal),
                None if !genoemd => continue,
                None if bot.inst.zinnen.is_empty() => {
                    let naam = &bot.inst.naam;
                    tekst!(BotIkBen, naam)
                }
                None => {
                    let n = usize::from(tussen((0, bot.inst.zinnen.len() as u16)));
                    let zin = &bot.inst.zinnen[n];
                    if trefwoorden {
                        vul_in(zin, &wie, &plek, aantal)
                    } else {
                        zin.clone()
                    }
                }
            };
            bot.rust = RUST;
            bot.straks.push((BEDENKTIJD, antwoord));
            kijken.push(*id);
        }
        for (id, zin) in fluister {
            self.bot_fluistert(id, from, zin);
        }
        if let Some(waar) = waar.filter(|_| gedrag) {
            for id in kijken {
                self.bot_kijkt(id, waar);
            }
        }
    }

    /// `naam` kwam binnen: bots die groeten, zeggen hallo. Een portier
    /// kijkt eerst of hij je kent (in de volgende tick).
    pub(super) fn bots_groeten(&mut self, user: UserId, naam: &str) {
        if self.flags.voor_iedereen(Flag::BotGedrag) {
            self.bots_wakker();
        }
        // Een portier onthoudt alleen wie er kwam terwijl er een bot stond:
        // anders hield elke plek bij wie er langskwam, en vertelde een bot
        // die je later neerzet wie er vóór hem was.
        if self.flags.voor_iedereen(Flag::BotPortier)
            && self.flags.voor_iedereen(Flag::Bots)
            && !self.bots.is_empty()
        {
            self.portier.nieuw.push((user, naam.to_owned()));
            return;
        }
        for bot in self.bots.values_mut() {
            if bot.inst.groeten {
                bot.straks.push((BEDENKTIJD, tekst!(BotGroet, naam)));
            }
        }
    }

    /// Of `avatar` hier mag bouwen, en dus bots mag instellen.
    fn mag_bot_instellen(&self, avatar: AvatarId) -> bool {
        self.members
            .get(&avatar)
            .is_some_and(|m| self.access().may_build(m.user.id))
    }

    /// Dubbelklik op een laadpaal: wie mag bouwen, krijgt de instellingen
    /// van de bot.
    pub(super) fn bot_openen(&mut self, avatar: AvatarId, item: u64) {
        if !self.mag_bot_instellen(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::BotAlleenBouwers.tekst().to_owned(),
            );
            return;
        }
        let instellingen = match self.bot_bij(item).and_then(|id| self.bots.get(&id)) {
            Some(bot) => bot.inst.clone(),
            None => {
                let def = self.items.get(&item).map_or("", |p| p.def.as_str());
                standaard(split_colour(def).0)
            }
        };
        self.send_to(avatar, ServerMsg::BotInstellingen { item, instellingen });
    }

    /// Bewaart wat de eigenaar instelde; de sessie schoonde het al op en
    /// haalde het door het woordfilter.
    pub(super) async fn bot_bewaar(
        &mut self,
        avatar: AvatarId,
        item: u64,
        mut inst: BotInstellingen,
        mag: super::BotFlags,
    ) {
        if !self.mag_bot_instellen(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::BotAlleenBouwers.tekst().to_owned(),
            );
            return;
        }
        if self.items.get(&item).map(|p| p.interaction) != Some(Interaction::Bot) {
            return;
        }
        // Met een flag uit blijft wat hij al kon.
        let oud = match self.bot_bij(item).and_then(|id| self.bots.get(&id)) {
            Some(bot) => bot.inst.clone(),
            None => {
                let def = self.items.get(&item).map_or("", |p| p.def.as_str());
                standaard(split_colour(def).0)
            }
        };
        if !mag.trefwoorden {
            inst.antwoorden = oud.antwoorden;
        }
        if !mag.ober {
            inst.ober = oud.ober;
        }
        if !mag.spelleider {
            inst.vragen = oud.vragen;
        }
        if !mag.blokjes {
            inst.regels = oud.regels;
        }
        // Wie hier gedempt is, praat ook niet via een bot.
        let user = self.members.get(&avatar).map(|m| m.user.id);
        if let Some(minutes) = user.and_then(|u| self.muted_minutes(u)) {
            self.send_error(avatar, ErrorCode::Muted, tekst!(BotGedempt, minutes));
            return;
        }
        if let Some(db) = &self.store
            && let Some(door) = user
            && let Err(err) = db.bewaar_bot(item, &inst, door).await
        {
            tracing::error!(room_id = %self.info.id, %err, "bot bewaren mislukt");
            return;
        }
        if let Some(id) = self.bot_bij(item) {
            let andere_naam = self.bots.get(&id).is_some_and(|b| b.inst.naam != inst.naam);
            if let Some(bot) = self.bots.get_mut(&id) {
                bot.inst = inst.clone();
            }
            if andere_naam {
                // Een nieuwe naam: zo ziet iedereen hem meteen.
                self.broadcast(&ServerMsg::AvatarLeft { id });
                if let Some(avatar) = self.bot_state(id) {
                    self.broadcast(&ServerMsg::AvatarJoined { avatar });
                }
            }
        }
        self.send_to(
            avatar,
            ServerMsg::BotInstellingen {
                item,
                instellingen: inst,
            },
        );
    }

    /// Alle bots, voor wie binnenkomt.
    pub(super) fn bot_states(&self) -> Vec<AvatarState> {
        self.bots
            .keys()
            .filter_map(|&id| self.bot_state(id))
            .collect()
    }
}

/// De bots van een plek, op avatar.
pub(super) type Bots = BTreeMap<AvatarId, BotInPlek>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_bot_hoort_zijn_naam() {
        assert!(noemt("hoi Bram!", "bram"));
        assert!(noemt("BRAM, kom eens", "Bram"));
        assert!(!noemt("brambessen", "bram"));
        assert!(!noemt("hallo", ""));
    }

    #[test]
    fn een_gids_verstaat_de_vraag() {
        let w = woorden("Waar is de Quiz?");
        assert!(vraagt_weg(&w));
        assert!(gaat_over(&w, pixelplein_protocol::QUIZ_ID, "De Quiz"));
        assert!(!gaat_over(&w, plein::PARK_ID, "Het Stadspark"));
        let w = woorden("hoe kom ik bij het zwembad");
        assert!(vraagt_weg(&w));
        assert!(gaat_over(&w, plein::ZWEMBAD_ID, "Buitenbad De Plons"));
        assert!(vraagt_druk(&woorden("waar is het druk?")));
        assert!(!vraagt_druk(&woorden("ik heb het druk")));
        assert!(!vraagt_weg(&woorden("de quiz is leuk")));
    }

    #[test]
    fn de_vraag_wie_er_was() {
        assert!(vraagt_bezoek("Jeeves, wie was er vandaag?"));
        assert!(vraagt_bezoek("wie waren er"));
        assert!(vraagt_bezoek("bezoek?"));
        assert!(!vraagt_bezoek("wie is er nu"));
        assert_eq!(namen_zin(&["Noor".into(), "Sem".into()], 0), "Noor, Sem");
        assert_eq!(namen_zin(&["Noor".into()], 4), "Noor en 4 anderen");
    }

    #[test]
    fn een_zin_invullen() {
        assert_eq!(
            vul_in(
                "Hoi {naam}, welkom in {plek}! We zijn met {aantal}.",
                "Noor",
                "Het Kopje",
                3
            ),
            "Hoi Noor, welkom in Het Kopje! We zijn met 3."
        );
        assert_eq!(vul_in("Gewoon een zin", "Noor", "x", 1), "Gewoon een zin");
    }

    #[test]
    fn elke_soort_heeft_eigen_zinnen() {
        let plein = standaard("pleinbot");
        let butler = standaard("butlerbot");
        assert!(plein.rondlopen && !butler.rondlopen);
        assert_ne!(plein.naam, butler.naam);
        assert_eq!(plein.zinnen.len(), 3);
        assert_eq!(plein.opgeschoond().as_ref(), Some(&plein));
        assert_eq!(butler.opgeschoond().as_ref(), Some(&butler));
    }
}
