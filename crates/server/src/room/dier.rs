//! Huisdieren in een plek: het dier van een speler komt met die speler
//! binnen, loopt achter hem aan, gaat soms zitten of liggen of snuffelt een
//! stukje rond, en doet wat de baas zegt (als het wil). Iedereen kan het
//! aaien. Een dier kan ook in een plek van zijn baas wonen: dan loopt het
//! daar rond bij zijn eigen tegel, ook als de baas er niet is. Honger,
//! energie en ervaring staan in [`crate::dier`].

use std::collections::VecDeque;

use pixelplein_protocol::dier::MAX_DIEREN_IN_PLEK;
use pixelplein_protocol::dier::{Commando, DierActie, DierStap, DierState, Voer};
use pixelplein_protocol::{AvatarId, ErrorCode, Flag, RoomId, ServerMsg, TilePos};
use pixelplein_tekst::{Tekst, tekst};
use pixelplein_world::{Terrain, can_step, find_path};

use super::{RoomActor, facing};
use crate::db::unix_now;
use crate::dier::{DierRij, Gehoor, ZetDierFout};

/// Tikken (van een halve seconde) dat een dier stilstaat voor het iets
/// gaat doen: zitten, liggen of een stukje rondsnuffelen.
const STIL_TIKKEN: u16 = 14;
/// Zo ver snuffelt een dier rond, in tegels van waar het staat.
const SNUFFEL: i16 = 2;
/// Zo ver loopt een dier dat in de plek woont van zijn eigen tegel.
const THUIS_RONDJE: i16 = 3;

/// Een dier in de plek.
pub(super) struct DierInPlek {
    pub rij: DierRij,
    /// De baas die het meeneemt; `None` voor een dier dat hier woont.
    pub baas: Option<AvatarId>,
    pub baas_naam: String,
    pub pos: TilePos,
    pub z: i16,
    pub dir: pixelplein_protocol::Direction,
    route: VecDeque<TilePos>,
    /// Loopt achter de baas aan; na "blijf" niet.
    volgt: bool,
    pose: Option<DierActie>,
    stil: u16,
    /// Wie erop rijdt: dan staat het waar de rijder staat.
    rijder: Option<AvatarId>,
}

impl DierInPlek {
    fn state(&self) -> DierState {
        DierState {
            id: self.rij.id,
            baas: self.rij.baas,
            baas_naam: self.baas_naam.clone(),
            naam: self.rij.naam.clone(),
            look: self.rij.look,
            niveau: self.rij.toestand.niveau(),
            pos: self.pos,
            z: self.z,
            dir: self.dir,
            pose: self.pose,
            rijder: self.rijder,
        }
    }
}

fn afstand(a: TilePos, b: TilePos) -> i16 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// Een willekeurig getal onder `n`.
fn worp(n: u16) -> u16 {
    let mut bytes = [0u8; 2];
    if getrandom::fill(&mut bytes).is_err() || n == 0 {
        return 0;
    }
    u16::from_le_bytes(bytes) % n
}

impl RoomActor {
    /// Waar een dier op `pos` kan staan, en hoe hoog: vloer zonder water.
    fn dier_hoogte(&self, pos: TilePos) -> Option<i16> {
        if self.room.layout().is_water(pos) {
            return None;
        }
        self.room.floor().height(pos)
    }

    /// Het dier van `avatar` komt de plek in, naast de baas.
    pub(super) fn dier_komt(&mut self, avatar: AvatarId, rij: DierRij) {
        let Some(member) = self.members.get(&avatar) else {
            return;
        };
        let baas_naam = member.user.name.clone();
        let Some(bij) = self.room.avatar(avatar).map(|a| a.pos()) else {
            return;
        };
        self.dier_gaat(avatar);
        // Een dier heeft één baas: komt het via een andere sessie binnen,
        // dan gaat het daar weg.
        if let Some(oud) = self.dieren.get(&rij.id).map(|d| d.baas) {
            match oud {
                Some(oud) => self.dier_gaat(oud),
                None => self.dier_weg(rij.id),
            }
        }
        let pos = pixelplein_world::neighbours(&self.room.floor(), bij)
            .find(|&p| self.dier_hoogte(p).is_some())
            .unwrap_or(bij);
        let z = self.dier_hoogte(pos).unwrap_or(0);
        let dier = DierInPlek {
            rij,
            baas: Some(avatar),
            baas_naam,
            pos,
            z,
            dir: facing(pos, bij),
            route: VecDeque::new(),
            volgt: true,
            pose: None,
            stil: 0,
            rijder: None,
        };
        let state = dier.state();
        self.dieren.insert(dier.rij.id, dier);
        self.broadcast(&ServerMsg::DierJoined { dier: state });
    }

