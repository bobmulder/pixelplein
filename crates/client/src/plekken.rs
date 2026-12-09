//! Plekken (design M9): the Plattegrond to go somewhere else, and for an
//! owner the settings of their plek.
//!
//! - "Plattegrond" at the top right opens a list in eight tabs. The first
//!   row is for finding something: the Plekken of the Plein, the most
//!   visited players' Plekken, where your Buren are and a search. The
//!   second is about you: your own Plekken, your favorieten, where you were
//!   lately and where you come often. A click on a line goes there; a door
//!   with a password asks for it first. The star behind a plek puts it in
//!   the tab Favorieten, or takes it out again. Under "Mijn plekken" you
//!   make a new plek from one of six floor plans.
//! - Above the tabs, "Vorige plek" and "Volgende plek" step back and forth
//!   through the Plekken you were in, as in a browser, and "Zomaar ergens
//!   heen" takes you to a Plek with people, chosen by the server.
//! - "Plek aanpassen" shows up in your own plek: name, description, the
//!   door (open, on slot, with a password), how many visitors fit, the
//!   colours of wall and floor, and who else may build. At the bottom you
//!   throw the plek away (a second click makes sure). The tab "Sfeer"
//!   holds the sfeerlicht, the walls and the edge under the floor; the tab
//!   "Regels" who may moderate, stilte, ruilen, walking through each
//!   other and eigen filterwoorden.
//!   "Plattegrond tekenen" opens the sheet to draw its floor plan (see
//!   [`crate::tekenen`]).
//! - A locked door offers "Aanbellen": whoever is inside and may build
//!   there gets a question at the top of the screen and opens, or not.
//!
//! Online only: the server keeps the Plekken (see `pixelplein_protocol::rooms`).

use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use pixelplein_protocol::patroon;
use pixelplein_protocol::rooms::{
    DEFAULT_ROOM_USERS, MAX_DESCRIPTION_CHARS, MAX_FILTER_WORD_CHARS, MAX_FILTER_WORDS,
    MAX_LISTED_ROOMS, MAX_ROOM_NAME_CHARS, MAX_ROOM_PASSWORD_CHARS, MAX_ROOM_USERS,
    MAX_SEARCH_CHARS, ROOM_LIGHTS, filter_words, settings_problem,
};
use pixelplein_protocol::{
    ClientMsg, DoorMode, ErrorCode, FloorEdge, ItemId, LAYOUTS, ROOM_COLOURS, RoomId, RoomInfo,
    RoomOptions, RoomSettings, RoomSummary, RoomTab, ServerMsg, UserId,
};

use crate::net::{Incoming, Outgoing, Session};
use crate::palette;
use crate::room::{
    self, CurrentRoom, DestinationWanted, KeyboardTaken, MijnPatronen, Person, PlekDetails,
};
use crate::tekenen::OpenTekenen;
use crate::ui_hit::{ButtonClicked, ClickButton, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Lines in the Plattegrond list: as many as the server sends at most.
pub const LIST_ROWS: usize = MAX_LISTED_ROOMS;

/// Lines in view at once; the list scrolls for the rest. The half line
/// at the bottom shows that there is more.
const VISIBLE_ROWS: f32 = 8.5;

/// Builders and guests shown in the settings.
pub const PEOPLE_ROWS: usize = 6;

/// Plekken remembered for "Vorige plek" and "Volgende plek".
pub const HISTORY_LEN: usize = 20;

/// The tabs of the Plattegrond.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tab {
    #[default]
    Plein,
    Popular,
    Mine,
    Favorites,
    Search,
    Recent,
    Frequent,
    Buren,
}

impl Tab {
    /// The first row of tabs: to find something.
    pub const FIND: [Tab; 4] = [Tab::Plein, Tab::Popular, Tab::Buren, Tab::Search];
    /// The second row: about you.
    pub const YOURS: [Tab; 4] = [Tab::Mine, Tab::Favorites, Tab::Recent, Tab::Frequent];

    /// Only for players with an account.
    pub fn needs_account(self) -> bool {
        matches!(
            self,
            Tab::Mine | Tab::Favorites | Tab::Recent | Tab::Frequent | Tab::Buren
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Plein => Tekst::HetPlein.tekst(),
            Tab::Popular => Tekst::Populair.tekst(),
            Tab::Mine => Tekst::MijnPlekken.tekst(),
            Tab::Favorites => Tekst::Favorieten.tekst(),
            Tab::Search => Tekst::Zoeken.tekst(),
            Tab::Recent => Tekst::NetBezocht.tekst(),
            Tab::Frequent => Tekst::VaakHier.tekst(),
            Tab::Buren => Tekst::BijBuren.tekst(),
        }
    }

    /// What to ask the server for; `query` for the search tab.
    pub fn request(self, query: &str) -> RoomTab {
        match self {
            Tab::Plein => RoomTab::Plein,
            Tab::Popular => RoomTab::Popular,
            Tab::Mine => RoomTab::Mine,
            Tab::Favorites => RoomTab::Favorites,
            Tab::Search => RoomTab::Search {
                query: query.trim().to_owned(),
            },
            Tab::Recent => RoomTab::Recent,
            Tab::Frequent => RoomTab::Frequent,
            Tab::Buren => RoomTab::Buren,
        }
    }

    fn of(tab: &RoomTab) -> Self {
        match tab {
            RoomTab::Plein => Tab::Plein,
            RoomTab::Popular => Tab::Popular,
            RoomTab::Mine => Tab::Mine,
            RoomTab::Favorites => Tab::Favorites,
            RoomTab::Search { .. } => Tab::Search,
            RoomTab::Recent => Tab::Recent,
            RoomTab::Frequent => Tab::Frequent,
            RoomTab::Buren => Tab::Buren,
        }
    }
}

/// The text fields of both panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Search,
    NewName,
    DoorPassword,
    Name,
    Description,
    NewPassword,
    RightsName,
    FilterWords,
}

/// Longest text of eigen filterwoorden: all of them at their longest,
/// with a `*` and a space each.
const MAX_FILTER_TEXT: usize = MAX_FILTER_WORDS * (MAX_FILTER_WORD_CHARS + 2);

impl Field {
    fn max_chars(self) -> usize {
        match self {
            Field::Search => MAX_SEARCH_CHARS,
            Field::NewName | Field::Name => MAX_ROOM_NAME_CHARS,
            Field::DoorPassword | Field::NewPassword => MAX_ROOM_PASSWORD_CHARS,
            Field::Description => MAX_DESCRIPTION_CHARS,
            Field::RightsName => pixelplein_protocol::auth::MAX_NAME_CHARS,
            Field::FilterWords => MAX_FILTER_TEXT,
        }
    }

    fn secret(self) -> bool {
        matches!(self, Field::DoorPassword | Field::NewPassword)
    }

    fn in_settings(self) -> bool {
        matches!(
            self,
            Field::Name
                | Field::Description
                | Field::NewPassword
                | Field::RightsName
                | Field::FilterWords
        )
    }
}

/// The settings as the owner is editing them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub description: String,
    pub door: DoorMode,
    /// A new password for the door; empty keeps the old one.
    pub password: String,
    pub max_users: u16,
    pub wall: u8,
    pub floor: u8,
    /// Behang, vloerpatroon en uitzicht (zie `pixelplein_protocol::patroon`).
    pub wall_pattern: u8,
    pub floor_pattern: u8,
    pub view: u8,
    /// Sfeer en regels; the filterwoorden are in `filter_text`.
    pub options: RoomOptions,
    /// The eigen filterwoorden as typed, with spaces between them.
    pub filter_text: String,
}

/// A rule of the plek that is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rule {
    /// The walls along the back show.
    Walls,
    BuildersModerate,
    Quiet,
    /// Ruilen can.
    Trade,
    WalkThrough,
}

impl Rule {
    /// The rules on the tab Regels, in order.
    pub const REGELS: [Rule; 4] = [
        Rule::BuildersModerate,
        Rule::Quiet,
        Rule::Trade,
        Rule::WalkThrough,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Rule::Walls => Tekst::Muren.tekst(),
            Rule::BuildersModerate => Tekst::RegelBouwersModereren.tekst(),
            Rule::Quiet => Tekst::RegelStilte.tekst(),
            Rule::Trade => Tekst::RegelRuilen.tekst(),
            Rule::WalkThrough => Tekst::RegelDoorElkaarLopen.tekst(),
        }
    }
}

/// The tabs of the window Plek aanpassen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum SettingsTab {
    #[default]
    Plek,
    Sfeer,
    Regels,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 3] = [SettingsTab::Plek, SettingsTab::Sfeer, SettingsTab::Regels];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Plek => Tekst::TabPlek.tekst(),
            SettingsTab::Sfeer => Tekst::TabSfeer.tekst(),
            SettingsTab::Regels => Tekst::TabRegels.tekst(),
        }
    }
}

/// The name of a sfeerlicht.
pub fn light_label(light: u8) -> &'static str {
    match light {
        1 => Tekst::LichtWarm.tekst(),
        2 => Tekst::LichtKoel.tekst(),
        3 => Tekst::LichtAvond.tekst(),
        4 => Tekst::LichtNacht.tekst(),
        _ => Tekst::Gewoon.tekst(),
    }
}

