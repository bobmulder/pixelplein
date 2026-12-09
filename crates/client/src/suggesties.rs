//! Suggesties voor chatcommando's: wie in de chatbalk `/` typt, ziet
//! boven de balk een lijstje gebaren dat past bij wat er al staat
//! (`/zwa` geeft `/zwaai`).
//!
//! - Pijltje omhoog en omlaag kiezen een regel; de gekozen regel is blauw.
//! - Tab vult het gekozen commando in de balk in.
//! - Enter doet het gekozen gebaar meteen, ook als het commando nog niet
//!   af is.
//! - Een klik of tik op een regel doet dat gebaar ook. Op een telefoon
//!   wordt daarna het verborgen tekstveld leeggemaakt ([`VeldLeeg`]).
//!
//! De lijst kent ook de andere schrijfwijzen van een commando (`/wave`,
//! `/hoi`), maar toont altijd het commando uit het Acties-menu. Wie het
//! hele commando al getypt heeft, ziet geen lijst meer: Enter doet het
//! dan toch al.

use bevy::input::keyboard::Key;
use bevy::prelude::*;

use crate::chat::{ChatInput, command_of, command_words};
use crate::editor::gesture_label;
use crate::mobiel::ChatBar;
use crate::room::{GestureChosen, KeyboardTaken};
use crate::ui_hit::{ButtonClicked, ClickButton, Solid};
use crate::uikit::{Look, On, bold};
use pixelplein_protocol::GestureKind;

/// Hoeveel regels de lijst hoogstens tegelijk toont; met de pijltjes
/// schuift hij verder.
pub const MAX_ZICHTBAAR: usize = 6;

/// De gebaren die bij `line` passen, het beste eerst: eerst die waarvan
/// het commando zelf begint met wat er na de `/` staat, dan die met een
/// andere schrijfwijze die zo begint. Leeg als de regel geen begin van
/// een commando is, of als er al een heel commando staat.
pub fn suggesties(line: &str) -> Vec<GestureKind> {
    let Some(word) = line.trim_start().strip_prefix('/') else {
        return Vec::new();
    };
    if word.contains(char::is_whitespace) {
        return Vec::new();
    }
    let word = word.to_lowercase();
    if crate::chat::gesture_command(line).flatten().is_some() {
        return Vec::new();
    }
    let mut out: Vec<GestureKind> = GestureKind::ALL
        .into_iter()
        .filter(|&k| command_words(k)[0].starts_with(&word))
        .collect();
    for kind in GestureKind::ALL {
        if !out.contains(&kind) && command_words(kind).iter().any(|w| w.starts_with(&word)) {
            out.push(kind);
        }
    }
    out
}

/// Welke regel van de lijst gekozen is. Begint weer bovenaan zodra de
/// regel in de balk verandert.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct SuggestieKeuze {
    pub index: usize,
    regel: String,
}

impl SuggestieKeuze {
    /// Bovenaan beginnen als `line` iets anders is dan de vorige keer.
    fn volg(&mut self, line: &str) {
        if self.regel != line {
            self.regel = line.to_owned();
            self.index = 0;
        }
    }
}

/// Wat een toets met de lijst deed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestieToets {
    /// Niets: de chatbalk krijgt de toets zelf.
    Niet,
    /// De lijst heeft de toets gebruikt (een andere regel, of ingevuld).
    Gebruikt,
    /// Doe dit gebaar; de balk is leeg.
    Gebaar(GestureKind),
}

/// Past één toets toe op de lijst bij `line`: pijltjes kiezen, Tab vult
/// in, Enter doet het gekozen gebaar. Andere toetsen, en elke toets
/// zonder lijst, laat hij aan de chatbalk.
pub fn suggestie_toets(line: &mut String, keuze: &mut SuggestieKeuze, key: &Key) -> SuggestieToets {
    let lijst = suggesties(line);
    if lijst.is_empty() {
        return SuggestieToets::Niet;
    }
    keuze.volg(line);
    let n = lijst.len();
    let i = keuze.index.min(n - 1);
    match key {
        Key::ArrowDown => keuze.index = (i + 1) % n,
        Key::ArrowUp => keuze.index = (i + n - 1) % n,
        Key::Tab => {
            *line = command_of(lijst[i]).to_owned();
            keuze.volg(line);
        }
        Key::Enter => {
            line.clear();
            keuze.volg(line);
            return SuggestieToets::Gebaar(lijst[i]);
        }
        _ => return SuggestieToets::Niet,
    }
    SuggestieToets::Gebruikt
}

