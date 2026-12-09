//! Schaatsijs in een Plek: wie op ijs stapt, glijdt door in de richting
//! waarin hij liep, tegel voor tegel en sneller dan lopen, tot hij van het
//! ijs af is of iets raakt. Sturen kan dan niet: een klik om te lopen wacht
//! tot je stilstaat. Zo maak je een ijsbaan, of een glijpuzzel waarin je
//! met kisten bepaalt waar je stopt.

use pixelplein_protocol::{AvatarId, AvatarStep, Flag, Interaction, ServerMsg, TilePos};
use pixelplein_world::{Glij, Step};

use super::{RoomActor, direction};

impl RoomActor {
    /// Of het bovenste spul op `pos` schaatsijs is.
    fn is_ijs(&self, pos: TilePos) -> bool {
        self.room
            .furniture()
            .top_at(pos, None)
            .is_some_and(|(id, _)| {
                self.items
                    .get(&id)
                    .is_some_and(|p| p.interaction == Interaction::Ijs)
            })
    }

    /// Of `avatar` nu over het ijs glijdt.
    pub(super) fn glijdt(&self, avatar: AvatarId) -> bool {
        self.glijden.contains_key(&avatar)
    }

    /// Wie deze stap op ijs zette, gaat glijden.
    pub(super) fn op_ijs(&mut self, steps: &[Step<AvatarId>]) {
        if !self.flags.voor_iedereen(Flag::Schaatsen) {
            return;
        }
        for step in steps {
            if self.glijden.contains_key(&step.id) || !self.is_ijs(step.to) {
                continue;
            }
            let richting = (
                (step.to.x - step.from.x).signum(),
                (step.to.y - step.from.y).signum(),
            );
            if richting == (0, 0) {
                continue;
            }
            // Op ijs stuur je niet: de rest van de route vervalt.
            let _ = self.room.stop(step.id);
            self.glijden.insert(step.id, richting);
        }
    }

    /// Eén stukje van een tick: wie glijdt, gaat een tegel verder als hij
    /// klaar is met de vorige.
    pub(super) async fn glij_tick(&mut self) {
        if self.glijden.is_empty() {
            return;
        }
        if !self.flags.voor_iedereen(Flag::Schaatsen) {
            self.glijden.clear();
            return;
        }
        let glijders: Vec<(AvatarId, (i16, i16))> =
            self.glijden.iter().map(|(&id, &r)| (id, r)).collect();
        let mut moves = Vec::new();
        let mut gestopt = Vec::new();
        for (id, richting) in glijders {
            match self.room.glij(id, richting) {
                Glij::Wacht => {}
                Glij::Klaar => {
                    self.glijden.remove(&id);
                    gestopt.push(id);
                }
                Glij::Stap(step) => {
                    self.stepped.insert(id);
                    moves.push(AvatarStep {
                        id,
                        pos: step.to,
                        z: step.z,
                        // Je kijkt waar je heen glijdt.
                        dir: self
                            .members
                            .get(&id)
                            .map_or_else(|| direction(&step), |m| m.dir),
                        rolled: true,
                    });
                    if !self.is_ijs(step.to) {
                        self.glijden.remove(&id);
                        gestopt.push(id);
                    }
                }
            }
        }
        if !moves.is_empty() {
            self.broadcast(&ServerMsg::AvatarMoves { moves });
            self.update_seated();
        }
        for id in gestopt {
            if self.room.avatar(id).is_some() {
                self.rolled_onto(id).await;
            }
        }
    }
}
