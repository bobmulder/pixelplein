//! Een vriend uitnodigen naar de plek waar je bent: die krijgt een melding
//! met "Ga erheen". Is de deur dicht voor die vriend (op slot, privé of met
//! een wachtwoord), dan gaat die één keer open, binnen
//! [`INVITE_SECS`](pixelplein_protocol::buren::INVITE_SECS), maar alleen als
//! wie uitnodigt hier mag bouwen: net als opendoen na aanbellen. Verbannen
//! blijft verbannen.
//!
//! Uitnodigen kan alleen naar vrienden: wie blokkeert, is geen vriend meer
//! en kan dus niet uitnodigen of uitgenodigd worden. Komt er toch een
//! uitnodiging van een geblokkeerde speler, dan laat de sessie die weg
//! (zie `hides` in blokkeren).

use std::time::{Duration, Instant};

use pixelplein_protocol::buren::INVITE_SECS;
use pixelplein_protocol::{BuurPlace, ErrorCode, ServerMsg, UserId};
use tokio::sync::oneshot;

use super::{Reply, Session, internal, needs_account, not_buren, not_in_room, too_fast};
use crate::plein::Entry as Door;
use crate::room::{RoomCmd, RoomGone};
use pixelplein_tekst::tekst;

impl Session {
    pub(super) async fn invite(&mut self, other: UserId) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        if !self.buren.contains(&other) {
            return not_buren();
        }
        let Some(handle) = self.room.as_ref().map(|r| r.handle.clone()) else {
            return not_in_room();
        };
        if !self.invite_limit.allow(Instant::now()) {
            return too_fast();
        }
        let presence = &self.state.presence;
        let buur = presence.buur(other, String::new());
        if !buur.online {
            return Reply::error(ErrorCode::BuurAway, tekst!(VriendNuNietOnline).to_owned());
        }
        let name = buur.name;
        let Some(place) = presence.place(me).filter(|p| p.id == handle.id()) else {
            return not_in_room();
        };
        if presence.place(other).is_some_and(|p| p.id == place.id) {
            return Reply::error(ErrorCode::BadTarget, tekst!(IsAlHier, name));
        }
        match handle.entry(other) {
            Door::Free => {}
            Door::Banned => {
                return Reply::error(ErrorCode::Banned, tekst!(MagHierNietIn, name));
            }
            Door::Locked | Door::Private | Door::Password(_) => {
                if !handle.may_build(me) {
                    return Reply::error(ErrorCode::NoRights, tekst!(DeurDichtVoor, name));
                }
                let until = Instant::now() + Duration::from_secs(INVITE_SECS);
                let (reply, done) = oneshot::channel();
                let sent = handle
                    .send(RoomCmd::Invite {
                        user: other,
                        until,
                        reply,
                    })
                    .await;
                if sent.is_err() || done.await.map_err(|_| RoomGone).is_err() {
                    return internal();
                }
            }
        }
        let invited = ServerMsg::Invited {
            user: me,
            name: my_name,
            room: BuurPlace {
                id: place.id,
                name: place.name.clone(),
            },
        };
        if !self.state.presence.send(other, invited) {
            return Reply::error(ErrorCode::BuurAway, tekst!(VriendNuNietOnline).to_owned());
        }
        Reply::send(ServerMsg::Notice {
            text: tekst!(UitgenodigdIn, name, room = place.name),
        })
    }
}
