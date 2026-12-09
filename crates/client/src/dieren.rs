//! De huisdieren in de plek: ze verschijnen bij [`ServerMsg::DierJoined`],
//! lopen van tegel naar tegel zoals de avatars, gaan zitten, liggen of
//! slapen, springen, draaien een rondje, kwispelen als ze geaaid worden en
//! eten uit een bakje. Boven elk dier staat de naam. Een klik op een dier
//! opent het kaartje ([`crate::huisdieren`]). Alleen online.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::PI;

use bevy::prelude::*;
use pixelplein_protocol::ServerMsg;
use pixelplein_protocol::dier::{DierActie, DierLook, DierState};
use pixelplein_world::{Height, TilePos};

use crate::avatar::{AvatarMotion, AvatarView, Facing};
use crate::blok::INK;
use crate::dier::{DierFrame, Houding, Kant, bakje_shape, dier_shape, kop_hoogte};
use crate::figuur::{self, Emote};
use crate::iso::{layer, tile_translation};
use crate::net::Incoming;
use crate::palette;
use crate::room::{self, TICK_SECONDS};
use crate::shape::ShapeBuilder;

/// Hoe lang een korte actie duurt, in seconden.
pub fn duur(actie: DierActie) -> f32 {
    match actie {
        DierActie::Spring => 0.8,
        DierActie::Draai => 1.2,
        DierActie::Blij => 1.6,
        DierActie::Eet => 2.5,
        DierActie::Nee => 1.4,
        DierActie::Zit | DierActie::Lig | DierActie::Slaap => 0.0,
    }
}

/// Hoe hoog een sprong gaat, in pixels.
const SPRONG: f32 = 12.0;

/// De dieren in de plek, zoals de server ze laatst beschreef: voor het
/// kaartje en de klikken.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct RoomDieren(pub BTreeMap<u64, DierState>);

impl RoomDieren {
    /// Neemt een bericht van de server over.
    pub fn receive(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::RoomSnapshot { .. } => self.0.clear(),
            ServerMsg::DierJoined { dier } => {
                self.0.insert(dier.id, dier.clone());
            }
            ServerMsg::DierLeft { id } => {
                self.0.remove(id);
            }
            ServerMsg::DierMoves { stappen } => {
                for stap in stappen {
                    if let Some(dier) = self.0.get_mut(&stap.id) {
                        dier.pos = stap.pos;
                        dier.z = stap.z;
                        dier.dir = stap.dir;
                        dier.pose = None;
                    }
                }
            }
            ServerMsg::DierRijder { id, rijder } => {
                if let Some(dier) = self.0.get_mut(id) {
                    dier.rijder = *rijder;
                    dier.pose = None;
                }
            }
            ServerMsg::DierDoes { id, actie } => {
                if let Some(dier) = self.0.get_mut(id) {
                    match actie {
                        Some(a) if a.is_lasting() => dier.pose = Some(*a),
                        Some(_) => {}
                        None => dier.pose = None,
                    }
                }
            }
            _ => {}
        }
    }
}

/// Een dier op het scherm.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DierView {
    pub id: u64,
}

/// Wat het dier op dit moment doet.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
struct Doen {
    look: DierLook,
    kant: Kant,
    pose: Option<DierActie>,
    /// Een korte actie en hoe lang die al bezig is.
    kort: Option<(DierActie, f32)>,
    /// Van waar naar waar het loopt, en hoe ver het is (0 tot 1).
    van: Vec3,
    naar: Vec3,
    voortgang: f32,
}

impl Doen {
    fn loopt(&self) -> bool {
        self.voortgang < 1.0 && self.van != self.naar
    }

