//! Behang, vloerpatronen en uitzichten tekenen (FEATURES 3.8). De nummers
//! komen uit `pixelplein_protocol::patroon`; hier staat hoe ze eruitzien.
//!
//! Alles blijft in de stijl "Grote koppen": vlakke tonen van de kleur die
//! de eigenaar koos, een tikje lichter of donkerder, zonder verloop. Een
//! patroon loopt door over de tegels heen; op de muur tellen de rijen vanaf
//! de bovenkant, omdat alle muren daar even hoog uitkomen.

use bevy::prelude::*;

use crate::blok;
use crate::palette::{self, FloorColours};
use crate::room::{PlekDetails, RoomSpul};
use crate::shape::ShapeBuilder;
use crate::spul::{catalogue, item_translation, view_shape};

/// Een mesh met het uitzicht in een raam van de plek.
#[derive(Component)]
pub struct UitzichtPlaatje;

/// Tekent het uitzicht van de plek in elk raam (een systeem van
/// [`crate::render::IsoRenderPlugin`], dat ook behang en vloer tekent).
#[allow(clippy::too_many_arguments)]
pub fn teken_uitzicht(
    mut commands: Commands,
    spul: Res<RoomSpul>,
    details: Res<PlekDetails>,
    mut getekend: Local<Option<u8>>,
    plaatjes: Query<Entity, With<UitzichtPlaatje>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    materials: Option<ResMut<Assets<ColorMaterial>>>,
    mut wit: Local<Option<Handle<ColorMaterial>>>,
) {
    let view = details.info.view;
    if !spul.is_changed() && *getekend == Some(view) {
        return;
    }
    *getekend = Some(view);
    for plaatje in &plaatjes {
        commands.entity(plaatje).despawn();
    }
    let (Some(mut meshes), Some(mut materials)) = (meshes, materials) else {
        return;
    };
    if view == 0 {
        return;
    }
    let wit = wit
        .get_or_insert_with(|| materials.add(ColorMaterial::from(Color::WHITE)))
        .clone();
    for (id, key) in &spul.defs {
        let Some(def) = catalogue().get(key) else {
            continue;
        };
        let Some(item) = spul.furniture.get(*id) else {
            continue;
        };
        let Some(shape) = view_shape(def, item.rot, view) else {
            continue;
        };
        commands.spawn((
            UitzichtPlaatje,
            Mesh2d(meshes.add(shape.build())),
            MeshMaterial2d(wit.clone()),
            // Net voor het raam, achter alles wat op de vloer staat.
            Transform::from_translation(item_translation(item) + Vec3::Z * 0.002),
        ));
    }
}

/// Een plek op een muurvlak: `s` van 0 tot 1 langs de tegel, `h` in
/// pixels omhoog vanaf de voet van de muur.
struct Vlak {
    a: Vec2,
    b: Vec2,
}

impl Vlak {
    fn at(&self, s: f32, h: f32) -> Vec2 {
        self.a.lerp(self.b, s) + Vec2::new(0.0, h)
    }

    /// Een rechthoek op de muur, in de breedte afgekapt op de tegel.
    fn vak(&self, shape: &mut ShapeBuilder, s: (f32, f32), h: (f32, f32), color: Color) {
        let (s0, s1) = (s.0.clamp(0.0, 1.0), s.1.clamp(0.0, 1.0));
        if s1 <= s0 || h.1 <= h.0 {
            return;
        }
        shape.quad(
            self.at(s0, h.0),
            self.at(s1, h.0),
            self.at(s1, h.1),
            self.at(s0, h.1),
            color,
        );
    }
}

