//! Plattegrond tekenen: the owner draws the floor plan of their own plek.
//!
//! "Plattegrond tekenen" in the panel "Plek aanpassen" opens a sheet of
//! tiles seen from above, starting from the plan the plek has now. Pick
//! what to do (Vloer, Gat, Hoger, Lager, Deur) and click or drag over the
//! tiles. Tiles that cannot be reached from the door turn red; the server
//! checks the plan once more when it is saved. Spul on a tile that is gone
//! goes back into its owner's rugzak, and whoever stood there goes to the
//! door. Online only.

use std::collections::{BTreeSet, VecDeque};

use bevy::prelude::*;
use pixelplein_protocol::rooms::{MAX_DRAWN_SIZE, check_drawn_layout};
use pixelplein_protocol::{ClientMsg, ServerMsg};
use pixelplein_world::{Height, RoomLayout, Terrain, TilePos, neighbours};

use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::room::{self, CurrentRoom, PlekDetails};
use crate::ui_hit::{ButtonClicked, ClickButton, PointerOnUi, Solid, UiHitPlugin};
use pixelplein_tekst::{Tekst, tekst};

/// Tiles along each side of the sheet.
pub const SIZE: usize = MAX_DRAWN_SIZE;

/// Highest level of a tile (the text format has one digit).
pub const MAX_LEVEL: u8 = 9;

/// What a click on a tile does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Floor where there was none, at the level of the last floor drawn.
    #[default]
    Floor,
    /// No tile.
    Hole,
    /// One level up.
    Up,
    /// One level down.
    Down,
    /// The door goes here; the old doorway goes away.
    Door,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::Floor, Tool::Hole, Tool::Up, Tool::Down, Tool::Door];

    pub fn label(self) -> &'static str {
        match self {
            Tool::Floor => Tekst::TekenVloer.tekst(),
            Tool::Hole => Tekst::TekenGat.tekst(),
            Tool::Up => Tekst::TekenHoger.tekst(),
            Tool::Down => Tekst::TekenLager.tekst(),
            Tool::Door => Tekst::TekenDeur.tekst(),
        }
    }
}

/// A floor plan being drawn: a level per tile (`None` is no tile) and at
/// most one door. Unlike a [`RoomLayout`] it may be unfinished: no door,
/// or tiles that cannot be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    levels: Vec<Option<u8>>,
    door: Option<TilePos>,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            levels: vec![None; SIZE * SIZE],
            door: None,
        }
    }
}

impl Sheet {
    /// The plan of `layout`; tiles outside the sheet are left out.
    pub fn of(layout: &RoomLayout) -> Self {
        let mut sheet = Self::default();
        for (pos, z) in layout.tiles() {
            if let Some(i) = index(pos) {
                sheet.levels[i] = Some(u8::try_from((z / 2).clamp(0, 9)).unwrap_or(0));
            }
        }
        if index(layout.door()).is_some() {
            sheet.door = Some(layout.door());
        }
        sheet
    }

    /// The level of the tile at `pos`, if there is one.
    pub fn level(&self, pos: TilePos) -> Option<u8> {
        index(pos).and_then(|i| self.levels[i])
    }

    pub fn door(&self) -> Option<TilePos> {
        self.door
    }

    /// Number of tiles, the door included.
    pub fn tiles(&self) -> usize {
        self.levels.iter().flatten().count()
    }

    /// Width and depth of the plan as it will be saved: from the top left
    /// corner of the sheet to the last tile in each direction.
    pub fn size(&self) -> (usize, usize) {
        let mut size = (0, 0);
        for (i, level) in self.levels.iter().enumerate() {
            if level.is_some() {
                size.0 = size.0.max(i % SIZE + 1);
                size.1 = size.1.max(i / SIZE + 1);
            }
        }
        size
    }