    /// Het plaatje van nu, en hoe hoog het dier boven de vloer is.
    fn frame(&self, tijd: f32) -> (DierFrame, f32) {
        let mut frame = DierFrame {
            kant: self.kant,
            houding: if self.loopt() {
                Houding::Staan
            } else {
                Houding::van(self.pose)
            },
            ..DierFrame::default()
        };
        let mut lift = 0.0;
        if self.loopt() {
            frame.stap = if self.voortgang < 0.5 { 1 } else { -1 };
            lift = (self.voortgang * PI).sin() * 1.5;
        }
        match self.kort {
            Some((DierActie::Spring, t)) => {
                frame.houding = Houding::Staan;
                lift = (t / duur(DierActie::Spring) * PI).sin().max(0.0) * SPRONG;
            }
            Some((DierActie::Draai, t)) => {
                frame.houding = Houding::Staan;
                let stappen = (t / duur(DierActie::Draai) * 4.0) as usize;
                for _ in 0..stappen.min(4) {
                    frame.kant = frame.kant.verder();
                }
            }
            Some((DierActie::Blij, t)) => {
                frame.staart = if (t * 8.0) as i32 % 2 == 0 { 1 } else { -1 };
            }
            Some((DierActie::Eet, t)) => {
                frame.houding = Houding::Staan;
                frame.eet = (t * 3.0) as i32 % 2 == 0;
            }
            _ => {
                // Af en toe een zwiepje met de staart.
                if frame.houding == Houding::Staan && (tijd * 0.7).fract() < 0.08 {
                    frame.staart = 1;
                }
            }
        }
        (frame, lift)
    }

    /// Het teken boven de kop, als er een is.
    fn teken(&self, tijd: f32) -> Option<Teken> {
        match self.kort {
            Some((DierActie::Blij, _)) => return Some(Teken::Hart),
            Some((DierActie::Nee, _)) => return Some(Teken::Vraag),
            _ => {}
        }
        if self.pose == Some(DierActie::Slaap) && !self.loopt() {
            let n = (tijd / 0.8) as u32 % 3;
            return Some(Teken::Zzz(u8::try_from(n).unwrap_or(0)));
        }
        None
    }
}

/// Een teken boven een dier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Teken {
    Hart,
    Vraag,
    Zzz(u8),
}

const HART: Color = Color::srgb(0.937, 0.333, 0.427);
const VRAAG: Color = Color::srgb(0.996, 0.835, 0.322);

fn teken_shape(teken: Teken) -> ShapeBuilder {
    match teken {
        Teken::Hart => {
            let mut shape = ShapeBuilder::new();
            let rows = [".#.#.", "#####", "#####", ".###.", "..#.."];
            figuur::glyph(&mut shape, &rows, Vec2::new(0.0, -10.0), HART);
            shape
        }
        Teken::Vraag => {
            let mut shape = ShapeBuilder::new();
            let rows = ["###", "..#", ".##", "...", ".#."];
            figuur::glyph(&mut shape, &rows, Vec2::new(0.0, -10.0), VRAAG);
            shape
        }
        Teken::Zzz(n) => figuur::emote_shape(Emote::Zzz(n)),
    }
}

/// Het figuurtje, als kind van het dier.
#[derive(Component)]
struct Lijf(Option<(DierLook, DierFrame)>);

/// Het teken boven de kop.
#[derive(Component)]
struct TekenView(Option<Teken>);

/// Het bakje waar het uit eet.
#[derive(Component)]
struct Bakje(Option<Kant>);

#[derive(Component)]
struct Schaduw;

#[derive(Resource)]
struct DierAssets {
    wit: Handle<ColorMaterial>,
    lijven: HashMap<(DierLook, DierFrame), Handle<Mesh>>,
    tekens: HashMap<Teken, Handle<Mesh>>,
    bakjes: HashMap<(Kant, pixelplein_protocol::DierLook), Handle<Mesh>>,
    schaduw: Handle<ColorMaterial>,
    schaduw_mesh: Handle<Mesh>,
}

/// Waar een dier op `pos` getekend wordt.
pub fn dier_translation(pos: TilePos, z: Height) -> Vec3 {
    tile_translation(pos, z, layer::AVATAR)
}

/// Halve breedte van wat een klik op een dier vangt.
pub const DIER_HALF_WIDTH: f32 = 16.0;

/// Het dier dat op `world` getekend is, uit dieren met hun plek op het
/// scherm; bij overlap wint het voorste.
pub fn dier_at(world: Vec2, dieren: impl IntoIterator<Item = (u64, Vec3, f32)>) -> Option<u64> {
    dieren
        .into_iter()
        .filter(|(_, at, hoog)| {
            (world.x - at.x).abs() <= DIER_HALF_WIDTH
                && world.y >= at.y - 10.0
                && world.y <= at.y + hoog
        })
        .max_by(|a, b| a.1.z.total_cmp(&b.1.z))
        .map(|(id, _, _)| id)
}

/// Hoe hoog een dier op het scherm is, voor [`dier_at`].
#[derive(Component, Debug, Clone, Copy)]
pub struct DierHoogte(pub f32);