/// The name of an edge under the floor.
pub fn edge_label(edge: FloorEdge) -> &'static str {
    match edge {
        FloorEdge::None => Tekst::RandGeen.tekst(),
        FloorEdge::Thin => Tekst::RandDun.tekst(),
        FloorEdge::Normal => Tekst::Gewoon.tekst(),
        FloorEdge::Thick => Tekst::BordDik.tekst(),
    }
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            door: DoorMode::Open,
            password: String::new(),
            max_users: DEFAULT_ROOM_USERS,
            wall: 0,
            floor: 0,
            wall_pattern: 0,
            floor_pattern: 0,
            view: 0,
            options: RoomOptions::default(),
            filter_text: String::new(),
        }
    }
}

impl Draft {
    /// The settings of a plek, to start editing.
    pub fn of(info: &RoomInfo) -> Self {
        Self {
            name: info.name.clone(),
            description: info.description.clone(),
            door: info.door,
            password: String::new(),
            max_users: info.max_users,
            wall: info.wall,
            floor: info.floor,
            wall_pattern: info.wall_pattern,
            floor_pattern: info.floor_pattern,
            view: info.view,
            options: info.options.clone(),
            filter_text: info.options.filter_words.join(" "),
        }
    }

    /// Whether `rule` is on.
    pub fn rule(&self, rule: Rule) -> bool {
        let o = &self.options;
        match rule {
            Rule::Walls => !o.hide_walls,
            Rule::BuildersModerate => o.builders_moderate,
            Rule::Quiet => o.quiet,
            Rule::Trade => !o.no_trade,
            Rule::WalkThrough => o.walk_through,
        }
    }

    /// Turns `rule` on or off.
    pub fn set_rule(&mut self, rule: Rule, on: bool) {
        let o = &mut self.options;
        match rule {
            Rule::Walls => o.hide_walls = !on,
            Rule::BuildersModerate => o.builders_moderate = on,
            Rule::Quiet => o.quiet = on,
            Rule::Trade => o.no_trade = !on,
            Rule::WalkThrough => o.walk_through = on,
        }
    }

    /// The settings to send, or why they cannot be saved.
    pub fn settings(&self) -> Result<RoomSettings, String> {
        let settings = RoomSettings {
            name: self.name.trim().to_owned(),
            description: self.description.trim().to_owned(),
            door: self.door,
            password: (!self.password.is_empty()).then(|| self.password.clone()),
            max_users: self.max_users,
            wall: self.wall,
            floor: self.floor,
            wall_pattern: self.wall_pattern,
            floor_pattern: self.floor_pattern,
            view: self.view,
            options: RoomOptions {
                filter_words: filter_words(&self.filter_text),
                ..self.options.clone()
            },
        };
        match settings_problem(&settings) {
            Some(problem) => Err(problem.to_owned()),
            None => Ok(settings),
        }
    }
}

/// Het volgende patroon van `soort` na `nu` dat de speler mag kiezen
/// (gratis of gekocht); na het laatste weer het gratis eerste.
pub fn volgend_patroon(soort: patroon::Soort, nu: u8, eigen: &MijnPatronen) -> u8 {
    let aantal = soort.aantal();
    (1..=aantal)
        .map(|stap| (nu + stap) % aantal)
        .find(|&nr| patroon::patroon(soort, nr).is_some_and(|p| eigen.heeft(p)))
        .unwrap_or(0)
}

/// De naam van patroon `nr` van `soort`, zoals op de knop.
pub fn patroon_naam(soort: patroon::Soort, nr: u8) -> &'static str {
    patroon::patroon(soort, nr).map_or("", |p| p.naam.tekst())
}

/// The label of a door choice in the settings.
pub fn door_label(door: DoorMode) -> &'static str {
    match door {
        DoorMode::Open => Tekst::DeurOpen.tekst(),
        DoorMode::Locked => Tekst::DeurOpSlot.tekst(),
        DoorMode::Password => Tekst::Wachtwoord.tekst(),
        DoorMode::Private => Tekst::DeurPrive.tekst(),
    }
}

/// What a door choice means, under the choices.
pub fn door_hint(door: DoorMode) -> &'static str {
    match door {
        DoorMode::Open => Tekst::DeurUitlegOpen.tekst(),
        DoorMode::Locked => Tekst::DeurUitlegSlot.tekst(),
        DoorMode::Password => Tekst::DeurUitlegWachtwoord.tekst(),
        DoorMode::Private => Tekst::DeurUitlegPrive.tekst(),
    }
}

/// One line of the list of builders and guests.
pub fn person_text(person: &Person) -> String {
    match person {
        Person::Builder(name) => tekst!(NaamBouwt, name),
        Person::Guest(name) => tekst!(NaamIsGast, name),
    }
}

/// The note under the list when not everyone fits.
pub fn more_people_text(people: usize) -> String {
    match people.checked_sub(PEOPLE_ROWS) {
        Some(n) if n > 0 => tekst!(EnNogMeer, n),
        _ => String::new(),
    }
}

/// One line of the Plattegrond.
pub fn row_text(room: &RoomSummary) -> String {
    let mut parts = vec![room.name.clone()];
    if let Some(owner) = &room.owner {
        parts.push(tekst!(VanEigenaar, owner));
    }
    parts.push(format!("{}/{}", room.users, room.max_users));
    if !room.buren.is_empty() {
        parts.push(tekst!(MetBuren, names = room.buren.join(", ")));
    }
    if room.door != DoorMode::Open {
        parts.push(
            match room.door {
                DoorMode::Locked => Tekst::OpSlot.tekst(),
                DoorMode::Private => Tekst::Prive.tekst(),
                _ => "wachtwoord",
            }
            .to_owned(),
        );
    }
    parts.join(" | ")
}

/// Both panels and everything typed in them.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct Plekken {
    pub map_open: bool,
    pub tab: Tab,
    pub rooms: Vec<RoomSummary>,
    pub search: String,
    /// The form for a new plek is open (on the tab "Mijn plekken").
    pub creating: bool,
    pub new_name: String,
    /// Index in [`LAYOUTS`].
    pub new_layout: usize,
    /// The plek we asked to enter, waiting for the server.
    pub joining: Option<(RoomId, String)>,
    /// Its door wants a password.
    pub asks_password: bool,
    /// The plek whose locked door we stand at: we may ring.
    pub locked: Option<(RoomId, String)>,
    /// We rang there and wait for an answer.
    pub ringing: bool,
    pub door_password: String,
    pub map_message: String,
    /// Picking where this deurmat goes: a click on a plek points the mat
    /// there instead of going there.
    pub picking: Option<u64>,

    /// The plek we just made: its settings open when we arrive.
    pub just_made: Option<RoomId>,

    pub settings_open: bool,
    pub settings_tab: SettingsTab,
    pub draft: Draft,
    pub rights_name: String,
    pub settings_message: String,
    /// "Plek weggooien" was clicked once; the next click throws it away.
    pub confirm_delete: bool,

    /// Who rings at the door of the plek we are in, oldest first.
    pub bells: Vec<(UserId, String)>,

    /// The Plekken we were in, oldest first, for "Vorige plek" and
    /// "Volgende plek"; at most [`HISTORY_LEN`].
    pub history: Vec<(RoomId, String)>,
    /// Where in [`Self::history`] we are.
    pub history_pos: usize,
    /// We step to this place in the history, waiting for the server.
    pub stepping: Option<usize>,

    pub focus: Option<Field>,
}

/// What a key press in a field asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKey {
    Submit,
    Close,
    Typed,
}

impl Plekken {
    fn field_mut(&mut self, field: Field) -> &mut String {
        match field {
            Field::Search => &mut self.search,
            Field::NewName => &mut self.new_name,
            Field::DoorPassword => &mut self.door_password,
            Field::Name => &mut self.draft.name,
            Field::Description => &mut self.draft.description,
            Field::NewPassword => &mut self.draft.password,
            Field::RightsName => &mut self.rights_name,
            Field::FilterWords => &mut self.draft.filter_text,
        }
    }

    pub fn field(&self, field: Field) -> &str {
        match field {
            Field::Search => &self.search,
            Field::NewName => &self.new_name,
            Field::DoorPassword => &self.door_password,
            Field::Name => &self.draft.name,
            Field::Description => &self.draft.description,
            Field::NewPassword => &self.draft.password,
            Field::RightsName => &self.rights_name,
            Field::FilterWords => &self.draft.filter_text,
        }
    }

    /// Applies one key press to the focused field.
    pub fn key(&mut self, key: &Key, text: Option<&str>) -> FieldKey {
        let Some(field) = self.focus else {
            return FieldKey::Typed;
        };
        match key {
            Key::Enter => return FieldKey::Submit,
            Key::Escape => return FieldKey::Close,
            Key::Backspace => {
                self.field_mut(field).pop();
            }
            _ => {
                let typed = match (text, key) {
                    (Some(text), _) => text,
                    (None, Key::Character(c)) => c.as_str(),
                    (None, Key::Space) => " ",
                    (None, _) => "",
                };
                let max = field.max_chars();
                let value = self.field_mut(field);
                for c in typed.chars() {
                    if !c.is_control() && value.chars().count() < max {
                        value.push(c);
                    }
                }
            }
        }
        FieldKey::Typed
    }

    /// Whether a field of an open panel has the keyboard.
    pub fn typing(&self) -> bool {
        match self.focus {
            Some(field) if field.in_settings() => self.settings_open,
            Some(_) => self.map_open,
            None => false,
        }
    }

    /// The place in the history one step back or forward, if there is
    /// one.
    pub fn step(&self, back: bool) -> Option<usize> {
        if back {
            self.history_pos.checked_sub(1)
        } else {
            Some(self.history_pos + 1).filter(|&i| i < self.history.len())
        }
    }

