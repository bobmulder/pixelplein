//! What a Plek is before its actor starts: Pixelplein's own Plekken (the
//! Plein, and the Proefplek where everyone may try out spul), and players'
//! own Plekken from the database. Also who may enter and build.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use pixelplein_protocol::{DoorMode, RoomId, RoomInfo, TilePos, UserId};

use crate::store::LoadedRoom;

/// Id of the Plein, the big public Plek.
pub use pixelplein_protocol::{KLEURVLAK_ID, PLEIN_ID, PROEFPLEK_ID, QUIZ_ID, STOELENDANS_ID};

/// Most players in the Plein at once.
pub const PLEIN_MAX_USERS: u16 = 100;

/// Floor plan of the Plein: a square with a fountain (the hole in the
/// middle), a raised terrace at the back and steps up to it.
pub const PLEIN_LAYOUT: &str = "\
xxxxxxxxxxxxxxxx
x22222222222222x
x22222222222222x
x11111111111111x
x00000000000000x
x00000000000000x
x00000xxxx00000x
x00000xxxx00000x
x00000xxxx00000x
x00000xxxx00000x
x00000000000000x
x00000000000000x
x00000000000000x
d00000000000000x
x00000000000000x
xxxxxxxxxxxxxxxx
";

/// Most players in the Proefplek at once.
pub const PROEFPLEK_MAX_USERS: u16 = 25;

/// Floor plan of the Proefplek: a room with a raised corner.
pub const PROEFPLEK_LAYOUT: &str = "\
xxxxxxxxxxx
x000000011x
x000000011x
x000000000x
x000000000x
d000000000x
x000000000x
x000000000x
x000000000x
xxxxxxxxxxx
";

/// Most players in Kleurvlak at once.
pub const KLEURVLAK_MAX_USERS: u16 = 16;

/// Floor plan of Kleurvlak: one flat field of ten by eight tiles.
pub const KLEURVLAK_LAYOUT: &str = "\
xxxxxxxxxxxx
x0000000000x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
x0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
";

/// Meeste spelers tegelijk in Stoelendans.
pub const STOELENDANS_MAX_USERS: u16 = 16;

/// Plattegrond van Stoelendans: links een verhoogde tribune met de deur,
/// rechts het speelveld van negen bij acht tegels.
pub const STOELENDANS_LAYOUT: &str = "\
xxxxxxxxxxxxx
x11000000000x
x11000000000x
x11000000000x
x11000000000x
d11000000000x
x11000000000x
x11000000000x
x11000000000x
xxxxxxxxxxxxx
";

/// Waar de stoelen van Stoelendans het liefst komen: om de tegel, zodat
/// er altijd een weg tussen de stoelen door is.
pub const STOELENDANS_PLEKKEN: [TilePos; 16] = {
    let mut spots = [TilePos::new(0, 0); 16];
    let mut i = 0;
    while i < 16 {
        spots[i] = TilePos::new(4 + 2 * (i % 4) as i16, 2 + 2 * (i / 4) as i16);
        i += 1;
    }
    spots
};

/// De jukebox van Stoelendans, die de muziek van het spel speelt.
pub const STOELENDANS_JUKEBOX: TilePos = TilePos::new(1, 1);

/// Spul in Stoelendans: de jukebox en twee planten op de tribune.
pub const STOELENDANS_SPUL: &[(&str, TilePos, u8)] = &[
    ("jukebox", STOELENDANS_JUKEBOX, 2),
    ("grote-plant", TilePos::new(2, 1), 0),
    ("grote-plant", TilePos::new(2, 8), 0),
];

/// Of `pos` bij het speelveld van Stoelendans hoort: de lage vloer.
pub fn stoelendans_veld(layout: &pixelplein_world::RoomLayout, pos: TilePos) -> bool {
    layout.height(pos) == Some(0) && pos != layout.door()
}

/// Meeste spelers tegelijk in de Quiz.
pub const QUIZ_MAX_USERS: u16 = 24;

/// Plattegrond van de Quiz: links een verhoogde tribune met de deur,
/// rechts het veld met de drie vakken (zie
/// [`pixelplein_protocol::quiz::VAK_COLUMNS`]).
pub const QUIZ_LAYOUT: &str = "\
xxxxxxxxxxxxxxx
x1100000000000x
x1100000000000x
x1100000000000x
x1100000000000x
d1100000000000x
x1100000000000x
x1100000000000x
x1100000000000x
xxxxxxxxxxxxxxx
";

/// Spul in de Quiz: een bord en planten op de tribune.
pub const QUIZ_SPUL: &[(&str, TilePos, u8)] = &[
    ("bord", TilePos::new(1, 1), 2),
    ("grote-plant", TilePos::new(2, 1), 0),
    ("grote-plant", TilePos::new(2, 8), 0),
];

/// Spul the Proefplek starts with: catalogue key, tile and rotation.
pub const PROEFPLEK_SPUL: &[(&str, TilePos, u8)] = &[
    ("kleed", TilePos::new(3, 4), 0),
    ("tafel", TilePos::new(5, 5), 0),
    ("stoel", TilePos::new(4, 5), 2),
    ("stoel", TilePos::new(7, 6), 6),
    ("plant", TilePos::new(1, 1), 0),
    ("lamp", TilePos::new(9, 3), 0),
    ("dobbelsteen", TilePos::new(6, 6), 0),
];

