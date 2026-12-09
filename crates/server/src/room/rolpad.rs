//! Rolpaden in een Plek: elke tick schuift de wereld wie erop stilstaat
//! en het spul dat erop staat één tegel verder (zie
//! [`pixelplein_world::Room::roll`]); hier gaat dat naar iedereen in de
//! Plek en naar de database.
//!
//! Spul op een rondgaande band kan eindeloos doorschuiven. Elke stap
//! meteen opslaan kost dan twee schrijfacties per seconde per stuk, dus de
//! actor onthoudt wat schoof en schrijft dat eens per
//! [`SAVE_EVERY`] ticks weg, en als de Plek stopt.

use std::collections::BTreeSet;

use pixelplein_protocol::{AvatarId, AvatarStep, Interaction, ServerMsg};

use super::{RoomActor, direction};

/// Om de hoeveel ticks verschoven spul wordt opgeslagen: 5 seconden.
pub(super) const SAVE_EVERY: u8 = 10;

impl RoomActor {
    /// Laat de rolpaden schuiven. `stepped` zette deze tick al een stap.
    pub(super) async fn roll(&mut self, stepped: &BTreeSet<AvatarId>) {
        let items = &self.items;
        let rolled = self.room.roll(
            |id| {
                items
                    .get(&id)
                    .is_some_and(|p| p.interaction == Interaction::Rolpad)
            },
            stepped,
        );
        if rolled.is_empty() {
            return;
        }
        for &id in &rolled.items {
            self.rolled_items.insert(id);
            if let Some(item) = self.item_state(id) {
                self.broadcast(&ServerMsg::ItemMoved { item });
            }
        }
        if !rolled.avatars.is_empty() {
            let moves = rolled
                .avatars
                .iter()
                .map(|step| AvatarStep {
                    id: step.id,
                    pos: step.to,
                    z: step.z,
                    // Een rolpad draait je niet om: je kijkt waar je keek.
                    dir: self
                        .members
                        .get(&step.id)
                        .map_or_else(|| direction(step), |m| m.dir),
                    rolled: true,
                })
                .collect();
            self.broadcast(&ServerMsg::AvatarMoves { moves });
        }
        self.update_seated();
        for step in rolled.avatars {
            self.rolled_onto(step.id).await;
        }
    }

    /// Een rolpad bracht `avatar` op een nieuwe tegel: een teleportplaat
    /// stuurt het door, een deurmat of kleedhokje doet wat het altijd doet.
    pub(super) async fn rolled_onto(&mut self, avatar: AvatarId) {
        let Some(pos) = self.room.avatar(avatar).map(|a| a.pos()) else {
            return;
        };
        let plate = self
            .room
            .furniture()
            .top_at(pos, None)
            .map(|(id, _)| id)
            .filter(|id| {
                self.items
                    .get(id)
                    .is_some_and(|p| p.interaction == Interaction::Teleport)
            });
        match plate {
            Some(plate) => self.teleport(avatar, plate).await,
            None => self.arrive(avatar).await,
        }
    }

    /// Schrijft weg waar verschoven spul nu staat, eens per
    /// [`SAVE_EVERY`] ticks of meteen met `now`.
    pub(super) async fn save_rolled(&mut self, now: bool) {
        self.rolled_ticks = self.rolled_ticks.saturating_add(1);
        if self.rolled_items.is_empty() || (!now && self.rolled_ticks < SAVE_EVERY) {
            return;
        }
        self.rolled_ticks = 0;
        let ids = std::mem::take(&mut self.rolled_items);
        let Some(db) = self.store.clone() else {
            return;
        };
        for id in ids {
            // Intussen opgepakt: dan staat het niet meer in de Plek.
            let Some(item) = self.room.furniture().get(id).copied() else {
                continue;
            };
            if let Err(err) = db.move_item(id, item.pos, item.z, item.rot).await {
                tracing::error!(room_id = %self.info.id, %err, "verschoven spul opslaan mislukt");
            }
        }
    }
}
