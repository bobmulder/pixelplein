//! What a session does for whiteboards: checks drawing, wiping and
//! reporting, and passes them on to the Plek.

use std::time::Instant;

use pixelplein_protocol::tekening::{Dot, dots_ok};
use pixelplein_protocol::{ErrorCode, ItemId};

use super::{Reply, Session, not_in_room, too_fast};
use crate::room::RoomCmd;
use pixelplein_tekst::Tekst;

impl Session {
    pub(super) async fn draw(&mut self, id: ItemId, dots: Vec<Dot>) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if let Some(muted) = self.auto_muted() {
            return muted;
        }
        if !self.draw_limit.allow(Instant::now()) {
            return too_fast();
        }
        if !dots_ok(&dots) {
            return Reply::error(
                ErrorCode::BadMessage,
                Tekst::BordTekeningKlopt.tekst().to_owned(),
            );
        }
        self.send_to_room(|avatar| RoomCmd::Draw { avatar, id, dots })
            .await
    }

    pub(super) async fn wipe_drawing(&mut self, id: ItemId) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        let admin = self.is_admin();
        self.send_to_room(|avatar| RoomCmd::WipeDrawing { avatar, id, admin })
            .await
    }

    pub(super) async fn report_drawing(&mut self, id: ItemId) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.report_limit.allow(Instant::now()) {
            return Reply::error(
                ErrorCode::RateLimited,
                Tekst::HebtNetAlPaar.tekst().to_owned(),
            );
        }
        self.send_to_room(|avatar| RoomCmd::ReportDrawing { avatar, id })
            .await
    }
}