pub struct DierenPlugin;

impl Plugin for DierenPlugin {
    fn build(&self, app: &mut App) {
        room::register(app);
        app.add_message::<Incoming>()
            .init_resource::<RoomDieren>()
            .add_systems(Startup, load_assets)
            .add_systems(
                Update,
                (sync, volg_ruiters, animate)
                    .chain()
                    .in_set(room::RoomSystems::Views),
            );
    }
}

fn load_assets(
    mut commands: Commands,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
) {
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    commands.insert_resource(DierAssets {
        wit: materials.add(ColorMaterial::from(Color::WHITE)),
        lijven: HashMap::new(),
        tekens: HashMap::new(),
        bakjes: HashMap::new(),
        schaduw: materials.add(ColorMaterial {
            color: palette::SHADOW,
            alpha_mode: bevy::sprite_render::AlphaMode2d::Blend,
            ..default()
        }),
        schaduw_mesh: meshes.add(Ellipse::new(11.0, 4.0)),
    });
}

/// Zet de berichten van de server om in dieren op het scherm.
fn sync(
    mut commands: Commands,
    mut incoming: MessageReader<Incoming>,
    mut dieren: ResMut<RoomDieren>,
    assets: Option<Res<DierAssets>>,
    mut views: Query<(Entity, &DierView, &mut Doen)>,
) {
    for Incoming(msg) in incoming.read() {
        dieren.receive(msg);
        match msg {
            ServerMsg::RoomSnapshot { .. } => {
                for (entity, _, _) in &views {
                    commands.entity(entity).despawn();
                }
            }
            ServerMsg::DierJoined { dier } => {
                for (entity, view, _) in &views {
                    if view.id == dier.id {
                        commands.entity(entity).despawn();
                    }
                }
                spawn(&mut commands, dier, assets.as_deref());
            }
            ServerMsg::DierLeft { id } => {
                for (entity, view, _) in &views {
                    if view.id == *id {
                        commands.entity(entity).despawn();
                    }
                }
            }
            ServerMsg::DierMoves { stappen } => {
                for stap in stappen {
                    for (_, view, mut doen) in &mut views {
                        if view.id != stap.id {
                            continue;
                        }
                        let van = huidig(&doen);
                        doen.van = van;
                        doen.naar = dier_translation(stap.pos, stap.z);
                        doen.voortgang = 0.0;
                        doen.kant = Kant::van(stap.dir);
                        doen.pose = None;
                    }
                }
            }
            ServerMsg::DierDoes { id, actie } => {
                for (_, view, mut doen) in &mut views {
                    if view.id != *id {
                        continue;
                    }
                    match actie {
                        Some(a) if a.is_lasting() => {
                            doen.pose = Some(*a);
                            doen.kort = None;
                        }
                        Some(a) => doen.kort = Some((*a, 0.0)),
                        None => doen.pose = None,
                    }
                }
            }
            _ => {}
        }
    }
}

/// Een paard waar iemand op rijdt, loopt precies onder de rijder: zelfde
/// stap, zelfde kant op.
fn volg_ruiters(
    dieren: Res<RoomDieren>,
    ruiters: Query<(&AvatarView, &AvatarMotion, &Facing), Without<DierView>>,
    mut views: Query<(&DierView, &mut Doen), Without<AvatarView>>,
) {
    for (view, mut doen) in &mut views {
        let Some(rijder) = dieren.0.get(&view.id).and_then(|d| d.rijder) else {
            continue;
        };
        let Some((_, motion, facing)) = ruiters.iter().find(|(a, _, _)| a.id == rijder.0) else {
            continue;
        };
        doen.van = motion.from;
        doen.naar = motion.to;
        doen.voortgang = if motion.glide { 1.0 } else { motion.progress };
        doen.kant = Kant::van(facing.0);
        doen.pose = None;
    }
}

/// Waar het dier nu getekend wordt, halverwege een stap of niet.
fn huidig(doen: &Doen) -> Vec3 {
    let t = doen.voortgang.clamp(0.0, 1.0);
    let mut at = doen.van.lerp(doen.naar, t);
    at.z = if t < 1.0 {
        doen.van.z.max(doen.naar.z)
    } else {
        doen.naar.z
    };
    at
}