    /// We arrived in Plek `id`: by stepping to place `stepping` in the
    /// history, or else as a new step that forgets the way forward.
    pub fn arrived(&mut self, id: RoomId, name: &str, stepping: Option<usize>) {
        if let Some(i) = stepping.filter(|&i| self.history.get(i).is_some_and(|(h, _)| *h == id)) {
            self.history_pos = i;
            self.history[i].1 = name.to_owned();
            return;
        }
        if self
            .history
            .get(self.history_pos)
            .is_some_and(|(h, _)| *h == id)
        {
            return;
        }
        self.history.truncate(self.history_pos + 1);
        self.history.push((id, name.to_owned()));
        if self.history.len() > HISTORY_LEN {
            self.history.remove(0);
        }
        self.history_pos = self.history.len() - 1;
    }

    fn show_message(&mut self, message: &str) {
        if self.settings_open {
            self.settings_message = message.to_owned();
        } else {
            self.map_open = true;
            self.map_message = message.to_owned();
        }
    }
}

/// What a button of the panels does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlekButton {
    ToggleMap,
    ToggleSettings,
    CloseMap,
    CloseSettings,
    Tab(Tab),
    Search,
    /// Go to the plek on this line of the list.
    Row(usize),
    /// Put a star on the plek on this line, or take it off.
    Star(usize),
    /// Back to the plek before this one.
    Previous,
    /// Forward again, after "Vorige plek".
    Next,
    /// "Zomaar ergens heen": the server picks a plek with people.
    Random,
    NewPlek,
    Layout(usize),
    Create,
    EnterWithPassword,
    Focus(Field),
    /// Choose this door.
    Door(DoorMode),
    FewerUsers,
    MoreUsers,
    Wall,
    Floor,
    /// Het volgende behang dat je hebt.
    WallPattern,
    /// Het volgende vloerpatroon dat je hebt.
    FloorPattern,
    /// Het volgende uitzicht dat je hebt.
    View,
    Save,
    GiveRights,
    /// Put the typed name on the guest list.
    AddGuest,
    /// Take the builder or guest on this line off the list.
    RemovePerson(usize),
    /// Open the sheet to draw the floor plan (see [`crate::tekenen`]).
    DrawLayout,
    /// Throw the plek away; asks once more first.
    Delete,
    /// Show this tab of Plek aanpassen.
    SettingsTab(SettingsTab),
    /// Choose this sfeerlicht.
    Light(u8),
    /// Choose this edge under the floor.
    Edge(FloorEdge),
    /// Turn a rule on (`true`) or off.
    Rule(Rule, bool),
    /// Ring the bell at the locked door.
    Ring,
    /// Open the door for whoever rang first, or not.
    AnswerBell(bool),
}

/// Parts of the panels that come and go.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Map,
    Settings,
    SettingsButton,
    SearchRow,
    PasswordRow,
    Create,
    CreateForm,
    NewPassword,
    BellRow,
    Doorbell,
    /// One tab of Plek aanpassen.
    Page(SettingsTab),
}

#[derive(Component)]
struct PasswordLabel;

#[derive(Component)]
struct UsersCount;

#[derive(Component)]
struct ButtonText(PlekButton);

#[derive(Component)]
struct FieldText(Field);

#[derive(Component)]
struct MapMessage;

#[derive(Component)]
struct SettingsMessage;

#[derive(Component)]
struct DoorbellText;

#[derive(Component)]
struct DoorHint;

#[derive(Component)]
struct MorePeople;

#[derive(Component)]
struct PersonRow(usize);

/// The scrolling list of the Plattegrond.
#[derive(Component)]
struct RoomListNode;

/// One line of the Plattegrond: the plek and its star.
#[derive(Component)]
struct ListLine(usize);

/// The star on this line of the Plattegrond.
#[derive(Component)]
struct StarIcon(usize);

#[derive(Component)]
struct PersonText(usize);

/// The Plattegrond and the plek settings. Online only.
pub struct PlekkenPlugin;

impl Plugin for PlekkenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<OpenTekenen>()
            .init_resource::<Plekken>()
            .add_systems(Startup, spawn_panels)
            .add_systems(
                Update,
                (receive, pick_destination, press_buttons, type_keys)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (
                    show_panels,
                    show_texts,
                    colour_buttons,
                    colour_stars,
                    scroll_to_top,
                )
                    .in_set(room::RoomSystems::Views),
            )
            .add_systems(Update, map_button.before(room::RoomSystems::Sources));
    }
}

/// The plek's name in the status bar opens the Plattegrond.
fn map_button(mut commands: Commands, parts: Query<Entity, Added<crate::hud::PlekDeel>>) {
    for entity in &parts {
        commands.entity(entity).insert((
            PlekButton::ToggleMap,
            crate::ui_hit::ClickButton,
            crate::uikit::Tip(Tekst::Plattegrond.tekst().to_owned()),
        ));
    }
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

/// A button whose label can change (see [`ButtonText`]).
fn button(parent: &mut ChildSpawnerCommands, label: &str, action: PlekButton, width: f32) {
    button_as(parent, label, action, width, crate::uikit::Look::Button);
}

/// A button with another look of the kit: a tab, the main button, danger.
fn button_as(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: PlekButton,
    width: f32,
    look: crate::uikit::Look,
) {
    let mut knop = parent.spawn((
        ClickButton,
        action,
        Node {
            width: Val::Px(width),
            height: Val::Px(28.0),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(Val::Px(8.0)),
            ..default()
        },
        look,
    ));
    knop.with_children(|b| {
        b.spawn((ButtonText(action), text(label, 13.0, palette::PANEL_TEXT)));
    });
    // Behang, vloerpatroon en uitzicht gaan weg als hun flag uit staat.
    if matches!(
        action,
        PlekButton::WallPattern | PlekButton::FloorPattern | PlekButton::View
    ) {
        knop.insert(crate::net::FlagKnop(pixelplein_protocol::Flag::Patronen));
    }
}

fn field(parent: &mut ChildSpawnerCommands, which: Field, width: f32) {
    parent
        .spawn((
            ClickButton,
            PlekButton::Focus(which),
            Node {
                width: Val::Px(width),
                height: Val::Px(28.0),
                padding: UiRect::horizontal(Val::Px(8.0)),
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            crate::uikit::Look::Field,
        ))
        .with_children(|f| {
            f.spawn((FieldText(which), text("", 14.0, palette::PANEL_TEXT)));
        });
}

fn row(gap: f32) -> Node {
    Node {
        column_gap: Val::Px(gap),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        ..default()
    }
}

fn spawn_panels(mut commands: Commands, bars: Option<Res<crate::uikit::Toolbars>>) {
    use crate::uikit::{Bar, PixelIcon, slot, spawn_tool};
    // Plek aanpassen in the werkbalk, only in your own plek; the
    // Plattegrond opens from the plek's name in the status bar.
    let action = PlekButton::ToggleSettings;
    let tool = spawn_tool(
        &mut commands,
        bars.as_deref(),
        Bar::Bottom,
        slot::PLEK,
        PixelIcon::Potlood,
        action,
    );
    commands
        .entity(tool)
        .insert(Part::SettingsButton)
        .with_child((
            ButtonText(action),
            text(Tekst::PlekAanpassen.tekst(), 13.0, palette::PANEL_TEXT),
        ));

    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(84.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    Part::Map,
                    Solid,
                    crate::uikit::window_node(MAP_WIDTH),
                    crate::uikit::Look::Panel,
                ))
                .with_children(spawn_map);
            centre
                .spawn((
                    Part::Settings,
                    Solid,
                    crate::uikit::window_node(SETTINGS_WIDTH),
                    crate::uikit::Look::Panel,
                ))
                .with_children(spawn_settings);
        });
    spawn_doorbell(&mut commands);
}

/// Width of the star behind a line of the Plattegrond.
const STAR_WIDTH: f32 = 34.0;