    /// Uses `tool` on the tile at `pos`; `level` is the level a new floor
    /// gets. Returns whether anything changed.
    pub fn apply(&mut self, tool: Tool, pos: TilePos, level: u8) -> bool {
        let Some(i) = index(pos) else {
            return false;
        };
        let before = (self.levels[i], self.door);
        let is_door = self.door == Some(pos);
        match tool {
            Tool::Floor => {
                if self.levels[i].is_none() {
                    self.levels[i] = Some(level.min(MAX_LEVEL));
                }
            }
            Tool::Hole => {
                self.levels[i] = None;
                if is_door {
                    self.door = None;
                }
            }
            // The door stays at level 0.
            Tool::Up if !is_door => {
                self.levels[i] = self.levels[i].map(|l| (l + 1).min(MAX_LEVEL));
            }
            Tool::Down => self.levels[i] = self.levels[i].map(|l| l.saturating_sub(1)),
            Tool::Up => {}
            Tool::Door => {
                // The old doorway goes with the door: a door sits on the
                // edge, and a tile left there would stick out of the wall.
                if let Some(old) = self.door.filter(|&d| d != pos)
                    && let Some(j) = index(old)
                {
                    self.levels[j] = None;
                }
                self.door = Some(pos);
                self.levels[i] = Some(0);
            }
        }
        before != (self.levels[i], self.door)
    }

    /// The plan in the text format of `pixelplein-world`. It always starts
    /// at the top left corner of the sheet, so spul keeps its place.
    pub fn to_text(&self) -> String {
        let (width, depth) = self.size();
        let mut text = String::new();
        for y in 0..depth {
            for x in 0..width.max(1) {
                let pos = tile(x, y);
                text.push(match self.level(pos) {
                    _ if self.door == Some(pos) => 'd',
                    None => 'x',
                    Some(level) => char::from_digit(u32::from(level), 10).unwrap_or('0'),
                });
            }
            text.push('\n');
        }
        text
    }

    /// The plan as the server will take it, or why not.
    pub fn check(&self) -> Result<RoomLayout, String> {
        if self.door.is_none() {
            return Err(Tekst::TekenGeenDeur.tekst().to_owned());
        }
        check_drawn_layout(&self.to_text())
    }

    /// Tiles that cannot be reached from the door by walking; all tiles
    /// when there is no door.
    pub fn unreachable(&self) -> BTreeSet<TilePos> {
        let mut seen = BTreeSet::new();
        if let Some(door) = self.door {
            seen.insert(door);
            let mut queue = VecDeque::from([door]);
            while let Some(pos) = queue.pop_front() {
                for next in neighbours(self, pos) {
                    if seen.insert(next) {
                        queue.push_back(next);
                    }
                }
            }
        }
        (0..SIZE)
            .flat_map(|y| (0..SIZE).map(move |x| tile(x, y)))
            .filter(|&pos| self.level(pos).is_some() && !seen.contains(&pos))
            .collect()
    }
}

impl Terrain for Sheet {
    fn height(&self, pos: TilePos) -> Option<Height> {
        self.level(pos).map(|l| Height::from(l) * 2)
    }
}

fn index(pos: TilePos) -> Option<usize> {
    let x = usize::try_from(pos.x).ok().filter(|&x| x < SIZE)?;
    let y = usize::try_from(pos.y).ok().filter(|&y| y < SIZE)?;
    Some(y * SIZE + x)
}

fn tile(x: usize, y: usize) -> TilePos {
    let c = |n: usize| i16::try_from(n).unwrap_or(i16::MAX);
    TilePos::new(c(x), c(y))
}

/// Ask to open the drawing sheet for the plek we are in.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenTekenen;

/// The drawing sheet and what is chosen on it.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct Tekenen {
    pub open: bool,
    pub sheet: Sheet,
    pub tool: Tool,
    /// The level new floor gets: that of the last tile touched.
    pub level: u8,
    /// Sent to the server; waiting for the plek to come back.
    pub saving: bool,
    pub message: String,
    /// Tiles already touched in this stroke of the mouse.
    stroke: BTreeSet<TilePos>,
}