/// Spul on the Plein: a row of shopfronts on the terrace, each with a
/// deurmat to one of the Pleinplekken, and benches and lanterns around the
/// fountain.
pub const PLEIN_SPUL: &[(&str, TilePos, u8)] = &[
    // Café: a café table under a parasol.
    ("cafetafel", TilePos::new(1, 1), 0),
    ("parasol", TilePos::new(3, 1), 0),
    // Park: two trees.
    ("boom", TilePos::new(4, 1), 0),
    ("boom", TilePos::new(6, 1), 0),
    // Lounge: an armchair and a big plant.
    ("fauteuil", TilePos::new(7, 1), 0),
    ("grote-plant", TilePos::new(9, 1), 0),
    // Speelhal: two arcade cabinets.
    ("arcadekast", TilePos::new(10, 1), 0),
    ("arcadekast", TilePos::new(12, 1), 0),
    // Leeszaal: a bookcase.
    ("boekenkast", TilePos::new(13, 1), 0),
    // Zwembad: a parasol and a palm beside its mat.
    ("parasol", TilePos::new(14, 7), 0),
    ("palm", TilePos::new(14, 9), 0),
    // Around the fountain.
    ("lantaarn", TilePos::new(5, 5), 0),
    ("lantaarn", TilePos::new(10, 5), 0),
    ("lantaarn", TilePos::new(5, 10), 0),
    ("lantaarn", TilePos::new(10, 10), 0),
    ("parkbank", TilePos::new(7, 5), 0),
    ("parkbank", TilePos::new(7, 10), 4),
    ("struik", TilePos::new(1, 4), 0),
    ("struik", TilePos::new(14, 4), 0),
    ("struik", TilePos::new(14, 14), 0),
    ("struik", TilePos::new(1, 14), 0),
];

/// Deurmatten on the Plein: where they lie and where they go.
pub const PLEIN_MATS: &[(TilePos, RoomId)] = &[
    (TilePos::new(2, 2), CAFE_ID),
    (TilePos::new(5, 2), PARK_ID),
    (TilePos::new(8, 2), LOUNGE_ID),
    (TilePos::new(11, 2), SPEELHAL_ID),
    (TilePos::new(14, 2), LEESZAAL_ID),
    (TilePos::new(14, 8), ZWEMBAD_ID),
];

/// Id of Koffiehuis Het Kopje.
pub const CAFE_ID: RoomId = RoomId(4);
/// Id of Het Stadspark.
pub const PARK_ID: RoomId = RoomId(5);
/// Id of De Lounge.
pub const LOUNGE_ID: RoomId = RoomId(6);
/// Id of De Speelhal.
pub const SPEELHAL_ID: RoomId = RoomId(7);
/// Id of De Leeszaal.
pub const LEESZAAL_ID: RoomId = RoomId(8);
/// Id of Buitenbad De Plons, the zwembad.
pub const ZWEMBAD_ID: RoomId = RoomId(9);

/// One of the Pleinplekken: a public Plek that Pixelplein furnishes itself.
/// Nobody builds in it; it starts the same after every restart.
#[derive(Debug, Clone, Copy)]
pub struct PublicPlek {
    pub id: RoomId,
    pub name: &'static str,
    pub description: &'static str,
    pub max_users: u16,
    pub layout: &'static str,
    /// Wall and floor colour, as in the plek settings.
    pub wall: u8,
    pub floor: u8,
    /// Behang, vloerpatroon en uitzicht (zie `pixelplein_protocol::patroon`).
    pub patterns: [u8; 3],
    /// Catalogue key, tile and rotation.
    pub spul: &'static [(&'static str, TilePos, u8)],
    /// Deurmatten: where they lie and where they go.
    pub mats: &'static [(TilePos, RoomId)],
}