    /// Het dier van `avatar` gaat weg, als het er is.
    pub(super) fn dier_gaat(&mut self, avatar: AvatarId) {
        let weg: Vec<u64> = self
            .dieren
            .iter()
            .filter(|(_, d)| d.baas == Some(avatar))
            .map(|(&id, _)| id)
            .collect();
        for id in weg {
            self.dieren.remove(&id);
            self.broadcast(&ServerMsg::DierLeft { id });
        }
    }

    /// Alle dieren voor wie net binnenkwam. Een dier op een tegel die er
    /// niet meer is (een nieuwe plattegrond), gaat eerst naar de baas.
    pub(super) fn send_dieren(&mut self, to: AvatarId) {
        let verkeerd: Vec<u64> = self
            .dieren
            .iter()
            .filter(|(_, d)| self.dier_hoogte(d.pos).is_none())
            .map(|(&id, _)| id)
            .collect();
        let deur = self.room.layout().door();
        for id in verkeerd {
            let baas = self.dieren.get(&id).and_then(|d| d.baas);
            let bij = match baas {
                Some(b) => self.room.avatar(b).map(|a| a.pos()),
                // Wie hier woont, begint opnieuw bij de deur.
                None => Some(deur),
            };
            let z = bij.and_then(|p| self.dier_hoogte(p));
            if let (Some(dier), Some(bij)) = (self.dieren.get_mut(&id), bij) {
                dier.pos = bij;
                dier.z = z.unwrap_or(0);
                dier.route.clear();
                if let Some(thuis) = dier.rij.plek.as_mut() {
                    thuis.pos = bij;
                }
            }
        }
        let states: Vec<DierState> = self.dieren.values().map(DierInPlek::state).collect();
        for dier in states {
            self.send_to(to, ServerMsg::DierJoined { dier });
        }
    }