impl Tekenen {
    /// Uses the tool on `pos`, once per stroke.
    pub fn touch(&mut self, pos: TilePos) {
        if !self.stroke.insert(pos) {
            return;
        }
        let level = self.level;
        if self.sheet.apply(self.tool, pos, level) {
            self.message.clear();
        }
        if let Some(l) = self.sheet.level(pos) {
            self.level = l;
        }
    }

    /// The mouse button went up: the next press is a new stroke.
    pub fn end_stroke(&mut self) {
        self.stroke.clear();
    }

    /// Opens the sheet on the plan of `layout`.
    pub fn open_on(&mut self, layout: &RoomLayout) {
        *self = Self {
            open: true,
            sheet: Sheet::of(layout),
            ..Self::default()
        };
    }

    /// What to show under the sheet.
    pub fn hint(&self) -> String {
        if !self.message.is_empty() {
            return self.message.clone();
        }
        if self.sheet.door().is_none() {
            return Tekst::TekenGeenDeur.tekst().to_owned();
        }
        if !self.sheet.unreachable().is_empty() {
            return Tekst::TekenOnbereikbaar.tekst().to_owned();
        }
        let (w, d) = self.sheet.size();
        let n = self.sheet.tiles();
        format!(
            "{} {}",
            tekst!(TekenTegels, n, w, d),
            Tekst::TekenUitleg.tekst()
        )
    }
}

/// What a button of the sheet does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum TekenButton {
    Tool(Tool),
    Save,
    Close,
}

/// One tile of the sheet.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
struct Cell(TilePos);

#[derive(Component)]
struct CellText(TilePos);

#[derive(Component)]
struct SheetPanel;

#[derive(Component)]
struct Hint;

/// The drawing sheet. Online only, next to [`crate::plekken::PlekkenPlugin`].
pub struct TekenenPlugin;

impl Plugin for TekenenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<OpenTekenen>()
            .init_resource::<Tekenen>()
            .add_systems(Startup, spawn_sheet)
            .add_systems(
                Update,
                (receive, open, press_buttons, paint)
                    .chain()
                    .in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show, colour_buttons).in_set(room::RoomSystems::Views),
            );
    }
}

/// Side of one tile on the sheet, in pixels.
const CELL: f32 = 14.0;
const GAP: f32 = 1.0;
const SHEET_PX: f32 = SIZE as f32 * (CELL + GAP) - GAP;

const BUTTON: Color = Color::srgb(0.27, 0.33, 0.45);
const BUTTON_HOVER: Color = Color::srgb(0.36, 0.43, 0.57);
const EMPTY: Color = Color::srgb(0.22, 0.20, 0.31);
const GRID: Color = Color::srgb(0.15, 0.13, 0.22);
const UNREACHABLE: Color = Color::srgb(0.90, 0.33, 0.33);

/// The colour of a tile at `level`: the floor of the plek, lighter going
/// up.
fn tile_colour(level: u8, floor: Color) -> Color {
    let t = f32::from(level) / f32::from(MAX_LEVEL);
    floor.mix(&Color::WHITE, t * 0.7)
}

fn text(label: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(label),
        TextFont::from_font_size(size),
        TextColor(color),
    )
}