/// The Pleinplekken. Each has a deurmat back to the Plein next to its door,
/// and the Plein has one to each of them.
pub const PUBLIC_PLEKKEN: [PublicPlek; 6] = [
    PublicPlek {
        id: CAFE_ID,
        name: "Koffiehuis Het Kopje",
        description: "Koffie aan de bar, een plaatje op de jukebox.",
        max_users: 40,
        layout: "\
xxxxxxxxxxxx
x0000000111x
x0000000111x
x0000000000x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
",
        wall: 1,
        floor: 4,
        patterns: [7, 1, 1],
        spul: &[
            ("koffiemachine", TilePos::new(1, 1), 0),
            ("bar", TilePos::new(2, 1), 0),
            ("bar", TilePos::new(4, 1), 0),
            ("koelkast", TilePos::new(6, 1), 0),
            ("barkruk", TilePos::new(2, 2), 4),
            ("barkruk", TilePos::new(3, 2), 4),
            ("barkruk", TilePos::new(4, 2), 4),
            ("barkruk", TilePos::new(5, 2), 4),
            ("jukebox", TilePos::new(8, 1), 0),
            ("platenspeler", TilePos::new(9, 1), 0),
            ("palm", TilePos::new(10, 1), 0),
            ("speaker", TilePos::new(10, 2), 2),
            ("radiator", TilePos::new(1, 3), 6),
            ("kapstok", TilePos::new(1, 8), 0),
            ("cafetafel", TilePos::new(4, 5), 0),
            ("stoel", TilePos::new(3, 5), 6),
            ("stoel", TilePos::new(5, 5), 2),
            ("cafetafel", TilePos::new(8, 5), 0),
            ("stoel", TilePos::new(7, 5), 6),
            ("stoel", TilePos::new(9, 5), 2),
            ("cafetafel", TilePos::new(4, 7), 0),
            ("stoel", TilePos::new(3, 7), 6),
            ("stoel", TilePos::new(5, 7), 2),
            ("cafetafel", TilePos::new(8, 7), 0),
            ("stoel", TilePos::new(7, 7), 6),
            ("stoel", TilePos::new(9, 7), 2),
            ("grote-plant", TilePos::new(10, 8), 0),
            ("prullenbak", TilePos::new(10, 4), 0),
        ],
        mats: &[(TilePos::new(1, 7), PLEIN_ID)],
    },
    PublicPlek {
        id: PARK_ID,
        name: "Het Stadspark",
        description: "Bomen, een fontein en bankjes in de zon.",
        max_users: 50,
        layout: "\
xxxxxxxxxxxxxx
x000000000000x
x000000000000x
x000000000000x
x000000000000x
d000000000000x
x000000000000x
x000000000000x
x000000000000x
x000000000000x
x000000000000x
xxxxxxxxxxxxxx
",
        wall: 2,
        floor: 0,
        patterns: [0, 0, 3],
        spul: &[
            ("boom", TilePos::new(1, 1), 0),
            ("struik", TilePos::new(2, 1), 0),
            ("boom", TilePos::new(4, 1), 0),
            ("boom", TilePos::new(9, 1), 0),
            ("struik", TilePos::new(10, 1), 0),
            ("boom", TilePos::new(12, 1), 0),
            // The path: across the park and up to the fountain.
            ("tegelvloer", TilePos::new(1, 5), 0),
            ("tegelvloer", TilePos::new(2, 5), 0),
            ("tegelvloer", TilePos::new(3, 5), 0),
            ("tegelvloer", TilePos::new(4, 5), 0),
            ("tegelvloer", TilePos::new(5, 5), 0),
            ("tegelvloer", TilePos::new(8, 5), 0),
            ("tegelvloer", TilePos::new(9, 5), 0),
            ("tegelvloer", TilePos::new(10, 5), 0),
            ("tegelvloer", TilePos::new(11, 5), 0),
            ("tegelvloer", TilePos::new(12, 5), 0),
            ("tegelvloer", TilePos::new(6, 1), 0),
            ("tegelvloer", TilePos::new(6, 2), 0),
            ("tegelvloer", TilePos::new(6, 3), 0),
            ("tegelvloer", TilePos::new(6, 6), 0),
            ("tegelvloer", TilePos::new(6, 7), 0),
            ("tegelvloer", TilePos::new(6, 8), 0),
            ("tegelvloer", TilePos::new(6, 9), 0),
            ("tegelvloer", TilePos::new(6, 10), 0),
            ("fontein", TilePos::new(6, 4), 0),
            ("lantaarn", TilePos::new(5, 3), 0),
            ("lantaarn", TilePos::new(8, 6), 0),
            ("parkbank", TilePos::new(2, 4), 0),
            ("parkbank", TilePos::new(9, 4), 0),
            ("parkbank", TilePos::new(2, 6), 4),
            ("parkbank", TilePos::new(9, 6), 4),
            ("picknicktafel", TilePos::new(9, 8), 0),
            ("parasol", TilePos::new(11, 8), 0),
            ("picknicktafel", TilePos::new(2, 8), 0),
            ("struik", TilePos::new(4, 9), 0),
            ("struik", TilePos::new(12, 10), 0),
            ("boom", TilePos::new(12, 7), 0),
            ("hek", TilePos::new(8, 10), 0),
            ("hek", TilePos::new(10, 10), 0),
        ],
        mats: &[(TilePos::new(1, 4), PLEIN_ID)],
    },
    PublicPlek {
        id: LOUNGE_ID,
        name: "De Lounge",
        description: "Diepe stoelen, zachte muziek en een aquarium.",
        max_users: 30,
        layout: "\
xxxxxxxxxxxx
x0000000000x
x0000000000x
x0000000000x
x0000000000x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
xxxxxxxxxxxx
",
        wall: 3,
        floor: 2,
        patterns: [6, 6, 6],
        spul: &[
            ("boekenkast", TilePos::new(1, 1), 0),
            ("bank", TilePos::new(4, 1), 0),
            ("lamp", TilePos::new(6, 1), 0),
            ("piano", TilePos::new(8, 1), 0),
            ("grote-plant", TilePos::new(10, 1), 0),
            ("aquarium", TilePos::new(1, 3), 6),
            ("salontafel", TilePos::new(4, 3), 0),
            ("fauteuil", TilePos::new(3, 3), 6),
            ("fauteuil", TilePos::new(6, 3), 2),
            ("platenspeler", TilePos::new(10, 3), 0),
            ("bijzettafel", TilePos::new(10, 5), 0),
            ("fauteuil", TilePos::new(10, 6), 2),
            ("kleed", TilePos::new(5, 5), 0),
            ("cactus", TilePos::new(1, 6), 0),
            ("grote-plant", TilePos::new(10, 8), 0),
        ],
        mats: &[(TilePos::new(1, 8), PLEIN_ID)],
    },
    PublicPlek {
        id: SPEELHAL_ID,
        name: "De Speelhal",
        description: "Kasten vol spelletjes, muziek, en de ingangen van Kleurvlak, Stoelendans en de Quiz.",
        max_users: 40,
        layout: "\
xxxxxxxxxxxx
x0000001111x
x0000001111x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
",
        wall: 4,
        floor: 5,
        patterns: [1, 3, 4],
        spul: &[
            ("arcadekast", TilePos::new(1, 1), 0),
            ("arcadekast", TilePos::new(2, 1), 0),
            ("arcadekast", TilePos::new(3, 1), 0),
            ("arcadekast", TilePos::new(4, 1), 0),
            ("barkruk", TilePos::new(2, 2), 4),
            ("barkruk", TilePos::new(4, 2), 4),
            ("speaker", TilePos::new(7, 1), 0),
            ("dj-tafel", TilePos::new(8, 1), 0),
            ("speaker", TilePos::new(10, 1), 0),
            ("jukebox", TilePos::new(1, 3), 6),
            ("waterkoeler", TilePos::new(1, 7), 6),
            ("bord", TilePos::new(10, 7), 0),
            ("prullenbak", TilePos::new(10, 4), 0),
            ("cactus", TilePos::new(10, 3), 0),
        ],
        mats: &[
            (TilePos::new(1, 6), PLEIN_ID),
            (TilePos::new(10, 8), KLEURVLAK_ID),
            (TilePos::new(10, 6), STOELENDANS_ID),
            (TilePos::new(10, 5), QUIZ_ID),
        ],
    },
    PublicPlek {
        id: LEESZAAL_ID,
        name: "De Leeszaal",
        description: "Boeken, een globe en een rustig plekje om te praten.",
        max_users: 30,
        layout: "\
xxxxxxxxxxxx
x0000000000x
x0000000000x
x0000000000x
x0000000000x
d0000000000x
x0000000000x
x0000000000x
x0000000000x
xxxxxxxxxxxx
",
        wall: 1,
        floor: 1,
        patterns: [3, 6, 5],
        spul: &[
            ("boekenkast", TilePos::new(1, 1), 0),
            ("boekenkast", TilePos::new(3, 1), 0),
            ("boekenkast", TilePos::new(5, 1), 0),
            ("boekenkast", TilePos::new(7, 1), 0),
            ("wereldbol", TilePos::new(9, 1), 0),
            ("grote-plant", TilePos::new(10, 1), 0),
            ("boekenkast", TilePos::new(1, 2), 6),
            ("boekenkast", TilePos::new(1, 7), 6),
            ("tafel", TilePos::new(4, 4), 0),
            ("stoel", TilePos::new(3, 4), 6),
            ("stoel", TilePos::new(3, 5), 6),
            ("stoel", TilePos::new(6, 4), 2),
            ("stoel", TilePos::new(6, 5), 2),
            ("bureau", TilePos::new(8, 3), 0),
            ("stoel", TilePos::new(8, 4), 4),
            ("bijzettafel", TilePos::new(10, 6), 0),
            ("fauteuil", TilePos::new(10, 7), 2),
            ("fauteuil", TilePos::new(8, 8), 0),
            ("plant", TilePos::new(10, 8), 0),
        ],
        mats: &[(TilePos::new(1, 6), PLEIN_ID)],
    },
    PublicPlek {
        id: ZWEMBAD_ID,
        name: "Buitenbad De Plons",
        description: "Omkleden, in de rij, springen. De kant geeft cijfers.",
        max_users: 60,
        // A big pool (`w`) of 15 by 10 tiles, with a wide edge round it:
        // kleedhokjes and douches at the back, the springplank in the
        // middle of the back edge, ligbedden on the right and banks at
        // the front to watch the jumps from.
        layout: "\
xxxxxxxxxxxxxxxxxxxxxxxx
x0000000000000000000000x
x0000000000000000000000x
x0000000000000000000000x
x0000000000000000000000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x000wwwwwwwwwwwwwww0000x
x0000000000000000000000x
d0000000000000000000000x
x0000000000000000000000x
x0000000000000000000000x
xxxxxxxxxxxxxxxxxxxxxxxx
",
        wall: 4,
        floor: 1,
        patterns: [4, 2, 2],
        spul: &[
            ("kleedhokje", TilePos::new(1, 1), 0),
            ("kleedhokje", TilePos::new(2, 1), 0),
            ("kleedhokje", TilePos::new(3, 1), 0),
            ("kleedhokje", TilePos::new(4, 1), 0),
            ("kleedhokje", TilePos::new(5, 1), 0),
            ("kleedhokje", TilePos::new(6, 1), 0),
            ("douche", TilePos::new(8, 1), 0),
            ("douche", TilePos::new(9, 1), 0),
            ("douche", TilePos::new(10, 1), 0),
            ("waterkoeler", TilePos::new(13, 1), 0),
            ("grote-plant", TilePos::new(15, 1), 0),
            ("springplank", TilePos::new(11, 4), 0),
            ("ligbed", TilePos::new(20, 3), 0),
            ("parasol", TilePos::new(21, 3), 0),
            ("ligbed", TilePos::new(22, 3), 0),
            ("ligbed", TilePos::new(20, 6), 0),
            ("parasol", TilePos::new(21, 6), 0),
            ("ligbed", TilePos::new(22, 6), 0),
            ("ligbed", TilePos::new(20, 9), 0),
            ("parasol", TilePos::new(21, 9), 0),
            ("ligbed", TilePos::new(22, 9), 0),
            ("ligbed", TilePos::new(20, 12), 0),
            ("parasol", TilePos::new(21, 12), 0),
            ("ligbed", TilePos::new(22, 12), 0),
            ("palm", TilePos::new(22, 1), 0),
            ("reddingsboei", TilePos::new(3, 4), 0),
            ("reddingsboei", TilePos::new(19, 15), 0),
            ("parkbank", TilePos::new(5, 16), 4),
            ("parkbank", TilePos::new(8, 16), 4),
            ("parkbank", TilePos::new(11, 16), 4),
            ("parkbank", TilePos::new(14, 16), 4),
            ("parkbank", TilePos::new(17, 16), 4),
            ("waterkoeler", TilePos::new(1, 9), 6),
            ("palm", TilePos::new(1, 12), 0),
            ("palm", TilePos::new(1, 18), 0),
            ("palm", TilePos::new(22, 18), 0),
            ("plant", TilePos::new(20, 17), 0),
        ],
        mats: &[(TilePos::new(1, 16), PLEIN_ID)],
    },
];

