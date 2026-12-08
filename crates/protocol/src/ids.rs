//! Identifiers shared by client and server. On the wire each one is a
//! plain JSON number.

use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident($inner:ty)) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub $inner);

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_type! {
    /// A player account, or a guest for the length of one session.
    UserId(u64)
}

id_type! {
    /// A Plek (room).
    RoomId(u64)
}

id_type! {
    /// An avatar inside one Plek. The server hands it out when a player
    /// enters and it is only meaningful within that Plek.
    AvatarId(u32)
}

id_type! {
    /// One placed or carried piece of Spul (furniture).
    ItemId(u64)
}
