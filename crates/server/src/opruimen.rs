//! Throwing things away for good: a Plek of your own, or your whole
//! account. The database goes first ([`Db::delete_room`],
//! [`Db::delete_account`]); then the running Plekken and the players online
//! hear about it, so nobody keeps standing in a Plek that no longer exists.
//!
//! [`Db::delete_room`]: crate::Db::delete_room
//! [`Db::delete_account`]: crate::Db::delete_account

use std::collections::BTreeMap;

use pixelplein_protocol::{ErrorCode, RoomId, RugzakItem, ServerMsg, UserId};

use crate::AppState;
use crate::db::DeletedAccount;
use crate::room::RoomCmd;
use pixelplein_tekst::{Tekst, tekst};

/// Why a Plek could not be thrown away; the text is for the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub code: ErrorCode,
    pub message: String,
}

impl Refused {
    fn new(code: ErrorCode, message: &str) -> Self {
        Self {
            code,
            message: message.to_owned(),
        }
    }
}

/// Throws away Plek `room_id` of `by`; a beheerder (`admin`) may throw away
/// any player's Plek. Answers with its name.
pub async fn delete_room(
    state: &AppState,
    by: UserId,
    admin: bool,
    room_id: RoomId,
) -> Result<String, Refused> {
    let internal = |err| {
        tracing::error!(%room_id, %err, "plek weggooien mislukt");
        Refused::new(ErrorCode::Internal, Tekst::GingIetsMisServer.tekst())
    };
    let Some(room) = state.db.room(room_id).await.map_err(internal)? else {
        return Err(Refused::new(
            ErrorCode::RoomNotFound,
            Tekst::PlekBestaatMeer.tekst(),
        ));
    };
    if room.owner != by && !admin {
        return Err(Refused::new(
            ErrorCode::NoRights,
            Tekst::AlleenEigenaarPlekWeggooien.tekst(),
        ));
    }
    let back = state.db.delete_room(room_id).await.map_err(internal)?;
    close(
        state,
        room_id,
        tekst!(WeggegooidDoorEigenaar, room = room.name),
    )
    .await;
    give_back(state, back);
    tracing::info!(%room_id, %by, "plek weggegooid");
    Ok(room.name)
}

/// Sends everyone in a running Plek to Het Plein and stops it.
async fn close(state: &AppState, room_id: RoomId, why: String) {
    if let Some(handle) = state.registry.running_handle(room_id) {
        // A stopping actor has nobody left to send away.
        let _ = handle.send(RoomCmd::Close { why }).await;
    }
}

/// Spul that went back into a rugzak: its owner sees it there at once.
fn give_back(state: &AppState, back: Vec<(UserId, RugzakItem)>) {
    for (owner, item) in back {
        state.presence.send(owner, ServerMsg::RugzakAdded { item });
    }
}

/// Follows up on a deleted account: its Plekken close, its spul leaves
/// other Plekken, spul of others goes back to them, its Buren lose it and
/// its own connection closes.
pub async fn account_deleted(state: &AppState, gone: DeletedAccount) {
    for room_id in gone.rooms {
        close(
            state,
            room_id,
            Tekst::DezePlekBestaatMeer.tekst().to_owned(),
        )
        .await;
    }
    let mut elsewhere: BTreeMap<RoomId, Vec<u64>> = BTreeMap::new();
    for (room_id, item) in gone.elsewhere {
        elsewhere.entry(room_id).or_default().push(item);
    }
    for (room_id, ids) in elsewhere {
        if let Some(handle) = state.registry.running_handle(room_id) {
            let _ = handle.send(RoomCmd::RemoveItems { ids }).await;
        }
    }
    give_back(state, gone.returned);
    for buur in gone.buren {
        state
            .presence
            .send(buur, ServerMsg::BuurRemoved { user: gone.id });
    }
    state.presence.send(
        gone.id,
        ServerMsg::Error {
            code: ErrorCode::AccountDeleted,
            message: Tekst::AccountVerwijderd.tekst().to_owned(),
        },
    );
    tracing::info!(user = %gone.id, "account verwijderd");
}