/// Tekent behang `patroon` op het muurvlak van `a` naar `b` (de voet van
/// de muur), tussen hoogte `lo` (boven de plint) en `hi` (onder de rand).
/// `face` is de kleur van dit vlak. Geeft `false` voor effen: dan tekent
/// de muur zijn eigen paneel.
pub fn behang(
    shape: &mut ShapeBuilder,
    a: Vec2,
    b: Vec2,
    lo: f32,
    hi: f32,
    patroon: u8,
    face: Color,
) -> bool {
    let vlak = Vlak { a, b };
    let donker = blok::shade(face, 0.09);
    let licht = blok::light(face, 0.22);
    // Rijen van `hoog` pixels vanaf de bovenkant; de onderste is afgekapt.
    let rijen = |hoog: f32| {
        (0..)
            .map(move |r| (r, hi - (r + 1) as f32 * hoog, hi - r as f32 * hoog))
            .take_while(move |&(_, _, top)| top > lo)
            .map(move |(r, bodem, top)| (r, bodem.max(lo), top))
    };
    match patroon {
        // Strepen: brede banen, om en om.
        1 => {
            for k in 0..4 {
                let s = k as f32 / 4.0;
                vlak.vak(shape, (s, s + 0.125), (lo, hi), donker);
            }
        }
        // Bakstenen: rijen van acht pixels, de voegen licht, elke rij een
        // halve steen verschoven.
        2 => {
            for (r, bodem, top) in rijen(8.0) {
                vlak.vak(shape, (0.0, 1.0), (top - 1.5, top), licht);
                let schuif = if r % 2 == 0 { 0.0 } else { 0.25 };
                for j in 0..2 {
                    let s = schuif + j as f32 * 0.5;
                    vlak.vak(shape, (s, s + 0.04), (bodem, top - 1.5), licht);
                }
            }
        }
        // Planken: drie staande planken per tegel, met een donkere naad en
        // een lichte kant ernaast.
        3 => {
            for k in 0..3 {
                let s = k as f32 / 3.0;
                vlak.vak(shape, (s, s + 0.03), (lo, hi), blok::shade(face, 0.18));
                vlak.vak(shape, (s + 0.03, s + 0.06), (lo, hi), licht);
            }
        }
        // Tegels: vier per tegel breed, tien pixels hoog, lichte voegen.
        4 => {
            for (_, bodem, top) in rijen(10.0) {
                vlak.vak(shape, (0.0, 1.0), (top - 1.0, top), licht);
                for k in 0..4 {
                    let s = k as f32 / 4.0;
                    vlak.vak(shape, (s, s + 0.03), (bodem, top - 1.0), licht);
                }
            }
        }
        // Stippen: kleine ruitjes in rijen, om en om verschoven.
        5 => {
            let stip = blok::shade(face, 0.16);
            for (r, bodem, top) in rijen(10.0) {
                let h = top - 5.0;
                if h - 2.0 < bodem {
                    continue;
                }
                for k in 0..4 {
                    let s = (k as f32 + 0.5) / 4.0 + if r % 2 == 0 { 0.0 } else { 0.125 };
                    if s + 0.05 > 1.0 {
                        continue;
                    }
                    shape.polygon(
                        &[
                            vlak.at(s - 0.05, h),
                            vlak.at(s, h - 2.5),
                            vlak.at(s + 0.05, h),
                            vlak.at(s, h + 2.5),
                        ],
                        stip,
                    );
                }
            }
        }
        // Ruiten: een harlekijn van liggende ruiten in twee tonen.
        6 => {
            for (r, bodem, top) in rijen(12.0) {
                if top - 12.0 < bodem - 0.01 {
                    continue;
                }
                let h = top - 6.0;
                for k in 0..4 {
                    if (k + r) % 2 == 1 {
                        continue;
                    }
                    let s = (k as f32 + 0.5) / 4.0;
                    shape.polygon(
                        &[
                            vlak.at(s - 0.125, h),
                            vlak.at(s, h - 6.0),
                            vlak.at(s + 0.125, h),
                            vlak.at(s, h + 6.0),
                        ],
                        donker,
                    );
                }
            }
        }
        // Lambrisering: onderaan houten panelen met een lijst erboven,
        // daarboven de muur zelf.
        7 => {
            let hout = blok::shade(face, 0.2);
            let top = (lo + 30.0).min(hi);
            vlak.vak(shape, (0.0, 1.0), (lo, top), hout);
            for k in 0..2 {
                let s = k as f32 / 2.0;
                vlak.vak(
                    shape,
                    (s + 0.08, s + 0.42),
                    (lo + 5.0, top - 5.0),
                    blok::shade(face, 0.13),
                );
            }
            vlak.vak(shape, (0.0, 1.0), (top, (top + 3.0).min(hi)), licht);
        }
        _ => return false,
    }
    true
}

