//! Blokkeren: een speler met een account blokkeert een ander. Daarna ziet
//! die eerste de chat (ook gefluister) en de berichten van de ander niet
//! meer, en kan de ander geen verzoeken meer sturen: geen vriendverzoek,
//! geen ruil. Vrienden zijn ze dan ook niet meer. De ander merkt er niets
//! van: wat die stuurt, komt gewoon nergens aan.

use serde::{Deserialize, Serialize};

use crate::UserId;

/// Hoeveel spelers één account hoogstens blokkeert.
pub const MAX_BLOCKED: usize = 500;

/// Een speler die je hebt geblokkeerd.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockedPlayer {
    pub user: UserId,
    pub name: String,
}