fn spawn_map(panel: &mut ChildSpawnerCommands) {
    use crate::uikit::{Accent, Look, PixelIcon};
    crate::uikit::spawn_window_bar(
        panel,
        Accent::Green,
        PixelIcon::Kaart,
        Tekst::Plattegrond.tekst(),
        (),
        PlekButton::CloseMap,
    );
    panel.spawn(row(6.0)).with_children(|nav| {
        button(nav, Tekst::VorigePlek.tekst(), PlekButton::Previous, 0.0);
        button(nav, Tekst::VolgendePlek.tekst(), PlekButton::Next, 0.0);
        button_as(
            nav,
            Tekst::ZomaarErgensHeen.tekst(),
            PlekButton::Random,
            0.0,
            Look::Primary,
        );
    });
    for tabs in [Tab::FIND, Tab::YOURS] {
        panel
            .spawn(crate::uikit::segment_row())
            .with_children(|row| {
                for tab in tabs {
                    button_as(row, tab.label(), PlekButton::Tab(tab), 0.0, Look::Tab);
                }
            });
    }
    panel
        .spawn((Part::SearchRow, row(6.0)))
        .with_children(|search| {
            field(search, Field::Search, MAP_INNER - 90.0);
            button(search, Tekst::Zoek.tekst(), PlekButton::Search, 74.0);
        });
    let list = Node {
        max_height: Val::Px(VISIBLE_ROWS * 38.0 - 4.0),
        overflow: Overflow::scroll_y(),
        ..column(4.0)
    };
    panel.spawn((RoomListNode, list)).with_children(|list| {
        for i in 0..LIST_ROWS {
            list.spawn((ListLine(i), row(6.0))).with_children(|line| {
                line.spawn((
                    ClickButton,
                    PlekButton::Row(i),
                    Node {
                        width: Val::Px(MAP_INNER - STAR_WIDTH - 6.0),
                        height: Val::Px(34.0),
                        padding: UiRect::horizontal(Val::Px(10.0)),
                        align_items: AlignItems::Center,
                        overflow: Overflow::clip(),
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    crate::uikit::Look::Tile,
                ))
                .with_children(|b| {
                    b.spawn((
                        ButtonText(PlekButton::Row(i)),
                        text("", 13.0, palette::PANEL_TEXT),
                        TextLayout::no_wrap(),
                    ));
                });
                line.spawn((
                    ClickButton,
                    PlekButton::Star(i),
                    crate::uikit::Tip(Tekst::ZetSter.tekst().to_owned()),
                    Node {
                        width: Val::Px(STAR_WIDTH),
                        height: Val::Px(34.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        ..default()
                    },
                    crate::uikit::Look::Tile,
                ))
                .with_children(|b| {
                    b.spawn((
                        StarIcon(i),
                        crate::uikit::icon_node(crate::uikit::PixelIcon::Ster, 2.0),
                    ));
                });
            });
        }
    });
    panel
        .spawn((Part::PasswordRow, column(6.0)))
        .with_children(|part| {
            part.spawn((PasswordLabel, text("", 13.0, palette::PANEL_HINT)));
            part.spawn(row(6.0)).with_children(|r| {
                field(r, Field::DoorPassword, MAP_INNER - 140.0);
                button(
                    r,
                    Tekst::NaarBinnen.tekst(),
                    PlekButton::EnterWithPassword,
                    120.0,
                );
            });
        });
    panel
        .spawn((Part::BellRow, row(6.0)))
        .with_children(|r| button(r, Tekst::Aanbellen.tekst(), PlekButton::Ring, 120.0));
    panel
        .spawn((Part::Create, column(6.0)))
        .with_children(|part| {
            button_as(
                part,
                Tekst::NieuwePlek.tekst(),
                PlekButton::NewPlek,
                130.0,
                Look::Primary,
            );
            part.spawn((Part::CreateForm, column(6.0)))
                .with_children(|form| {
                    form.spawn(text(Tekst::NaamPlek.tekst(), 13.0, palette::PANEL_HINT));
                    field(form, Field::NewName, MAP_INNER);
                    form.spawn(text(Tekst::Plattegrond.tekst(), 13.0, palette::PANEL_HINT));
                    form.spawn(Node {
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        row_gap: Val::Px(6.0),
                        width: Val::Px(MAP_INNER),
                        ..default()
                    })
                    .with_children(|grid| {
                        for (i, layout) in LAYOUTS.iter().enumerate() {
                            button_as(
                                grid,
                                layout.name.tekst(),
                                PlekButton::Layout(i),
                                0.0,
                                Look::Tab,
                            );
                        }
                    });
                    button_as(
                        form,
                        Tekst::MaakPlek.tekst(),
                        PlekButton::Create,
                        130.0,
                        Look::Primary,
                    );
                });
        });
    panel.spawn((
        MapMessage,
        text("", 13.0, palette::PANEL_HINT),
        Node {
            max_width: Val::Px(MAP_INNER),
            ..default()
        },
    ));
}

fn spawn_settings(panel: &mut ChildSpawnerCommands) {
    use crate::uikit::{Accent, Look, PixelIcon, field_label, section, segment_row};
    crate::uikit::spawn_window_bar(
        panel,
        Accent::Violet,
        PixelIcon::Potlood,
        Tekst::PlekAanpassen.tekst(),
        (),
        PlekButton::CloseSettings,
    );
    panel.spawn(crate::uikit::segment_row()).with_children(|r| {
        for tab in SettingsTab::ALL {
            button_as(r, tab.label(), PlekButton::SettingsTab(tab), 0.0, Look::Tab);
        }
    });
    let page = |tab| (section(), Part::Page(tab));
    // Name and description.
    panel.spawn(page(SettingsTab::Plek)).with_children(|part| {
        for (label, which) in [
            (Tekst::Naam.tekst(), Field::Name),
            (Tekst::Omschrijving.tekst(), Field::Description),
        ] {
            part.spawn(field_label(label));
            field(part, which, SECTION_INNER);
        }
    });
    // Who may come in.
    panel.spawn(page(SettingsTab::Plek)).with_children(|part| {
        part.spawn(field_label(Tekst::WieBinnen.tekst()));
        part.spawn(segment_row()).with_children(|r| {
            for door in DoorMode::ALL {
                button_as(r, door_label(door), PlekButton::Door(door), 0.0, Look::Tab);
            }
        });
        part.spawn((
            DoorHint,
            text("", 13.0, palette::PANEL_HINT),
            Node {
                max_width: Val::Px(SECTION_INNER),
                ..default()
            },
        ));
        part.spawn((Part::NewPassword, column(6.0)))
            .with_children(|pw| {
                pw.spawn(field_label(Tekst::NieuwWachtwoordLeegLaten.tekst()));
                field(pw, Field::NewPassword, SECTION_INNER);
            });
    });
    // The plek itself: how many, colours, floor plan.
    panel.spawn(page(SettingsTab::Plek)).with_children(|part| {
        part.spawn(row(6.0)).with_children(|r| {
            r.spawn(field_label(Tekst::Bezoekers.tekst()));
            button(r, "-", PlekButton::FewerUsers, 34.0);
            r.spawn((
                UsersCount,
                text("", 15.0, palette::PANEL_TEXT),
                Node {
                    width: Val::Px(30.0),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
            ));
            button(r, "+", PlekButton::MoreUsers, 34.0);
        });
        // Wat bij de muur hoort boven, wat bij de vloer eronder.
        part.spawn(segment_row()).with_children(|r| {
            button(r, "", PlekButton::Wall, 160.0);
            button(r, "", PlekButton::WallPattern, 160.0);
            button(r, "", PlekButton::View, 160.0);
        });
        part.spawn(segment_row()).with_children(|r| {
            button(r, "", PlekButton::Floor, 160.0);
            button(r, "", PlekButton::FloorPattern, 160.0);
            button(
                r,
                Tekst::PlattegrondTekenen.tekst(),
                PlekButton::DrawLayout,
                160.0,
            );
        });
        part.spawn((
            text(Tekst::PatronenOpDeMarkt.tekst(), 13.0, palette::PANEL_HINT),
            crate::net::FlagKnop(pixelplein_protocol::Flag::Patronen),
        ));
    });
    // Who may always come in or build.
    panel.spawn(page(SettingsTab::Plek)).with_children(|part| {
        part.spawn(field_label(Tekst::VasteGastenEnBouwers.tekst()));
        field(part, Field::RightsName, SECTION_INNER);
        part.spawn(segment_row()).with_children(|r| {
            button(r, Tekst::MagAltijdBinnen.tekst(), PlekButton::AddGuest, 0.0);
            button(r, Tekst::MagBouwen.tekst(), PlekButton::GiveRights, 0.0);
        });
        for i in 0..PEOPLE_ROWS {
            part.spawn((
                PersonRow(i),
                Node {
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceBetween,
                    ..default()
                },
            ))
            .with_children(|r| {
                r.spawn((
                    PersonText(i),
                    text("", 14.0, palette::PANEL_TEXT),
                    Node {
                        flex_shrink: 1.0,
                        ..default()
                    },
                ));
                button(r, Tekst::Weg.tekst(), PlekButton::RemovePerson(i), 60.0);
            });
        }
        part.spawn((MorePeople, text("", 12.0, palette::PANEL_HINT)));
    });
    // Sfeer: the light, the walls and the edge under the floor.
    panel.spawn(page(SettingsTab::Sfeer)).with_children(|part| {
        part.spawn(field_label(Tekst::Sfeerlicht.tekst()));
        part.spawn(segment_row()).with_children(|r| {
            for light in 0..ROOM_LIGHTS {
                button_as(
                    r,
                    light_label(light),
                    PlekButton::Light(light),
                    0.0,
                    Look::Tab,
                );
            }
        });
        part.spawn(field_label(Tekst::RandOnderVloer.tekst()));
        part.spawn(segment_row()).with_children(|r| {
            for edge in FloorEdge::ALL {
                button_as(r, edge_label(edge), PlekButton::Edge(edge), 0.0, Look::Tab);
            }
        });
        spawn_rule(part, Rule::Walls);
    });
    // Regels: who moderates, stilte, ruilen, walking, filterwoorden.
    panel
        .spawn(page(SettingsTab::Regels))
        .with_children(|part| {
            for rule in Rule::REGELS {
                spawn_rule(part, rule);
            }
            part.spawn(field_label(Tekst::EigenFilterwoorden.tekst()));
            field(part, Field::FilterWords, SECTION_INNER);
        });
    panel.spawn((
        SettingsMessage,
        text("", 13.0, palette::PANEL_HINT),
        Node {
            max_width: Val::Px(SETTINGS_WIDTH - 32.0),
            ..default()
        },
    ));
    panel
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            ..crate::uikit::footer_row()
        })
        .with_children(|r| {
            button_as(r, "", PlekButton::Delete, 0.0, Look::Danger);
            button_as(
                r,
                Tekst::Bewaar.tekst(),
                PlekButton::Save,
                110.0,
                Look::Primary,
            );
        });
}

/// A rule with its name and the choice Aan or Uit.
fn spawn_rule(part: &mut ChildSpawnerCommands, rule: Rule) {
    use crate::uikit::{Look, field_label, segment_row};
    part.spawn(Node {
        column_gap: Val::Px(8.0),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    })
    .with_children(|r| {
        r.spawn((
            field_label(rule.label()),
            Node {
                flex_shrink: 1.0,
                ..default()
            },
        ));
        r.spawn(segment_row()).with_children(|choice| {
            for (on, label) in [
                (true, Tekst::Aan.tekst()),
                (false, Tekst::Uittrekken.tekst()),
            ] {
                button_as(choice, label, PlekButton::Rule(rule, on), 0.0, Look::Tab);
            }
        });
    });
}

/// Widths of the two windows, and of what fits inside them.
/// Wide enough for the five tabs on one line.
const MAP_WIDTH: f32 = 544.0;
const MAP_INNER: f32 = MAP_WIDTH - 2.0 * crate::uikit::WINDOW_EDGE;
const SETTINGS_WIDTH: f32 = 420.0;
const SECTION_INNER: f32 = SETTINGS_WIDTH - 32.0 - 24.0;

/// The question for who may open: someone rings at the door.
fn spawn_doorbell(commands: &mut Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            top: Val::Px(54.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|centre| {
            centre
                .spawn((
                    Part::Doorbell,
                    Solid,
                    Node {
                        display: Display::None,
                        column_gap: Val::Px(10.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)),
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        ..default()
                    },
                    crate::uikit::Look::Panel,
                ))
                .with_children(|panel| {
                    panel.spawn((DoorbellText, text("", 14.0, palette::PANEL_TEXT)));
                    button_as(
                        panel,
                        Tekst::DoeOpen.tekst(),
                        PlekButton::AnswerBell(true),
                        96.0,
                        crate::uikit::Look::Primary,
                    );
                    button(
                        panel,
                        Tekst::NietNu.tekst(),
                        PlekButton::AnswerBell(false),
                        80.0,
                    );
                });
        });
}