fn button(parent: &mut ChildSpawnerCommands, label: &str, action: TekenButton, width: f32) {
    parent
        .spawn((
            ClickButton,
            action,
            Node {
                width: Val::Px(width),
                height: Val::Px(28.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BUTTON),
        ))
        .with_children(|b| {
            b.spawn(text(label, 13.0, palette::PANEL_TEXT));
        });
}

fn spawn_sheet(mut commands: Commands) {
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
                    SheetPanel,
                    Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        width: Val::Px(SHEET_PX + 28.0),
                        ..default()
                    },
                    BackgroundColor(palette::PANEL),
                ))
                .with_children(|panel| {
                    panel.spawn(text(
                        Tekst::PlattegrondTekenen.tekst(),
                        16.0,
                        palette::PANEL_TEXT,
                    ));
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(4.0),
                            ..default()
                        })
                        .with_children(|tools| {
                            for tool in Tool::ALL {
                                button(tools, tool.label(), TekenButton::Tool(tool), 68.0);
                            }
                        });
                    // Opaque, so the plek does not show between the tiles.
                    panel
                        .spawn((
                            Node {
                                display: Display::Grid,
                                grid_template_columns: RepeatedGridTrack::px(SIZE as u16, CELL),
                                column_gap: Val::Px(GAP),
                                row_gap: Val::Px(GAP),
                                ..default()
                            },
                            BackgroundColor(GRID),
                        ))
                        .with_children(|grid| {
                            for y in 0..SIZE {
                                for x in 0..SIZE {
                                    let pos = tile(x, y);
                                    grid.spawn((
                                        ClickButton,
                                        Cell(pos),
                                        Node {
                                            width: Val::Px(CELL),
                                            height: Val::Px(CELL),
                                            justify_content: JustifyContent::Center,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                        BackgroundColor(EMPTY),
                                    ))
                                    .with_children(|c| {
                                        c.spawn((CellText(pos), text("", 10.0, palette::INK)));
                                    });
                                }
                            }
                        });
                    panel.spawn((
                        Hint,
                        text("", 13.0, palette::PANEL_HINT),
                        Node {
                            max_width: Val::Px(SHEET_PX),
                            ..default()
                        },
                    ));
                    panel
                        .spawn(Node {
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|r| {
                            button(r, Tekst::Bewaar.tekst(), TekenButton::Save, 90.0);
                            button(r, Tekst::Sluit.tekst(), TekenButton::Close, 74.0);
                        });
                });
        });
}

fn receive(mut incoming: MessageReader<Incoming>, mut tekenen: ResMut<Tekenen>) {
    for Incoming(msg) in incoming.read() {
        match msg {
            // The plek came (back) with its new plan, or we went elsewhere.
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } if tekenen.open => {
                tekenen.open = false;
                tekenen.saving = false;
            }
            ServerMsg::Error { message, .. } if tekenen.saving => {
                tekenen.saving = false;
                tekenen.message = message.clone();
            }
            _ => {}
        }
    }
}

fn open(
    mut asked: MessageReader<OpenTekenen>,
    current: Res<CurrentRoom>,
    details: Res<PlekDetails>,
    mut tekenen: ResMut<Tekenen>,
) {
    for OpenTekenen in asked.read() {
        if let Some(layout) = &current.layout
            && details.info.is_owner
        {
            tekenen.open_on(layout);
        }
    }
}

fn press_buttons(
    mut clicked: MessageReader<ButtonClicked>,
    buttons: Query<&TekenButton>,
    cells: Query<&Cell>,
    mut tekenen: ResMut<Tekenen>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    for ButtonClicked(entity) in clicked.read() {
        // A click too quick for `paint` to see the button held down, such
        // as a tap: the tile is touched here. In a stroke it was already.
        if let Ok(Cell(pos)) = cells.get(*entity) {
            if tekenen.open && !tekenen.saving {
                tekenen.touch(*pos);
            }
            continue;
        }
        let Ok(action) = buttons.get(*entity) else {
            continue;
        };
        match *action {
            TekenButton::Tool(tool) => tekenen.tool = tool,
            TekenButton::Close => tekenen.open = false,
            TekenButton::Save if !tekenen.saving => match tekenen.sheet.check() {
                Ok(layout) => {
                    tekenen.saving = true;
                    tekenen.message = Tekst::Bewaren.tekst().to_owned();
                    outgoing.write(Outgoing(ClientMsg::SaveLayout {
                        layout: layout.to_text(),
                    }));
                }
                Err(problem) => tekenen.message = problem,
            },
            TekenButton::Save => {}
        }
    }
}