/// One of the Pleinplekken by id.
pub fn public_plek(id: RoomId) -> Option<&'static PublicPlek> {
    PUBLIC_PLEKKEN.iter().find(|p| p.id == id)
}

/// A deurmat to `target`.
fn mat(pos: TilePos, target: RoomId) -> StartItem {
    StartItem {
        def: "deurmat".to_owned(),
        pos,
        target: Some(target),
        ..StartItem::default()
    }
}

/// Spul from a table of catalogue key, tile and rotation.
fn start_spul<'a>(spul: &'a [(&'a str, TilePos, u8)]) -> impl Iterator<Item = StartItem> + 'a {
    spul.iter().map(|&(def, pos, rot)| StartItem {
        def: def.to_owned(),
        pos,
        rot,
        ..StartItem::default()
    })
}

/// Who may come in and who may build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Access {
    pub owner: Option<UserId>,
    /// Players the owner lets build, with their names.
    pub rights: BTreeMap<UserId, String>,
    /// Players who may always come in, with their names.
    pub guests: BTreeMap<UserId, String>,
    pub door: DoorMode,
    /// Argon2 hash of the door's password.
    pub password_hash: Option<String>,
    /// Everyone may build here (the Proefplek).
    pub everyone_builds: bool,
    /// Players the owner keeps out, with their names.
    pub banned: BTreeMap<UserId, String>,
    /// Players someone inside opened the door for, after they rang; they
    /// get in once.
    pub admitted: BTreeSet<UserId>,
    /// Players someone who may build here invited, with until when the
    /// invitation holds; they get in once before then.
    pub invited: BTreeMap<UserId, Instant>,
}

/// Invitations one Plek keeps at most; the oldest goes first.
pub const MAX_INVITED: usize = 50;

/// What it takes for one player to get through the door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Free,
    Locked,
    /// The owner banned this player.
    Banned,
    /// The password must match this hash; `None` if no password was ever
    /// set, so nobody gets in by guessing.
    Password(Option<String>),
    /// Only those on the guest list; ringing does not help.
    Private,
}

impl Access {
    pub fn is_owner(&self, user: UserId) -> bool {
        self.owner == Some(user)
    }

