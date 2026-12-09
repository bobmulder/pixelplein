//! Wat een sessie doet voor huisdieren: kopen, de eigen dieren laten zien,
//! een dier meenemen of thuislaten, en commando's, aaien en voeren
//! doorgeven aan de plek. Het meegenomen dier komt met de speler mee elke
//! plek in.

use std::time::Instant;

use pixelplein_protocol::dier::{Commando, DierLook, MAX_VOER, Voer, clean_naam};
use pixelplein_protocol::{ErrorCode, Flag, OpdrachtKind, RoomId, ServerMsg};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::db::unix_now;
use crate::dier::KoopDierFout;
use crate::room::RoomCmd;
use crate::voer::KoopVoerFout;

impl Session {
    pub(super) async fn buy_dier(&mut self, look: DierLook, naam: &str, key: u32) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !look.is_valid() {
            return Reply::error(
                ErrorCode::NotForSale,
                Tekst::DierBestaatNiet.tekst().to_owned(),
            );
        }
        if look.soort.rijdbaar() && !self.flag_aan(Flag::Paarden) {
            return super::flags::staat_uit(Flag::Paarden);
        }
        let naam = match clean_naam(naam) {
            Some(naam) if !self.state.filter.catches(&naam) => naam,
            _ => {
                return Reply::error(ErrorCode::BadChat, Tekst::DierNaamKan.tekst().to_owned());
            }
        };
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self
            .state
            .db
            .buy_dier(me, look, &naam, key, unix_now())
            .await
        {
            Ok((dier, knopen)) => {
                let mut msgs = vec![
                    ServerMsg::DierBought {
                        key,
                        dier: dier.huisdier(unix_now()),
                    },
                    ServerMsg::Wallet { knopen, bonus: 0 },
                ];
                msgs.extend(self.opdracht(OpdrachtKind::Markt).await.msgs);
                Reply { msgs, close: false }
            }
            Err(KoopDierFout::NietGenoegKnopen) => Reply::error(
                ErrorCode::NotEnoughKnopen,
                Tekst::DaarvoorHebGenoegKnopen.tekst().to_owned(),
            ),
            Err(KoopDierFout::TeVeel) => Reply::error(
                ErrorCode::NotForSale,
                Tekst::TeVeelDieren.tekst().to_owned(),
            ),
            Err(KoopDierFout::SleutelGebruikt) => {
                tracing::warn!(key, "aankoopsleutel al gebruikt");
                internal()
            }
            Err(KoopDierFout::Db(err)) => {
                tracing::error!(%err, "dier kopen mislukt");
                internal()
            }
        }
    }

    /// Onze dieren, zoals ze er nu bij staan.
    async fn dieren_lijst(&self) -> Reply {
        let Some(me) = self.account() else {
            return Reply::send(ServerMsg::Dieren { dieren: Vec::new() });
        };
        match self.state.db.dieren(me).await {
            Ok(rijen) => {
                let now = unix_now();
                let dieren = rijen.iter().map(|r| r.huisdier(now)).collect();
                let mut msgs = vec![ServerMsg::Dieren { dieren }];
                if self.flag_aan(Flag::Dierenvoer) {
                    match self.state.db.voerbak(me).await {
                        Ok(voerbak) => msgs.push(ServerMsg::Voerbak { voerbak }),
                        Err(err) => tracing::error!(%err, "voerbak opzoeken mislukt"),
                    }
                }
                Reply { msgs, close: false }
            }
            Err(err) => {
                tracing::error!(%err, "dieren opzoeken mislukt");
                internal()
            }
        }
    }

    pub(super) async fn list_dieren(&mut self) -> Reply {
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.dieren_lijst().await
    }

    pub(super) async fn take_dier(&mut self, id: Option<u64>) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.look_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.neem_dier_mee(me, id).await {
            Ok(Some(woonde)) => {
                if let (Some(plek), Some(id)) = (woonde, id) {
                    self.dier_weg_uit(plek, id).await;
                }
            }
            Ok(None) => {
                return Reply::error(
                    ErrorCode::CannotUse,
                    Tekst::DierNietVanJou.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "dier meenemen mislukt");
                return internal();
            }
        }
        if self.room.is_some() {
            let _ = self
                .send_to_room(|avatar| RoomCmd::DierGaat { avatar })
                .await;
            self.dier_meebrengen().await;
        }
        self.dieren_lijst().await
    }

    /// Dier `id` woont niet meer in `plek`: als die plek draait, gaat het
    /// daar weg.
    async fn dier_weg_uit(&self, plek: RoomId, id: u64) {
        if let Some(handle) = self.state.registry.running_handle(plek) {
            let _ = handle.send(RoomCmd::DierWeg { id }).await;
        }
    }

    /// Laat dier `id` wonen in de plek waar we zijn.
    pub(super) async fn zet_dier(&mut self, id: u64) -> Reply {
        if self.account().is_none() {
            return needs_account();
        }
        if !self.look_limit.allow(Instant::now()) {
            return too_fast();
        }
        let (reply, answer) = tokio::sync::oneshot::channel();
        let sent = self
            .send_to_room(|avatar| RoomCmd::DierZetten { avatar, id, reply })
            .await;
        if !sent.msgs.is_empty() {
            return sent;
        }
        // De plek zegt zelf wat er mis was; anders woont het daar nu.
        if let Ok(Some(woonde)) = answer.await {
            if let Some(plek) = woonde {
                self.dier_weg_uit(plek, id).await;
            }
            return self.dieren_lijst().await;
        }
        Reply::none()
    }

    /// Ons meegenomen dier komt de plek in waar we net zijn.
    pub(super) async fn dier_meebrengen(&mut self) {
        let Some(me) = self.account() else {
            return;
        };
        if !self.flag_aan(pixelplein_protocol::Flag::Huisdieren) {
            return;
        }
        match self.state.db.dier_mee(me).await {
            Ok(Some(dier)) => {
                let _ = self
                    .send_to_room(|avatar| RoomCmd::DierKomt { avatar, dier })
                    .await;
            }
            Ok(None) => {}
            Err(err) => tracing::error!(%err, "dier opzoeken mislukt"),
        }
    }

    pub(super) async fn command_dier(&mut self, id: u64, commando: Commando) -> Reply {
        if !self.gesture_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::DierCommando {
            avatar,
            id,
            commando,
        })
        .await
    }

    pub(super) async fn stroke_dier(&mut self, id: u64) -> Reply {
        if !self.gesture_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::DierAaien { avatar, id })
            .await
    }

    /// Stapt op paard `id`, of met `None` eraf.
    /// Een eigen paard dat nog niet met ons mee is (het woont ergens, of
    /// staat thuis), nemen we eerst mee: dan staat het naast ons en
    /// stappen we meteen op.
    pub(super) async fn rij_dier(&mut self, id: Option<u64>) -> Reply {
        if !self.gesture_limit.allow(Instant::now()) {
            return too_fast();
        }
        let mut msgs = Vec::new();
        if let (Some(id), Some(me)) = (id, self.account()) {
            let mee = match self.state.db.dier_mee(me).await {
                Ok(mee) => mee.map(|d| d.id),
                Err(err) => {
                    tracing::error!(%err, "dier opzoeken mislukt");
                    return internal();
                }
            };
            let paard = match self.state.db.dieren(me).await {
                Ok(dieren) => dieren.iter().any(|d| d.id == id && d.look.soort.rijdbaar()),
                Err(err) => {
                    tracing::error!(%err, "dieren opzoeken mislukt");
                    return internal();
                }
            };
            if paard && mee != Some(id) && self.room.is_some() {
                let reply = self.take_dier(Some(id)).await;
                if reply
                    .msgs
                    .iter()
                    .any(|m| matches!(m, ServerMsg::Error { .. }))
                {
                    return reply;
                }
                msgs = reply.msgs;
            }
        }
        let mut reply = self
            .send_to_room(|avatar| RoomCmd::DierRijden { avatar, id })
            .await;
        msgs.append(&mut reply.msgs);
        reply.msgs = msgs;
        reply
    }

    /// Voert dier `id`. Met de flag `dierenvoer` uit is voeren gratis,
    /// en alleen met brokjes.
    pub(super) async fn feed_dier(&mut self, id: u64, voer: Voer) -> Reply {
        if !self.gesture_limit.allow(Instant::now()) {
            return too_fast();
        }
        let betalen = self.flag_aan(Flag::Dierenvoer);
        let voer = if betalen { voer } else { Voer::Brokjes };
        self.send_to_room(|avatar| RoomCmd::DierVoeren {
            avatar,
            id,
            voer,
            betalen,
        })
        .await
    }

    /// Koopt een paar porties dierenvoer.
    pub(super) async fn buy_voer(&mut self, voer: Voer, key: u32) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.buy_voer(me, voer, key).await {
            Ok((voerbak, knopen)) => Reply {
                msgs: vec![
                    ServerMsg::Voerbak { voerbak },
                    ServerMsg::Wallet { knopen, bonus: 0 },
                ],
                close: false,
            },
            Err(KoopVoerFout::NietGenoegKnopen) => Reply::error(
                ErrorCode::NotEnoughKnopen,
                Tekst::DaarvoorHebGenoegKnopen.tekst().to_owned(),
            ),
            Err(KoopVoerFout::Vol) => {
                Reply::error(ErrorCode::NotForSale, tekst!(VoerbakVol, max = MAX_VOER))
            }
            Err(KoopVoerFout::SleutelGebruikt) => {
                tracing::warn!(key, "aankoopsleutel al gebruikt");
                internal()
            }
            Err(KoopVoerFout::Db(err)) => {
                tracing::error!(%err, "voer kopen mislukt");
                internal()
            }
        }
    }
}
