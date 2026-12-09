//! Buitenbad De Plons: the springplank and the jury (design
//! `design/stijl/zwembad`). A panel above the chat bar shows who is on
//! the plank, your place in the rij and the last and best jump, with the
//! buttons that fit the moment: in or out of the rij, the moves and
//! Spring! on the plank, the cijfers 1 to 10 while a jump is judged.
//!
//! The jumper stands on the end of the plank, flies to the water doing
//! its moves and lands with a splash; cijfers pop up above the heads of
//! the people who give them. Online only: the server runs the rij.

use bevy::prelude::*;
use pixelplein_protocol::zwembad::{
    AIR_TICKS, MAX_MOVES, PLANK_TICKS, SCORES, forward, moves_text,
};
use pixelplein_protocol::{
    AvatarId, ClientMsg, DiveMove, DiveResult, Interaction, ServerMsg, Springplank,
};
use pixelplein_world::{Item, TilePos};

use crate::avatar::{
    Airborne, AvatarName, AvatarTile, AvatarView, Facing, LABEL_HEIGHT, Look, OnPlank,
    standing_translation,
};
use crate::geluid::{PlaySound, Sound};
use crate::iso::{layer, tile_depth, tile_translation};
use crate::net::{Incoming, Outgoing};
use crate::palette;
use crate::render::WATER_SINK;
use crate::room::{self, CurrentRoom, RoomSpul, TICK_SECONDS};
use crate::spul::{PLANK_END, PLANK_TOP, catalogue};
use crate::ui_hit::{ButtonClicked, ClickButton, UiHitPlugin};
use crate::uikit;
use pixelplein_tekst::{Tekst, tekst};

/// How long a cijfer stays above someone's head, in seconds.
const CARD_SECONDS: f32 = 3.0;
/// A result this high (in tenths) gets applause.
const APPLAUSE_FROM: u16 = 80;

/// The springplank as the server last told it, and what the player
/// chose for it.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct SpringplankView {
    /// `None` outside a plek with water.
    pub state: Option<Springplank>,
    /// The moves the player on the plank picked so far.
    pub chosen: Vec<DiveMove>,
    /// The jump the player gave a cijfer for, and the cijfer.
    pub scored: Option<(AvatarId, u8)>,
    /// Who is in the air: drawn flying, not on the plank.
    pub flying: Option<AvatarId>,
}

impl SpringplankView {
    pub fn receive(&mut self, msg: &ServerMsg, me: Option<AvatarId>) {
        match msg {
            ServerMsg::RoomSnapshot { .. } | ServerMsg::Welcome { .. } => *self = Self::default(),
            ServerMsg::Springplank { plank } => {
                if plank.on_plank.is_none() || plank.on_plank != me {
                    self.chosen.clear();
                }
                let judged = plank.judging.as_ref().map(|j| j.avatar);
                if self.scored.is_some_and(|(a, _)| Some(a) != judged) {
                    self.scored = None;
                }
                if self.flying.is_some() && plank.on_plank != self.flying {
                    self.flying = None;
                }
                self.state = Some(plank.clone());
            }
            ServerMsg::Dived { avatar, .. } => {
                self.flying = Some(*avatar);
                self.chosen.clear();
            }
            _ => {}
        }
    }

    /// Whether `me` stands on the plank (and has not jumped yet).
    pub fn on_plank(&self, me: Option<AvatarId>) -> bool {
        me.is_some() && self.flying != me && self.state.as_ref().is_some_and(|s| s.on_plank == me)
    }

    /// Whether the panel shows for `me`: near the plank, in the rij, on
    /// the plank or while a jump is judged (everyone in the bad gives a
    /// cijfer). Elsewhere in the bad it stays out of the way.
    pub fn panel_wanted(&self, me: Option<AvatarId>, near: bool) -> bool {
        let Some(state) = &self.state else {
            return false;
        };
        let queued = me.is_some_and(|me| state.place_of(me).is_some());
        near || queued || self.on_plank(me) || self.may_score(me)
    }

    /// Whether `me` may give a cijfer now.
    pub fn may_score(&self, me: Option<AvatarId>) -> bool {
        let Some(judging) = self.state.as_ref().and_then(|s| s.judging.as_ref()) else {
            return false;
        };
        me.is_some_and(|me| me != judging.avatar) && self.scored.is_none()
    }