    /// Opens the door for `user` once, until `until`. Invitations that ran
    /// out go; beyond [`MAX_INVITED`] the one that runs out first goes too.
    pub fn invite(&mut self, user: UserId, until: Instant) {
        let now = Instant::now();
        self.invited.retain(|_, &mut until| until > now);
        self.invited.insert(user, until);
        while self.invited.len() > MAX_INVITED {
            let Some(first) = self
                .invited
                .iter()
                .min_by_key(|&(_, &until)| until)
                .map(|(&user, _)| user)
            else {
                break;
            };
            self.invited.remove(&first);
        }
    }

    pub fn may_build(&self, user: UserId) -> bool {
        self.everyone_builds || self.is_owner(user) || self.rights.contains_key(&user)
    }

    /// The owner, those with rights and the guests always get in.
    pub fn entry(&self, user: UserId) -> Entry {
        if self.banned.contains_key(&user) {
            return Entry::Banned;
        }
        if self.is_owner(user)
            || self.rights.contains_key(&user)
            || self.guests.contains_key(&user)
            || self.admitted.contains(&user)
            || self
                .invited
                .get(&user)
                .is_some_and(|&until| until > Instant::now())
        {
            return Entry::Free;
        }
        match self.door {
            DoorMode::Open => Entry::Free,
            DoorMode::Locked => Entry::Locked,
            DoorMode::Password => Entry::Password(self.password_hash.clone()),
            DoorMode::Private => Entry::Private,
        }
    }
}

/// Spul a Plek starts with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartItem {
    /// The id in the database for stored Plekken, or a fixed id for spul
    /// that other Plekken point to.
    pub id: Option<u64>,
    pub def: String,
    pub pos: TilePos,
    pub rot: u8,
    /// What it shows (design M13).
    pub state: u8,
    /// Where a deurmat sends you.
    pub target: Option<RoomId>,
    /// The fixed pair of a teleport plate in Pixelplein's own Plekken.
    /// Stored plates find their pair in the database.
    pub link: Option<(RoomId, u64)>,
}

/// Id of the teleport plate in the Plein and in the Proefplek: they are
/// each other's pair.
pub const BUILTIN_TELEPORT: u64 = 1;

/// Where the Plein's teleport plate lies.
pub const PLEIN_TELEPORT_AT: TilePos = TilePos::new(2, 11);

/// Where the Proefplek's teleport plate lies.
pub const PROEFPLEK_TELEPORT_AT: TilePos = TilePos::new(1, 8);

fn builtin_teleport(pos: TilePos, to: RoomId) -> StartItem {
    StartItem {
        id: Some(BUILTIN_TELEPORT),
        def: "teleportplaat".to_owned(),
        pos,
        link: Some((to, BUILTIN_TELEPORT)),
        ..StartItem::default()
    }
}

/// What the server knows about a Plek before it starts its actor.
#[derive(Debug, Clone)]
pub struct RoomDef {
    /// As a visitor without rights sees it.
    pub info: RoomInfo,
    pub layout: String,
    pub access: Access,
    pub spul: Vec<StartItem>,
    /// Kept in the database: changes to the spul are saved.
    pub stored: bool,
    /// The plek of the minigame Kleurvlak.
    pub game: bool,
    /// De plek van Stoelendans.
    pub stoelendans: bool,
    /// De plek van de Quiz.
    pub quiz: bool,
}

/// Looks up one of Pixelplein's own Plekken by id.
pub fn builtin_room(id: RoomId) -> Option<RoomDef> {
    match id {
        PLEIN_ID => Some(RoomDef {
            info: RoomInfo {
                id: PLEIN_ID,
                name: "Het Plein".to_owned(),
                description: "Het grote plein in het midden van de stad.".to_owned(),
                max_users: PLEIN_MAX_USERS,
                ..RoomInfo::default()
            },
            layout: PLEIN_LAYOUT.to_owned(),
            access: Access::default(),
            spul: start_spul(PLEIN_SPUL)
                .chain(PLEIN_MATS.iter().map(|&(pos, to)| mat(pos, to)))
                .chain([builtin_teleport(PLEIN_TELEPORT_AT, PROEFPLEK_ID)])
                .collect(),
            stored: false,
            game: false,
            stoelendans: false,
            quiz: false,
        }),
        PROEFPLEK_ID => Some(RoomDef {
            info: RoomInfo {
                id: PROEFPLEK_ID,
                name: "De Proefplek".to_owned(),
                description: "Hier mag iedereen spul neerzetten.".to_owned(),
                max_users: PROEFPLEK_MAX_USERS,
                may_build: true,
                ..RoomInfo::default()
            },
            layout: PROEFPLEK_LAYOUT.to_owned(),
            access: Access {
                everyone_builds: true,
                ..Access::default()
            },
            spul: start_spul(PROEFPLEK_SPUL)
                .chain([builtin_teleport(PROEFPLEK_TELEPORT_AT, PLEIN_ID)])
                .collect(),
            stored: false,
            game: false,
            stoelendans: false,
            quiz: false,
        }),
        KLEURVLAK_ID => Some(RoomDef {
            info: RoomInfo {
                id: KLEURVLAK_ID,
                name: "Kleurvlak".to_owned(),
                description: "Kleur met je team zoveel mogelijk tegels in 90 seconden.".to_owned(),
                max_users: KLEURVLAK_MAX_USERS,
                ..RoomInfo::default()
            },
            layout: KLEURVLAK_LAYOUT.to_owned(),
            access: Access::default(),
            spul: Vec::new(),
            stored: false,
            game: true,
            stoelendans: false,
            quiz: false,
        }),
        STOELENDANS_ID => Some(RoomDef {
            info: RoomInfo {
                id: STOELENDANS_ID,
                name: "Stoelendans".to_owned(),
                description: "Als de muziek stopt, zoek een stoel. Wie er geen heeft, valt af."
                    .to_owned(),
                max_users: STOELENDANS_MAX_USERS,
                wall: 4,
                floor: 5,
                ..RoomInfo::default()
            },
            layout: STOELENDANS_LAYOUT.to_owned(),
            access: Access::default(),
            spul: start_spul(STOELENDANS_SPUL)
                .chain([mat(TilePos::new(1, 8), SPEELHAL_ID)])
                .collect(),
            stored: false,
            game: false,
            stoelendans: true,
            quiz: false,
        }),
        QUIZ_ID => Some(RoomDef {
            info: RoomInfo {
                id: QUIZ_ID,
                name: "De Quiz".to_owned(),
                description:
                    "Loop naar het vak met het goede antwoord. Wie de meeste goed heeft, wint."
                        .to_owned(),
                max_users: QUIZ_MAX_USERS,
                wall: 2,
                floor: 5,
                ..RoomInfo::default()
            },
            layout: QUIZ_LAYOUT.to_owned(),
            access: Access::default(),
            spul: start_spul(QUIZ_SPUL)
                .chain([mat(TilePos::new(1, 8), SPEELHAL_ID)])
                .collect(),
            stored: false,
            game: false,
            stoelendans: false,
            quiz: true,
        }),
        _ => public_plek(id).map(|plek| RoomDef {
            info: RoomInfo {
                id: plek.id,
                name: plek.name.to_owned(),
                description: plek.description.to_owned(),
                max_users: plek.max_users,
                wall: plek.wall,
                floor: plek.floor,
                wall_pattern: plek.patterns[0],
                floor_pattern: plek.patterns[1],
                view: plek.patterns[2],
                ..RoomInfo::default()
            },
            layout: plek.layout.to_owned(),
            access: Access::default(),
            spul: start_spul(plek.spul)
                .chain(plek.mats.iter().map(|&(pos, to)| mat(pos, to)))
                .collect(),
            stored: false,
            game: false,
            stoelendans: false,
            quiz: false,
        }),
    }
}

