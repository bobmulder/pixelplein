//! Wat een sessie doet voor het gastenboek van de plek waar de speler is:
//! het laten zien, erin schrijven, een boodschap wissen of melden.
//!
//! Alles gaat over de plek waar je nu bent, dus een client kan niet in een
//! ander gastenboek kijken of schrijven. Wie door de eigenaar is
//! geblokkeerd, merkt daar niets van: de boodschap lijkt geschreven, maar
//! komt nergens.

use std::time::Instant;

use pixelplein_protocol::gastenboek::{MAX_GASTENBOEK_CHARS, MAX_PER_DAY, clean_entry};
use pixelplein_protocol::{ErrorCode, GastenboekEntry, ReportReason, RoomId, ServerMsg};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal, needs_account, not_in_room, too_fast};
use crate::db::unix_now;
use crate::gastenboek::Written;
use crate::moderatie::NewReport;
use crate::store::StoredRoom;

fn no_gastenboek() -> Reply {
    Reply::error(
        ErrorCode::CannotUse,
        Tekst::PlekHeeftGeenGastenboek.tekst().to_owned(),
    )
}

fn not_found() -> Reply {
    Reply::error(
        ErrorCode::BadTarget,
        Tekst::BoodschapNietGevonden.tekst().to_owned(),
    )
}

impl Session {
    /// De plek waar we zijn, als die van een speler is.
    async fn gastenboek_plek(&self) -> Result<StoredRoom, Reply> {
        let Some(room) = self.room.as_ref().map(|r| r.handle.id()) else {
            return Err(not_in_room());
        };
        match self.state.db.room(room).await {
            Ok(Some(stored)) => Ok(stored),
            Ok(None) => Err(no_gastenboek()),
            Err(err) => {
                tracing::error!(%err, "plek opzoeken mislukt");
                Err(internal())
            }
        }
    }

    /// Het gastenboek van `room` zoals wij het zien.
    async fn gastenboek_list(&self, room: RoomId) -> Reply {
        match self.state.db.gastenboek(room, self.account()).await {
            Ok(entries) => Reply::send(ServerMsg::Gastenboek { room, entries }),
            Err(err) => {
                tracing::error!(%err, "gastenboek lezen mislukt");
                internal()
            }
        }
    }

    pub(super) async fn gastenboek(&mut self) -> Reply {
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.gastenboek_plek().await {
            Ok(plek) => self.gastenboek_list(plek.id).await,
            Err(reply) => reply,
        }
    }

    pub(super) async fn write_gastenboek(&mut self, text: &str) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        let Some(text) = clean_entry(text) else {
            return Reply::error(
                ErrorCode::BadChat,
                tekst!(BoodschapTotTekens, max = MAX_GASTENBOEK_CHARS),
            );
        };
        let plek = match self.gastenboek_plek().await {
            Ok(plek) => plek,
            Err(reply) => return reply,
        };
        if plek.owner == me {
            return Reply::error(
                ErrorCode::BadTarget,
                Tekst::EigenGastenboek.tekst().to_owned(),
            );
        }
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        if let Some(refused) = self.spam_check(&text).await {
            return refused;
        }
        if let Some(muted) = self.filter_check(&text).await {
            return muted;
        }
        let text = self.state.filter.censor(&text);
        let now = unix_now();
        if self.blocked_by(plek.owner).await {
            // Zoals bij blokkeren: het lijkt gelukt, maar niemand ziet het.
            let mut reply = self.gastenboek_list(plek.id).await;
            if let Some(ServerMsg::Gastenboek { entries, .. }) = reply.msgs.first_mut() {
                entries.insert(
                    0,
                    GastenboekEntry {
                        id: 0,
                        user: me,
                        name: my_name,
                        text,
                        at: now,
                    },
                );
            }
            return reply;
        }
        match self
            .state
            .db
            .write_gastenboek(plek.id, me, &text, now)
            .await
        {
            Ok(Written::Done(id)) => {
                tracing::info!(room = %plek.id, entry = id, "boodschap in gastenboek");
                self.state.presence.send(
                    plek.owner,
                    ServerMsg::Notice {
                        text: tekst!(SchreefInGastenboek, name = my_name, room = plek.name),
                    },
                );
                self.gastenboek_list(plek.id).await
            }
            Ok(Written::TooMany) => Reply::error(
                ErrorCode::RateLimited,
                tekst!(VandaagAlInGastenboek, max = MAX_PER_DAY),
            ),
            Err(err) => {
                tracing::error!(%err, "boodschap bewaren mislukt");
                internal()
            }
        }
    }

    pub(super) async fn wipe_gastenboek(&mut self, id: u64) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let plek = match self.gastenboek_plek().await {
            Ok(plek) => plek,
            Err(reply) => return reply,
        };
        let entry = match self.state.db.gastenboek_entry(plek.id, id).await {
            Ok(Some(entry)) => entry,
            Ok(None) => return not_found(),
            Err(err) => {
                tracing::error!(%err, "boodschap opzoeken mislukt");
                return internal();
            }
        };
        if entry.user != me && plek.owner != me && !self.is_admin() {
            return Reply::error(
                ErrorCode::NoRights,
                Tekst::AlleenEigenaarWist.tekst().to_owned(),
            );
        }
        if let Err(err) = self.state.db.wipe_gastenboek(plek.id, id).await {
            tracing::error!(%err, "boodschap wissen mislukt");
            return internal();
        }
        self.gastenboek_list(plek.id).await
    }

    pub(super) async fn report_gastenboek(&mut self, id: u64, reason: ReportReason) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        let plek = match self.gastenboek_plek().await {
            Ok(plek) => plek,
            Err(reply) => return reply,
        };
        let entry = match self.state.db.gastenboek_entry(plek.id, id).await {
            Ok(Some(entry)) => entry,
            Ok(None) => return not_found(),
            Err(err) => {
                tracing::error!(%err, "boodschap opzoeken mislukt");
                return internal();
            }
        };
        if entry.user == me {
            return Reply::error(ErrorCode::BadTarget, Tekst::JezelfMelden.tekst().to_owned());
        }
        if !self.report_limit.allow(Instant::now()) {
            return Reply::error(
                ErrorCode::RateLimited,
                Tekst::HebtNetAlPaar.tekst().to_owned(),
            );
        }
        let report = NewReport {
            reporter: me,
            reporter_name: my_name,
            target: entry.user,
            target_name: entry.name.clone(),
            target_guest: false,
            room: plek.id,
            room_name: plek.name.clone(),
            reason,
            chat: vec![tekst!(
                GastenboekMeldingRegel,
                name = entry.name,
                text = entry.text
            )],
        };
        match self.state.db.store_report(&report).await {
            Ok(report_id) => {
                tracing::info!(report = report_id, target = %entry.user, "melding over gastenboek");
                self.report_strike(me, entry.user, entry.name.clone(), plek.name)
                    .await;
                Reply::send(ServerMsg::Notice {
                    text: tekst!(BedanktMeldingOverBeheerders, name = entry.name),
                })
            }
            Err(err) => {
                tracing::error!(%err, "melding opslaan mislukt");
                Reply::error(
                    ErrorCode::Internal,
                    Tekst::MeldingKonBewaardWorden.tekst().to_owned(),
                )
            }
        }
    }
}