    /// The lines of the panel for `me`, who `swims` or not; `name_of`
    /// gives the name of an avatar in the plek.
    pub fn lines(
        &self,
        me: Option<AvatarId>,
        swims: bool,
        name_of: impl Fn(AvatarId) -> Option<String>,
    ) -> Vec<String> {
        let Some(state) = &self.state else {
            return Vec::new();
        };
        let seconds = (f32::from(state.ticks_left) * TICK_SECONDS).ceil() as u32;
        let mut lines = Vec::new();
        match state.on_plank {
            Some(avatar) if self.flying == Some(avatar) => {
                let name = name_of(avatar).unwrap_or_default();
                lines.push(tekst!(InDeLucht, name));
            }
            Some(avatar) if Some(avatar) == me => {
                if self.chosen.is_empty() {
                    lines.push(tekst!(KiesBewegingen, max = MAX_MOVES, seconds));
                } else {
                    lines.push(tekst!(
                        NogSeconden,
                        moves = moves_text(&self.chosen),
                        seconds
                    ));
                }
            }
            Some(avatar) => {
                let name = name_of(avatar).unwrap_or_default();
                lines.push(tekst!(OpDePlank, name, seconds));
            }
            None => lines.push(Tekst::PlankLeeg.tekst().to_owned()),
        }
        if let Some(judging) = &state.judging
            && me.is_some_and(|me| me != judging.avatar)
        {
            lines.push(match self.scored {
                Some((_, score)) => tekst!(JeGafCijfer, score),
                None => tekst!(CijferVoor, name = judging.name.clone()),
            });
        } else if let Some(place) = me.and_then(|me| state.place_of(me)) {
            lines.push(tekst!(JijBentNummer, place));
        } else if !swims {
            lines.push(Tekst::ZwembadUitleg.tekst().to_owned());
        } else if !state.queue.is_empty() {
            lines.push(tekst!(RijMetJou, queue = state.queue.len()));
        }
        if let Some(last) = &state.last {
            lines.push(result_line(last));
        }
        if let Some(best) = &state.best {
            lines.push(tekst!(
                BesteSprong,
                name = best.name.clone(),
                score = best.score_text()
            ));
        }
        lines
    }
}

/// One line for a result.
pub fn result_line(result: &DiveResult) -> String {
    if result.scores == 0 {
        tekst!(
            UitslagGeenCijfers,
            name = result.name.clone(),
            moves = moves_text(&result.moves)
        )
    } else {
        tekst!(
            Uitslag,
            name = result.name.clone(),
            moves = moves_text(&result.moves),
            score = result.score_text(),
            n = result.scores
        )
    }
}

/// The springplank in the plek: where its plank ends and which way it
/// points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlankEnd {
    /// The feet of someone standing on the end, in world space.
    pub at: Vec3,
    pub facing: Facing,
}

/// The end of the plank of springplank `item`.
pub fn plank_end(item: &Item) -> PlankEnd {
    let (dx, dy) = forward(item.rot);
    // From the centre of the tower's tile, out along the plank.
    let reach = PLANK_END - 0.75;
    let (x, y) = (f32::from(dx) * reach, f32::from(dy) * reach);
    let half_w = (pixelplein_world::TILE_WIDTH / 2) as f32;
    let half_h = (pixelplein_world::TILE_HEIGHT / 2) as f32;
    let offset = Vec2::new((x - y) * half_w, -(x + y) * half_h + PLANK_TOP);
    let mut at = tile_translation(item.pos, item.z, 0.0) + offset.extend(0.0);
    let front = item.pos.offset(dx, dy).unwrap_or(item.pos);
    at.z = tile_depth(front) + layer::AVATAR + 0.9;
    let step = Vec2::new(f32::from(dx - dy), -f32::from(dx + dy));
    PlankEnd {
        at,
        facing: Facing::default().after(step),
    }
}

/// Whether `tile` is at most [`NEAR_PLANK`] tiles from springplank
/// `item` (its tower or its plank).
pub fn near_plank(item: &Item, tile: TilePos) -> bool {
    let (dx, dy) = forward(item.rot);
    let plank = item.pos.offset(dx, dy).unwrap_or(item.pos);
    [item.pos, plank]
        .iter()
        .any(|p| (tile.x - p.x).abs() <= NEAR_PLANK && (tile.y - p.y).abs() <= NEAR_PLANK)
}