    /// Eén tik voor alle dieren: achter de baas aan, of iets doen.
    pub(super) fn dieren_tick(&mut self) {
        let mut stappen = Vec::new();
        let mut acties = Vec::new();
        let ids: Vec<u64> = self.dieren.keys().copied().collect();
        for id in ids {
            let Some(dier) = self.dieren.get(&id) else {
                continue;
            };
            // Een bereden paard staat waar de rijder staat (de clients
            // tekenen het onder de rijder); in het water stapt die af.
            if let Some(rijder) = dier.rijder {
                let Some((pos, z)) = self.room.avatar(rijder).map(|a| (a.pos(), a.z())) else {
                    continue;
                };
                if self.room.layout().is_water(pos) {
                    self.afstappen(id);
                    continue;
                }
                if let Some(dier) = self.dieren.get_mut(&id) {
                    if dier.pos != pos {
                        dier.dir = facing(dier.pos, pos);
                    }
                    dier.pos = pos;
                    dier.z = z;
                    dier.route.clear();
                }
                continue;
            }
            // Achter de baas aan; wie hier woont, blijft bij zijn tegel.
            let (anker, volgen) = match dier.baas {
                Some(baas) => match self.room.avatar(baas) {
                    Some(a) => (a.pos(), true),
                    None => continue,
                },
                None => (dier.rij.plek.as_ref().map_or(dier.pos, |t| t.pos), false),
            };
            let baas_pos = anker;
            let water = |p: TilePos| self.room.layout().is_water(p);
            let floor = self.room.floor();
            let Some(dier) = self.dieren.get_mut(&id) else {
                continue;
            };
            if volgen && dier.volgt && afstand(dier.pos, baas_pos) > 1 {
                let goed = dier
                    .route
                    .back()
                    .is_some_and(|&doel| afstand(doel, baas_pos) <= 1);
                if !goed {
                    let mut route =
                        find_path(&floor, dier.pos, baas_pos, water).unwrap_or_default();
                    // Niet bovenop de baas: ernaast is genoeg.
                    route.pop();
                    dier.route = route.into();
                }
                if dier.pose.take().is_some() {
                    acties.push((id, None));
                }
            }
            if let Some(next) = dier.route.pop_front() {
                dier.stil = 0;
                match floor.height(next) {
                    Some(z) if can_step(&floor, dier.pos, next) && !water(next) => {
                        dier.dir = facing(dier.pos, next);
                        dier.pos = next;
                        dier.z = z;
                        stappen.push(DierStap {
                            id,
                            pos: next,
                            z,
                            dir: dier.dir,
                        });
                    }
                    _ => dier.route.clear(),
                }
                continue;
            }
            dier.stil += 1;
            if dier.stil < STIL_TIKKEN + worp(STIL_TIKKEN) {
                continue;
            }
            dier.stil = 0;
            let keus = worp(100);
            if keus < 30 && dier.pose.is_none() {
                dier.pose = Some(DierActie::Zit);
                acties.push((id, dier.pose));
            } else if keus < 45 && dier.pose != Some(DierActie::Slaap) {
                let moe = dier.rij.toestand.energie(unix_now()) < 50;
                dier.pose = Some(if moe {
                    DierActie::Slaap
                } else {
                    DierActie::Lig
                });
                acties.push((id, dier.pose));
            } else if dier.volgt && keus >= 60 {
                // Een stukje rondsnuffelen, niet te ver van de baas of van
                // de eigen tegel.
                let ver = if volgen { SNUFFEL } else { THUIS_RONDJE };
                let dx = i16::try_from(worp(5)).unwrap_or(2) - SNUFFEL;
                let dy = i16::try_from(worp(5)).unwrap_or(2) - SNUFFEL;
                let doel = dier.pos.offset(dx, dy).filter(|&p| {
                    (!volgen || p != baas_pos) && afstand(p, baas_pos) <= ver && !water(p)
                });
                if let Some(route) = doel.and_then(|d| find_path(&floor, dier.pos, d, water)) {
                    dier.route = route.into();
                    if dier.pose.take().is_some() {
                        acties.push((id, None));
                    }
                }
            }
        }
        for (id, actie) in acties {
            self.broadcast(&ServerMsg::DierDoes { id, actie });
        }
        if !stappen.is_empty() {
            self.broadcast(&ServerMsg::DierMoves { stappen });
        }
    }

    /// Het dier `id` van `avatar`, als het van `avatar` is; zegt het als
    /// dat niet zo is.
    fn eigen_dier(&mut self, avatar: AvatarId, id: u64) -> bool {
        let user = self.members.get(&avatar).map(|m| m.user.id);
        if self
            .dieren
            .get(&id)
            .is_some_and(|d| Some(d.rij.baas) == user)
        {
            return true;
        }
        self.send_error(
            avatar,
            ErrorCode::CannotUse,
            Tekst::DierNietVanJou.tekst().to_owned(),
        );
        false
    }