/// Pixelplein's own Plekken, in the order of the Plattegrond: the Plein,
/// the Pleinplekken, Kleurvlak, Stoelendans, de Quiz and the Proefplek.
pub const BUILTIN_ROOMS: [RoomId; 11] = [
    PLEIN_ID,
    CAFE_ID,
    PARK_ID,
    LOUNGE_ID,
    SPEELHAL_ID,
    LEESZAAL_ID,
    ZWEMBAD_ID,
    KLEURVLAK_ID,
    STOELENDANS_ID,
    QUIZ_ID,
    PROEFPLEK_ID,
];

/// A player's Plek from the database: on the floor plan its owner drew,
/// or else the one it was made from. `None` if that plan is unknown.
pub fn stored_room(loaded: LoadedRoom) -> Option<RoomDef> {
    let LoadedRoom {
        room,
        rights,
        guests,
        bans,
        items,
    } = loaded;
    let layout = match room.layout_text {
        Some(text) => text,
        None => pixelplein_protocol::rooms::layout(&room.layout)?
            .text
            .to_owned(),
    };
    Some(RoomDef {
        info: RoomInfo {
            id: room.id,
            name: room.name,
            description: room.description,
            max_users: room.max_users,
            owner: Some(room.owner_name),
            door: room.door,
            wall: room.wall,
            floor: room.floor,
            wall_pattern: room.wall_pattern,
            floor_pattern: room.floor_pattern,
            view: room.view,
            options: room.options,
            ..RoomInfo::default()
        },
        layout,
        access: Access {
            owner: Some(room.owner),
            rights,
            guests,
            door: room.door,
            password_hash: room.password_hash,
            everyone_builds: false,
            banned: bans,
            admitted: BTreeSet::new(),
            invited: BTreeMap::new(),
        },
        spul: items
            .into_iter()
            .map(|item| StartItem {
                id: Some(item.id),
                def: item.def,
                pos: item.pos,
                rot: item.rot,
                state: item.state,
                target: item.target,
                link: None,
            })
            .collect(),
        stored: true,
        game: false,
        stoelendans: false,
        quiz: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_world::RoomLayout;

    #[test]
    fn an_invitation_opens_the_door_until_it_runs_out() {
        use std::time::Duration;
        let (sem, noor) = (UserId(7), UserId(8));
        let mut access = Access {
            owner: Some(UserId(1)),
            door: DoorMode::Private,
            ..Access::default()
        };
        assert_eq!(access.entry(sem), Entry::Private);
        access.invite(sem, Instant::now() + Duration::from_secs(60));
        assert_eq!(access.entry(sem), Entry::Free);
        assert_eq!(
            access.entry(noor),
            Entry::Private,
            "alleen wie uitgenodigd is"
        );
        access
            .invited
            .insert(sem, Instant::now() - Duration::from_secs(1));
        assert_eq!(access.entry(sem), Entry::Private, "verlopen");
        // Verbannen blijft verbannen, uitnodiging of niet.
        access.invite(noor, Instant::now() + Duration::from_secs(60));
        access.banned.insert(noor, "Noor".into());
        assert_eq!(access.entry(noor), Entry::Banned);
        // Er blijven er nooit meer dan MAX_INVITED, en verlopen gaan eerst.
        for n in 0..MAX_INVITED as u64 + 5 {
            access.invite(
                UserId(100 + n),
                Instant::now() + Duration::from_secs(60 + n),
            );
        }
        assert_eq!(access.invited.len(), MAX_INVITED);
        assert!(!access.invited.contains_key(&sem));
        assert!(
            access
                .invited
                .contains_key(&UserId(100 + MAX_INVITED as u64 + 4))
        );
    }

    #[test]
    fn plein_layout_is_valid() {
        let layout = RoomLayout::parse(PLEIN_LAYOUT).expect("valid layout");
        assert!(layout.tiles().count() > 150);
    }

    #[test]
    fn stoelendans_has_a_tribune_and_room_for_every_chair() {
        let layout = RoomLayout::parse(STOELENDANS_LAYOUT).expect("valid layout");
        for spot in STOELENDANS_PLEKKEN {
            assert!(stoelendans_veld(&layout, spot), "{spot:?} ligt op het veld");
        }
        // Een stoel voor elke speler op één na.
        assert!(STOELENDANS_PLEKKEN.len() >= usize::from(STOELENDANS_MAX_USERS) - 1);
        assert!(!stoelendans_veld(&layout, layout.door()));
        assert!(!stoelendans_veld(&layout, STOELENDANS_JUKEBOX), "tribune");
        let def = builtin_room(STOELENDANS_ID).expect("Stoelendans bestaat");
        assert!(def.stoelendans && !def.game && !def.info.may_build);
    }

    #[test]
    fn de_quiz_heeft_een_tribune_en_drie_vakken() {
        use pixelplein_protocol::quiz::{ANSWERS, vak, vak_tiles};
        let layout = RoomLayout::parse(QUIZ_LAYOUT).expect("valid layout");
        for v in 0..ANSWERS {
            for pos in vak_tiles(u8::try_from(v).expect("klein")) {
                assert_eq!(layout.height(pos), Some(0), "{pos:?} ligt op het veld");
            }
        }
        // Op de tribune en bij de deur is geen vak.
        for (pos, _) in layout.tiles() {
            if layout.height(pos) != Some(0) || pos == layout.door() {
                assert_eq!(vak(pos), None, "{pos:?}");
            }
        }
        let def = builtin_room(QUIZ_ID).expect("de Quiz bestaat");
        assert!(def.quiz && !def.game && !def.stoelendans && !def.info.may_build);
        // Het spul staat niet in een vak.
        assert!(def.spul.iter().all(|item| vak(item.pos).is_none()));
    }

    #[test]
    fn kleurvlak_is_one_flat_field() {
        let layout = RoomLayout::parse(KLEURVLAK_LAYOUT).expect("valid layout");
        assert_eq!(layout.tiles().count(), 81, "80 field tiles and the door");
        assert!(layout.tiles().all(|(_, z)| z == 0));
    }

    #[test]
    fn proefplek_layout_and_spul_are_valid() {
        let layout = RoomLayout::parse(PROEFPLEK_LAYOUT).expect("valid layout");
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        let mut room = pixelplein_world::Room::<u32>::new(layout);
        for (i, (key, pos, rot)) in PROEFPLEK_SPUL.iter().enumerate() {
            let def = catalogue.get(key).expect("known item");
            room.place_item(i as u64 + 1, def.shape(), *pos, *rot)
                .unwrap_or_else(|e| panic!("{key} at {pos:?}: {e}"));
        }
    }

    #[test]
    fn the_builtin_teleport_plates_fit_and_point_at_each_other() {
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        for (id, other) in [(PLEIN_ID, PROEFPLEK_ID), (PROEFPLEK_ID, PLEIN_ID)] {
            let def = builtin_room(id).expect("room");
            let mut room =
                pixelplein_world::Room::<u32>::new(RoomLayout::parse(&def.layout).expect("layout"));
            for (i, item) in def.spul.iter().enumerate() {
                let shape = catalogue.get(&item.def).expect("known").shape();
                room.place_item(i as u64 + 100, shape, item.pos, item.rot)
                    .unwrap_or_else(|e| panic!("{} at {:?}: {e}", item.def, item.pos));
            }
            let plate = def
                .spul
                .iter()
                .find(|i| i.def == "teleportplaat")
                .expect("plate");
            assert_eq!(plate.link, Some((other, BUILTIN_TELEPORT)));
        }
    }

    #[test]
    fn only_known_plekken_exist() {
        assert!(builtin_room(PLEIN_ID).is_some_and(|d| !d.info.may_build));
        assert!(builtin_room(PROEFPLEK_ID).is_some_and(|d| d.info.may_build));
        assert!(builtin_room(KLEURVLAK_ID).is_some_and(|d| d.game && !d.info.may_build));
        assert!(builtin_room(RoomId(12)).is_none());
    }

    /// Builds the world of one of Pixelplein's own Plekken with all its
    /// start spul, failing on spul that does not fit.
    fn furnished(id: RoomId) -> (RoomDef, pixelplein_world::Room<u32>) {
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        let def = builtin_room(id).expect("room");
        let mut room =
            pixelplein_world::Room::<u32>::new(RoomLayout::parse(&def.layout).expect("layout"));
        for (i, item) in def.spul.iter().enumerate() {
            let shape = catalogue
                .get(&item.def)
                .unwrap_or_else(|| panic!("{}: unknown spul {}", def.info.name, item.def))
                .shape();
            let id = item.id.unwrap_or(i as u64 + 100);
            room.place_item(id, shape, item.pos, item.rot)
                .unwrap_or_else(|e| {
                    panic!("{}: {} at {:?}: {e}", def.info.name, item.def, item.pos)
                });
        }
        (def, room)
    }

    #[test]
    fn all_start_spul_fits() {
        for id in BUILTIN_ROOMS {
            furnished(id);
        }
    }

    #[test]
    fn the_pleinplekken_are_public_and_furnished() {
        for plek in &PUBLIC_PLEKKEN {
            assert!(plek.id.0 < 100, "ids below 100 are Pixelplein's own");
            assert!(
                BUILTIN_ROOMS.contains(&plek.id),
                "{} in the Plattegrond",
                plek.name
            );
            let def = builtin_room(plek.id).expect("room");
            assert!(!def.info.may_build && def.access.owner.is_none() && !def.stored);
            assert_eq!(def.access.door, DoorMode::Open);
            assert!(def.spul.len() >= 10, "{} has spul", plek.name);
            assert!(usize::from(plek.wall) < usize::from(pixelplein_protocol::ROOM_COLOURS));
            assert!(usize::from(plek.floor) < usize::from(pixelplein_protocol::ROOM_COLOURS));
            use pixelplein_protocol::patroon::{BEHANGEN, UITZICHTEN, VLOEREN};
            let [w, f, v] = plek.patterns;
            assert!(
                w < BEHANGEN && f < VLOEREN && v < UITZICHTEN,
                "{}",
                plek.name
            );
        }
        for id in BUILTIN_ROOMS {
            let info = builtin_room(id).expect("room").info;
            // The game font has no accents: "Café" would show a box.
            assert!(info.name.is_ascii(), "{} is plain ASCII", info.name);
        }
        let mut ids: Vec<RoomId> = BUILTIN_ROOMS.to_vec();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), BUILTIN_ROOMS.len(), "no id twice");
    }

    #[test]
    fn the_zwembad_is_big_and_swimmers_get_in_and_out() {
        use pixelplein_protocol::zwembad::landing;
        let (def, mut room) = furnished(ZWEMBAD_ID);
        let layout = room.layout().clone();
        let water: Vec<TilePos> = layout
            .tiles()
            .map(|(pos, _)| pos)
            .filter(|&pos| layout.is_water(pos))
            .collect();
        assert!(water.len() >= 150, "een groot bad: {} tegels", water.len());
        let at =
            |key: &str| -> Vec<&StartItem> { def.spul.iter().filter(|i| i.def == key).collect() };
        let plank = at("springplank")[0];
        let jump = landing(plank.pos, plank.rot).expect("voor de plank");
        assert!(layout.is_water(jump), "de plank wijst naar het water");
        let door = layout.door();
        let hokjes = at("kleedhokje");
        assert!(hokjes.len() >= 4);

        // In kleren: van de deur naar elk kleedhokje, om het water heen.
        room.add_avatar(1).expect("avatar");
        for hokje in &hokjes {
            room.place_avatar(1, door).expect("bij de deur");
            room.walk_to(1, hokje.pos)
                .unwrap_or_else(|e| panic!("naar het hokje op {:?}: {e:?}", hokje.pos));
        }
        // In zwemkleding: vanaf het hokje elke vrije watertegel in, en er
        // weer uit naar het hokje en de deur.
        room.set_swims(1, true).expect("zwemt");
        let free: Vec<TilePos> = water
            .iter()
            .copied()
            .filter(|&t| room.furniture().top_at(t, None).is_none())
            .collect();
        assert!(
            free.len() + 2 >= water.len(),
            "alleen de plank hangt boven het water"
        );
        for &tile in &free {
            room.place_avatar(1, hokjes[0].pos).expect("in het hokje");
            room.walk_to(1, tile)
                .unwrap_or_else(|e| panic!("het water in naar {tile:?}: {e:?}"));
            room.place_avatar(1, tile).expect("in het water");
            room.walk_to(1, hokjes[0].pos)
                .unwrap_or_else(|e| panic!("uit het water vanaf {tile:?}: {e:?}"));
            room.place_avatar(1, tile).expect("in het water");
            room.walk_to(1, door)
                .unwrap_or_else(|e| panic!("naar de deur vanaf {tile:?}: {e:?}"));
        }
    }

    #[test]
    fn deurmatten_link_the_plein_and_the_pleinplekken() {
        let targets = |id| -> Vec<RoomId> {
            builtin_room(id)
                .expect("room")
                .spul
                .iter()
                .filter(|i| i.def == "deurmat")
                .filter_map(|i| i.target)
                .collect()
        };
        let from_plein = targets(PLEIN_ID);
        for plek in &PUBLIC_PLEKKEN {
            assert!(from_plein.contains(&plek.id), "Plein to {}", plek.name);
            assert!(
                targets(plek.id).contains(&PLEIN_ID),
                "{} to the Plein",
                plek.name
            );
        }
        assert!(targets(SPEELHAL_ID).contains(&KLEURVLAK_ID));
        for id in BUILTIN_ROOMS {
            for to in targets(id) {
                assert!(builtin_room(to).is_some() && to != id, "{id:?} to {to:?}");
            }
        }
    }

    #[test]
    fn from_the_door_you_reach_every_mat_and_seat() {
        let catalogue = pixelplein_protocol::Catalogue::builtin();
        for id in BUILTIN_ROOMS {
            let (def, mut room) = furnished(id);
            for item in &def.spul {
                let shape = catalogue.get(&item.def).expect("known").shape();
                if !(shape.sittable || item.def == "deurmat" || item.def == "teleportplaat") {
                    continue;
                }
                room.add_avatar(1).expect("at the door");
                assert!(
                    room.walk_to(1, item.pos).is_ok(),
                    "{}: no way to {} at {:?}",
                    def.info.name,
                    item.def,
                    item.pos
                );
                room.remove_avatar(1);
            }
        }
    }

    #[test]
    fn the_door_lets_owner_and_helpers_through() {
        let owner = UserId(1);
        let helper = UserId(2);
        let visitor = UserId(3);
        let mut access = Access {
            owner: Some(owner),
            rights: BTreeMap::from([(helper, "Helper".to_owned())]),
            guests: BTreeMap::new(),
            door: DoorMode::Locked,
            password_hash: Some("hash".to_owned()),
            everyone_builds: false,
            banned: BTreeMap::new(),
            admitted: BTreeSet::new(),
            invited: BTreeMap::new(),
        };
        assert_eq!(access.entry(owner), Entry::Free);
        assert_eq!(access.entry(helper), Entry::Free);
        assert_eq!(access.entry(visitor), Entry::Locked);
        access.admitted.insert(visitor);
        assert_eq!(
            access.entry(visitor),
            Entry::Free,
            "someone opened the door"
        );
        access.admitted.clear();
        access.door = DoorMode::Password;
        assert_eq!(
            access.entry(visitor),
            Entry::Password(Some("hash".to_owned()))
        );
        access.door = DoorMode::Open;
        assert_eq!(access.entry(visitor), Entry::Free);
        access.banned.insert(visitor, "Bezoeker".to_owned());
        assert_eq!(access.entry(visitor), Entry::Banned);
        access.banned.clear();
        assert!(access.may_build(owner) && access.may_build(helper));
        assert!(!access.may_build(visitor));
        assert!(access.is_owner(owner) && !access.is_owner(helper));
    }

    #[test]
    fn guests_always_get_in_and_a_private_door_keeps_the_rest_out() {
        let owner = UserId(1);
        let helper = UserId(2);
        let guest = UserId(3);
        let visitor = UserId(4);
        let mut access = Access {
            owner: Some(owner),
            rights: BTreeMap::from([(helper, "Helper".to_owned())]),
            guests: BTreeMap::from([(guest, "Gast".to_owned())]),
            door: DoorMode::Private,
            ..Access::default()
        };
        for user in [owner, helper, guest] {
            assert_eq!(access.entry(user), Entry::Free);
        }
        assert_eq!(access.entry(visitor), Entry::Private);
        assert!(!access.may_build(guest), "guests do not build");
        for door in [DoorMode::Locked, DoorMode::Password] {
            access.door = door;
            assert_eq!(access.entry(guest), Entry::Free, "{door:?}");
            assert_ne!(access.entry(visitor), Entry::Free, "{door:?}");
        }
        access.banned.insert(guest, "Gast".to_owned());
        assert_eq!(access.entry(guest), Entry::Banned, "a ban wins");
    }
}
