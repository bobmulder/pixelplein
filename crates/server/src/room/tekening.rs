//! Whiteboards in a Plek: everyone inside draws on them together, whoever
//! may build wipes them, and everyone can report a drawing.
//!
//! The actor keeps every drawing in memory and writes the ones that
//! changed to the database once a tick, so a stroke of many small batches
//! costs one write per half second.

use std::collections::BTreeSet;

use pixelplein_protocol::tekening::{Dot, Drawing, WIPE_REPORTS};
use pixelplein_protocol::{
    AvatarId, ErrorCode, Interaction, ItemId, ReportReason, ServerMsg, UserId,
};

use super::RoomActor;
use crate::automod::Strike;
use crate::moderatie::{LogEntry, NewReport};
use pixelplein_tekst::{Tekst, tekst};

/// One whiteboard's drawing.
#[derive(Debug, Clone, Default)]
pub(super) struct Board {
    drawing: Drawing,
    /// Who drew on it last.
    by: Option<(UserId, String)>,
    /// Changed since it was last written to the database.
    dirty: bool,
    /// Who reported this drawing, since it was last wiped.
    reporters: BTreeSet<UserId>,
}

impl RoomActor {
    fn is_board(&self, id: u64) -> bool {
        self.items.get(&id).map(|p| p.interaction) == Some(Interaction::Draw)
    }

    fn drawing_msg(&self, id: u64) -> ServerMsg {
        let board = self.boards.get(&id);
        ServerMsg::Drawing {
            id: ItemId(id),
            pixels: board.map(|b| b.drawing.encode()).unwrap_or_default(),
            by: board.and_then(|b| b.by.as_ref()).map(|(_, n)| n.clone()),
        }
    }

