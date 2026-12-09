//! Buren and private messages (design M11): players with an account ask
//! each other to be Buren, see which Buren are online and where, follow
//! them to their Plek and send them messages, which wait for them when
//! they are offline.

use serde::{Deserialize, Serialize};

use crate::{RoomId, UserId};

/// Most Buren one account can have.
pub const MAX_BUREN: usize = 200;

/// Most open requests one account can receive; more are refused until it
/// answers some.
pub const MAX_BUUR_REQUESTS: usize = 50;

/// Longest private message, counted in characters.
pub const MAX_PRIVATE_CHARS: usize = 200;

/// Most messages that wait for one offline player; more are refused until
/// they log in.
pub const MAX_WAITING_PRIVATE: usize = 100;

/// How long an invitation to a Plek opens its door, in seconds: who is
/// invited gets in once within this time, whatever the door.
pub const INVITE_SECS: u64 = 600;

/// Where a Buur is right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuurPlace {
    pub id: RoomId,
    pub name: String,
}

/// One of your Buren, with whether they are online and in which Plek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Buur {
    pub user: UserId,
    pub name: String,
    pub online: bool,
    /// The Plek they are in, when online and in one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<BuurPlace>,
}

/// Someone who asked to be your Buur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuurRequest {
    pub user: UserId,
    pub name: String,
}

/// Messages in one page of a conversation, see [`crate::ClientMsg::ChatHistory`].
pub const CHAT_PAGE: usize = 30;

/// Messages the server keeps of one conversation; older ones go.
pub const MAX_KEPT_PER_CHAT: usize = 500;

/// Conversations listed at once in [`crate::ServerMsg::Chats`], newest first.
pub const MAX_CHATS_LISTED: usize = 50;

/// A private message between two Vrienden.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateMessage {
    pub from: UserId,
    pub to: UserId,
    pub text: String,
    /// When it was sent, in seconds since 1970-01-01 (UTC).
    pub sent_at: i64,
    /// The number the server keeps it under; later messages have higher
    /// numbers. 0 for one the server could not keep.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub id: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// One conversation in the chat window: with whom, the last message and
/// how many of theirs you have not read yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    pub with: UserId,
    pub name: String,
    pub last: PrivateMessage,
    #[serde(default)]
    pub unread: u32,
}

/// The text of a private message without control characters and spaces
/// around it; `None` when that leaves nothing or more than
/// [`MAX_PRIVATE_CHARS`].
pub fn clean_private(text: &str) -> Option<String> {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim();
    (1..=MAX_PRIVATE_CHARS)
        .contains(&clean.chars().count())
        .then(|| clean.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_text_is_cleaned_and_limited() {
        assert_eq!(clean_private(" hoi\u{7} "), Some("hoi".to_owned()));
        assert_eq!(clean_private("  "), None);
        let max = "é".repeat(MAX_PRIVATE_CHARS);
        assert_eq!(clean_private(&max), Some(max.clone()));
        assert_eq!(clean_private(&format!("{max}a")), None);
    }
}