fn spawn(commands: &mut Commands, dier: &DierState, assets: Option<&DierAssets>) {
    let at = dier_translation(dier.pos, dier.z);
    let hoog = kop_hoogte(dier.look);
    commands
        .spawn((
            DierView { id: dier.id },
            DierHoogte(hoog),
            Doen {
                look: dier.look,
                kant: Kant::van(dier.dir),
                pose: dier.pose,
                kort: None,
                van: at,
                naar: at,
                voortgang: 1.0,
            },
            Transform::from_translation(at),
            Visibility::default(),
        ))
        .with_children(|root| {
            root.spawn((
                Text2d::new(dier.naam.clone()),
                TextFont::from_font_size(10.0),
                TextColor(INK),
                bevy::sprite::Anchor::BOTTOM_CENTER,
                Transform::from_xyz(0.0, hoog + 3.0, 0.06),
            ));
            root.spawn((
                Lijf(None),
                Transform::from_xyz(0.0, 0.0, 0.03),
                Visibility::default(),
            ));
            root.spawn((
                TekenView(None),
                Transform::from_xyz(10.0, hoog, 0.05),
                Visibility::Hidden,
            ));
            root.spawn((
                Bakje(None),
                Transform::from_xyz(0.0, 0.0, 0.02),
                Visibility::Hidden,
            ));
            if let Some(assets) = assets {
                root.spawn((
                    Schaduw,
                    Mesh2d(assets.schaduw_mesh.clone()),
                    MeshMaterial2d(assets.schaduw.clone()),
                    Transform::from_xyz(0.0, 0.0, 0.01),
                ));
            }
        });
}

type Lijven<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Transform, &'static mut Lijf),
    (Without<DierView>, Without<TekenView>, Without<Bakje>),
>;
type Tekens<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut Transform,
        &'static mut TekenView,
        &'static mut Visibility,
    ),
    (Without<DierView>, Without<Lijf>, Without<Bakje>),
>;
type Bakjes<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Bakje, &'static mut Visibility),
    (Without<DierView>, Without<Lijf>, Without<TekenView>),
