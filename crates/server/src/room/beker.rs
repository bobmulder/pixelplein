//! Bekers in een plek: dubbelklik toont wat erop staat, en wie mag
//! bouwen, graveert er één keer een tekst op. Het opschrift staat in de
//! database ([`crate::beker`]); een plek zonder database (een Pleinplek in
//! een test) onthoudt het zolang hij draait.

use pixelplein_protocol::{AvatarId, ErrorCode, Flag, Interaction, Opschrift, ServerMsg};
use pixelplein_tekst::{Tekst, tekst};

use super::RoomActor;

impl RoomActor {
    fn is_beker(&self, item: u64) -> bool {
        self.items
            .get(&item)
            .is_some_and(|p| p.interaction == Interaction::Beker)
    }

    fn mag_graveren(&self, avatar: AvatarId) -> bool {
        self.flags.voor_iedereen(Flag::Bekers)
            && self
                .members
                .get(&avatar)
                .is_some_and(|m| self.access().may_build(m.user.id))
    }

    /// Wat er op `item` staat: eerst wat de plek al weet, dan de database.
    async fn opschrift_van(&mut self, item: u64) -> Option<Opschrift> {
        if let Some(opschrift) = self.opschriften.get(&item) {
            return Some(opschrift.clone());
        }
        let db = self.store.clone()?;
        match db.opschrift(item).await {
            Ok(Some(opschrift)) => {
                self.opschriften.insert(item, opschrift.clone());
                Some(opschrift)
            }
            Ok(None) => None,
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "opschrift lezen mislukt");
                None
            }
        }
    }

    /// Dubbelklik op een beker: wie klikte, leest het opschrift.
    pub(super) async fn beker_openen(&mut self, avatar: AvatarId, item: u64) {
        let opschrift = self.opschrift_van(item).await;
        let mag_graveren = opschrift.is_none() && self.mag_graveren(avatar);
        self.send_to(
            avatar,
            ServerMsg::Beker {
                item,
                opschrift,
                mag_graveren,
            },
        );
    }

    /// Graveert `tekst` op beker `item`; de sessie schoonde hem op en
    /// haalde hem door het woordfilter.
    pub(super) async fn graveer(&mut self, avatar: AvatarId, item: u64, tekst: String) {
        if !self.is_beker(item) {
            return;
        }
        if !self.mag_graveren(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::BekerAlleenBouwers.tekst().to_owned(),
            );
            return;
        }
        if self.opschrift_van(item).await.is_some() {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::BekerAlGegraveerd.tekst().to_owned(),
            );
            self.beker_openen(avatar, item).await;
            return;
        }
        let Some(user) = self.members.get(&avatar).map(|m| m.user.clone()) else {
            return;
        };
        if let Some(minutes) = self.muted_minutes(user.id) {
            self.send_error(avatar, ErrorCode::Muted, tekst!(BekerGedempt, minutes));
            return;
        }
        let opschrift = match &self.store {
            Some(db) => match db.graveer(item, &tekst, user.id, &user.name).await {
                Ok(Some(opschrift)) => opschrift,
                Ok(None) => {
                    // Net iemand anders: die tekst blijft.
                    self.beker_openen(avatar, item).await;
                    return;
                }
                Err(err) => {
                    tracing::error!(room_id = %self.info.id, %err, "graveren mislukt");
                    return;
                }
            },
            None => Opschrift {
                tekst,
                door: user.name.clone(),
                op: crate::db::unix_now(),
            },
        };
        self.opschriften.insert(item, opschrift);
        self.beker_openen(avatar, item).await;
    }
}