/// The springplank of the plek, if it has one.
fn find_plank(spul: &RoomSpul) -> Option<&Item> {
    spul.defs.iter().find_map(|(&id, key)| {
        let def = catalogue().get(key)?;
        (def.interaction == Interaction::Springplank)
            .then(|| spul.furniture.get(id))
            .flatten()
    })
}

/// A button of the panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZwemKnop {
    Rij,
    Move(DiveMove),
    Spring,
    Score(u8),
}

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct PanelText;

#[derive(Component)]
struct RijLabel;

/// A cijfer above someone's head, for this many more seconds.
#[derive(Component)]
struct ScoreCard(f32);

/// A drop of a splash: its speed and how long it has left.
#[derive(Component)]
struct Drop {
    speed: Vec2,
    left: f32,
}

/// A splash still to come, when a jumper reaches the water.
#[derive(Resource, Default)]
struct Splashes(Vec<(Vec3, f32)>);

/// How close to the springplank (in tiles) the panel shows by itself.
pub const NEAR_PLANK: i16 = 3;

/// The springplank, its panel and the jumps. Online only.
pub struct ZwembadPlugin;

impl Plugin for ZwembadPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        if !app.is_plugin_added::<UiHitPlugin>() {
            app.add_plugins(UiHitPlugin);
        }
        app.add_message::<Incoming>()
            .add_message::<Outgoing>()
            .add_message::<PlaySound>()
            .init_resource::<SpringplankView>()
            .init_resource::<Splashes>()
            .add_systems(Startup, spawn_panel)
            .add_systems(
                Update,
                (receive, press).chain().in_set(room::RoomSystems::Sources),
            )
            .add_systems(
                Update,
                (show_panel, mark_moves, place_jumper, show_cards, splash)
                    .in_set(room::RoomSystems::Views),
            );
    }
}