/// Een voorbeeld van `patroon` voor de Markt, `size` pixels in het
/// vierkant: een hoek van een kamer met dat behang, een stukje vloer met
/// dat patroon, of een raam met dat uitzicht.
pub fn voorbeeld(patroon: &pixelplein_protocol::patroon::Patroon, size: u32) -> Image {
    use crate::icoon::{paint, paint_window, pixel_image};
    use pixelplein_protocol::patroon::Soort;
    let shape = voorbeeld_shape(patroon);
    let bytes = match (patroon.soort, shape.bounds()) {
        // De muur is hoog: laat het middenstuk zien, zo groot dat het
        // patroon goed te zien is, de lambrisering onderaan erbij.
        (Soort::Behang, Some((lo, hi))) => {
            let scale = (size as f32 - 4.0) / (hi.x - lo.x);
            let zicht = size as f32 / scale;
            let centre = Vec2::new((lo.x + hi.x) / 2.0, hi.y - 40.0 - zicht / 2.0);
            paint_window(&shape, UVec2::splat(size), centre, scale)
        }
        _ => paint(&shape, size),
    };
    pixel_image(UVec2::splat(size), bytes)
}

/// De tekening achter [`voorbeeld`].
pub fn voorbeeld_shape(patroon: &pixelplein_protocol::patroon::Patroon) -> ShapeBuilder {
    use crate::render::{Walls, floor_tile_mesh_at, wall_mesh_with};
    use pixelplein_protocol::TilePos;
    use pixelplein_protocol::patroon::Soort;
    let mut shape = ShapeBuilder::new();
    let at = |pos: TilePos| crate::iso::tile_translation(pos, 0, 0.0).truncate();
    match patroon.soort {
        Soort::Behang => {
            let walls = Walls {
                left: true,
                right: true,
            };
            let colours = palette::wall_colours(4);
            shape.append(
                &wall_mesh_with(walls, 0, 0, patroon.nr, &colours),
                Vec2::ZERO,
            );
            shape.append(
                &floor_tile_mesh_at(
                    0,
                    TilePos::new(0, 0),
                    0,
                    &palette::floor_colours(1),
                    crate::render::SLAB,
                ),
                Vec2::ZERO,
            );
        }
        Soort::Vloer => {
            let colours = palette::floor_colours(4);
            let origin = at(TilePos::new(0, 0));
            // Achter eerst, zodat de randen van voren eroverheen vallen.
            for pos in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let pos = TilePos::new(pos.0, pos.1);
                shape.append(
                    &floor_tile_mesh_at(0, pos, patroon.nr, &colours, crate::render::SLAB),
                    at(pos) - origin,
                );
            }
        }
        Soort::Uitzicht => {
            if let Some(raam) = catalogue().get("raam") {
                shape.append(&crate::spul::item_shape(raam, 0, 0), Vec2::ZERO);
                if let Some(view) = view_shape(raam, 0, patroon.nr) {
                    shape.append(&view, Vec2::ZERO);
                }
            }
        }
    }
    shape
}

/// Een getal dat vast bij een tegel en een `k` hoort, van 0 tot 1: voor
/// patronen die per tegel een beetje anders zijn.
fn ruis(x: i32, y: i32, k: i32) -> f32 {
    let mut n = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263))
        .wrapping_add(k.wrapping_mul(1_274_126_177)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    n ^= n >> 16;
    (n % 1000) as f32 / 1000.0
}