/// Het eerste van de [`MAX_ZICHTBAAR`] getoonde regels van een lijst van
/// `n`, zodat regel `index` altijd te zien is.
pub fn eerste_zichtbaar(n: usize, index: usize) -> usize {
    if n <= MAX_ZICHTBAAR {
        0
    } else {
        (index + 1)
            .saturating_sub(MAX_ZICHTBAAR)
            .min(n - MAX_ZICHTBAAR)
    }
}

/// Een gebaar is via de lijst gekozen met een klik of tik: het verborgen
/// tekstveld van een telefoon moet weer leeg (`toetsenbord.rs`).
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct VeldLeeg;

/// Het blok met suggesties boven de chatbalk.
#[derive(Component)]
struct SuggestiePaneel;

/// Regel `slot` van het blok, met het gebaar dat er nu staat.
#[derive(Component)]
struct SuggestieRij {
    slot: usize,
    kind: Option<GestureKind>,
}

/// De tekst van een regel: het commando, of de naam van het gebaar.
#[derive(Component)]
struct SuggestieTekst {
    slot: usize,
    commando: bool,
}

/// De keuze en het klikken: draait ook zonder scherm (de tests).
pub struct SuggestiesPlugin;

impl Plugin for SuggestiesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SuggestieKeuze>()
            .add_message::<VeldLeeg>()
            .add_message::<ButtonClicked>()
            .add_systems(
                Update,
                kies_met_klik.in_set(crate::room::RoomSystems::Sources),
            );
    }
}

/// Het blok zelf, alleen in de echte client.
pub struct SuggestiesPaneelPlugin;

impl Plugin for SuggestiesPaneelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (maak_paneel, toon_paneel).chain());
    }
}

fn kies_met_klik(
    mut clicked: MessageReader<ButtonClicked>,
    rijen: Query<&SuggestieRij>,
    mut input: ResMut<ChatInput>,
    mut gestures: MessageWriter<GestureChosen>,
    mut leeg: MessageWriter<VeldLeeg>,
) {
    for ButtonClicked(entity) in clicked.read() {
        if let Ok(SuggestieRij {
            kind: Some(kind), ..
        }) = rijen.get(*entity)
        {
            gestures.write(GestureChosen(*kind));
            input.0.clear();
            leeg.write(VeldLeeg);
        }
    }
}