>;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn animate(
    mut commands: Commands,
    time: Res<Time>,
    mut assets: Option<ResMut<DierAssets>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    mut dieren: Query<
        (&mut Doen, &mut Transform, &DierHoogte, &Children),
        (With<DierView>, Without<Lijf>),
    >,
    mut lijven: Lijven,
    mut tekens: Tekens,
    mut bakjes: Bakjes,
) {
    let dt = time.delta_secs();
    let nu = time.elapsed_secs();
    for (mut doen, mut transform, hoogte, children) in &mut dieren {
        if doen.voortgang < 1.0 {
            doen.voortgang = (doen.voortgang + dt / TICK_SECONDS).min(1.0);
        }
        if let Some((actie, t)) = doen.kort {
            let t = t + dt;
            doen.kort = (t < duur(actie)).then_some((actie, t));
        }
        let at = huidig(&doen);
        transform.translation = Vec3::new(at.x.round(), at.y.round(), at.z);
        let (frame, lift) = doen.frame(nu);
        let teken = doen.teken(nu);
        let eet = matches!(doen.kort, Some((DierActie::Eet, _)));
        for &child in children {
            if let Ok((entity, mut at, mut lijf)) = lijven.get_mut(child) {
                at.translation.y = lift.round();
                let key = (doen.look, frame);
                if lijf.0 == Some(key) {
                    continue;
                }
                let (Some(assets), Some(meshes)) = (assets.as_mut(), meshes.as_mut()) else {
                    continue;
                };
                let handle = assets
                    .lijven
                    .entry(key)
                    .or_insert_with(|| meshes.add(dier_shape(key.0, key.1).build()))
                    .clone();
                commands
                    .entity(entity)
                    .insert((Mesh2d(handle), MeshMaterial2d(assets.wit.clone())));
                lijf.0 = Some(key);
                continue;
            }
            if let Ok((entity, mut at, mut shown, mut visible)) = tekens.get_mut(child) {
                at.translation.y = (hoogte.0 + lift).round();
                visible.set_if_neq(if teken.is_some() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                if let Some(teken) = teken
                    && shown.0 != Some(teken)
                    && let (Some(assets), Some(meshes)) = (assets.as_mut(), meshes.as_mut())
                {
                    let handle = assets
                        .tekens
                        .entry(teken)
                        .or_insert_with(|| meshes.add(teken_shape(teken).build()))
                        .clone();
                    commands
                        .entity(entity)
                        .insert((Mesh2d(handle), MeshMaterial2d(assets.wit.clone())));
                    shown.0 = Some(teken);
                }
                continue;
            }
            if let Ok((entity, mut bakje, mut visible)) = bakjes.get_mut(child) {
                visible.set_if_neq(if eet {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
                if eet
                    && bakje.0 != Some(doen.kant)
                    && let (Some(assets), Some(meshes)) = (assets.as_mut(), meshes.as_mut())
                {
                    let key = (doen.kant, doen.look);
                    let handle = assets
                        .bakjes
                        .entry(key)
                        .or_insert_with(|| meshes.add(bakje_shape(key.0, key.1).build()))
                        .clone();
                    commands
                        .entity(entity)
                        .insert((Mesh2d(handle), MeshMaterial2d(assets.wit.clone())));
                    bakje.0 = Some(doen.kant);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::dier::{DierStap, Soort};
    use pixelplein_protocol::{Direction, RoomInfo, UserId};

    fn dier(id: u64) -> DierState {
        DierState {
            id,
            baas: UserId(5),
            baas_naam: "Noor".into(),
            naam: "Bello".into(),
            look: DierLook {
                soort: Soort::Hond,
                kleur: 1,
                ras: 0,
            },
            niveau: 1,
            pos: TilePos::new(2, 2),
            z: 0,
            dir: Direction::SouthWest,
            pose: None,
            rijder: None,
        }
    }

    #[test]
    fn de_lijst_volgt_de_server() {
        let mut lijst = RoomDieren::default();
        lijst.receive(&ServerMsg::DierJoined { dier: dier(4) });
        lijst.receive(&ServerMsg::DierDoes {
            id: 4,
            actie: Some(DierActie::Zit),
        });
        assert_eq!(lijst.0[&4].pose, Some(DierActie::Zit));
        // Een korte actie verandert de houding niet.
        lijst.receive(&ServerMsg::DierDoes {
            id: 4,
            actie: Some(DierActie::Blij),
        });
        assert_eq!(lijst.0[&4].pose, Some(DierActie::Zit));
        lijst.receive(&ServerMsg::DierMoves {
            stappen: vec![DierStap {
                id: 4,
                pos: TilePos::new(3, 2),
                z: 0,
                dir: Direction::SouthEast,
            }],
        });
        assert_eq!(lijst.0[&4].pos, TilePos::new(3, 2));
        assert_eq!(lijst.0[&4].pose, None);
        lijst.receive(&ServerMsg::RoomSnapshot {
            room: RoomInfo::default(),
            layout: String::new(),
            avatars: Vec::new(),
            items: Vec::new(),
        });
        assert!(lijst.0.is_empty());
    }

    #[test]
    fn een_klik_vindt_het_voorste_dier() {
        let dieren = [
            (1, Vec3::new(0.0, 0.0, 5.0), 20.0),
            (2, Vec3::new(4.0, 0.0, 6.0), 20.0),
        ];
        assert_eq!(dier_at(Vec2::new(2.0, 5.0), dieren), Some(2));
        assert_eq!(dier_at(Vec2::new(-14.0, 5.0), dieren), Some(1));
        assert_eq!(dier_at(Vec2::new(60.0, 5.0), dieren), None);
        assert_eq!(dier_at(Vec2::new(0.0, 40.0), dieren), None);
    }

    #[test]
    fn springen_tilt_en_draaien_draait() {
        let at = Vec3::ZERO;
        let mut doen = Doen {
            look: dier(1).look,
            kant: Kant::PlusY,
            pose: Some(DierActie::Zit),
            kort: Some((DierActie::Spring, duur(DierActie::Spring) / 2.0)),
            van: at,
            naar: at,
            voortgang: 1.0,
        };
        let (frame, lift) = doen.frame(0.0);
        assert_eq!(frame.houding, Houding::Staan);
        assert!((lift - SPRONG).abs() < 0.01);
        doen.kort = Some((DierActie::Draai, duur(DierActie::Draai) * 0.3));
        assert_eq!(doen.frame(0.0).0.kant, Kant::PlusY.verder());
        doen.kort = None;
        assert_eq!(doen.frame(0.0).0.houding, Houding::Zitten);
        doen.pose = Some(DierActie::Slaap);
        assert!(matches!(doen.teken(0.0), Some(Teken::Zzz(_))));
    }
}
