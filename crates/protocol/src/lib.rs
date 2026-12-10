//! Messages exchanged between the Pixelplein client and server over a
//! WebSocket.
//!
//! # Wire format
//!
//! - Every message is one JSON object in one WebSocket **text** frame.
//! - The object carries its message type in the field `"t"`, in
//!   `snake_case`, for example `{"t":"walk_to","pos":{"x":5,"y":7}}`.
//! - Optional fields that are empty are left out when encoding and may be
//!   left out when decoding.
//! - A frame is at most [`MAX_FRAME_BYTES`] bytes; [`decode`] refuses larger
//!   frames before parsing them.
//!
//! # Versioning
//!
//! The first message a client sends is [`ClientMsg::Hello`] with the
//! [`PROTOCOL_VERSION`] it speaks. The server checks it with
//! [`check_version`] and answers either [`ServerMsg::Welcome`] or a
//! [`ServerMsg::Error`] with [`ErrorCode::VersionMismatch`], after which it
//! closes the connection. Any change that breaks old clients raises
//! [`PROTOCOL_VERSION`]; there is no negotiation between versions.
//!
//! This protocol is Pixelplein's own design; it is not compatible with any
//! other game's server protocol.

pub mod auth;
pub mod beker;
pub mod blokkeren;
pub mod bot;
pub mod buren;
mod catalogue;
mod codec;
pub mod dagopdracht;
pub mod dier;
pub mod flags;
pub mod gastenboek;
mod ids;
pub mod kaartje;
pub mod kleding;
pub mod kleurvlak;
pub mod markt;
mod messages;
pub mod moderatie;
pub mod patroon;
pub mod quiz;
pub mod rooms;
pub mod ruil;
pub mod spaarpad;
pub mod stoelendans;
pub mod tekening;
mod types;
pub mod verdiensten;
pub mod zwembad;

pub use beker::Opschrift;
pub use blokkeren::BlockedPlayer;
pub use bot::{BotAls, BotAntwoord, BotDoe, BotInstellingen, BotRegel, BotVraag};
pub use buren::{Buur, BuurPlace, BuurRequest, ChatSummary, PrivateMessage};
pub use catalogue::{
    Catalogue, DICE_ROLLING, Interaction, ItemDef, MAX_COLOURS, SPUL_RON, TRAMPOLINE, colour_key,
    place_error_text, split_colour,
};
pub use codec::{DecodeError, MAX_FRAME_BYTES, decode, encode};
pub use dagopdracht::{Dagopdracht, OpdrachtKind};
pub use dier::{
    Commando, DierActie, DierLook, DierStap, DierState, Huisdier, Soort, Voer, Voerbak,
};
pub use flags::{ActieveFlags, Flag, FlagStand};
pub use gastenboek::GastenboekEntry;
pub use ids::{AvatarId, ItemId, RoomId, UserId};
pub use kaartje::Kaartje;
pub use kleurvlak::{ColouredTile, KleurvlakPhase, KleurvlakState, KleurvlakTeam};
pub use markt::{Markt, RugzakItem};
pub use messages::{ClientMsg, ServerMsg};
pub use moderatie::{ModAction, Report, ReportReason};
pub use quiz::{QuizPhase, QuizScore, QuizState};
pub use rooms::{
    DoorMode, FloorEdge, LAYOUTS, LayoutDef, ROOM_COLOURS, RoomOptions, RoomSettings, RoomSummary,
    RoomTab,
};
pub use ruil::RuilView;
pub use spaarpad::{Pad, PadStand, Teller, TellerStand};
pub use stoelendans::{StoelendansPhase, StoelendansState};
pub use types::{
    Appearance, AvatarState, AvatarStep, BODY_COLOURS, ChatMode, Direction, ErrorCode, Eyes,
    GestureKind, HAARKLEUREN, HAARSTIJLEN, Haar, Hat, ItemState, Pattern, RoomInfo, SKIN_TONES,
    Snack, TilePos, UserInfo,
};
pub use zwembad::{DiveMove, DiveResult, Judging, Springplank};

/// Version of the wire protocol. The server refuses clients that speak
/// another version.
pub const PROTOCOL_VERSION: u32 = 38;

/// Longest chat message, counted in characters (Unicode scalar values).
/// Shared so the client can stop typing at the same limit the server
/// enforces.
pub const MAX_CHAT_CHARS: usize = 120;

/// The Plein, the big public plek every player can enter. Clients join it
/// after the welcome.
pub const PLEIN_ID: RoomId = RoomId(1);

/// The Proefplek, a small plek where everyone may place spul from the
/// test rugzak, until players have pleks of their own (milestone M9).
pub const PROEFPLEK_ID: RoomId = RoomId(2);

/// Kleurvlak, the plek of the minigame (milestone M14).
pub const KLEURVLAK_ID: RoomId = RoomId(3);

/// De plek van Stoelendans.
pub const STOELENDANS_ID: RoomId = RoomId(10);

/// De plek van de Quiz.
pub const QUIZ_ID: RoomId = RoomId(11);

/// Checks the version a client announced in [`ClientMsg::Hello`].
///
/// On a mismatch, turn the error into the [`ServerMsg::Error`] the server
/// sends back before closing the connection with `ServerMsg::from(err)`.
pub fn check_version(client_version: u32) -> Result<(), VersionMismatch> {
    if client_version == PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(VersionMismatch {
            client: client_version,
        })
    }
}

/// A client announced a protocol version other than [`PROTOCOL_VERSION`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionMismatch {
    /// The version the client announced.
    pub client: u32,
}

impl std::fmt::Display for VersionMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "client speaks protocol {}, server speaks {PROTOCOL_VERSION}",
            self.client
        )
    }
}

impl std::error::Error for VersionMismatch {}

impl From<VersionMismatch> for ServerMsg {
    fn from(_: VersionMismatch) -> Self {
        ServerMsg::Error {
            code: ErrorCode::VersionMismatch,
            // For the player, without version numbers; the server's log
            // has them (see the Display above).
            message: pixelplein_tekst::Tekst::NieuweVersie.tekst().to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_version_is_accepted() {
        assert_eq!(check_version(PROTOCOL_VERSION), Ok(()));
    }

    #[test]
    fn other_versions_are_refused_with_version_mismatch() {
        for v in [0, PROTOCOL_VERSION + 1, u32::MAX] {
            let err = check_version(v).expect_err("other versions are refused");
            assert_eq!(err, VersionMismatch { client: v });
            match ServerMsg::from(err) {
                ServerMsg::Error { code, message } => {
                    assert_eq!(code, ErrorCode::VersionMismatch);
                    assert!(message.contains("nieuwe versie"));
                    assert!(!message.contains("protocol"));
                }
                other => panic!("version {v}: expected an error message, got {other:?}"),
            }
        }
    }
}
