//! Huisdieren in een plek: het dier van een speler komt met die speler
//! binnen, loopt achter hem aan, gaat soms zitten of liggen of snuffelt een
//! stukje rond, en doet wat de baas zegt (als het wil). Iedereen kan het
//! aaien. Honger, energie en ervaring staan in [`crate::dier`].

use std::collections::VecDeque;

use pixelplein_protocol::dier::{Commando, DierActie, DierStap, DierState};
use pixelplein_protocol::{AvatarId, ErrorCode, ServerMsg, TilePos};
use pixelplein_tekst::{Tekst, tekst};
use pixelplein_world::{Terrain, can_step, find_path};

use super::{RoomActor, facing};
use crate::db::unix_now;
use crate::dier::{DierRij, Gehoor};

/// Tikken (van een halve seconde) dat een dier stilstaat voor het iets
/// gaat doen: zitten, liggen of een stukje rondsnuffelen.
const STIL_TIKKEN: u16 = 14;
/// Zo ver snuffelt een dier rond, in tegels van waar het staat.
const SNUFFEL: i16 = 2;

/// Een dier in de plek.
pub(super) struct DierInPlek {
    pub rij: DierRij,
    pub baas: AvatarId,
    pub baas_naam: String,
    pub pos: TilePos,
    pub z: i16,
    pub dir: pixelplein_protocol::Direction,
    route: VecDeque<TilePos>,
    /// Loopt achter de baas aan; na "blijf" niet.
    volgt: bool,
    pose: Option<DierActie>,
    stil: u16,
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
            self.dier_gaat(oud);
        }
        let pos = pixelplein_world::neighbours(&self.room.floor(), bij)
            .find(|&p| self.dier_hoogte(p).is_some())
            .unwrap_or(bij);
        let z = self.dier_hoogte(pos).unwrap_or(0);
        let dier = DierInPlek {
            rij,
            baas: avatar,
            baas_naam,
            pos,
            z,
            dir: facing(pos, bij),
            route: VecDeque::new(),
            volgt: true,
            pose: None,
            stil: 0,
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
            .filter(|(_, d)| d.baas == avatar)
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
        for id in verkeerd {
            let baas = self.dieren.get(&id).map(|d| d.baas);
            let bij = baas.and_then(|b| self.room.avatar(b)).map(|a| a.pos());
            let z = bij.and_then(|p| self.dier_hoogte(p));
            if let (Some(dier), Some(bij)) = (self.dieren.get_mut(&id), bij) {
                dier.pos = bij;
                dier.z = z.unwrap_or(0);
                dier.route.clear();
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
            let Some(baas_pos) = self
                .dieren
                .get(&id)
                .and_then(|d| self.room.avatar(d.baas))
                .map(|a| a.pos())
            else {
                continue;
            };
            let water = |p: TilePos| self.room.layout().is_water(p);
            let floor = self.room.floor();
            let Some(dier) = self.dieren.get_mut(&id) else {
                continue;
            };
            if dier.volgt && afstand(dier.pos, baas_pos) > 1 {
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
                // Een stukje rondsnuffelen, niet te ver van de baas.
                let dx = i16::try_from(worp(5)).unwrap_or(2) - SNUFFEL;
                let dy = i16::try_from(worp(5)).unwrap_or(2) - SNUFFEL;
                let doel = dier
                    .pos
                    .offset(dx, dy)
                    .filter(|&p| p != baas_pos && afstand(p, baas_pos) <= SNUFFEL && !water(p));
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
        if self.dieren.get(&id).is_some_and(|d| d.baas == avatar) {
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
        match gehoor {
            Gehoor::Doet => {
                dier.stil = 0;
                match commando {
                    Commando::Kom => {
                        dier.volgt = true;
                        if dier.pose.take().is_some() {
                            actie = Some(None);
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
            .filter(|d| d.baas == avatar)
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

    /// `avatar` voert het eigen dier `id`.
    pub(super) async fn dier_voeren(&mut self, avatar: AvatarId, id: u64) {
        if !self.eigen_dier(avatar, id) {
            return;
        }
        let now = unix_now();
        let Some(dier) = self.dieren.get_mut(&id) else {
            return;
        };
        if !dier.rij.toestand.wil_eten(now) {
            let text = tekst!(DierGeenHonger, name = dier.rij.naam);
            self.send_to(avatar, ServerMsg::Notice { text });
            return;
        }
        dier.rij.toestand.voer(now);
        dier.stil = 0;
        self.broadcast(&ServerMsg::DierDoes {
            id,
            actie: Some(DierActie::Eet),
        });
        self.dier_bewaren(id, now).await;
    }

    /// Bewaart hoe het met dier `id` gaat en vertelt het de baas.
    async fn dier_bewaren(&mut self, id: u64, now: i64) {
        let Some((baas, rij)) = self.dieren.get(&id).map(|d| (d.baas, d.rij.clone())) else {
            return;
        };
        if let Err(err) = self.db.bewaar_dier(id, &rij.toestand).await {
            tracing::error!(%err, dier = id, "dier bewaren mislukt");
        }
        let mut dier = rij.huisdier(now);
        dier.mee = true;
        self.send_to(baas, ServerMsg::DierUpdated { dier });
    }
}