/// Zet het blok boven de chatbalk zodra die er is.
fn maak_paneel(mut commands: Commands, balken: Query<Entity, Added<ChatBar>>) {
    for balk in &balken {
        commands.entity(balk).with_children(|balk| {
            balk.spawn((
                SuggestiePaneel,
                Solid,
                Look::Panel,
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    bottom: Val::Percent(100.0),
                    left: Val::Px(0.0),
                    min_width: Val::Px(260.0),
                    margin: UiRect::bottom(Val::Px(12.0)),
                    padding: UiRect::all(Val::Px(8.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
            ))
            .with_children(|paneel| {
                for slot in 0..MAX_ZICHTBAAR {
                    paneel
                        .spawn((
                            SuggestieRij { slot, kind: None },
                            ClickButton,
                            Look::Tab,
                            Node {
                                height: Val::Px(34.0),
                                padding: UiRect::horizontal(Val::Px(14.0)),
                                column_gap: Val::Px(10.0),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|rij| {
                            rij.spawn((
                                SuggestieTekst {
                                    slot,
                                    commando: true,
                                },
                                crate::uikit::Label,
                                bold("", 15.0, crate::uikit::INK),
                                TextLayout::no_wrap(),
                            ));
                            rij.spawn((
                                SuggestieTekst {
                                    slot,
                                    commando: false,
                                },
                                crate::uikit::Label,
                                bold("", 13.0, crate::uikit::MUTED),
                                TextLayout::no_wrap(),
                            ));
                        });
                }
            });
        });
    }
}

fn toon_paneel(
    input: Res<ChatInput>,
    taken: Res<KeyboardTaken>,
    mut keuze: ResMut<SuggestieKeuze>,
    mut panelen: Query<&mut Node, With<SuggestiePaneel>>,
    mut rijen: Query<(&mut SuggestieRij, &mut Node, &mut On), Without<SuggestiePaneel>>,
    mut teksten: Query<(&SuggestieTekst, &mut Text)>,
) {
    if !(input.is_changed() || keuze.is_changed() || taken.is_changed()) {
        return;
    }
    let lijst = if taken.any() {
        Vec::new()
    } else {
        suggesties(&input.0)
    };
    keuze.volg(&input.0);
    let index = keuze.index.min(lijst.len().saturating_sub(1));
    let eerste = eerste_zichtbaar(lijst.len(), index);
    let display = if lijst.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut panelen {
        if node.display != display {
            node.display = display;
        }
    }
    let gebaar = |slot: usize| lijst.get(eerste + slot).copied();
    for (mut rij, mut node, mut on) in &mut rijen {
        rij.kind = gebaar(rij.slot);
        let display = if rij.kind.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        on.set_if_neq(On(eerste + rij.slot == index));
    }
    for (tekst, mut text) in &mut teksten {
        let nieuw = match gebaar(tekst.slot) {
            Some(kind) if tekst.commando => command_of(kind),
            Some(kind) => gesture_label(kind),
            None => "",
        };
        if text.0 != nieuw {
            text.0 = nieuw.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_begin_geeft_de_passende_gebaren() {
        assert_eq!(suggesties("/zwa"), vec![GestureKind::Wave]);
        assert_eq!(suggesties("  /ZW"), vec![GestureKind::Wave]);
        // Eerst het commando zelf, dan de andere schrijfwijzen.
        assert_eq!(
            suggesties("/s"),
            vec![
                GestureKind::Jump,
                GestureKind::Sleep,
                GestureKind::Sit,
                GestureKind::Surprised,
                GestureKind::Sad
            ]
        );
        assert_eq!(suggesties("/wa"), vec![GestureKind::Wave]);
        // Alleen de slash: alles uit het Acties-menu.
        assert_eq!(suggesties("/"), GestureKind::ALL.to_vec());
    }

    #[test]
    fn geen_lijst_zonder_slash_na_een_spatie_of_bij_een_heel_commando() {
        assert!(suggesties("").is_empty());
        assert!(suggesties("hoi /zwa").is_empty());
        assert!(suggesties("/zwaai").is_empty());
        assert!(suggesties("/hoi").is_empty());
        assert!(suggesties("/zwa ").is_empty());
        assert!(suggesties("/salto").is_empty());
    }

    #[test]
    fn pijltjes_tab_en_enter() {
        let mut line = "/s".to_owned();
        let mut keuze = SuggestieKeuze::default();
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::ArrowDown),
            SuggestieToets::Gebruikt
        );
        assert_eq!(keuze.index, 1);
        // Omhoog vanaf de eerste gaat naar de laatste.
        suggestie_toets(&mut line, &mut keuze, &Key::ArrowUp);
        suggestie_toets(&mut line, &mut keuze, &Key::ArrowUp);
        assert_eq!(keuze.index, 4);
        // Tab vult het gekozen commando in; daarna is er geen lijst meer.
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Tab),
            SuggestieToets::Gebruikt
        );
        assert_eq!(line, "/huil");
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Enter),
            SuggestieToets::Niet
        );

        // Enter met een half commando doet het gekozen gebaar.
        let mut line = "/zwa".to_owned();
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Enter),
            SuggestieToets::Gebaar(GestureKind::Wave)
        );
        assert!(line.is_empty());
    }

    #[test]
    fn andere_regel_begint_weer_bovenaan_en_letters_gaan_door() {
        let mut line = "/s".to_owned();
        let mut keuze = SuggestieKeuze::default();
        suggestie_toets(&mut line, &mut keuze, &Key::ArrowDown);
        assert_eq!(keuze.index, 1);
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Character("l".into())),
            SuggestieToets::Niet
        );
        line.push('l');
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Enter),
            SuggestieToets::Gebaar(GestureKind::Sleep)
        );
        // Zonder lijst blijven pijltjes en Tab van de chatbalk.
        let mut line = "hoi".to_owned();
        assert_eq!(
            suggestie_toets(&mut line, &mut keuze, &Key::Tab),
            SuggestieToets::Niet
        );
    }

    #[test]
    fn de_gekozen_regel_blijft_in_beeld() {
        assert_eq!(eerste_zichtbaar(4, 3), 0);
        assert_eq!(eerste_zichtbaar(12, 0), 0);
        assert_eq!(eerste_zichtbaar(12, 5), 0);
        assert_eq!(eerste_zichtbaar(12, 6), 1);
        assert_eq!(eerste_zichtbaar(12, 11), 6);
    }
}