    /// `avatar` geeft het eigen dier `id` een commando.
    pub(super) async fn dier_commando(&mut self, avatar: AvatarId, id: u64, commando: Commando) {
        if !self.eigen_dier(avatar, id) {
            return;
        }
        // Een paard waar je op zit, loopt al waar jij loopt.
        if self.dieren.get(&id).is_some_and(|d| d.rijder.is_some()) {
            return;
        }
        let now = unix_now();
        let worp = u8::try_from(worp(100)).unwrap_or(0);
        let Some(dier) = self.dieren.get_mut(&id) else {
            return;
        };
        let niveau = dier.rij.toestand.niveau();
        let naam = dier.rij.naam.clone();
        let gehoor = dier.rij.toestand.hoor(commando, now, worp);
        let mut actie = None;
        let mut notice = None;
        let mut kom_naar = false;
        match gehoor {
            Gehoor::Doet => {
                dier.stil = 0;
                match commando {
                    Commando::Kom => {
                        dier.volgt = true;
                        if dier.pose.take().is_some() {
                            actie = Some(None);
                        }
                        // Wie hier woont, komt één keer naar je toe.
                        if dier.baas.is_none() {
                            kom_naar = true;
                        }
                    }
                    Commando::Blijf => {
                        dier.volgt = false;
                        dier.route.clear();
                    }
                    _ => {}
                }
                if let Some(a) = commando.actie() {
                    if a.is_lasting() {
                        dier.route.clear();
                        dier.pose = Some(a);
                    }
                    actie = Some(Some(a));
                }
                let nu = dier.rij.toestand.niveau();
                if nu > niveau {
                    notice = Some(tekst!(DierNiveauOmhoog, name = naam, niveau = nu));
                }
            }
            Gehoor::Weigert => actie = Some(Some(DierActie::Nee)),
            Gehoor::Honger => {
                actie = Some(Some(DierActie::Nee));
                notice = Some(tekst!(DierHeeftHonger, name = naam));
            }
            Gehoor::Moe => {
                actie = Some(Some(DierActie::Nee));
                notice = Some(tekst!(DierIsMoe, name = naam));
            }
        }
        if let Some(actie) = actie {
            self.broadcast(&ServerMsg::DierDoes { id, actie });
        }
        if kom_naar {
            self.dier_kom_naar(id, avatar);
        }
        if let Some(text) = notice {
            self.send_to(avatar, ServerMsg::Notice { text });
        }
        if gehoor == Gehoor::Doet {
            self.dier_bewaren(id, now).await;
        }
    }

    /// Wat `avatar` zei, als het een commando is voor het eigen dier.
    pub(super) async fn dier_hoort(&mut self, avatar: AvatarId, text: &str) {
        if !self
            .flags
            .voor_iedereen(pixelplein_protocol::Flag::Huisdieren)
        {
            return;
        }
        let commando = self
            .dieren
            .values()
            .filter(|d| {
                d.baas == Some(avatar)
                    || (d.baas.is_none()
                        && self.members.get(&avatar).map(|m| m.user.id) == Some(d.rij.baas))
            })
            .find_map(|d| Commando::uit_chat(&d.rij.naam, text).map(|c| (d.rij.id, c)));
        if let Some((id, commando)) = commando {
            self.dier_commando(avatar, id, commando).await;
        }
    }

    /// `avatar` aait dier `id`.
    pub(super) fn dier_aaien(&mut self, avatar: AvatarId, id: u64) {
        if !self.members.contains_key(&avatar) || !self.dieren.contains_key(&id) {
            return;
        }
        if let Some(dier) = self.dieren.get_mut(&id) {
            dier.stil = 0;
        }
        self.broadcast(&ServerMsg::DierDoes {
            id,
            actie: Some(DierActie::Blij),
        });
    }

