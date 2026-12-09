//! Stoelendans in de plek van Stoelendans: de jukebox aan en uit, stoelen
//! neerzetten en weghalen, wie afvalt naar de tribune, en Knopen voor de
//! winnaar. Het spel zelf staat in [`crate::stoelendans`].

use pixelplein_protocol::stoelendans::{REWARD, REWARDS_PER_DAY};
use pixelplein_protocol::{AvatarId, ErrorCode, ServerMsg, TilePos};
use pixelplein_tekst::{Tekst, tekst};

use super::RoomActor;
use crate::plein::{STOELENDANS_JUKEBOX, STOELENDANS_PLEKKEN, stoelendans_veld};
use crate::stoelendans::Stoelendans;

/// Het spel van de plek, met de stoelen die er nu staan.
#[derive(Debug, Default)]
pub(super) struct Spel {
    game: Stoelendans,
    /// Item-ids van de stoelen op het veld.
    chairs: Vec<u64>,
}

impl RoomActor {
    /// De stand voor iemand die binnenkomt.
    pub(super) fn stoelendans_on_join(&mut self, id: AvatarId) {
        if let Some(spel) = &self.stoelendans {
            let game = spel.game.state();
            self.send_to(id, ServerMsg::Stoelendans { game });
        }
    }

    /// Iemand drukte op start.
    pub(super) fn start_stoelendans(&mut self, avatar: AvatarId) {
        let players = self.members.len();
        let Some(spel) = self.stoelendans.as_mut() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::HierGeenSpel.tekst().to_owned(),
            );
            return;
        };
        match spel.game.start(players) {
            Ok(()) => {
                let game = spel.game.state();
                self.broadcast(&ServerMsg::Stoelendans { game });
            }
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why.to_owned()),
        }
    }

    /// Of `avatar` niet naar `pos` mag: tijdens een spel is het veld voor
    /// wie meedoet. Zegt het de speler als het niet mag.
    pub(super) fn stoelendans_blocks(&mut self, avatar: AvatarId, pos: TilePos) -> bool {
        let Some(spel) = &self.stoelendans else {
            return false;
        };
        let blocked = spel.game.is_running()
            && !spel.game.plays(avatar)
            && stoelendans_veld(self.room.layout(), pos);
        if blocked {
            self.send_error(
                avatar,
                ErrorCode::BadTile,
                Tekst::StoelendansKijkMee.tekst().to_owned(),
            );
        }
        blocked
    }

    /// Of `id` de jukebox van het spel is, die alleen het spel bedient.
    pub(super) fn is_stoelendans_jukebox(&self, id: u64) -> bool {
        self.stoelendans.is_some()
            && self
                .room
                .furniture()
                .get(id)
                .is_some_and(|item| item.pos == STOELENDANS_JUKEBOX)
    }

    /// Eén tick van Stoelendans.
    pub(super) async fn play_stoelendans(&mut self) {
        let Some(spel) = self.stoelendans.as_mut() else {
            return;
        };
        let layout = self.room.layout();
        let present: Vec<(AvatarId, bool)> = self
            .members
            .keys()
            .map(|&id| {
                let seated = self.room.is_seated(id)
                    && self
                        .room
                        .avatar(id)
                        .is_some_and(|a| stoelendans_veld(layout, a.pos()));
                (id, seated)
            })
            .collect();
        let tick = spel.game.tick(&present, random);
        let round = spel.game.state().round;

        if let Some(on) = tick.music {
            self.stoelendans_music(on, round).await;
        }
        if tick.clear_chairs {
            self.clear_chairs();
        }
        if let Some(count) = tick.place_chairs {
            let placed = self.place_chairs(count);
            if let Some(spel) = self.stoelendans.as_mut() {
                spel.game.set_chairs(placed);
            }
        }
        if tick.state
            && let Some(spel) = &self.stoelendans
        {
            let game = spel.game.state();
            self.broadcast(&ServerMsg::Stoelendans { game });
        }
        for avatar in tick.out {
            self.naar_tribune(avatar);
        }
        if let Some(avatar) = tick.winner {
            self.reward_stoelendans(avatar).await;
        }
    }

    /// Zet de jukebox aan, met elke ronde een ander liedje, of uit.
    async fn stoelendans_music(&mut self, on: bool, round: u16) {
        let Some(id) = self
            .room
            .furniture()
            .iter()
            .find(|(_, item)| item.pos == STOELENDANS_JUKEBOX)
            .map(|(id, _)| id)
        else {
            return;
        };
        let state = if on {
            u8::try_from(round % 3).unwrap_or(0) + 1
        } else {
            0
        };
        if self.items.get(&id).is_some_and(|p| p.state != state) {
            self.set_state(id, state).await;
        }
    }

    /// Zet `count` stoelen op vrije tegels van het veld; geeft terug
    /// hoeveel het er werden.
    fn place_chairs(&mut self, count: u16) -> u16 {
        let layout = self.room.layout();
        let taken: Vec<TilePos> = self.room.avatars().map(|(_, a)| a.pos()).collect();
        let free = |pos: &TilePos| {
            stoelendans_veld(layout, *pos)
                && !taken.contains(pos)
                && self.room.furniture().top_at(*pos, None).is_none()
        };
        let mut spots: Vec<TilePos> = STOELENDANS_PLEKKEN.iter().copied().filter(free).collect();
        shuffle(&mut spots);
        // Te weinig vrije vaste plekken: dan ergens anders op het veld.
        let mut rest: Vec<TilePos> = layout
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|pos| free(pos) && !spots.contains(pos))
            .collect();
        shuffle(&mut rest);
        spots.extend(rest);

        let mut placed = 0u16;
        for pos in spots {
            if placed >= count {
                break;
            }
            let id = self.local_id();
            let rot = u8::try_from(random() % 4).unwrap_or(0) * 2;
            if self.put_item(id, "stoel", pos, rot).is_err() {
                continue;
            }
            if let Some(item) = self.item_state(id) {
                self.broadcast(&ServerMsg::ItemPlaced { item });
            }
            if let Some(spel) = self.stoelendans.as_mut() {
                spel.chairs.push(id);
            }
            placed += 1;
        }
        placed
    }

    /// Haalt alle stoelen weg; wie erop zat, staat weer.
    fn clear_chairs(&mut self) {
        let chairs = self
            .stoelendans
            .as_mut()
            .map(|spel| std::mem::take(&mut spel.chairs))
            .unwrap_or_default();
        for id in chairs {
            if self.room.remove_item(id).is_ok() {
                self.items.remove(&id);
                self.broadcast(&ServerMsg::ItemRemoved {
                    id: pixelplein_protocol::ItemId(id),
                });
            }
        }
        self.update_seated();
    }

    /// Wie afviel, loopt naar een vrije plek op de tribune.
    fn naar_tribune(&mut self, avatar: AvatarId) {
        let layout = self.room.layout();
        let door = layout.door();
        let taken: Vec<TilePos> = self.room.avatars().map(|(_, a)| a.pos()).collect();
        let spot = layout.tiles().map(|(pos, _)| pos).find(|&pos| {
            !stoelendans_veld(layout, pos)
                && pos != door
                && !taken.contains(&pos)
                && self.room.furniture().top_at(pos, None).is_none()
        });
        if let Some(pos) = spot {
            self.walk_to(avatar, pos);
        }
    }

    /// Knopen voor de winnaar, een paar keer per dag.
    async fn reward_stoelendans(&mut self, avatar: AvatarId) {
        let Some(user) = self.members.get(&avatar).map(|m| m.user.id) else {
            return;
        };
        let day = crate::knopen::today();
        match self
            .db
            .reward(user, REWARD, "stoelendans", day, REWARDS_PER_DAY)
            .await
        {
            Ok(Some(knopen)) => self.send_to(avatar, ServerMsg::Wallet { knopen, bonus: 0 }),
            Ok(None) => self.send_to(
                avatar,
                ServerMsg::Notice {
                    text: tekst!(StoelendansGenoegVandaag, most = REWARDS_PER_DAY),
                },
            ),
            Err(err) => tracing::error!(%err, %user, "beloning mislukt"),
        }
    }
}

/// Een willekeurig getal.
fn random() -> u16 {
    let mut bytes = [0u8; 2];
    if getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    u16::from_le_bytes(bytes)
}

/// Husselt `items` door elkaar (Fisher-Yates).
fn shuffle<T>(items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let j = usize::from(random()) % (i + 1);
        items.swap(i, j);
    }
}
