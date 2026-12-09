//! Voetbal in een Plek: wie op een bal stapt, schopt hem weg in de
//! richting waarin hij liep. De bal rolt een paar tegels, steeds wat
//! langzamer, stuitert terug van wat in de weg staat en ligt dan stil.
//! Rolt hij tegen een doel, dan is het een goal: het doel telt mee en
//! iedereen in de Plek ziet het.
//!
//! Waar de bal stil komt te liggen, gaat net als bij een rolpad mee met
//! [`RoomActor::save_rolled`]. De stand van een doel telt alleen zolang de
//! Plek draait.

use pixelplein_protocol::{AvatarId, Flag, Interaction, ServerMsg};
use pixelplein_tekst::tekst;
use pixelplein_world::{BalStap, Step};

use super::{RoomActor, catalogue};

/// Hoeveel tegels een schop een bal verder brengt, als niets hem tegenhoudt.
pub(super) const KRACHT: u8 = 5;

/// Een bal die rolt.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rol {
    /// De richting, elk -1, 0 of 1.
    richting: (i16, i16),
    /// Hoeveel tegels hij nog gaat.
    kracht: u8,
    /// Hoeveel stukjes van een tick hij nog wacht voor de volgende tegel.
    wacht: u8,
}

impl Rol {
    /// Hoe lang hij na een tegel wacht: hoe minder kracht, hoe langzamer.
    fn wachttijd(kracht: u8) -> u8 {
        1 + KRACHT.saturating_sub(kracht) / 2
    }
}

impl RoomActor {
    /// Wie deze stap op een bal zette, schopt hem weg.
    pub(super) fn trap_ballen(&mut self, steps: &[Step<AvatarId>]) {
        if !self.flags.voor_iedereen(Flag::Voetbal) {
            return;
        }
        for step in steps {
            let Some(bal) = self
                .room
                .furniture()
                .top_at(step.to, None)
                .map(|(id, _)| id)
                .filter(|id| {
                    self.items
                        .get(id)
                        .is_some_and(|p| p.interaction == Interaction::Bal)
                })
            else {
                continue;
            };
            let richting = (
                (step.to.x - step.from.x).signum(),
                (step.to.y - step.from.y).signum(),
            );
            if richting == (0, 0) {
                continue;
            }
            self.ballen.insert(
                bal,
                Rol {
                    richting,
                    kracht: KRACHT,
                    wacht: 0,
                },
            );
            // Meteen een tegel weg, zodat hij niet onder de voeten blijft.
            self.rol_een(bal);
        }
    }

    /// Eén stukje van een tick: elke rollende bal die niet meer hoeft te
    /// wachten, gaat een tegel verder.
    pub(super) fn ballen_tick(&mut self) {
        if self.ballen.is_empty() {
            return;
        }
        if !self.flags.voor_iedereen(Flag::Voetbal) {
            self.ballen.clear();
            return;
        }
        let klaar: Vec<u64> = self
            .ballen
            .iter_mut()
            .filter_map(|(&id, rol)| {
                if rol.wacht > 0 {
                    rol.wacht -= 1;
                    None
                } else {
                    Some(id)
                }
            })
            .collect();
        for id in klaar {
            self.rol_een(id);
        }
    }

    /// Laat bal `id` één tegel rollen, of terugstuiteren, of scoren.
    fn rol_een(&mut self, id: u64) {
        let Some(mut rol) = self.ballen.get(&id).copied() else {
            return;
        };
        if !self.items.contains_key(&id) || rol.kracht == 0 {
            self.ballen.remove(&id);
            return;
        }
        match self.room.rol_bal(id, rol.richting) {
            BalStap::Gerold => {
                rol.kracht -= 1;
                rol.wacht = Rol::wachttijd(rol.kracht);
                self.rolled_items.insert(id);
                // Het patroon verspringt, zodat hij er rollend uitziet.
                if let Some(placed) = self.items.get_mut(&id) {
                    placed.state = u8::from(placed.state == 0);
                }
                if let Some(item) = self.item_state(id) {
                    self.broadcast(&ServerMsg::ItemMoved { item });
                }
            }
            BalStap::Botst(Some(muur)) if self.is_doel(muur) => {
                self.goal(muur);
                self.ballen.remove(&id);
                return;
            }
            BalStap::Botst(_) => {
                // Terug, en het kost wat vaart.
                rol.richting = (-rol.richting.0, -rol.richting.1);
                rol.kracht = rol.kracht.saturating_sub(2);
                rol.wacht = Rol::wachttijd(rol.kracht);
            }
        }
        if rol.kracht == 0 {
            self.ballen.remove(&id);
        } else {
            self.ballen.insert(id, rol);
        }
    }

    fn is_doel(&self, id: u64) -> bool {
        self.items
            .get(&id)
            .and_then(|p| catalogue().get(&p.def))
            .is_some_and(|def| def.doel)
    }

    /// Een goal in doel `doel`: het net bolt op en iedereen hoort hoeveel.
    fn goal(&mut self, doel: u64) {
        let teller = self.doelpunten.entry(doel).or_insert(0);
        *teller = teller.saturating_add(1);
        let n = *teller;
        if let Some(placed) = self.items.get(&doel) {
            let state = placed.interaction.next_state(placed.state);
            self.show_state(doel, state);
        }
        self.broadcast(&ServerMsg::Notice {
            text: tekst!(VoetbalGoal, n),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_bal_gaat_steeds_langzamer() {
        let wachten: Vec<u8> = (0..=KRACHT).rev().map(Rol::wachttijd).collect();
        assert!(wachten.windows(2).all(|w| w[0] <= w[1]), "{wachten:?}");
        assert_eq!(wachten.first(), Some(&1));
    }
}