/// Tekent het bovenvlak van een vloertegel op `(x, y)` met vloerpatroon
/// `patroon`. `at(u, v)` geeft een punt op het vlak, `u` naar rechts en
/// `v` naar links, allebei van 0 tot 1 vanaf de bovenste hoek.
pub fn vloer(
    shape: &mut ShapeBuilder,
    at: impl Fn(f32, f32) -> Vec2,
    x: i32,
    y: i32,
    patroon: u8,
    colours: &FloorColours,
) {
    let mut vak = |u: (f32, f32), v: (f32, f32), color: Color| {
        shape.quad(
            at(u.0, v.0),
            at(u.1, v.0),
            at(u.1, v.1),
            at(u.0, v.1),
            color,
        );
    };
    let naad = palette::darker(colours.top, 0.13);
    let odd = (x + y).rem_euclid(2) == 1;
    match patroon {
        // Planken: vier banen langs de tegel, om en om een tikje donkerder,
        // met donkere naden en elke baan een stootvoeg op een andere plek.
        1 => {
            for i in 0..4 {
                let v = i as f32 * 0.25;
                let tone = if i % 2 == 0 {
                    colours.top
                } else {
                    colours.checker
                };
                vak((0.0, 1.0), (v, v + 0.25), tone);
                vak((0.0, 1.0), (v, v + 0.03), naad);
                let u = ((i * 3 + x).rem_euclid(4)) as f32 * 0.25 + 0.12;
                vak((u, u + 0.03), (v, v + 0.25), naad);
            }
        }
        // Tegels: één grote tegel met een lichte voeg langs twee kanten.
        2 => {
            vak((0.0, 1.0), (0.0, 1.0), colours.top);
            let voeg = palette::lighter(colours.top, 0.45);
            vak((0.0, 1.0), (0.0, 0.05), voeg);
            vak((0.0, 0.05), (0.05, 1.0), voeg);
        }
        // Schaakbord: hele tegels om en om licht en donker.
        3 => {
            let tone = if odd {
                palette::darker(colours.top, 0.16)
            } else {
                colours.top
            };
            vak((0.0, 1.0), (0.0, 1.0), tone);
        }
        // Mozaïek: vier bij vier kleine steentjes.
        4 => {
            let donker = palette::darker(colours.top, 0.1);
            for i in 0..4 {
                for j in 0..4 {
                    let (u, v) = (i as f32 * 0.25, j as f32 * 0.25);
                    let tone = if (i + j) % 2 == 0 {
                        colours.top
                    } else {
                        donker
                    };
                    vak((u, u + 0.25), (v, v + 0.25), tone);
                }
            }
        }
        // Terrazzo: één vlak met snippers in drie tonen.
        5 => {
            vak((0.0, 1.0), (0.0, 1.0), colours.top);
            let tonen = [
                palette::darker(colours.top, 0.22),
                palette::lighter(colours.top, 0.5),
                palette::darker(colours.top, 0.1),
            ];
            for k in 0..7 {
                let u = 0.1 + ruis(x, y, k) * 0.8;
                let v = 0.1 + ruis(x, y, k + 31) * 0.8;
                let r = 0.035 + ruis(x, y, k + 57) * 0.03;
                shape.polygon(
                    &[at(u - r, v), at(u, v - r), at(u + r, v), at(u, v + r)],
                    tonen[k as usize % tonen.len()],
                );
            }
        }
        // Parket: een vlechtwerk van vakjes met twee latten, om en om
        // dwars.
        6 => {
            for qi in 0..2 {
                for qj in 0..2 {
                    let (u, v) = (qi as f32 * 0.5, qj as f32 * 0.5);
                    let langs = (qi + qj + x + y).rem_euclid(2) == 0;
                    vak((u, u + 0.5), (v, v + 0.5), colours.top);
                    if langs {
                        vak((u, u + 0.5), (v + 0.25, v + 0.5), colours.checker);
                        vak((u, u + 0.5), (v, v + 0.025), naad);
                    } else {
                        vak((u + 0.25, u + 0.5), (v, v + 0.5), colours.checker);
                        vak((u, u + 0.025), (v, v + 0.5), naad);
                    }
                }
            }
        }
        // Ruitjes: twee bij twee vlakjes, zoals altijd.
        _ => {
            for (i, (u, v)) in [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)]
                .into_iter()
                .enumerate()
            {
                let even = (i == 0 || i == 3) != odd;
                vak(
                    (u, u + 0.5),
                    (v, v + 0.5),
                    if even { colours.top } else { colours.checker },
                );
            }
        }
    }
}

/// Het glas van een raam in muurruimte: `u` langs de muur, `h` omhoog.
pub const GLAS_U: (f32, f32) = (0.27, 1.73);
pub const GLAS_H: (f32, f32) = (40.0, 78.0);

