//! Moderation (milestone M15): what owners of a Plek and beheerders can do
//! about players who misbehave, and how players report them.
//!
//! - The owner of a Plek (and any beheerder) can mute, send away or ban a
//!   visitor with [`ModAction`]. A ban keeps an account out of that Plek
//!   until the owner lifts it.
//! - Everyone can report a player in the same Plek with a
//!   [`ReportReason`]; the server keeps the report with the last lines of
//!   chat, for the beheerders.
//! - Beheerders can ban an account from all of Pixelplein for a number of
//!   days.

use serde::{Deserialize, Serialize};

use crate::ids::UserId;
use pixelplein_tekst::Tekst;

/// How long a mute lasts.
pub const MUTE_MINUTES: u64 = 5;
/// Days of a global ban when a beheerder clicks the ban button.
pub const BAN_DAYS: u16 = 7;
/// Longest global ban, in days.
pub const MAX_BAN_DAYS: u16 = 3650;
/// Lines of chat kept with a report.
pub const REPORT_CHAT_LINES: usize = 10;
/// Open reports sent to a beheerder at once.
pub const MAX_LISTED_REPORTS: usize = 20;
/// Most players banned from one Plek.
pub const MAX_ROOM_BANS: usize = 100;

/// What an owner or beheerder does to a visitor of the Plek.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModAction {
    /// The visitor cannot chat here for [`MUTE_MINUTES`] minutes.
    Mute,
    /// Lift a mute.
    Unmute,
    /// Send the visitor to Het Plein.
    Kick,
    /// Send the visitor away and keep them out of this Plek. Only in a
    /// player's own Plek.
    Ban,
}

/// Why a player reports someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportReason {
    /// Swearing or rude language.
    Language,
    /// Bullying or threatening.
    Bullying,
    /// The same thing over and over, or advertising.
    Spam,
    /// Something else.
    Other,
}

impl ReportReason {
    pub const ALL: [ReportReason; 4] = [
        ReportReason::Language,
        ReportReason::Bullying,
        ReportReason::Spam,
        ReportReason::Other,
    ];

    /// The reason as players see it.
    pub fn label(self) -> &'static str {
        match self {
            ReportReason::Language => Tekst::Schelden.tekst(),
            ReportReason::Bullying => Tekst::Pesten.tekst(),
            ReportReason::Spam => Tekst::Spam.tekst(),
            ReportReason::Other => Tekst::Anders.tekst(),
        }
    }
}

/// An open report, as a beheerder sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub id: u64,
    /// Name of who reported.
    pub reporter: String,
    /// Name of who was reported.
    pub target: String,
    /// The account that was reported.
    pub target_user: UserId,
    /// `true` if the reported player was a guest, from when Pixelplein
    /// still let guests in. New reports are always about an account.
    #[serde(default, skip_serializing_if = "is_false")]
    pub target_guest: bool,
    /// Name of the Plek it happened in.
    pub room: String,
    pub reason: ReportReason,
    /// The last lines of chat in the Plek, oldest first, as `name: text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chat: Vec<String>,
    /// Unix seconds.
    pub at: i64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_has_a_label() {
        for reason in ReportReason::ALL {
            assert!(!reason.label().is_empty());
        }
    }
}
