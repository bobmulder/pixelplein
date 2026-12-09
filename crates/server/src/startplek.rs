//! De ingerichte eerste plek (FEATURES 3.8): een nieuw account krijgt meteen
//! een kleine eigen plek met wat basisspul erin, zodat een nieuwe speler
//! direct iets heeft om te laten zien en mee te schuiven. Het spul is van de
//! speler zelf: oppakken zet het in de rugzak, net als gekocht spul.

use pixelplein_protocol::rooms::{DEFAULT_ROOM_USERS, ROOM_COLOURS};
use pixelplein_protocol::{TilePos, UserId, colour_key};
use pixelplein_tekst::tekst;

use crate::db::{Db, DbError, unix_now, user_db_id};

/// De plattegrond van de eerste plek: het kamertje van zes bij zes.
pub const STARTPLEK_LAYOUT: &str = "kamertje";

/// Waar een stuk komt te staan in een opstelling, en uit welke kleine
/// keuze het komt.
#[derive(Debug, Clone, Copy)]
pub struct Plaats {
    pub keuze: &'static [Stuk],
    pub pos: TilePos,
    pub rot: u8,
}

/// Een stuk dat in de eerste plek kan staan: sleutel uit de catalogus en
/// hoeveel extra kleuren het heeft (0: alleen de gewone).
#[derive(Debug, Clone, Copy)]
pub struct Stuk {
    pub key: &'static str,
    pub kleuren: u8,
}

const fn stuk(key: &'static str, kleuren: u8) -> Stuk {
    Stuk { key, kleuren }
}

// De selectie: alleen goedkoop basisspul (hoogstens 18 Knopen op de Markt),
// zodat nieuwe accounts maken om spul te verzamelen niets oplevert. De
// variatie zit in de mix, de kleuren en de opstelling.
const BANK: &[Stuk] = &[stuk("bank", 4)];
const STOEL: &[Stuk] = &[stuk("fauteuil", 4), stuk("stoel", 4), stuk("kruk", 4)];
const SALONTAFEL: &[Stuk] = &[stuk("salontafel", 0)];
const KLEED: &[Stuk] = &[stuk("kleed", 4)];
const PLANT: &[Stuk] = &[
    stuk("plant", 0),
    stuk("cactus", 0),
    stuk("palm", 0),
    stuk("grote-plant", 0),
];
const LICHT: &[Stuk] = &[stuk("lamp", 0), stuk("bijzettafel", 0)];
const EXTRA: &[Stuk] = &[stuk("kapstok", 0), stuk("prullenbak", 4), stuk("dozen", 0)];

const fn plaats(keuze: &'static [Stuk], x: i16, y: i16, rot: u8) -> Plaats {
    Plaats {
        keuze,
        pos: TilePos::new(x, y),
        rot,
    }
}

/// De opstellingen in het kamertje. Elke opstelling heeft een bank met een
/// salontafel op een kleed, een stoel, een plant, een lamp en nog iets. De
/// deur (links, op rij 3) en de weg erheen blijven vrij; het kleed staat
/// eerst, zodat de tafel erop komt.
pub const OPSTELLINGEN: &[&[Plaats]] = &[
    // Bank tegen de achtermuur, stoel rechts aan tafel.
    &[
        plaats(KLEED, 3, 3, 0),
        plaats(BANK, 3, 1, 4),
        plaats(SALONTAFEL, 3, 4, 0),
        plaats(STOEL, 6, 4, 6),
        plaats(PLANT, 1, 1, 0),
        plaats(LICHT, 6, 1, 0),
        plaats(EXTRA, 1, 6, 0),
    ],
    // Bank aan de open rechterkant, stoel aan de overkant van de tafel.
    &[
        plaats(KLEED, 4, 2, 0),
        plaats(BANK, 6, 2, 6),
        plaats(SALONTAFEL, 5, 2, 2),
        plaats(STOEL, 4, 3, 2),
        plaats(PLANT, 6, 6, 0),
        plaats(LICHT, 1, 1, 0),
        plaats(EXTRA, 6, 1, 0),
    ],
    // Bank rechts tegen de achtermuur, tafel en stoel samen op het kleed.
    &[
        plaats(KLEED, 4, 2, 2),
        plaats(BANK, 5, 1, 4),
        plaats(SALONTAFEL, 5, 2, 0),
        plaats(STOEL, 4, 2, 2),
        plaats(PLANT, 3, 1, 0),
        plaats(LICHT, 1, 1, 0),
        plaats(EXTRA, 1, 6, 0),
    ],
];

