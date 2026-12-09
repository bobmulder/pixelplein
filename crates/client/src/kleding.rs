//! Kleding in de client: wat er in je kledingkast hangt
//! ([`MijnKleding`]), en wat er gebeurt als je iets aantrekt. Na het kopen
//! van kleding vraagt een melding of je het meteen aantrekt; in de rugzak
//! staat ook een knop **Aantrekken**, en een dubbelklik op je eigen paspop
//! in een plek doet hetzelfde. Wat je aantrekt, heb je meteen aan: de
//! client zet het in je uiterlijk en stuurt dat naar de server.
//!
//! Hoe kleding eruitziet, staat in [`crate::figuur`]; de paspop als spul in
//! [`crate::spul`]. Kiezen uit je kledingkast doe je in Uiterlijk.

use bevy::prelude::*;
use pixelplein_protocol::kleding::{Stuk, kleding};
use pixelplein_protocol::{ClientMsg, ItemId, ServerMsg};
use pixelplein_tekst::tekst;

use crate::melding::Melding;
use crate::net::{Incoming, Outgoing};
use crate::room::{self, LookChosen, MyLook, MyRugzak};

/// De kledingkast: alles wat je hebt aangetrokken, op nummer en kleur. De
/// gratis basisstukken staan er niet in; die heeft iedereen ([`heeft`]).
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct MijnKleding(pub Vec<Stuk>);

impl MijnKleding {
    /// Of je `stuk` mag dragen: het hangt in je kast of het is gratis.
    pub fn heeft(&self, stuk: Stuk) -> bool {
        self.0.contains(&stuk) || kleding().get(stuk.id).is_some_and(|k| k.is_gratis())
    }

    /// Alles wat je kunt dragen: eerst de gratis stukken, dan je kast.
    pub fn alles(&self) -> Vec<Stuk> {
        let mut alles: Vec<Stuk> = kleding().gratis().collect();
        for stuk in &self.0 {
            if !alles.contains(stuk) {
                alles.push(*stuk);
            }
        }
        alles
    }

    fn voeg_toe(&mut self, stuk: Stuk) {
        if !self.0.contains(&stuk) {
            self.0.push(stuk);
            self.0.sort();
        }
    }
}

/// Vraag om kledingstuk `.0` uit de rugzak aan te trekken.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AantrekWens(pub ItemId);

/// De naam van `stuk`, voor meldingen.
pub fn naam(stuk: Stuk) -> &'static str {
    kleding().get(stuk.id).map_or("?", |k| k.name.as_str())
}

pub struct KledingPlugin;

impl Plugin for KledingPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<AantrekWens>()
            .init_resource::<MijnKleding>()
            .add_systems(
                Update,
                (ontvang, stuur_wensen).in_set(room::RoomSystems::Sources),
            );
    }
}

fn ontvang(
    mut incoming: MessageReader<Incoming>,
    mut kast: ResMut<MijnKleding>,
    mut look: ResMut<MyLook>,
    mut rugzak: ResMut<MyRugzak>,
    mut chosen: MessageWriter<LookChosen>,
    mut meldingen: MessageWriter<Melding>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::Kledingkast { stukken } => {
                kast.0.clone_from(stukken);
                kast.0.sort();
            }
            ServerMsg::KledingErbij { stuk, item } => {
                kast.voeg_toe(*stuk);
                if let Some(item) = item {
                    rugzak.remove(item.0);
                }
                // Meteen aan.
                if let Some(k) = kleding().get(stuk.id) {
                    let mut next = look.0;
                    next.kleding.set(k.vak(), Some(*stuk));
                    if next != look.0 {
                        look.0 = next;
                        chosen.write(LookChosen(next));
                        crate::storage::save_look(&next);
                    }
                }
                meldingen.write(Melding::gelukt(tekst!(KledingAan, name = naam(*stuk))));
            }
            ServerMsg::Bought { item, .. } => {
                if kleding().van_spul(&item.def).is_some() {
                    let name = crate::spul::catalogue()
                        .get(&item.def)
                        .map_or("?", |d| d.name.as_str());
                    meldingen.write(Melding::actie(
                        tekst!(PaspopInRugzak, name),
                        pixelplein_tekst::Tekst::Aantrekken.tekst(),
                        ClientMsg::Aantrekken { item: item.id },
                    ));
                }
            }
            _ => {}
        }
    }
}

fn stuur_wensen(mut wensen: MessageReader<AantrekWens>, mut outgoing: MessageWriter<Outgoing>) {
    for AantrekWens(item) in wensen.read() {
        outgoing.write(Outgoing(ClientMsg::Aantrekken { item: *item }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gratis_kleding_heeft_iedereen() {
        let kast = MijnKleding::default();
        let gratis = kleding().gratis().next().expect("gratis");
        assert!(kast.heeft(gratis));
        let hoed = kleding()
            .iter()
            .find(|k| !k.is_gratis())
            .expect("iets te koop");
        let stuk = Stuk {
            id: hoed.id,
            kleur: 0,
        };
        assert!(!kast.heeft(stuk));
        let mut kast = kast;
        kast.voeg_toe(stuk);
        kast.voeg_toe(stuk);
        assert!(kast.heeft(stuk));
        assert_eq!(kast.0.len(), 1);
        assert!(kast.alles().contains(&stuk) && kast.alles().contains(&gratis));
    }
}

/// Proefplaatjes van alle kleding, voor wie de tekeningen wil bekijken:
/// `PROEF=/tmp/kleding cargo test -p pixelplein-client proefplaatjes -- --ignored`
/// schrijft per stuk ruwe RGBA-bestanden (figuur van voren en van achteren,
/// en de paspop), met de maat in de naam.
#[cfg(test)]
mod proef {
    use pixelplein_protocol::kleding::{Stuk, kleding};
    use pixelplein_protocol::{Appearance, Direction, Haar};

    use crate::portret::{Crop, paint_look};

    #[test]
    #[ignore = "schrijft plaatjes; alleen met de hand"]
    fn proefplaatjes() {
        let Ok(dir) = std::env::var("PROEF") else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("map");
        let size = Crop::Body.size();
        for k in kleding().iter() {
            for kleur in [0, 2] {
                let stuk = Stuk { id: k.id, kleur };
                let mut look = Appearance {
                    skin: 2,
                    body: 3,
                    haar: Some(Haar { stijl: 3, kleur: 0 }),
                    ..Appearance::default()
                };
                look.kleding.set(k.vak(), Some(stuk));
                for (naam, dir_) in [
                    ("voor", Direction::SouthWest),
                    ("achter", Direction::NorthEast),
                    ("recht", Direction::South),
                    ("opzij", Direction::West),
                ] {
                    let bytes = paint_look(&look, dir_, Crop::Body);
                    let pad = format!("{dir}/{}-{kleur}-{naam}-{}x{}.rgba", k.key, size.x, size.y);
                    std::fs::write(pad, bytes).expect("schrijven");
                }
                let def = format!(
                    "{}{}",
                    k.def_key(),
                    if kleur == 0 {
                        String::new()
                    } else {
                        format!("#{kleur}")
                    }
                );
                if let Some(d) = crate::spul::catalogue().get(&def) {
                    let bytes = crate::icoon::paint(&crate::spul::item_shape(d, 0, 0), 80);
                    std::fs::write(format!("{dir}/{}-{kleur}-paspop-80x80.rgba", k.key), bytes)
                        .expect("schrijven");
                }
            }
        }
    }
}