/// Tekent uitzicht `nr` in het glas van een raam. `at(u, h)` geeft een punt
/// op het glas. Geeft `false` voor de gewone lucht: die zit al in het raam.
pub fn uitzicht(shape: &mut ShapeBuilder, at: impl Fn(f32, f32) -> Vec2, nr: u8) -> bool {
    let (u0, u1) = GLAS_U;
    let (h0, h1) = GLAS_H;
    let breed = u1 - u0;
    // `x` van 0 tot 1 over het glas, `h` in pixels vanaf de onderkant.
    let p = |x: f32, h: f32| at(u0 + x.clamp(0.0, 1.0) * breed, h0 + h.clamp(0.0, h1 - h0));
    let vak = |shape: &mut ShapeBuilder, x: (f32, f32), h: (f32, f32), color: Color| {
        shape.quad(p(x.0, h.0), p(x.1, h.0), p(x.1, h.1), p(x.0, h.1), color);
    };
    let hoog = h1 - h0;
    let rgb = |r: u8, g: u8, b: u8| Color::srgb_u8(r, g, b);
    match nr {
        // Stad: lucht, daken in rijen en verlichte ramen.
        1 => {
            vak(shape, (0.0, 1.0), (0.0, hoog), rgb(0xB8, 0xDC, 0xF2));
            let achter = rgb(0x9A, 0x96, 0xC8);
            for (x, w, h) in [
                (0.0, 0.2, 22.0),
                (0.18, 0.16, 28.0),
                (0.5, 0.22, 25.0),
                (0.8, 0.2, 31.0),
            ] {
                vak(shape, (x, x + w), (0.0, h), achter);
            }
            let voor = rgb(0x6E, 0x66, 0xA8);
            let raam = rgb(0xFF, 0xD8, 0x4A);
            for (x, w, h) in [
                (0.06, 0.18, 16.0),
                (0.3, 0.22, 21.0),
                (0.62, 0.14, 13.0),
                (0.78, 0.2, 18.0),
            ] {
                vak(shape, (x, x + w), (0.0, h), voor);
                let mut y = h - 5.0;
                while y > 2.0 {
                    let mut k = x + 0.03;
                    while k + 0.03 < x + w {
                        vak(shape, (k, k + 0.025), (y, y + 2.0), raam);
                        k += 0.06;
                    }
                    y -= 5.0;
                }
            }
        }
        // Zee: lucht, een zon, de zee en een zeilbootje.
        2 => {
            vak(shape, (0.0, 1.0), (0.0, hoog), rgb(0x9C, 0xD6, 0xF4));
            shape.ellipse(p(0.78, 28.0), 3.5, 3.5, rgb(0xFF, 0xE0, 0x6A));
            vak(shape, (0.0, 1.0), (0.0, 14.0), rgb(0x3E, 0x8E, 0xD0));
            vak(shape, (0.0, 1.0), (13.0, 14.0), rgb(0x7A, 0xC0, 0xEC));
            for (x, h) in [(0.1, 5.0), (0.45, 9.0), (0.7, 3.0)] {
                vak(shape, (x, x + 0.1), (h, h + 1.0), rgb(0x8C, 0xCC, 0xF0));
            }
            vak(shape, (0.26, 0.4), (14.0, 16.0), rgb(0x8A, 0x5A, 0x3A));
            shape.polygon(
                &[p(0.32, 16.0), p(0.32, 26.0), p(0.39, 16.5)],
                rgb(0xFF, 0xFF, 0xFF),
            );
        }
        // Bos: lucht, een groene heuvel en dennen.
        3 => {
            vak(shape, (0.0, 1.0), (0.0, hoog), rgb(0xBC, 0xE4, 0xF4));
            vak(shape, (0.0, 1.0), (0.0, 8.0), rgb(0x7C, 0xC4, 0x6A));
            for (i, x) in [0.06, 0.2, 0.36, 0.52, 0.66, 0.82, 0.95]
                .into_iter()
                .enumerate()
            {
                let h = [20.0, 26.0, 18.0, 24.0, 28.0, 19.0, 23.0][i];
                let tone = if i % 2 == 0 {
                    rgb(0x3E, 0x8A, 0x52)
                } else {
                    rgb(0x2E, 0x6E, 0x48)
                };
                vak(
                    shape,
                    (x - 0.012, x + 0.012),
                    (4.0, 8.0),
                    rgb(0x7A, 0x4E, 0x32),
                );
                shape.polygon(&[p(x - 0.08, 7.0), p(x + 0.08, 7.0), p(x, h)], tone);
            }
        }
        // Sterren: een donkerblauwe nacht met sterren en een maansikkel.
        4 => {
            vak(shape, (0.0, 1.0), (0.0, hoog), rgb(0x24, 0x2A, 0x5E));
            vak(shape, (0.0, 1.0), (0.0, 8.0), rgb(0x30, 0x38, 0x72));
            let ster = rgb(0xFF, 0xF4, 0xC4);
            for (x, h) in [
                (0.08, 30.0),
                (0.2, 20.0),
                (0.33, 33.0),
                (0.46, 14.0),
                (0.58, 27.0),
                (0.68, 10.0),
                (0.9, 22.0),
                (0.14, 9.0),
            ] {
                vak(shape, (x, x + 0.018), (h, h + 1.5), ster);
            }
            shape.ellipse(p(0.8, 31.0), 4.0, 4.0, rgb(0xFF, 0xF0, 0xB0));
            shape.ellipse(p(0.83, 32.0), 3.5, 3.5, rgb(0x24, 0x2A, 0x5E));
        }
        // Bergen: lucht, bergen met sneeuw op de top en een groen dal.
        5 => {
            vak(shape, (0.0, 1.0), (0.0, hoog), rgb(0xA8, 0xD8, 0xF4));
            let berg = [rgb(0x8A, 0x8C, 0xB8), rgb(0x6C, 0x70, 0xA4)];
            for (i, (x, w, h)) in [(0.2, 0.32, 30.0), (0.62, 0.36, 34.0), (0.95, 0.26, 24.0)]
                .into_iter()
                .enumerate()
            {
                shape.polygon(&[p(x - w, 4.0), p(x + w, 4.0), p(x, h)], berg[i % 2]);
                let t = 0.28;
                shape.polygon(
                    &[
                        p(x - w * t, h - (h - 4.0) * t),
                        p(x + w * t, h - (h - 4.0) * t),
                        p(x, h),
                    ],
                    rgb(0xF4, 0xF6, 0xFF),
                );
            }
            vak(shape, (0.0, 1.0), (0.0, 5.0), rgb(0x86, 0xC8, 0x70));
        }
        // Zonsondergang: banen van oranje naar roze, een halve zon en een
        // paarse zee.
        6 => {
            let banen = [
                rgb(0xFF, 0xC8, 0x6A),
                rgb(0xFF, 0xA8, 0x6C),
                rgb(0xF4, 0x8C, 0x8C),
                rgb(0xC8, 0x80, 0xB4),
            ];
            let band = hoog / banen.len() as f32;
            for (i, tone) in banen.into_iter().enumerate() {
                let top = hoog - i as f32 * band;
                vak(shape, (0.0, 1.0), (top - band, top), tone);
            }
            shape.ellipse_part(
                p(0.5, 10.0),
                7.0,
                6.0,
                0.0,
                std::f32::consts::PI,
                rgb(0xFF, 0xE6, 0x7A),
            );
            vak(shape, (0.0, 1.0), (0.0, 10.0), rgb(0x6A, 0x4E, 0x9C));
            for (x, h) in [(0.4, 7.0), (0.48, 4.0), (0.56, 7.5)] {
                vak(shape, (x, x + 0.08), (h, h + 1.0), rgb(0xFF, 0xC8, 0x6A));
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::patroon::{BEHANGEN, UITZICHTEN, VLOEREN};

    #[test]
    fn elk_behang_tekent_iets_behalve_effen() {
        let colours = palette::wall_colours(0);
        for nr in 0..BEHANGEN {
            let mut shape = ShapeBuilder::new();
            let a = Vec2::new(-32.0, 0.0);
            let b = Vec2::new(0.0, 16.0);
            let getekend = behang(&mut shape, a, b, 8.0, 91.0, nr, colours.left);
            assert_eq!(getekend, nr != 0, "behang {nr}");
            assert_eq!(shape.triangle_count() > 0, nr != 0, "behang {nr}");
            // Binnen de muur gebleven.
            if let Some((min, max)) = shape.bounds() {
                assert!(min.x >= -32.01 && max.x <= 0.01, "behang {nr}: {min} {max}");
                assert!(
                    min.y >= 7.99 && max.y <= 16.0 + 91.01,
                    "behang {nr}: {min} {max}"
                );
            }
        }
    }

    /// Schrijft proefplaatjes (RGBA) naar de map in `PROEF`: een kamertje
    /// per patroon en de voorbeelden voor de Markt. Alleen met de hand:
    /// `PROEF=/tmp/patronen cargo test -p pixelplein-client --lib bekleding -- --ignored`.
    #[test]
    #[ignore]
    fn proefplaatjes() {
        use crate::render::{floor_tile_mesh_at, wall_mesh_with, walls_for};
        use pixelplein_protocol::TilePos;
        use pixelplein_protocol::patroon::{Soort, van};
        use pixelplein_world::RoomLayout;
        let Ok(dir) = std::env::var("PROEF") else {
            return;
        };
        std::fs::create_dir_all(&dir).expect("map");
        let layout = RoomLayout::parse("xxxxx\nx000x\nd000x\nx000x\nxxxxx\n").expect("plan");
        let kamer = |wall: u8, floor: u8, behang: u8, vloer: u8, view: u8| {
            let mut shape = ShapeBuilder::new();
            let wc = palette::wall_colours(wall);
            let fc = palette::floor_colours(floor);
            for (pos, z) in layout.tiles() {
                let at = crate::iso::tile_translation(pos, z, 0.0).truncate();
                shape.append(
                    &wall_mesh_with(walls_for(&layout, pos), z, 0, behang, &wc),
                    at,
                );
            }
            for (pos, z) in layout.tiles() {
                let at = crate::iso::tile_translation(pos, z, 0.0).truncate();
                shape.append(
                    &floor_tile_mesh_at(z, pos, vloer, &fc, crate::render::SLAB),
                    at,
                );
            }
            let raam = catalogue().get("raam").expect("raam");
            let at = crate::iso::tile_translation(TilePos::new(1, 0), 0, 0.0).truncate();
            shape.append(&crate::spul::item_shape(raam, 0, 0), at);
            if let Some(v) = view_shape(raam, 0, view) {
                shape.append(&v, at);
            }
            let (lo, hi) = shape.bounds().expect("kamer");
            crate::icoon::paint_window(&shape, UVec2::new(240, 200), (lo + hi) / 2.0, 1.0)
        };
        for p in van(Soort::Behang) {
            for wall in [0, 5] {
                let bytes = kamer(wall, 1, p.nr, 0, 0);
                std::fs::write(
                    format!("{dir}/behang-{}-{wall}-240x200.rgba", p.naam_key),
                    bytes,
                )
                .expect("schrijven");
            }
        }
        for p in van(Soort::Vloer) {
            for floor in [0, 4] {
                let bytes = kamer(1, floor, 0, p.nr, 0);
                std::fs::write(
                    format!("{dir}/vloer-{}-{floor}-240x200.rgba", p.naam_key),
                    bytes,
                )
                .expect("schrijven");
            }
        }
        for p in van(Soort::Uitzicht) {
            let bytes = kamer(3, 2, 0, 0, p.nr);
            std::fs::write(format!("{dir}/uitzicht-{}-240x200.rgba", p.naam_key), bytes)
                .expect("schrijven");
        }
        for soort in Soort::ALL {
            for p in van(soort) {
                let image = voorbeeld(p, 80);
                let bytes = image.data.clone().expect("pixels");
                std::fs::write(
                    format!("{dir}/markt-{}-80x80.rgba", p.key().replace(':', "-")),
                    bytes,
                )
                .expect("schrijven");
            }
        }
    }

    #[test]
    fn elke_vloer_bedekt_de_tegel() {
        let colours = palette::floor_colours(1);
        let at = |u: f32, v: f32| Vec2::new(u * 32.0 - v * 32.0, -(u + v) * 16.0);
        for nr in 0..VLOEREN {
            let mut shape = ShapeBuilder::new();
            vloer(&mut shape, at, 3, 4, nr, &colours);
            let (min, max) = shape.bounds().expect("getekend");
            assert!(
                (min.x + 32.0).abs() < 0.01 && (max.x - 32.0).abs() < 0.01,
                "vloer {nr}"
            );
            assert!(
                (min.y + 32.0).abs() < 0.01 && max.y.abs() < 0.01,
                "vloer {nr}"
            );
        }
    }

    #[test]
    fn elk_uitzicht_blijft_in_het_glas() {
        let at = |u: f32, h: f32| Vec2::new(u * 32.0, h);
        for nr in 0..UITZICHTEN {
            let mut shape = ShapeBuilder::new();
            assert_eq!(uitzicht(&mut shape, at, nr), nr != 0, "uitzicht {nr}");
            if let Some((min, max)) = shape.bounds() {
                assert!(min.x >= GLAS_U.0 * 32.0 - 4.5 && max.x <= GLAS_U.1 * 32.0 + 4.5);
                assert!(
                    min.y >= GLAS_H.0 - 0.01 && max.y <= GLAS_H.1 + 4.5,
                    "uitzicht {nr}"
                );
            }
        }
    }
}