fn spawn_panel(mut commands: Commands) {
    let button = |knop: ZwemKnop, label: String, width: f32| {
        (
            ClickButton,
            knop,
            Node {
                display: Display::None,
                min_width: Val::Px(width),
                height: Val::Px(28.0),
                padding: UiRect::horizontal(Val::Px(8.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(Val::Px(8.0)),
                ..default()
            },
            if knop == ZwemKnop::Spring {
                uikit::Look::Primary
            } else if matches!(knop, ZwemKnop::Move(_)) {
                uikit::Look::Tab
            } else {
                uikit::Look::Button
            },
            uikit::On(false),
            children![(
                Text::new(label),
                TextFont::from_font_size(14.0),
                uikit::Label,
            )],
        )
    };
    commands
        .spawn((
            crate::mobiel::Verschuif::top(84.0),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(66.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_children(|centre| {
            centre
                .spawn((
                    Panel,
                    crate::ui_hit::Solid,
                    Node {
                        display: Display::None,
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(6.0),
                        padding: UiRect::axes(Val::Px(16.0), Val::Px(10.0)),
                        max_width: Val::Px(600.0),
                        border_radius: BorderRadius::all(Val::Px(14.0)),
                        ..default()
                    },
                    uikit::Look::Panel,
                ))
                .with_children(|panel| {
                    panel.spawn((
                        PanelText,
                        Text::new(""),
                        TextFont::from_font_size(14.0),
                        TextColor(uikit::INK),
                        TextLayout::justify(Justify::Center),
                    ));
                    panel
                        .spawn(Node {
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            column_gap: Val::Px(6.0),
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((
                                ClickButton,
                                ZwemKnop::Rij,
                                Node {
                                    display: Display::None,
                                    min_width: Val::Px(110.0),
                                    height: Val::Px(28.0),
                                    padding: UiRect::horizontal(Val::Px(8.0)),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    border_radius: BorderRadius::all(Val::Px(8.0)),
                                    ..default()
                                },
                                uikit::Look::Primary,
                                children![(
                                    RijLabel,
                                    Text::new(Tekst::InDeRij.tekst()),
                                    TextFont::from_font_size(14.0),
                                    uikit::Label,
                                )],
                            ));
                            for m in DiveMove::ALL {
                                row.spawn(button(ZwemKnop::Move(m), m.name().to_owned(), 80.0));
                            }
                            row.spawn(button(
                                ZwemKnop::Spring,
                                Tekst::SpringNu.tekst().to_owned(),
                                80.0,
                            ));
                            for s in SCORES {
                                row.spawn(button(ZwemKnop::Score(s), s.to_string(), 30.0));
                            }
                        });
                });
        });
}

fn me(current: &CurrentRoom) -> Option<AvatarId> {
    current.own.map(AvatarId)
}

fn receive(
    mut incoming: MessageReader<Incoming>,
    mut view: ResMut<SpringplankView>,
    (current, spul): (Res<CurrentRoom>, Res<RoomSpul>),
    mut splashes: ResMut<Splashes>,
    mut play: MessageWriter<PlaySound>,
    mut commands: Commands,
    avatars: Query<(Entity, &AvatarView)>,
) {
    for Incoming(msg) in incoming.read() {
        let before = view.state.as_ref().and_then(|s| s.last.clone());
        view.receive(msg, me(&current));
        match msg {
            ServerMsg::Springplank { plank } => {
                if let Some(last) = &plank.last
                    && before.as_ref() != Some(last)
                    && last.tenths >= APPLAUSE_FROM
                {
                    play.write(PlaySound(Sound::Applaus));
                }
            }
            ServerMsg::Dived {
                avatar, moves, to, ..
            } => {
                let Some(item) = find_plank(&spul) else {
                    continue;
                };
                let end = plank_end(item);
                let z = current
                    .layout
                    .as_ref()
                    .and_then(|l| l.height(*to))
                    .unwrap_or(0);
                let mut water = standing_translation(*to, z);
                water.y -= WATER_SINK;
                let secs = f32::from(AIR_TICKS + moves.len() as u16) * TICK_SECONDS;
                for (entity, view) in &avatars {
                    if view.id == avatar.0 {
                        commands
                            .entity(entity)
                            .remove::<OnPlank>()
                            .insert(Airborne {
                                from: end.at,
                                to: water - Vec3::new(0.0, 8.0, 0.0),
                                facing: end.facing,
                                moves: moves.clone(),
                                time: 0.0,
                                secs,
                            });
                    }
                }
                splashes.0.push((water, secs));
            }
            _ => {}
        }
    }
}

fn press(
    mut clicked: MessageReader<ButtonClicked>,
    knoppen: Query<&ZwemKnop>,
    mut view: ResMut<SpringplankView>,
    current: Res<CurrentRoom>,
    mut outgoing: MessageWriter<Outgoing>,
) {
    let me = me(&current);
    for ButtonClicked(entity) in clicked.read() {
        let Ok(knop) = knoppen.get(*entity) else {
            continue;
        };
        match *knop {
            ZwemKnop::Rij => {
                let queued = me
                    .zip(view.state.as_ref())
                    .is_some_and(|(me, s)| s.place_of(me).is_some());
                outgoing.write(Outgoing(ClientMsg::DiveQueue { join: !queued }));
            }
            ZwemKnop::Move(m) => {
                if view.chosen.len() < MAX_MOVES {
                    view.chosen.push(m);
                }
            }
            ZwemKnop::Spring => {
                let moves = std::mem::take(&mut view.chosen);
                outgoing.write(Outgoing(ClientMsg::Dive { moves }));
            }
            ZwemKnop::Score(score) => {
                if let Some(judging) = view.state.as_ref().and_then(|s| s.judging.as_ref()) {
                    let avatar = judging.avatar;
                    view.scored = Some((avatar, score));
                    outgoing.write(Outgoing(ClientMsg::DiveScore { score }));
                }
            }
        }
    }
}

#[allow(clippy::type_complexity)]
fn show_panel(
    view: Res<SpringplankView>,
    (current, spul): (Res<CurrentRoom>, Res<RoomSpul>),
    avatars: Query<(&AvatarView, &AvatarName, &Look, &AvatarTile)>,
    mut panel: Query<&mut Node, (With<Panel>, Without<ZwemKnop>)>,
    mut knoppen: Query<(&ZwemKnop, &mut Node), Without<Panel>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<PanelText>>,
        Query<&mut Text, With<RijLabel>>,
    )>,
    mut shown: Local<Option<(Vec<String>, [bool; 4], bool, bool)>>,
) {
    let me = me(&current);
    let own = avatars.iter().find(|(v, ..)| Some(AvatarId(v.id)) == me);
    let swims = own.is_some_and(|(_, _, look, _)| look.0.swim);
    let near = own
        .zip(find_plank(&spul))
        .is_some_and(|((.., tile), plank)| near_plank(plank, tile.0));
    let lines = view.lines(me, swims, |id| {
        avatars
            .iter()
            .find(|(v, ..)| v.id == id.0)
            .map(|(_, name, ..)| name.0.clone())
    });
    let on_plank = view.on_plank(me);
    let queued = me
        .zip(view.state.as_ref())
        .is_some_and(|(me, s)| s.place_of(me).is_some());
    let modes = [
        swims && !on_plank && view.state.is_some(),
        on_plank,
        on_plank,
        view.may_score(me),
    ];
    let wanted = view.panel_wanted(me, near);
    let now = (lines, modes, queued, wanted);
    if shown.as_ref() == Some(&now) {
        return;
    }
    let (lines, modes, queued, wanted) = now.clone();
    *shown = Some(now);
    for mut node in &mut panel {
        node.display = if wanted { Display::Flex } else { Display::None };
    }
    for (knop, mut node) in &mut knoppen {
        let on = match knop {
            ZwemKnop::Rij => modes[0],
            ZwemKnop::Move(_) => modes[1],
            ZwemKnop::Spring => modes[2],
            ZwemKnop::Score(_) => modes[3],
        };
        node.display = if on { Display::Flex } else { Display::None };
    }
    for mut text in &mut texts.p0() {
        text.0 = lines.join("\n");
    }
    for mut text in &mut texts.p1() {
        text.0 = if queued {
            Tekst::UitDeRij
        } else {
            Tekst::InDeRij
        }
        .tekst()
        .to_owned();
    }
}

/// The moves picked so far show as chosen.
fn mark_moves(view: Res<SpringplankView>, mut buttons: Query<(&ZwemKnop, &mut uikit::On)>) {
    for (knop, mut on) in &mut buttons {
        let picked = matches!(knop, ZwemKnop::Move(m) if view.chosen.contains(m));
        on.set_if_neq(uikit::On(picked));
    }
}

/// Puts whoever is on the plank on its end; ends a jump when it is over.
fn place_jumper(
    mut commands: Commands,
    view: Res<SpringplankView>,
    spul: Res<RoomSpul>,
    avatars: Query<(Entity, &AvatarView, Option<&OnPlank>, Option<&Airborne>)>,
) {
    let end = find_plank(&spul).map(plank_end);
    let on = view
        .state
        .as_ref()
        .and_then(|s| s.on_plank)
        .filter(|&a| view.flying != Some(a));
    for (entity, avatar, plank, air) in &avatars {
        if let Some(air) = air
            && air.time >= air.secs
        {
            commands.entity(entity).remove::<Airborne>();
        }
        let here = on == Some(AvatarId(avatar.id)) && air.is_none();
        match (here, end, plank) {
            (true, Some(end), None) => {
                commands.entity(entity).insert(OnPlank {
                    at: end.at,
                    facing: end.facing,
                });
            }
            (false, _, Some(_)) => {
                commands.entity(entity).remove::<OnPlank>();
            }
            _ => {}
        }
    }
}

/// Cijfers above the heads of who gives them, for [`CARD_SECONDS`].
fn show_cards(
    mut commands: Commands,
    mut incoming: MessageReader<Incoming>,
    time: Res<Time>,
    avatars: Query<(Entity, &AvatarView)>,
    mut cards: Query<(Entity, &mut ScoreCard, &mut Transform)>,
) {
    for Incoming(msg) in incoming.read() {
        let ServerMsg::ScoreCard { avatar, score } = msg else {
            continue;
        };
        for (entity, view) in &avatars {
            if view.id != avatar.0 {
                continue;
            }
            commands.entity(entity).with_children(|root| {
                root.spawn((
                    ScoreCard(CARD_SECONDS),
                    Sprite::from_color(palette::INK, Vec2::new(26.0, 20.0)),
                    Transform::from_xyz(0.0, LABEL_HEIGHT + 22.0, 0.08),
                ))
                .with_children(|card| {
                    card.spawn((
                        Sprite::from_color(Color::srgb(1.0, 0.976, 0.933), Vec2::new(22.0, 16.0)),
                        Transform::from_xyz(0.0, 0.0, 0.001),
                    ));
                    card.spawn((
                        Text2d::new(score.to_string()),
                        TextFont::from_font_size(13.0),
                        TextColor(palette::INK),
                        Transform::from_xyz(0.0, 0.0, 0.002),
                    ));
                });
            });
        }
    }
    let dt = time.delta_secs();
    for (entity, mut card, mut transform) in &mut cards {
        card.0 -= dt;
        // Up it goes, then it stays.
        let shown = CARD_SECONDS - card.0;
        transform.translation.y = LABEL_HEIGHT + 22.0 + (shown * 20.0).min(6.0);
        if card.0 <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// A splash where a jumper lands, with its plons.
fn splash(
    mut commands: Commands,
    time: Res<Time>,
    mut splashes: ResMut<Splashes>,
    mut play: MessageWriter<PlaySound>,
    mut drops: Query<(Entity, &mut Drop, &mut Transform)>,
) {
    let dt = time.delta_secs();
    let mut landed = Vec::new();
    splashes.0.retain_mut(|(at, left)| {
        *left -= dt;
        if *left <= 0.0 {
            landed.push(*at);
            false
        } else {
            true
        }
    });
    for at in landed {
        play.write(PlaySound(Sound::Plons));
        for i in 0..14 {
            let angle = std::f32::consts::PI * (0.15 + 0.7 * i as f32 / 13.0);
            let speed = 70.0 + (i * 37 % 5) as f32 * 14.0;
            let colour = if i % 3 == 0 {
                Color::WHITE
            } else {
                Color::srgb(0.839, 0.949, 0.980)
            };
            commands.spawn((
                Drop {
                    speed: Vec2::new(angle.cos() * speed * 0.8, angle.sin() * speed * 1.3),
                    left: 0.7,
                },
                Sprite::from_color(colour, Vec2::splat(4.0)),
                Transform::from_translation(at + Vec3::new(0.0, 0.0, 1.5)),
            ));
        }
    }
    for (entity, mut drop, mut transform) in &mut drops {
        drop.left -= dt;
        drop.speed.y -= 420.0 * dt;
        transform.translation += (drop.speed * dt).extend(0.0);
        if drop.left <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

/// How long someone may stand on the plank, in seconds.
pub fn plank_seconds() -> f32 {
    f32::from(PLANK_TICKS) * TICK_SECONDS
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::Judging;

    fn plank(on: Option<u32>, queue: &[u32]) -> Springplank {
        Springplank {
            on_plank: on.map(AvatarId),
            ticks_left: 14,
            queue: queue.iter().map(|&a| AvatarId(a)).collect(),
            ..Springplank::default()
        }
    }

    fn names(id: AvatarId) -> Option<String> {
        Some(["", "Noor", "Sem", "Lot"][id.0 as usize].to_owned())
    }

    #[test]
    fn the_panel_follows_the_plank() {
        let mut view = SpringplankView::default();
        assert!(view.lines(None, false, names).is_empty());
        let me = Some(AvatarId(2));
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(None, &[]),
            },
            me,
        );
        assert_eq!(
            view.lines(me, false, names),
            vec![
                Tekst::PlankLeeg.tekst().to_owned(),
                Tekst::ZwembadUitleg.tekst().to_owned()
            ]
        );
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(Some(1), &[2]),
            },
            me,
        );
        assert_eq!(
            view.lines(me, true, names),
            vec![
                "Op de plank: Noor (nog 7 s)".to_owned(),
                "Je bent nummer 1 in de rij.".to_owned()
            ]
        );
        assert!(!view.on_plank(me));
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(Some(2), &[]),
            },
            me,
        );
        assert!(view.on_plank(me));
        view.chosen = vec![DiveMove::Salto, DiveMove::Schroef];
        assert_eq!(view.lines(me, true, names)[0], "Salto + Schroef. Nog 7 s.");
        view.receive(
            &ServerMsg::Dived {
                avatar: AvatarId(2),
                plank: pixelplein_protocol::ItemId(1),
                moves: vec![DiveMove::Salto],
                to: TilePos::new(7, 4),
            },
            me,
        );
        assert!(!view.on_plank(me) && view.chosen.is_empty());
        assert_eq!(view.lines(me, true, names)[0], "Sem springt!");
    }

    #[test]
    fn one_cijfer_per_jump_and_not_for_your_own() {
        let mut view = SpringplankView::default();
        let judged = |avatar: u32| Springplank {
            judging: Some(Judging {
                avatar: AvatarId(avatar),
                name: "Noor".into(),
                moves: vec![DiveMove::Bommetje],
                ticks_left: 10,
            }),
            ..Springplank::default()
        };
        let me = Some(AvatarId(2));
        view.receive(&ServerMsg::Springplank { plank: judged(1) }, me);
        assert!(view.may_score(me));
        assert_eq!(view.lines(me, true, names)[1], "Cijfer voor Noor");
        view.scored = Some((AvatarId(1), 8));
        assert!(!view.may_score(me));
        assert_eq!(view.lines(me, true, names)[1], "Je gaf een 8.");
        view.receive(&ServerMsg::Springplank { plank: judged(1) }, me);
        assert!(view.scored.is_some(), "the same jump keeps its cijfer");
        view.receive(&ServerMsg::Springplank { plank: judged(3) }, me);
        assert!(view.may_score(me), "a new jump, a new cijfer");
        view.receive(&ServerMsg::Springplank { plank: judged(2) }, me);
        assert!(!view.may_score(me), "not for your own jump");
    }

    #[test]
    fn the_panel_shows_only_where_it_matters() {
        let mut view = SpringplankView::default();
        let me = Some(AvatarId(2));
        assert!(!view.panel_wanted(me, true), "not outside the bad");
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(Some(1), &[]),
            },
            me,
        );
        assert!(!view.panel_wanted(me, false), "far from the plank");
        assert!(view.panel_wanted(me, true), "near the plank");
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(Some(1), &[2]),
            },
            me,
        );
        assert!(view.panel_wanted(me, false), "in the rij");
        view.receive(
            &ServerMsg::Springplank {
                plank: plank(Some(2), &[]),
            },
            me,
        );
        assert!(view.panel_wanted(me, false), "on the plank");
        view.receive(
            &ServerMsg::Springplank {
                plank: Springplank {
                    judging: Some(Judging {
                        avatar: AvatarId(1),
                        name: "Noor".into(),
                        moves: vec![DiveMove::Salto],
                        ticks_left: 10,
                    }),
                    ..Springplank::default()
                },
            },
            me,
        );
        assert!(view.panel_wanted(me, false), "a cijfer to give");
        view.scored = Some((AvatarId(1), 7));
        assert!(!view.panel_wanted(me, false), "given, and far away");

        let item = Item {
            shape: catalogue()
                .get("springplank")
                .expect("in the catalogue")
                .shape(),
            pos: TilePos::new(7, 2),
            rot: 0,
            z: 0,
        };
        assert!(near_plank(&item, TilePos::new(7, 6)));
        assert!(near_plank(&item, TilePos::new(4, 1)));
        assert!(!near_plank(&item, TilePos::new(1, 10)));
        assert!(!near_plank(&item, TilePos::new(7, 7)));
    }

    #[test]
    fn results_read_well() {
        let mut result = DiveResult {
            name: "Lot".into(),
            moves: vec![DiveMove::Salto, DiveMove::Spreid],
            tenths: 83,
            scores: 5,
        };
        assert_eq!(
            result_line(&result),
            "Lot: Salto + Spreidsprong, 8,3 (5 cijfers)"
        );
        result.scores = 0;
        assert_eq!(
            result_line(&result),
            "Lot: Salto + Spreidsprong, geen cijfers"
        );
    }

    #[test]
    fn the_plank_end_is_over_the_water_in_front() {
        let item = Item {
            shape: catalogue()
                .get("springplank")
                .expect("in the catalogue")
                .shape(),
            pos: TilePos::new(7, 2),
            rot: 0,
            z: 0,
        };
        let end = plank_end(&item);
        let tower = tile_translation(item.pos, 0, 0.0);
        let landing = tile_translation(TilePos::new(7, 4), 0, 0.0);
        // Down the screen towards the landing, high above the floor.
        assert!(end.at.x < tower.x && end.at.x > landing.x);
        assert!(end.at.y > tower.y + 40.0);
        assert!(end.at.z > tile_depth(TilePos::new(7, 3)));
        assert!(!end.facing.drawn().1, "facing the viewer");
        assert!((plank_seconds() - 10.0).abs() < f32::EPSILON);
    }
}