/// Clicking and dragging over the tiles.
fn paint(
    mouse: Option<Res<ButtonInput<MouseButton>>>,
    pointer: Res<PointerOnUi>,
    cells: Query<&Cell>,
    mut tekenen: ResMut<Tekenen>,
) {
    let Some(mouse) = mouse else {
        return;
    };
    if !tekenen.open || tekenen.saving {
        return;
    }
    if !mouse.pressed(MouseButton::Left) {
        if !tekenen.stroke.is_empty() {
            tekenen.end_stroke();
        }
        return;
    }
    // Only a stroke that started on the sheet paints.
    let started_here = pointer.pressed.is_some_and(|e| cells.contains(e));
    if let Some(Cell(pos)) = pointer.button.and_then(|e| cells.get(e).ok())
        && started_here
    {
        // The door is set with a click, not dragged around.
        if tekenen.tool == Tool::Door && !tekenen.stroke.is_empty() {
            return;
        }
        tekenen.touch(*pos);
    }
}

fn colour_buttons(
    pointer: Res<PointerOnUi>,
    tekenen: Res<Tekenen>,
    mut buttons: Query<(Entity, &TekenButton, &mut BackgroundColor)>,
) {
    for (entity, action, mut colour) in &mut buttons {
        let chosen = matches!(action, TekenButton::Tool(tool) if *tool == tekenen.tool);
        let wanted = if chosen || pointer.pressed == Some(entity) {
            palette::ACCENT
        } else if pointer.button == Some(entity) {
            BUTTON_HOVER
        } else {
            BUTTON
        };
        colour.set_if_neq(BackgroundColor(wanted));
    }
}