    /// Reads the drawings on the spul of a stored Plek, at start.
    pub(super) async fn load_boards(&mut self) {
        let Some(db) = &self.store else {
            return;
        };
        match db.drawings_in_room(self.info.id.0).await {
            Ok(stored) => {
                for s in stored {
                    if self.is_board(s.item) {
                        self.boards.insert(
                            s.item,
                            Board {
                                drawing: s.drawing,
                                by: s.by,
                                ..Board::default()
                            },
                        );
                    }
                }
            }
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "tekeningen lezen mislukt");
            }
        }
    }

    /// A whiteboard from a rugzak came into the Plek: with its drawing.
    pub(super) async fn load_board(&mut self, id: u64) {
        if !self.is_board(id) {
            return;
        }
        let Some(db) = &self.store else {
            return;
        };
        match db.drawing(id).await {
            Ok(Some(s)) => {
                self.boards.insert(
                    id,
                    Board {
                        drawing: s.drawing,
                        by: s.by,
                        ..Board::default()
                    },
                );
                let msg = self.drawing_msg(id);
                self.broadcast(&msg);
            }
            Ok(None) => {}
            Err(err) => {
                tracing::error!(room_id = %self.info.id, %err, "tekening lezen mislukt");
            }
        }
    }

    /// Sends a newcomer every drawing there is.
    pub(super) fn send_boards(&mut self, avatar: AvatarId) {
        let ids: Vec<u64> = self
            .boards
            .iter()
            .filter(|(id, b)| !b.drawing.is_empty() && self.is_board(**id))
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            let msg = self.drawing_msg(id);
            self.send_to(avatar, msg);
        }
    }

    /// Opening a whiteboard: the drawing as it is now.
    pub(super) fn open_board(&mut self, avatar: AvatarId, id: u64) {
        let msg = self.drawing_msg(id);
        self.send_to(avatar, msg);
    }

    /// Writes every drawing that changed.
    pub(super) async fn save_boards(&mut self) {
        let Some(db) = self.store.clone() else {
            return;
        };
        for (&id, board) in &mut self.boards {
            if !board.dirty {
                continue;
            }
            board.dirty = false;
            if let Err(err) = db
                .save_drawing(id, &board.drawing, board.by.as_ref().map(|b| b.0))
                .await
            {
                tracing::error!(room_id = %self.info.id, %err, "tekening opslaan mislukt");
            }
        }
    }

    /// Item `id` leaves the Plek: its drawing goes with it, saved.
    pub(super) async fn put_away_board(&mut self, id: u64) {
        let Some(board) = self.boards.remove(&id) else {
            return;
        };
        if board.dirty
            && let Some(db) = &self.store
            && let Err(err) = db
                .save_drawing(id, &board.drawing, board.by.as_ref().map(|b| b.0))
                .await
        {
            tracing::error!(room_id = %self.info.id, %err, "tekening opslaan mislukt");
        }
    }

    pub(super) fn draw(&mut self, avatar: AvatarId, id: ItemId, dots: &[Dot]) {
        let Some(user) = self.members.get(&avatar).map(|m| m.user.clone()) else {
            return;
        };
        if let Some(minutes) = self.muted_minutes(user.id) {
            self.send_error(avatar, ErrorCode::Muted, tekst!(BordGedempt, minutes));
            return;
        }
        if !self.is_board(id.0) {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::BordNietTekenen.tekst().to_owned(),
            );
            return;
        }
        let board = self.boards.entry(id.0).or_default();
        if !board.drawing.apply(dots) {
            return;
        }
        board.dirty = true;
        board.by = Some((user.id, user.name.clone()));
        self.broadcast_except(
            avatar,
            &ServerMsg::DrawingDots {
                id,
                dots: dots.to_vec(),
                by: user.name,
            },
        );
    }

    /// Makes a whiteboard white again and tells everyone.
    async fn wipe(&mut self, id: u64) {
        let board = self.boards.entry(id).or_default();
        board.drawing.wipe();
        board.by = None;
        board.dirty = true;
        board.reporters.clear();
        self.save_boards().await;
        let msg = self.drawing_msg(id);
        self.broadcast(&msg);
    }

    pub(super) async fn wipe_drawing(&mut self, avatar: AvatarId, id: ItemId, admin: bool) {
        let Some(user) = self.members.get(&avatar).map(|m| m.user.id) else {
            return;
        };
        if !admin && !self.access().may_build(user) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::BordAlleenBouwers.tekst().to_owned(),
            );
            return;
        }
        if !self.is_board(id.0) {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::BordNietTekenen.tekst().to_owned(),
            );
            return;
        }
        self.wipe(id.0).await;
    }

    pub(super) async fn report_drawing(&mut self, avatar: AvatarId, id: ItemId) {
        let Some(reporter) = self.members.get(&avatar).map(|m| m.user.clone()) else {
            return;
        };
        let drawer = self
            .boards
            .get(&id.0)
            .filter(|b| !b.drawing.is_empty() && self.is_board(id.0))
            .and_then(|b| b.by.clone());
        let Some((drawer, drawer_name)) = drawer else {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::BordNietsTeMelden.tekst().to_owned(),
            );
            return;
        };
        if drawer == reporter.id {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::BordEigenTekening.tekst().to_owned(),
            );
            return;
        }
        let new = self
            .boards
            .get_mut(&id.0)
            .is_some_and(|b| b.reporters.insert(reporter.id));
        if !new {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::BordAlGemeld.tekst().to_owned(),
            );
            return;
        }
        let mut chat = vec![tekst!(BordMeldingRegel, name = drawer_name)];
        chat.extend(self.chat_log.iter().cloned());
        let report = NewReport {
            reporter: reporter.id,
            reporter_name: reporter.name.clone(),
            target: drawer,
            target_name: drawer_name.clone(),
            target_guest: false,
            room: self.info.id,
            room_name: self.info.name.clone(),
            reason: ReportReason::Other,
            chat,
        };
        match self.db.store_report(&report).await {
            Ok(report) => {
                tracing::info!(room_id = %self.info.id, report, target = %drawer, item = id.0, "tekening gemeld");
                self.send_to(
                    avatar,
                    ServerMsg::Notice {
                        text: tekst!(BordGemeld, name = drawer_name),
                    },
                );
            }
            Err(err) => {
                tracing::error!(%err, "melding opslaan mislukt");
                self.send_error(
                    avatar,
                    ErrorCode::Internal,
                    Tekst::MeldingKonBewaardWorden.tekst().to_owned(),
                );
                return;
            }
        }
        let strike = Strike::Report { by: reporter.id };
        if let Some(mute) = self
            .automod
            .strike(drawer, strike, std::time::Instant::now())
            && let Some(target) = self
                .members
                .iter()
                .find(|(_, m)| m.user.id == drawer)
                .map(|(&a, _)| a)
        {
            self.auto_muted(target, mute).await;
        }
        let reports = self.boards.get(&id.0).map_or(0, |b| b.reporters.len());
        if reports >= WIPE_REPORTS {
            self.wipe(id.0).await;
            self.db
                .log_moderation(&LogEntry {
                    target: Some(drawer),
                    target_name: drawer_name,
                    action: "veeg_bord",
                    reason: "meldingen",
                    minutes: None,
                    room_name: self.info.name.clone(),
                    by: None,
                })
                .await;
            let text = Tekst::BordWeggeveegd.tekst().to_owned();
            self.broadcast(&ServerMsg::Notice { text });
        }
    }
}