/// What the doorbell question says.
pub fn doorbell_text(bells: &[(UserId, String)]) -> String {
    match bells {
        [] => String::new(),
        [(_, name)] => tekst!(BeltAan, name),
        [(_, name), rest @ ..] => tekst!(BeltAanEnMeer, name, n = rest.len()),
    }
}

fn is_member(session: Option<&Session>) -> bool {
    session.and_then(|s| s.user.as_ref()).is_some()
}

/// Asks the server for the list of the current tab.
fn ask_list(plekken: &mut Plekken, outgoing: &mut MessageWriter<Outgoing>) {
    plekken.rooms.clear();
    plekken.map_message = Tekst::EvenKijken.tekst().to_owned();
    outgoing.write(Outgoing(ClientMsg::ListRooms {
        tab: plekken.tab.request(&plekken.search),
    }));
}

fn go_to(
    plekken: &mut Plekken,
    room: &RoomSummary,
    current: &CurrentRoom,
    outgoing: &mut MessageWriter<Outgoing>,
) {
    if room.id.0 == current.id {
        plekken.map_open = false;
        return;
    }
    plekken.joining = Some((room.id, room.name.clone()));
    plekken.asks_password = false;
    plekken.locked = None;
    plekken.ringing = false;
    plekken.door_password.clear();
    plekken.map_message = tekst!(OpWegNaar, room = room.name);
    outgoing.write(Outgoing(ClientMsg::JoinRoom {
        room_id: room.id,
        password: None,
    }));
}

fn save(plekken: &mut Plekken, outgoing: &mut MessageWriter<Outgoing>) {
    match plekken.draft.settings() {
        Ok(settings) => {
            plekken.settings_message = Tekst::Bewaren.tekst().to_owned();
            plekken.draft.password.clear();
            outgoing.write(Outgoing(ClientMsg::UpdateRoom { settings }));
        }
        Err(problem) => plekken.settings_message = problem,
    }
}

/// Gives the typed name building rights, or puts it on the guest list.
fn name_person(plekken: &mut Plekken, guest: bool, outgoing: &mut MessageWriter<Outgoing>) {
    let name = plekken.rights_name.trim().to_owned();
    if name.is_empty() {
        plekken.settings_message = Tekst::TypEerstNaamSpeler.tekst().to_owned();
        return;
    }
    plekken.rights_name.clear();
    plekken.settings_message.clear();
    outgoing.write(Outgoing(if guest {
        ClientMsg::AddGuest { name }
    } else {
        ClientMsg::GiveRights { name }
    }));
}

fn create(plekken: &mut Plekken, outgoing: &mut MessageWriter<Outgoing>) {
    let name = plekken.new_name.trim().to_owned();
    if !pixelplein_protocol::rooms::valid_room_name(&name) {
        plekken.map_message = Tekst::PlekHeetTotTekens.tekst().to_owned();
        return;
    }
    let Some(layout) = LAYOUTS.get(plekken.new_layout) else {
        return;
    };
    plekken.map_message = Tekst::PlekWordtGemaakt.tekst().to_owned();
    outgoing.write(Outgoing(ClientMsg::CreateRoom {
        name,
        layout: layout.key.to_owned(),
    }));
}

fn enter_with_password(plekken: &mut Plekken, outgoing: &mut MessageWriter<Outgoing>) {
    let Some((id, _)) = plekken.joining.clone() else {
        return;
    };
    if plekken.door_password.is_empty() {
        plekken.map_message = Tekst::TypEerstHetWachtwoord.tekst().to_owned();
        return;
    }
    outgoing.write(Outgoing(ClientMsg::JoinRoom {
        room_id: id,
        password: Some(std::mem::take(&mut plekken.door_password)),
    }));
}

/// What the Plattegrond says while picking where a deurmat goes.
pub const PICK_TEXT: Tekst = Tekst::KlikPlekWaarDeurmat;

/// The building panel asks where a deurmat should go: open the
/// Plattegrond to pick a plek.
fn pick_destination(
    mut wanted: MessageReader<DestinationWanted>,
    mut plekken: ResMut<Plekken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    if let Some(DestinationWanted(id)) = wanted.read().last().copied() {
        let p = &mut *plekken;
        p.map_open = true;
        p.settings_open = false;
        p.focus = None;
        p.asks_password = false;
        p.picking = Some(id);
        ask_list(p, &mut outgoing);
    }
}

