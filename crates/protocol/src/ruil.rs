//! Ruilen (design M12): two Buren in the same Plek swap spul from their
//! rugzak. Both put spul in; every change takes back both agreements. When
//! both agree, both confirm once more, and then the server swaps
//! everything at once, or nothing.

use serde::{Deserialize, Serialize};

use crate::{RugzakItem, UserId};

/// Most items one side can offer in one ruil.
pub const MAX_RUIL_ITEMS: usize = 12;

/// A ruil as one side sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuilView {
    /// Who we ruil with.
    pub with: UserId,
    pub name: String,
    /// What we give.
    pub mine: Vec<RugzakItem>,
    /// What we get.
    pub theirs: Vec<RugzakItem>,
    /// Step one: both agree with what is on the table.
    pub i_agree: bool,
    pub they_agree: bool,
    /// Step two, after both agreed: both confirm.
    pub i_confirm: bool,
    pub they_confirm: bool,
}

impl RuilView {
    /// Both agreed: the next step is confirming.
    pub fn both_agree(&self) -> bool {
        self.i_agree && self.they_agree
    }
}