#[allow(clippy::type_complexity)]
fn show(
    tekenen: Res<Tekenen>,
    details: Res<PlekDetails>,
    mut panel: Query<&mut Node, With<SheetPanel>>,
    mut cells: Query<(&Cell, &mut BackgroundColor)>,
    mut texts: ParamSet<(Query<(&CellText, &mut Text)>, Query<&mut Text, With<Hint>>)>,
) {
    if !tekenen.is_changed() && !details.is_changed() {
        return;
    }
    let display = if tekenen.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panel {
        if node.display != display {
            node.display = display;
        }
    }
    if !tekenen.open {
        return;
    }
    let floor = palette::floor_colours(details.info.floor).top;
    let unreachable = tekenen.sheet.unreachable();
    for (Cell(pos), mut colour) in &mut cells {
        let wanted = match tekenen.sheet.level(*pos) {
            _ if tekenen.sheet.door() == Some(*pos) => palette::ACCENT,
            None => EMPTY,
            Some(_) if unreachable.contains(pos) => UNREACHABLE,
            Some(level) => tile_colour(level, floor),
        };
        colour.set_if_neq(BackgroundColor(wanted));
    }
    for (CellText(pos), mut text) in &mut texts.p0() {
        let label = match tekenen.sheet.level(*pos) {
            Some(level) if level > 0 && tekenen.sheet.door() != Some(*pos) => level.to_string(),
            _ => String::new(),
        };
        if text.0 != label {
            text.0 = label;
        }
    }
    let hint = tekenen.hint();
    for mut text in &mut texts.p1() {
        if text.0 != hint {
            text.0.clone_from(&hint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i16, y: i16) -> TilePos {
        TilePos::new(x, y)
    }

    fn sheet(text: &str) -> Sheet {
        Sheet::of(&RoomLayout::parse(text).expect("valid layout"))
    }

    #[test]
    fn a_sheet_reads_and_writes_the_plan() {
        let s = sheet("xxx\nd01\nx02");
        assert_eq!(s.door(), Some(p(0, 1)));
        assert_eq!(s.level(p(2, 2)), Some(2));
        assert_eq!(s.level(p(0, 0)), None);
        assert_eq!(s.tiles(), 5);
        assert_eq!(s.size(), (3, 3));
        assert_eq!(s.to_text(), "xxx\nd01\nx02\n");
        assert!(s.check().is_ok());
        assert!(s.unreachable().is_empty());
    }

    #[test]
    fn tools_change_tiles() {
        let mut s = sheet("d00\n000");
        assert!(s.apply(Tool::Up, p(2, 1), 0));
        assert!(s.apply(Tool::Up, p(2, 1), 0));
        assert_eq!(s.level(p(2, 1)), Some(2));
        assert!(!s.apply(Tool::Up, p(0, 0), 0), "the door stays at level 0");
        assert!(s.apply(Tool::Down, p(2, 1), 0));
        assert_eq!(s.level(p(2, 1)), Some(1));
        assert!(
            !s.apply(Tool::Floor, p(2, 1), 5),
            "floor does not change a tile"
        );
        assert!(s.apply(Tool::Floor, p(3, 1), 1));
        assert_eq!(s.level(p(3, 1)), Some(1));
        assert!(s.apply(Tool::Hole, p(1, 0), 0));
        assert_eq!(s.level(p(1, 0)), None);
        assert!(s.apply(Tool::Door, p(2, 0), 0));
        assert_eq!(s.door(), Some(p(2, 0)));
        assert_eq!(s.level(p(0, 0)), None, "the old doorway goes too");
        assert!(s.apply(Tool::Hole, p(2, 0), 0));
        assert_eq!(s.door(), None);
        assert!(!s.apply(Tool::Floor, p(-1, 0), 0));
        assert!(!s.apply(Tool::Floor, p(0, SIZE as i16), 0));
    }

    #[test]
    fn levels_stay_within_one_digit() {
        let mut s = sheet("d0");
        for _ in 0..12 {
            s.apply(Tool::Up, p(1, 0), 0);
        }
        assert_eq!(s.level(p(1, 0)), Some(MAX_LEVEL));
        for _ in 0..12 {
            s.apply(Tool::Down, p(1, 0), 0);
        }
        assert_eq!(s.level(p(1, 0)), Some(0));
    }

    #[test]
    fn unreachable_tiles_are_found() {
        let mut s = sheet("d000");
        s.apply(Tool::Floor, p(5, 0), 0);
        s.apply(Tool::Up, p(3, 0), 0);
        s.apply(Tool::Up, p(3, 0), 0);
        let red: Vec<TilePos> = s.unreachable().into_iter().collect();
        assert_eq!(red, vec![p(3, 0), p(5, 0)], "a cliff and an island");
        assert!(s.check().is_err());
        s.apply(Tool::Hole, p(0, 0), 0);
        assert_eq!(
            s.unreachable().len(),
            s.tiles(),
            "no door: nothing is reachable"
        );
        assert_eq!(
            s.check().err().as_deref(),
            Some(Tekst::TekenGeenDeur.tekst())
        );
    }

    #[test]
    fn the_plan_keeps_its_top_left_corner() {
        // Spul stands at fixed tile positions, so empty rows and columns
        // at the top and left must stay.
        let mut s = Sheet::default();
        s.apply(Tool::Door, p(3, 2), 0);
        for x in 4..7 {
            s.apply(Tool::Floor, p(x, 2), 0);
        }
        assert_eq!(s.to_text(), "xxxxxxx\nxxxxxxx\nxxxd000\n");
        let layout = s.check().expect("valid");
        assert_eq!(layout.door(), p(3, 2));
    }

    #[test]
    fn a_stroke_touches_each_tile_once() {
        let mut t = Tekenen {
            open: true,
            sheet: sheet("d000"),
            tool: Tool::Up,
            ..Tekenen::default()
        };
        t.touch(p(2, 0));
        t.touch(p(2, 0));
        assert_eq!(t.sheet.level(p(2, 0)), Some(1));
        t.end_stroke();
        t.touch(p(2, 0));
        assert_eq!(t.sheet.level(p(2, 0)), Some(2));
        // New floor takes the level of the last tile touched.
        t.tool = Tool::Floor;
        t.touch(p(3, 1));
        assert_eq!(t.sheet.level(p(3, 1)), Some(2));
    }
}