/// Answers from the server that concern the panels.
fn receive(
    mut incoming: MessageReader<Incoming>,
    mut plekken: ResMut<Plekken>,
    details: Res<PlekDetails>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for Incoming(msg) in incoming.read() {
        match msg {
            ServerMsg::RoomList { tab, rooms } if Tab::of(tab) == plekken.tab => {
                plekken.rooms.clone_from(rooms);
                plekken.map_message = if !rooms.is_empty() {
                    if plekken.picking.is_some() {
                        PICK_TEXT.tekst().to_owned()
                    } else {
                        String::new()
                    }
                } else {
                    match plekken.tab {
                        Tab::Popular => Tekst::NuNiemandPlekkenSpelers.tekst(),
                        Tab::Mine => Tekst::HebtGeenEigenPlek.tekst(),
                        Tab::Favorites => Tekst::GeenFavorieten.tekst(),
                        Tab::Recent => Tekst::GeenBezoeken.tekst(),
                        Tab::Frequent => Tekst::NogNergensVaak.tekst(),
                        Tab::Buren => Tekst::GeenBurenInPlek.tekst(),
                        Tab::Search => Tekst::GeenPlekkenGevonden.tekst(),
                        Tab::Plein => "",
                    }
                    .to_owned()
                };
            }
            ServerMsg::Favorite { room_id, favorite } => {
                for room in plekken.rooms.iter_mut().filter(|r| r.id == *room_id) {
                    room.favorite = *favorite;
                }
            }
            ServerMsg::RoomCreated { room } => {
                plekken.creating = false;
                plekken.new_name.clear();
                plekken.just_made = Some(room.id);
                go_to(&mut plekken, room, &CurrentRoom::default(), &mut outgoing);
            }
            ServerMsg::RoomSnapshot { room, .. } => {
                // Arrived: the map has done its job.
                plekken.map_open = false;
                plekken.settings_open = false;
                plekken.confirm_delete = false;
                plekken.joining = None;
                plekken.asks_password = false;
                plekken.locked = None;
                plekken.ringing = false;
                plekken.bells.clear();
                plekken.focus = None;
                plekken.picking = None;
                plekken.map_message.clear();
                plekken.draft = Draft::of(room);
                let stepping = plekken.stepping.take();
                plekken.arrived(room.id, &room.name, stepping);
                // A new plek: show its settings straight away, so the owner
                // sees who may come in and where to change it.
                if plekken.just_made.take() == Some(room.id) && room.is_owner {
                    plekken.settings_open = true;
                    plekken.settings_message = Tekst::PlekGemaaktUitleg.tekst().to_owned();
                }
            }
            ServerMsg::RoomUpdated { room } => {
                if plekken.settings_open && room.id == details.info.id && room.is_owner {
                    plekken.settings_message = Tekst::Bewaard.tekst().to_owned();
                    plekken.draft = Draft::of(room);
                }
            }
            ServerMsg::RoomDeleted { name, .. } => {
                plekken.settings_open = false;
                plekken.confirm_delete = false;
                plekken.focus = None;
                plekken.map_message = tekst!(Weggegooid, name);
                if plekken.map_open && plekken.tab == Tab::Mine {
                    ask_list(&mut plekken, &mut outgoing);
                    plekken.map_message = tekst!(Weggegooid, name);
                }
            }
            ServerMsg::Doorbell { user, name } => {
                if !plekken.bells.iter().any(|(u, _)| u == user) {
                    plekken.bells.push((*user, name.clone()));
                }
            }
            ServerMsg::DoorbellDone { user } => plekken.bells.retain(|(u, _)| u != user),
            ServerMsg::BellAnswer { open: false, .. } => {
                plekken.ringing = false;
                plekken.map_open = true;
                plekken.map_message = match &plekken.locked {
                    Some((_, name)) => tekst!(NietOpengedaanBij, name),
                    None => Tekst::NietOpengedaan.tekst().to_owned(),
                };
            }
            ServerMsg::Error { code, message } => match code {
                ErrorCode::PasswordNeeded if plekken.joining.is_some() => {
                    plekken.map_open = true;
                    plekken.asks_password = true;
                    plekken.focus = Some(Field::DoorPassword);
                    plekken.map_message.clone_from(message);
                }
                ErrorCode::RoomLocked
                | ErrorCode::RoomPrivate
                | ErrorCode::RoomFull
                | ErrorCode::RoomNotFound
                    if plekken.joining.is_some() || plekken.map_open =>
                {
                    let joining = plekken.joining.take();
                    plekken.stepping = None;
                    plekken.locked = joining.filter(|_| *code == ErrorCode::RoomLocked);
                    plekken.ringing = false;
                    plekken.asks_password = false;
                    plekken.map_open = true;
                    plekken.map_message = if plekken.locked.is_some() {
                        tekst!(BelWieBinnenBouwen, message)
                    } else {
                        message.clone()
                    };
                }
                ErrorCode::NoAnswer
                | ErrorCode::Banned
                | ErrorCode::PasswordNeeded
                | ErrorCode::RoomPrivate
                | ErrorCode::BadTarget
                    if plekken.ringing =>
                {
                    plekken.ringing = false;
                    plekken.map_open = true;
                    plekken.map_message.clone_from(message);
                }
                ErrorCode::RoomNotFound | ErrorCode::NoRights if plekken.confirm_delete => {
                    plekken.confirm_delete = false;
                    plekken.show_message(message);
                }
                ErrorCode::BadSettings
                | ErrorCode::TooManyRooms
                | ErrorCode::TooManyFavorites
                | ErrorCode::UnknownPlayer
                | ErrorCode::NotLoggedIn
                | ErrorCode::RateLimited
                    if plekken.map_open || plekken.settings_open =>
                {
                    plekken.show_message(message);
                }
                ErrorCode::NoRights if plekken.settings_open => plekken.show_message(message),
                _ => {}
            },
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&PlekButton>,
    mut plekken: ResMut<Plekken>,
    details: Res<PlekDetails>,
    current: Res<CurrentRoom>,
    session: Option<Res<Session>>,
    mut outgoing: MessageWriter<Outgoing>,
    mut draw: MessageWriter<OpenTekenen>,
    eigen: Res<MijnPatronen>,
) {
    for ButtonClicked(entity) in clicked.read() {
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        let p = &mut *plekken;
        match *action {
            PlekButton::ToggleMap => {
                p.map_open = !p.map_open;
                p.settings_open = false;
                p.focus = None;
                p.picking = None;
                if p.map_open {
                    p.asks_password = false;
                    ask_list(p, &mut outgoing);
                }
            }
            PlekButton::ToggleSettings => {
                p.settings_open = !p.settings_open && details.info.is_owner;
                p.settings_tab = SettingsTab::Plek;
                p.confirm_delete = false;
                p.map_open = false;
                p.focus = None;
                p.settings_message.clear();
                if p.settings_open {
                    p.draft = Draft::of(&details.info);
                }
            }
            PlekButton::CloseMap => {
                p.map_open = false;
                p.focus = None;
                p.picking = None;
            }
            PlekButton::CloseSettings => {
                p.settings_open = false;
                p.confirm_delete = false;
                p.focus = None;
            }
            PlekButton::Tab(tab) => {
                p.tab = tab;
                p.creating = false;
                p.asks_password = false;
                p.focus = (tab == Tab::Search).then_some(Field::Search);
                if tab.needs_account() && !is_member(session.as_deref()) {
                    p.rooms.clear();
                    p.map_message = match tab {
                        Tab::Mine => Tekst::LogKnopInloggenEigen,
                        Tab::Favorites => Tekst::LogInFavorieten,
                        _ => Tekst::LogInLijst,
                    }
                    .tekst()
                    .to_owned();
                } else {
                    ask_list(p, &mut outgoing);
                }
            }
            PlekButton::Search => ask_list(p, &mut outgoing),
            PlekButton::Row(i) => match (p.rooms.get(i).cloned(), p.picking) {
                (Some(room), Some(id)) => {
                    outgoing.write(Outgoing(ClientMsg::SetItemTarget {
                        id: ItemId(id),
                        room_id: room.id,
                    }));
                    p.picking = None;
                    p.map_open = false;
                }
                (Some(room), None) => go_to(p, &room, &current, &mut outgoing),
                (None, _) => {}
            },
            PlekButton::Star(i) => {
                if !is_member(session.as_deref()) {
                    p.map_message = Tekst::LogInFavorieten.tekst().to_owned();
                } else if let Some(room) = p.rooms.get(i) {
                    outgoing.write(Outgoing(ClientMsg::SetFavorite {
                        room_id: room.id,
                        favorite: !room.favorite,
                    }));
                }
            }
            PlekButton::Previous | PlekButton::Next => {
                let back = *action == PlekButton::Previous;
                if let Some(i) = p.step(back)
                    && let Some((id, name)) = p.history.get(i).cloned()
                {
                    p.picking = None;
                    go_to(
                        p,
                        &RoomSummary {
                            id,
                            name,
                            owner: None,
                            users: 0,
                            max_users: 0,
                            door: DoorMode::Open,
                            favorite: false,
                            buren: Vec::new(),
                        },
                        &current,
                        &mut outgoing,
                    );
                    p.stepping = Some(i);
                }
            }
            PlekButton::Random => {
                p.picking = None;
                p.joining = Some((RoomId(0), String::new()));
                p.asks_password = false;
                p.locked = None;
                p.ringing = false;
                p.stepping = None;
                p.map_message = Tekst::OpZoekNaarPlek.tekst().to_owned();
                outgoing.write(Outgoing(ClientMsg::RandomRoom));
            }
            PlekButton::NewPlek => {
                p.creating = !p.creating;
                p.focus = p.creating.then_some(Field::NewName);
            }
            PlekButton::Layout(i) => p.new_layout = i.min(LAYOUTS.len() - 1),
            PlekButton::Create => create(p, &mut outgoing),
            PlekButton::EnterWithPassword => enter_with_password(p, &mut outgoing),
            PlekButton::Focus(field) => p.focus = Some(field),
            PlekButton::Door(door) => p.draft.door = door,
            PlekButton::FewerUsers => {
                p.draft.max_users = p.draft.max_users.saturating_sub(1).max(1)
            }
            PlekButton::MoreUsers => {
                p.draft.max_users = (p.draft.max_users + 1).min(MAX_ROOM_USERS)
            }
            PlekButton::Wall => p.draft.wall = (p.draft.wall + 1) % ROOM_COLOURS,
            PlekButton::Floor => p.draft.floor = (p.draft.floor + 1) % ROOM_COLOURS,
            PlekButton::WallPattern => {
                p.draft.wall_pattern =
                    volgend_patroon(patroon::Soort::Behang, p.draft.wall_pattern, &eigen);
            }
            PlekButton::FloorPattern => {
                p.draft.floor_pattern =
                    volgend_patroon(patroon::Soort::Vloer, p.draft.floor_pattern, &eigen);
            }
            PlekButton::View => {
                p.draft.view = volgend_patroon(patroon::Soort::Uitzicht, p.draft.view, &eigen);
            }
            PlekButton::Save => save(p, &mut outgoing),
            PlekButton::GiveRights => name_person(p, false, &mut outgoing),
            PlekButton::AddGuest => name_person(p, true, &mut outgoing),
            PlekButton::RemovePerson(i) => match details.people().get(i).cloned() {
                Some(Person::Builder(name)) => {
                    outgoing.write(Outgoing(ClientMsg::TakeRights { name }));
                }
                Some(Person::Guest(name)) => {
                    outgoing.write(Outgoing(ClientMsg::RemoveGuest { name }));
                }
                None => {}
            },
            PlekButton::DrawLayout => {
                p.settings_open = false;
                p.focus = None;
                draw.write(OpenTekenen);
            }
            PlekButton::Delete => {
                if p.confirm_delete {
                    p.settings_message = Tekst::Weggooien.tekst().to_owned();
                    outgoing.write(Outgoing(ClientMsg::DeleteRoom {
                        room_id: details.info.id,
                    }));
                } else {
                    p.confirm_delete = true;
                    p.settings_message = "Weggooien kan niet ongedaan worden. Iedereen gaat naar \
                        Het Plein en het spul gaat terug naar de rugzak van wie het neerzette. \
                        Klik nog een keer om het zeker te weten."
                        .to_owned();
                }
            }
            PlekButton::SettingsTab(tab) => {
                p.settings_tab = tab;
                p.focus = None;
            }
            PlekButton::Light(light) => p.draft.options.light = light.min(ROOM_LIGHTS - 1),
            PlekButton::Edge(edge) => p.draft.options.edge = edge,
            PlekButton::Rule(rule, on) => p.draft.set_rule(rule, on),
            PlekButton::Ring => {
                if let Some((room_id, name)) = p.locked.clone()
                    && !p.ringing
                {
                    p.ringing = true;
                    p.map_message = tekst!(JeBeltAan, name);
                    outgoing.write(Outgoing(ClientMsg::RingBell { room_id }));
                }
            }
            PlekButton::AnswerBell(open) => {
                if !p.bells.is_empty() {
                    let (user, _) = p.bells.remove(0);
                    outgoing.write(Outgoing(ClientMsg::AnswerBell { user, open }));
                }
            }
        }
    }
}

fn type_keys(
    mut keys: MessageReader<KeyboardInput>,
    mut plekken: ResMut<Plekken>,
    mut taken: ResMut<KeyboardTaken>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let typing = plekken.typing();
    if taken.plekken != typing {
        taken.plekken = typing;
    }
    if !typing {
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        let Some(field) = plekken.focus else {
            continue;
        };
        match plekken.key(&key.logical_key, key.text.as_deref()) {
            FieldKey::Submit => match field {
                Field::Search => ask_list(&mut plekken, &mut outgoing),
                Field::NewName => create(&mut plekken, &mut outgoing),
                Field::DoorPassword => enter_with_password(&mut plekken, &mut outgoing),
                Field::RightsName => name_person(&mut plekken, true, &mut outgoing),
                Field::Name | Field::Description | Field::NewPassword | Field::FilterWords => {
                    save(&mut plekken, &mut outgoing);
                }
            },
            FieldKey::Close => {
                plekken.focus = None;
                if field.in_settings() {
                    plekken.settings_open = false;
                } else {
                    plekken.map_open = false;
                }
            }
            FieldKey::Typed => {}
        }
    }
}

/// Everything that [`show_panels`] shows or hides.
type Toggled<'a> = (
    &'a mut Node,
    AnyOf<(&'a Part, &'a PlekButton, &'a PersonRow, &'a ListLine)>,
);

fn show_panels(plekken: Res<Plekken>, details: Res<PlekDetails>, mut nodes: Query<Toggled>) {
    if !plekken.is_changed() && !details.is_changed() {
        return;
    }
    let people = details.people().len();
    for (mut node, (part, action, person_row, line)) in &mut nodes {
        let on = match (part, action, person_row, line) {
            (Some(part), _, _, _) => match part {
                Part::Map => plekken.map_open,
                Part::Settings => plekken.settings_open,
                Part::SettingsButton => details.info.is_owner,
                Part::SearchRow => plekken.tab == Tab::Search,
                Part::PasswordRow => plekken.asks_password,
                Part::Create => plekken.tab == Tab::Mine,
                Part::CreateForm => plekken.creating,
                Part::NewPassword => plekken.draft.door == DoorMode::Password,
                Part::BellRow => plekken.locked.is_some() && !plekken.ringing,
                Part::Doorbell => !plekken.bells.is_empty(),
                Part::Page(tab) => plekken.settings_tab == *tab,
            },
            (None, _, _, Some(line)) => line.0 < plekken.rooms.len(),
            (None, _, Some(line), _) => line.0 < people,
            _ => continue,
        };
        let display = if on { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_texts(
    plekken: Res<Plekken>,
    details: Res<PlekDetails>,
    mut texts: ParamSet<(
        Query<(&mut Text, &ButtonText)>,
        Query<(&mut Text, &FieldText)>,
        Query<&mut Text, With<MapMessage>>,
        Query<&mut Text, With<SettingsMessage>>,
        Query<(&mut Text, &PersonText)>,
        Query<&mut Text, With<PasswordLabel>>,
        Query<&mut Text, With<UsersCount>>,
        Query<
            (&mut Text, Has<DoorHint>, Has<MorePeople>),
            Or<(With<DoorbellText>, With<DoorHint>, With<MorePeople>)>,
        >,
    )>,
) {
    if !plekken.is_changed() && !details.is_changed() {
        return;
    }
    let draft = &plekken.draft;
    for (mut text, label) in &mut texts.p0() {
        let new = match label.0 {
            PlekButton::Row(i) => plekken.rooms.get(i).map(row_text),
            PlekButton::Wall => Some(tekst!(
                Muur,
                kleur = palette::WALL_NAMES[usize::from(draft.wall) % palette::WALL_NAMES.len()]
            )),
            PlekButton::Delete => Some(
                if plekken.confirm_delete {
                    Tekst::JaGooiWeg.tekst()
                } else {
                    Tekst::PlekWeggooien.tekst()
                }
                .to_owned(),
            ),
            PlekButton::Floor => Some(tekst!(
                Vloer,
                kleur = palette::FLOOR_NAMES[usize::from(draft.floor) % palette::FLOOR_NAMES.len()]
            )),
            PlekButton::WallPattern => Some(tekst!(
                BehangKnop,
                patroon = patroon_naam(patroon::Soort::Behang, draft.wall_pattern)
            )),
            PlekButton::FloorPattern => Some(tekst!(
                VloerpatroonKnop,
                patroon = patroon_naam(patroon::Soort::Vloer, draft.floor_pattern)
            )),
            PlekButton::View => Some(tekst!(
                UitzichtKnop,
                patroon = patroon_naam(patroon::Soort::Uitzicht, draft.view)
            )),
            _ => None,
        };
        if let Some(new) = new
            && text.0 != new
        {
            text.0 = new;
        }
    }
    for (mut text, which) in &mut texts.p1() {
        let value = plekken.field(which.0);
        let shown = if which.0.secret() {
            "*".repeat(value.chars().count())
        } else {
            value.to_owned()
        };
        let cursor = if plekken.focus == Some(which.0) {
            "|"
        } else {
            ""
        };
        text.0 = format!("{shown}{cursor}");
    }
    for mut text in &mut texts.p2() {
        text.0.clone_from(&plekken.map_message);
    }
    for mut text in &mut texts.p3() {
        text.0.clone_from(&plekken.settings_message);
    }
    let people = details.people();
    for (mut text, line) in &mut texts.p4() {
        text.0 = people.get(line.0).map(person_text).unwrap_or_default();
    }
    for (mut text, is_hint, is_more) in &mut texts.p7() {
        let new = if is_hint {
            door_hint(draft.door).to_owned()
        } else if is_more {
            more_people_text(people.len())
        } else {
            doorbell_text(&plekken.bells)
        };
        if text.0 != new {
            text.0 = new;
        }
    }
    for mut text in &mut texts.p6() {
        text.0 = draft.max_users.to_string();
    }
    for mut text in &mut texts.p5() {
        text.0 = match &plekken.joining {
            Some((_, name)) => tekst!(WachtwoordVoor, name),
            None => String::new(),
        };
    }
}

fn colour_buttons(
    plekken: Res<Plekken>,
    mut buttons: Query<(&PlekButton, &mut crate::uikit::On)>,
    mut offs: Query<(&PlekButton, &mut crate::uikit::Off)>,
) {
    for (action, mut on) in &mut buttons {
        let active = match action {
            PlekButton::Focus(field) => plekken.focus == Some(*field),
            PlekButton::Tab(tab) => plekken.tab == *tab,
            PlekButton::Layout(i) => plekken.new_layout == *i,
            PlekButton::ToggleMap => plekken.map_open,
            PlekButton::ToggleSettings => plekken.settings_open,
            PlekButton::NewPlek => plekken.creating,
            PlekButton::Delete => plekken.confirm_delete,
            PlekButton::Door(door) => plekken.draft.door == *door,
            PlekButton::SettingsTab(tab) => plekken.settings_tab == *tab,
            PlekButton::Light(light) => plekken.draft.options.light == *light,
            PlekButton::Edge(edge) => plekken.draft.options.edge == *edge,
            PlekButton::Rule(rule, on) => plekken.draft.rule(*rule) == *on,
            _ => false,
        };
        on.set_if_neq(crate::uikit::On(active));
    }
    for (action, mut off) in &mut offs {
        let unusable = match action {
            PlekButton::Previous => plekken.step(true).is_none(),
            PlekButton::Next => plekken.step(false).is_none(),
            _ => continue,
        };
        off.set_if_neq(crate::uikit::Off(unusable));
    }
}

/// A new list starts at the top.
fn scroll_to_top(
    plekken: Res<Plekken>,
    mut last: Local<Vec<RoomId>>,
    mut lists: Query<&mut ScrollPosition, With<RoomListNode>>,
) {
    if !plekken.is_changed() {
        return;
    }
    let ids: Vec<RoomId> = plekken.rooms.iter().map(|r| r.id).collect();
    if *last == ids {
        return;
    }
    *last = ids;
    for mut position in &mut lists {
        if position.y != 0.0 {
            position.y = 0.0;
        }
    }
}

/// A star in full colour on a favoriete plek, faint on the others.
fn colour_stars(
    plekken: Res<Plekken>,
    mut icons: Query<(&StarIcon, &mut ImageNode)>,
    mut tips: Query<(&PlekButton, &mut crate::uikit::Tip)>,
) {
    let changed = plekken.is_changed();
    let favorite = |i: usize| plekken.rooms.get(i).is_some_and(|r| r.favorite);
    // A new icon image starts in full colour.
    for (StarIcon(i), mut image) in &mut icons {
        if !changed && !image.is_added() {
            continue;
        }
        let alpha = if favorite(*i) { 1.0 } else { 0.25 };
        if image.color.alpha() != alpha {
            image.color = Color::WHITE.with_alpha(alpha);
        }
    }
    if !changed {
        return;
    }
    for (action, mut tip) in &mut tips {
        if let PlekButton::Star(i) = action {
            let new = if favorite(*i) {
                Tekst::HaalSterWeg
            } else {
                Tekst::ZetSter
            }
            .tekst();
            if tip.0 != new {
                new.clone_into(&mut tip.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(door: DoorMode, owner: Option<&str>) -> RoomSummary {
        RoomSummary {
            id: RoomId(100),
            name: "Kelderbar".to_owned(),
            owner: owner.map(str::to_owned),
            users: 3,
            max_users: 25,
            door,
            favorite: false,
            buren: Vec::new(),
        }
    }

    #[test]
    fn rows_say_whose_it_is_how_full_and_the_door() {
        assert_eq!(
            row_text(&summary(DoorMode::Open, Some("Bob"))),
            "Kelderbar | van Bob | 3/25"
        );
        assert_eq!(
            row_text(&summary(DoorMode::Password, None)),
            "Kelderbar | 3/25 | wachtwoord"
        );
        assert_eq!(
            row_text(&summary(DoorMode::Private, Some("Bob"))),
            "Kelderbar | van Bob | 3/25 | privé"
        );
        let with_buren = RoomSummary {
            buren: vec!["Noor".to_owned(), "Sem".to_owned()],
            ..summary(DoorMode::Open, None)
        };
        assert_eq!(row_text(&with_buren), "Kelderbar | 3/25 | met Noor, Sem");
    }

    #[test]
    fn the_history_steps_back_and_forth_like_a_browser() {
        let mut p = Plekken::default();
        assert_eq!((p.step(true), p.step(false)), (None, None));
        let (plein, cafe, kelder, park) = (RoomId(1), RoomId(4), RoomId(100), RoomId(5));
        p.arrived(plein, "Het Plein", None);
        p.arrived(cafe, "Café", None);
        p.arrived(kelder, "Kelder", None);
        // The same Plek again (a reconnect) is no new step.
        p.arrived(kelder, "Kelder", None);
        assert_eq!(p.history.len(), 3);
        assert_eq!((p.step(true), p.step(false)), (Some(1), None));
        // Back twice, forward once.
        p.arrived(cafe, "Café", Some(1));
        p.arrived(plein, "Het Plein", Some(0));
        assert_eq!(p.step(true), None);
        p.arrived(cafe, "Café", p.step(false));
        assert_eq!(p.history_pos, 1);
        // Somewhere new forgets the way forward.
        p.arrived(park, "Park", None);
        let ids: Vec<RoomId> = p.history.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [plein, cafe, park]);
        assert_eq!(p.step(false), None);
        // Only the last ones are kept.
        for i in 0..HISTORY_LEN as u64 {
            p.arrived(RoomId(200 + i), "Ergens", None);
        }
        assert_eq!(p.history.len(), HISTORY_LEN);
        assert_eq!(p.history_pos, HISTORY_LEN - 1);
        assert_eq!(p.history[0].0, RoomId(200));
    }

    #[test]
    fn the_doorbell_says_who_rings() {
        assert_eq!(doorbell_text(&[]), "");
        let mira = (UserId(1), "Mira".to_owned());
        assert_eq!(doorbell_text(std::slice::from_ref(&mira)), "Mira belt aan.");
        let both = [mira, (UserId(2), "Noor".to_owned())];
        assert_eq!(doorbell_text(&both), "Mira belt aan (en nog 1 meer).");
    }

    #[test]
    fn every_door_has_a_label_and_says_what_it_means() {
        let labels: Vec<_> = DoorMode::ALL.into_iter().map(door_label).collect();
        assert_eq!(labels, ["Open", "Op slot", "Wachtwoord", "Privé"]);
        for door in DoorMode::ALL {
            assert!(door_hint(door).ends_with('.'), "{door:?}");
        }
        assert!(door_hint(DoorMode::Private).contains("Plattegrond"));
    }

    #[test]
    fn builders_come_before_guests_and_extra_names_are_counted() {
        let details = PlekDetails {
            rights: vec!["Mira".to_owned()],
            guests: vec!["Noor".to_owned(), "Sam".to_owned()],
            ..PlekDetails::default()
        };
        let lines: Vec<String> = details.people().iter().map(person_text).collect();
        assert_eq!(
            lines,
            ["Mira (bouwt)", "Noor (vaste gast)", "Sam (vaste gast)"]
        );
        assert_eq!(more_people_text(3), "");
        assert_eq!(more_people_text(PEOPLE_ROWS), "");
        assert_eq!(more_people_text(PEOPLE_ROWS + 2), "En nog 2 meer.");
    }

    #[test]
    fn patronen_kiezen_gaat_langs_wat_je_hebt() {
        use pixelplein_protocol::patroon::Soort;
        let niets = MijnPatronen::default();
        assert_eq!(volgend_patroon(Soort::Behang, 0, &niets), 0);
        let eigen = MijnPatronen(vec!["behang:planken".into(), "behang:ruiten".into()]);
        assert_eq!(volgend_patroon(Soort::Behang, 0, &eigen), 3);
        assert_eq!(volgend_patroon(Soort::Behang, 3, &eigen), 6);
        assert_eq!(volgend_patroon(Soort::Behang, 6, &eigen), 0, "rond");
        assert_eq!(volgend_patroon(Soort::Vloer, 0, &eigen), 0);
        assert_eq!(patroon_naam(Soort::Behang, 3), "planken");
        assert_eq!(patroon_naam(Soort::Uitzicht, 0), "lucht");
    }

    #[test]
    fn tabs_ask_for_their_list() {
        assert_eq!(Tab::Plein.request("x"), RoomTab::Plein);
        assert_eq!(
            Tab::Search.request("  kelder "),
            RoomTab::Search {
                query: "kelder".to_owned()
            }
        );
        let all: Vec<Tab> = Tab::FIND.into_iter().chain(Tab::YOURS).collect();
        for (i, &tab) in all.iter().enumerate() {
            assert_eq!(Tab::of(&tab.request("")), tab);
            assert!(!all[..i].contains(&tab), "{tab:?} twice");
        }
        assert_eq!(all.len(), 8);
        assert!(!Tab::Plein.needs_account() && !Tab::Search.needs_account());
        assert!(Tab::Recent.needs_account() && Tab::Buren.needs_account());
    }

    #[test]
    fn a_draft_becomes_settings_or_says_what_is_wrong() {
        let info = RoomInfo {
            id: RoomId(100),
            name: "Kelderbar".to_owned(),
            max_users: 10,
            door: DoorMode::Locked,
            wall: 2,
            ..RoomInfo::default()
        };
        let mut draft = Draft::of(&info);
        let settings = draft.settings().expect("valid");
        assert_eq!(settings.password, None);
        assert_eq!(
            (settings.door, settings.max_users, settings.wall),
            (DoorMode::Locked, 10, 2)
        );
        draft.password = "sesam".to_owned();
        assert_eq!(
            draft.settings().expect("valid").password.as_deref(),
            Some("sesam")
        );
        draft.name = "x".to_owned();
        assert!(draft.settings().is_err());
    }

    #[test]
    fn sfeer_and_regels_go_along_with_the_settings() {
        let info = RoomInfo {
            id: RoomId(100),
            name: "Kelderbar".to_owned(),
            max_users: 10,
            options: RoomOptions {
                light: 3,
                filter_words: vec!["taart".to_owned(), "koek*".to_owned()],
                no_trade: true,
                ..RoomOptions::default()
            },
            ..RoomInfo::default()
        };
        let mut draft = Draft::of(&info);
        assert_eq!(draft.filter_text, "taart koek*");
        assert!(!draft.rule(Rule::Trade));
        assert!(draft.rule(Rule::Walls));
        draft.set_rule(Rule::Trade, true);
        draft.set_rule(Rule::Walls, false);
        draft.set_rule(Rule::Quiet, true);
        draft.filter_text = "Taart, ijs".to_owned();
        let options = draft.settings().expect("valid").options;
        assert_eq!(options.light, 3);
        assert!(!options.no_trade && options.hide_walls && options.quiet);
        assert_eq!(options.filter_words, vec!["taart", "ijs"]);
        draft.filter_text = "x".to_owned();
        assert!(draft.settings().is_err());
        // Every light has a name of its own.
        let names: std::collections::HashSet<_> = (0..ROOM_LIGHTS).map(light_label).collect();
        assert_eq!(names.len(), usize::from(ROOM_LIGHTS));
    }

    #[test]
    fn typing_goes_to_the_focused_field_and_stops_at_its_limit() {
        let mut plekken = Plekken {
            map_open: true,
            focus: Some(Field::NewName),
            ..Plekken::default()
        };
        assert!(plekken.typing());
        for _ in 0..40 {
            plekken.key(&Key::Character("a".into()), Some("a"));
        }
        assert_eq!(plekken.new_name.chars().count(), MAX_ROOM_NAME_CHARS);
        plekken.key(&Key::Backspace, None);
        assert_eq!(plekken.new_name.chars().count(), MAX_ROOM_NAME_CHARS - 1);
        assert_eq!(plekken.key(&Key::Enter, None), FieldKey::Submit);
        assert_eq!(plekken.key(&Key::Escape, None), FieldKey::Close);
        // A settings field only types while the settings are open.
        plekken.focus = Some(Field::Name);
        assert!(!plekken.typing());
        plekken.settings_open = true;
        assert!(plekken.typing());
    }
}