/// De eerste plek van één account: muur- en vloerkleur en het spul
/// (sleutel met kleur, tegel en draaiing).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Inrichting {
    pub muur: u8,
    pub vloer: u8,
    pub spul: Vec<(String, TilePos, u8)>,
}

/// Een kleine, vaste toevalsgenerator (splitmix64): dezelfde `seed` geeft
/// dezelfde inrichting, opeenvolgende accounts een heel andere.
struct Toeval(u64);

impl Toeval {
    fn volgende(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Een getal van 0 tot `n` (niet meegerekend).
    fn onder(&mut self, n: usize) -> usize {
        usize::try_from(self.volgende() % n.max(1) as u64).unwrap_or(0)
    }
}

/// De inrichting die bij `seed` hoort (het id van het account): een
/// opstelling, en per plaats een stuk uit de keuze in een van zijn kleuren.
pub fn inrichting(seed: u64) -> Inrichting {
    let mut toeval = Toeval(seed);
    let opstelling = OPSTELLINGEN[toeval.onder(OPSTELLINGEN.len())];
    let muur = u8::try_from(toeval.onder(usize::from(ROOM_COLOURS))).unwrap_or(0);
    let vloer = u8::try_from(toeval.onder(usize::from(ROOM_COLOURS))).unwrap_or(0);
    let spul = opstelling
        .iter()
        .map(|plaats| {
            let stuk = plaats.keuze[toeval.onder(plaats.keuze.len())];
            let kleur = u8::try_from(toeval.onder(usize::from(stuk.kleuren) + 1)).unwrap_or(0);
            (colour_key(stuk.key, kleur), plaats.pos, plaats.rot)
        })
        .collect();
    Inrichting { muur, vloer, spul }
}

/// De naam van de eerste plek van `name`.
pub fn startplek_naam(name: &str) -> String {
    tekst!(PlekVanNaam, name)
}

impl Db {
    /// Geeft een nieuw account `user` (dat `name` heet) zijn eerste plek,
    /// ingericht volgens [`inrichting`], in één keer.
    pub(crate) async fn give_start_room(&self, user: UserId, name: &str) -> Result<(), DbError> {
        let owner = user_db_id(user);
        let inrichting = inrichting(user.0);
        let mut tx = self.write().await?;
        let (room,): (i64,) = sqlx::query_as(
            "INSERT INTO rooms (owner_id, name, layout_key, max_users, wall_color, \
             floor_color, created_at) VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(owner)
        .bind(startplek_naam(name))
        .bind(STARTPLEK_LAYOUT)
        .bind(i64::from(DEFAULT_ROOM_USERS))
        .bind(i64::from(inrichting.muur))
        .bind(i64::from(inrichting.vloer))
        .bind(unix_now())
        .fetch_one(&mut *tx)
        .await?;
        for (def, pos, rot) in &inrichting.spul {
            sqlx::query(
                "INSERT INTO items (def_key, owner_id, room_id, x, y, z, rot) \
                 VALUES (?, ?, ?, ?, ?, 0, ?)",
            )
            .bind(def)
            .bind(owner)
            .bind(room)
            .bind(pos.x)
            .bind(pos.y)
            .bind(rot)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use pixelplein_protocol::Catalogue;
    use pixelplein_protocol::rooms::layout;
    use pixelplein_world::{Room, RoomLayout, Terrain};

    use super::*;

    /// Zet `spul` in het kamertje en loopt vanaf de deur naar elke vrije
    /// hoek; zegt wat er misgaat.
    fn past(spul: &[(String, TilePos, u8)], catalogue: &Catalogue) -> Result<(), String> {
        let def = layout(STARTPLEK_LAYOUT).expect("bestaande plattegrond");
        let layout = RoomLayout::parse(def.text).expect("geldige plattegrond");
        let mut room = Room::<u32>::new(layout);
        for (i, (key, pos, rot)) in spul.iter().enumerate() {
            let def = catalogue
                .get(key)
                .ok_or_else(|| format!("onbekend spul {key}"))?;
            room.place_item(i as u64 + 1, def.shape(), *pos, *rot)
                .map_err(|e| format!("{key} op {pos:?}: {e}"))?;
        }
        room.add_avatar(1).map_err(|e| format!("deur: {e}"))?;
        // Elke tegel waar niets staat, is lopend bereikbaar.
        let vrij: Vec<TilePos> = (1..=6)
            .flat_map(|y| (1..=6).map(move |x| TilePos::new(x, y)))
            .filter(|&t| room.floor().height(t).is_some())
            .collect();
        for doel in vrij {
            room.walk_to(1, doel)
                .map_err(|e| format!("geen weg naar {doel:?}: {e}"))?;
        }
        Ok(())
    }

    #[test]
    fn elke_opstelling_met_elk_stuk_past() {
        let catalogue = Catalogue::builtin();
        for (o, opstelling) in OPSTELLINGEN.iter().enumerate() {
            // Elk stuk uit elke keuze, in de grootste kleur, op zijn plaats.
            let langste = opstelling.iter().map(|p| p.keuze.len()).max().unwrap_or(1);
            for i in 0..langste {
                let spul: Vec<(String, TilePos, u8)> = opstelling
                    .iter()
                    .map(|p| {
                        let stuk = p.keuze[i % p.keuze.len()];
                        (colour_key(stuk.key, stuk.kleuren), p.pos, p.rot)
                    })
                    .collect();
                past(&spul, &catalogue).unwrap_or_else(|e| panic!("opstelling {o}: {e}"));
            }
        }
    }

    #[test]
    fn inrichtingen_verschillen_en_passen() {
        let catalogue = Catalogue::builtin();
        let mut gezien = BTreeSet::new();
        for id in 1..=200 {
            let inrichting = inrichting(id);
            assert!(inrichting.muur < ROOM_COLOURS && inrichting.vloer < ROOM_COLOURS);
            past(&inrichting.spul, &catalogue).unwrap_or_else(|e| panic!("account {id}: {e}"));
            gezien.insert(inrichting);
        }
        assert_eq!(gezien.len(), 200, "elk account een eigen inrichting");
        assert_eq!(inrichting(7), inrichting(7));
    }

    #[test]
    fn alleen_goedkoop_basisspul() {
        let markt = pixelplein_protocol::markt::Markt::builtin();
        for opstelling in OPSTELLINGEN {
            for plaats in *opstelling {
                for stuk in plaats.keuze {
                    let prijs = markt
                        .price(stuk.key)
                        .unwrap_or_else(|| panic!("{} staat niet op de Markt", stuk.key));
                    assert!(prijs <= 18, "{} kost {prijs}", stuk.key);
                }
            }
        }
    }

    #[test]
    fn de_naam_past_ook_bij_de_langste_spelersnaam() {
        let name = "a".repeat(pixelplein_protocol::auth::MAX_NAME_CHARS);
        assert!(pixelplein_protocol::rooms::valid_room_name(
            &startplek_naam(&name)
        ));
    }

    #[tokio::test]
    async fn een_nieuw_account_heeft_meteen_een_ingerichte_plek() {
        let db = Db::memory().await.expect("db");
        let account = db
            .register("Noor", "noor@example.com", "geheim123")
            .await
            .expect("account")
            .account;
        let rooms = db.rooms_of(account.id, 10).await.expect("plekken");
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].name, "Plek van Noor");
        assert_eq!(rooms[0].layout, STARTPLEK_LAYOUT);
        let verwacht = inrichting(account.id.0);
        assert_eq!(
            (rooms[0].wall, rooms[0].floor),
            (verwacht.muur, verwacht.vloer)
        );
        let loaded = db
            .load_room(rooms[0].id)
            .await
            .expect("laden")
            .expect("bestaat");
        let mut defs: Vec<&str> = loaded.items.iter().map(|i| i.def.as_str()).collect();
        defs.sort_unstable();
        let mut expected: Vec<&str> = verwacht.spul.iter().map(|(d, _, _)| d.as_str()).collect();
        expected.sort_unstable();
        assert_eq!(defs, expected);
    }
}