    /// `avatar` stapt op het eigen paard `id`, of met `None` van het
    /// paard waar het op zit.
    pub(super) fn dier_rijden(&mut self, avatar: AvatarId, id: Option<u64>) {
        let Some(id) = id else {
            let bereden: Vec<u64> = self
                .dieren
                .iter()
                .filter(|(_, d)| d.rijder == Some(avatar))
                .map(|(&id, _)| id)
                .collect();
            for id in bereden {
                self.afstappen(id);
            }
            return;
        };
        if !self.eigen_dier(avatar, id) {
            return;
        }
        let Some(dier) = self.dieren.get(&id) else {
            return;
        };
        let melding = if !dier.rij.look.soort.rijdbaar() {
            Some(Tekst::AlleenPaardRijden.tekst().to_owned())
        } else if dier.baas != Some(avatar) {
            Some(tekst!(PaardEerstMee, name = dier.rij.naam))
        } else {
            None
        };
        if let Some(text) = melding {
            self.send_error(avatar, ErrorCode::CannotUse, text);
            return;
        }
        let Some((pos, z)) = self.room.avatar(avatar).map(|a| (a.pos(), a.z())) else {
            return;
        };
        if self.room.layout().is_water(pos) {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::PaardGeenWater.tekst().to_owned(),
            );
            return;
        }
        let Some(dier) = self.dieren.get_mut(&id) else {
            return;
        };
        let dir = dier.dir;
        dier.pos = pos;
        dier.z = z;
        dier.route.clear();
        dier.pose = None;
        dier.volgt = true;
        dier.rijder = Some(avatar);
        self.broadcast(&ServerMsg::DierMoves {
            stappen: vec![DierStap { id, pos, z, dir }],
        });
        self.broadcast(&ServerMsg::DierRijder {
            id,
            rijder: Some(avatar),
        });
    }

    /// Wie op dier `id` rijdt, stapt af; het paard blijft staan.
    fn afstappen(&mut self, id: u64) {
        let Some(dier) = self.dieren.get_mut(&id) else {
            return;
        };
        if dier.rijder.take().is_none() {
            return;
        }
        let stap = DierStap {
            id,
            pos: dier.pos,
            z: dier.z,
            dir: dier.dir,
        };
        self.broadcast(&ServerMsg::DierRijder { id, rijder: None });
        self.broadcast(&ServerMsg::DierMoves {
            stappen: vec![stap],
        });
    }

    /// `avatar` voert het eigen dier `id` met `voer`; met `betalen` kost
    /// dat een portie uit de voerbak van de baas.
    pub(super) async fn dier_voeren(
        &mut self,
        avatar: AvatarId,
        id: u64,
        voer: Voer,
        betalen: bool,
    ) {
        if !self.eigen_dier(avatar, id) {
            return;
        }
        let now = unix_now();
        let Some((naam, baas, wil, niveau)) = self.dieren.get(&id).map(|d| {
            (
                d.rij.naam.clone(),
                d.rij.baas,
                d.rij.toestand.wil(now, voer),
                d.rij.toestand.niveau(),
            )
        }) else {
            return;
        };
        if !wil {
            let text = tekst!(DierGeenHonger, name = naam);
            self.send_to(avatar, ServerMsg::Notice { text });
            return;
        }
        if betalen {
            match self.db.eet_voer(baas, voer).await {
                Ok(Some(voerbak)) => self.send_to(avatar, ServerMsg::Voerbak { voerbak }),
                Ok(None) => {
                    let text = match voer {
                        Voer::Brokjes => Tekst::GeenBrokjes,
                        Voer::Lekkernij => Tekst::GeenLekkernij,
                    }
                    .tekst()
                    .to_owned();
                    self.send_to(avatar, ServerMsg::Notice { text });
                    return;
                }
                Err(err) => {
                    tracing::error!(%err, dier = id, "voer pakken mislukt");
                    return;
                }
            }
        }
        let Some(dier) = self.dieren.get_mut(&id) else {
            return;
        };
        dier.rij.toestand.eet(now, voer);
        dier.stil = 0;
        let nu = dier.rij.toestand.niveau();
        self.broadcast(&ServerMsg::DierDoes {
            id,
            actie: Some(DierActie::Eet),
        });
        if nu > niveau {
            let text = tekst!(DierNiveauOmhoog, name = naam, niveau = nu);
            self.send_to(avatar, ServerMsg::Notice { text });
        }
        self.dier_bewaren(id, now).await;
    }

    /// Bewaart hoe het met dier `id` gaat en vertelt het de baas.
    async fn dier_bewaren(&mut self, id: u64, now: i64) {
        let Some((mee, rij)) = self
            .dieren
            .get(&id)
            .map(|d| (d.baas.is_some(), d.rij.clone()))
        else {
            return;
        };
        if let Err(err) = self.db.bewaar_dier(id, &rij.toestand).await {
            tracing::error!(%err, dier = id, "dier bewaren mislukt");
        }
        let mut dier = rij.huisdier(now);
        dier.mee = mee;
        let baas: Vec<AvatarId> = self
            .members
            .iter()
            .filter(|(_, m)| m.user.id == rij.baas)
            .map(|(&a, _)| a)
            .collect();
        for avatar in baas {
            self.send_to(avatar, ServerMsg::DierUpdated { dier: dier.clone() });
        }
    }

    /// Wie hier woont, komt naar `avatar` toe.
    fn dier_kom_naar(&mut self, id: u64, avatar: AvatarId) {
        let Some(bij) = self.room.avatar(avatar).map(|a| a.pos()) else {
            return;
        };
        let water = |p: TilePos| self.room.layout().is_water(p);
        let floor = self.room.floor();
        if let Some(dier) = self.dieren.get_mut(&id) {
            let mut route = find_path(&floor, dier.pos, bij, water).unwrap_or_default();
            route.pop();
            dier.route = route.into();
        }
    }

    /// De dieren die hier wonen, bij het starten van de plek.
    pub(super) async fn load_dieren(&mut self) {
        if self.store.is_none() || !self.flags.voor_iedereen(Flag::Huisdieren) {
            return;
        }
        let dieren = match self.db.dieren_in_plek(self.info.id).await {
            Ok(dieren) => dieren,
            Err(err) => {
                tracing::error!(%err, room_id = %self.info.id, "dieren laden mislukt");
                return;
            }
        };
        for (rij, baas_naam) in dieren.into_iter().take(MAX_DIEREN_IN_PLEK) {
            self.dier_woont(rij, baas_naam);
        }
    }

    /// Een dier woont hier: het staat op zijn eigen tegel (of bij de deur
    /// als die er niet meer is).
    fn dier_woont(&mut self, rij: DierRij, baas_naam: String) {
        let thuis = rij.plek.as_ref().map(|t| t.pos);
        let pos = thuis
            .filter(|&p| self.dier_hoogte(p).is_some())
            .unwrap_or_else(|| self.room.layout().door());
        let z = self.dier_hoogte(pos).unwrap_or(0);
        let mut rij = rij;
        if let Some(t) = rij.plek.as_mut() {
            t.pos = pos;
        }
        let dier = DierInPlek {
            rij,
            baas: None,
            baas_naam,
            pos,
            z,
            dir: pixelplein_protocol::Direction::SouthEast,
            route: VecDeque::new(),
            volgt: true,
            pose: None,
            stil: 0,
            rijder: None,
        };
        let state = dier.state();
        self.dieren.insert(dier.rij.id, dier);
        self.broadcast(&ServerMsg::DierJoined { dier: state });
    }

    /// Dier `id` woont hier niet meer (de baas nam het mee).
    pub(super) fn dier_weg(&mut self, id: u64) {
        if self.dieren.get(&id).is_some_and(|d| d.baas.is_none()) {
            self.dieren.remove(&id);
            self.broadcast(&ServerMsg::DierLeft { id });
        }
    }

    /// `avatar` laat het eigen dier `id` hier wonen, waar het staat of
    /// naast de baas. Het antwoord is de plek waar het eerst woonde, of
    /// `None` als het niet lukte.
    pub(super) async fn dier_zetten(
        &mut self,
        avatar: AvatarId,
        id: u64,
    ) -> Option<Option<RoomId>> {
        let user = self.members.get(&avatar).map(|m| m.user.clone())?;
        if self.store.is_none() || !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::DierAlleenEigenPlek.tekst().to_owned(),
            );
            return None;
        }
        let bij = self.room.avatar(avatar).map(|a| a.pos())?;
        let pos = match self.dieren.get(&id) {
            Some(d) => d.pos,
            None => pixelplein_world::neighbours(&self.room.floor(), bij)
                .find(|&p| self.dier_hoogte(p).is_some())
                .unwrap_or(bij),
        };
        let (rij, woonde) = match self.db.zet_dier_neer(user.id, id, self.info.id, pos).await {
            Ok(Ok(antwoord)) => antwoord,
            Ok(Err(fout)) => {
                let text = match fout {
                    ZetDierFout::NietVanJou => Tekst::DierBestaatNiet.tekst().to_owned(),
                    ZetDierFout::PlekVol => {
                        tekst!(DierPlekVol, max = MAX_DIEREN_IN_PLEK)
                    }
                };
                self.send_error(avatar, ErrorCode::CannotUse, text);
                return None;
            }
            Err(err) => {
                tracing::error!(%err, dier = id, "dier neerzetten mislukt");
                return None;
            }
        };
        self.afstappen(id);
        match self.dieren.get_mut(&id) {
            // Het liep al mee: nu woont het hier, waar het staat.
            Some(dier) => {
                dier.baas = None;
                dier.rij = rij;
                dier.route.clear();
            }
            None => self.dier_woont(rij, user.name.clone()),
        }
        let naam = self
            .dieren
            .get(&id)
            .map(|d| d.rij.naam.clone())
            .unwrap_or_default();
        self.send_to(
            avatar,
            ServerMsg::Notice {
                text: tekst!(DierWoontHier, name = naam),
            },
        );
        Some(woonde)
    }
}
