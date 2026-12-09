//! Het figuurtje van een huisdier in de stijl "Grote koppen": een hond of
//! kat uit blokjes met drie tinten en één inktrand, met een grote kop, net
//! als de avatars. Het dier kijkt vier kanten op, langs het raster; recht
//! naar voren en opzij op het scherm kiest de dichtstbijzijnde kant.
//!
//! De maten zijn in ontwerppixels ([`S`] is één pixel in tegels); `f` is
//! naar voren (de neus), `s` opzij en `h` omhoog.

use bevy::color::{Color, Srgba};
use bevy::math::Vec2;
use pixelplein_protocol::dier::{DIER_KLEUREN, DierLook, Soort};
use pixelplein_protocol::{DierActie, Direction};

use crate::blok::{self, Blok, INK, blok, light, shade};
use crate::shape::ShapeBuilder;

/// Eén ontwerppixel, in tegels.
const S: f32 = 1.0 / 32.0;

/// De vachtkleuren, voor honden en katten hetzelfde. Op volgorde van de
/// knoppen: zand, bruin, chocola, zwart, grijs, wit, rood, roze, blauw en
/// mint.
pub const VACHT: [&str; DIER_KLEUREN as usize] = [
    "E2B07A", "A8683A", "6A4128", "3D3646", "9C9AA6", "F2EDE4", "D9673A", "EFA3BE", "86B4E6",
    "8FD6B4",
];

/// De vachtkleur `kleur`.
pub fn vacht(kleur: u8) -> Color {
    let hex = VACHT[usize::from(kleur) % VACHT.len()];
    Color::Srgba(Srgba::hex(hex).unwrap_or(Srgba::WHITE))
}

/// Een van de vier kanten langs het raster: naar `+x` (rechtsonder op het
/// scherm), `+y` (linksonder), `-x` (linksboven) of `-y` (rechtsboven).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Kant {
    PlusX,
    #[default]
    PlusY,
    MinX,
    MinY,
}

impl Kant {
    /// De kant die het dichtst bij `dir` ligt.
    pub fn van(dir: Direction) -> Self {
        match dir {
            Direction::SouthEast | Direction::East => Self::PlusX,
            Direction::SouthWest | Direction::South => Self::PlusY,
            Direction::NorthWest | Direction::West => Self::MinX,
            Direction::NorthEast | Direction::North => Self::MinY,
        }
    }

    /// Een kwartslag verder, met de klok mee op het scherm.
    pub fn verder(self) -> Self {
        match self {
            Self::PlusY => Self::MinX,
            Self::MinX => Self::MinY,
            Self::MinY => Self::PlusX,
            Self::PlusX => Self::PlusY,
        }
    }

    /// Of de kop naar de kijker toe staat, zodat je het gezicht ziet.
    pub fn naar_voren(self) -> bool {
        matches!(self, Self::PlusX | Self::PlusY)
    }

    /// Een punt `f` naar voren en `s` opzij, in tegels op het raster.
    fn plek(self, f: f32, s: f32) -> (f32, f32) {
        let (x, y) = match self {
            Self::PlusX => (f, s),
            Self::PlusY => (-s, f),
            Self::MinX => (-f, -s),
            Self::MinY => (s, -f),
        };
        (x * S, y * S)
    }
}

/// Hoe het lijf erbij staat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Houding {
    #[default]
    Staan,
    Zitten,
    Liggen,
    Slapen,
}

impl Houding {
    pub fn van(pose: Option<DierActie>) -> Self {
        match pose {
            Some(DierActie::Zit) => Self::Zitten,
            Some(DierActie::Lig) => Self::Liggen,
            Some(DierActie::Slaap) => Self::Slapen,
            _ => Self::Staan,
        }
    }
}

/// Eén plaatje van een dier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct DierFrame {
    pub kant: Kant,
    pub houding: Houding,
    /// Lopen: de poten om en om, -1, 0 of 1.
    pub stap: i8,
    /// De staart opzij: -1, 0 of 1 (kwispelen).
    pub staart: i8,
    /// De kop omlaag, naar het bakje.
    pub eet: bool,
}

/// Het lijf, de poten, de kop en de rest, als blokjes.
struct Maten {
    /// Lijf: van achter naar voren, breedte, van onder naar boven.
    lijf: (f32, f32, f32, f32, f32),
    poot: f32,
    kop: (f32, f32, f32, f32, f32),
}

fn maten(soort: Soort) -> Maten {
    match soort {
        Soort::Hond => Maten {
            lijf: (-8.0, 7.0, 4.0, 5.0, 12.0),
            poot: 3.0,
            kop: (5.0, 14.0, 5.0, 9.0, 19.0),
        },
        Soort::Kat => Maten {
            lijf: (-7.0, 6.0, 3.5, 5.0, 11.0),
            poot: 2.5,
            kop: (4.0, 13.0, 5.0, 8.0, 17.0),
        },
    }
}

/// Het figuurtje van `look` in `frame`, met de pootjes op de oorsprong.
pub fn dier_shape(look: DierLook, frame: DierFrame) -> ShapeBuilder {
    let kant = frame.kant;
    let c = vacht(look.kleur);
    // Snuit en buik lichter; oren en staartpunt donkerder of lichter, zodat
    // ook een witte en een zwarte vacht vorm houden.
    let licht = light(c, 0.45);
    let donker = shade(c, 0.25);
    let m = maten(look.soort);
    let mut dozen: Vec<Blok> = Vec::new();
    let mut doos = |f: (f32, f32), s: (f32, f32), h: (f32, f32), kleur: Color| {
        let (x0, y0) = kant.plek(f.0, s.0);
        let (x1, y1) = kant.plek(f.1, s.1);
        dozen.push(blok((x0, x1), (y0, y1), h, kleur));
    };

    let (achter, voor, half, onder, boven) = m.lijf;
    let p = m.poot;
    let (kop_achter, kop_voor, kop_half, kop_onder, kop_boven) = m.kop;
    let stap = f32::from(frame.stap) * 1.5;
    // Hoe het lijf en de kop liggen in elke houding.
    let (lijf_onder, lijf_boven, kop_zak, kop_naar) = match frame.houding {
        Houding::Staan => (onder, boven, 0.0, 0.0),
        Houding::Zitten => (onder - 2.0, boven + 1.0, 2.0, -1.0),
        Houding::Liggen => (1.0, boven - onder + 1.0, -6.0, 1.0),
        Houding::Slapen => (1.0, boven - onder + 1.0, -8.0, 0.0),
    };
    let kop_zak = if frame.eet { kop_zak - 5.0 } else { kop_zak };
    let kop_naar = if frame.eet { kop_naar + 2.0 } else { kop_naar };

    // De poten.
    match frame.houding {
        Houding::Staan => {
            for (fx, sx, d) in [
                (voor - p, -half, stap),
                (voor - p, half - p, -stap),
                (achter, -half, -stap),
                (achter, half - p, stap),
            ] {
                doos((fx + d, fx + p + d), (sx, sx + p), (0.0, onder + 1.0), c);
            }
        }
        Houding::Zitten => {
            // Voorpoten recht, achterpoten gevouwen onder het lijf.
            for sx in [-half, half - p] {
                doos((voor - p, voor), (sx, sx + p), (0.0, onder + 2.0), c);
                doos((achter, achter + 6.0), (sx, sx + p), (0.0, 3.0), c);
            }
        }
        Houding::Liggen | Houding::Slapen => {
            // Voorpoten gestrekt naar voren.
            for sx in [-half, half - p] {
                doos((voor, voor + 4.0), (sx, sx + p), (0.0, 2.0), licht);
            }
        }
    }

    // Het lijf; zittend zakt het achtereind.
    if frame.houding == Houding::Zitten {
        let midden = (achter + voor) / 2.0;
        doos(
            (achter + 1.0, midden),
            (-half, half),
            (lijf_onder + 2.0, lijf_boven - 2.0),
            c,
        );
        doos(
            (midden, voor),
            (-half, half),
            (lijf_onder + 4.0, lijf_boven),
            c,
        );
    } else {
        doos((achter, voor), (-half, half), (lijf_onder, lijf_boven), c);
    }

    // De staart.
    let zij = f32::from(frame.staart) * 2.0;
    match (look.soort, frame.houding) {
        (Soort::Hond, Houding::Liggen | Houding::Slapen) => doos(
            (achter - 5.0, achter),
            (-1.0 + zij, 1.0 + zij),
            (lijf_onder, lijf_onder + 2.0),
            c,
        ),
        (Soort::Hond, _) => {
            doos(
                (achter - 3.0, achter),
                (-1.0 + zij, 1.0 + zij),
                (lijf_boven - 3.0, lijf_boven + 3.0),
                c,
            );
        }
        (Soort::Kat, Houding::Liggen | Houding::Slapen) => {
            doos(
                (achter - 1.0, voor - 4.0),
                (half, half + 2.0),
                (lijf_onder, lijf_onder + 2.0),
                donker,
            );
        }
        (Soort::Kat, _) => {
            let top = lijf_boven + 8.0;
            doos(
                (achter - 2.0, achter),
                (-1.0 + zij, 1.0 + zij),
                (lijf_onder + 2.0, top - 2.0),
                c,
            );
            doos(
                (achter - 2.0, achter),
                (-1.0 + zij, 1.0 + zij),
                (top - 2.0, top),
                donker,
            );
        }
    }

    // De kop, groot en vierkant, met snuit en oren.
    let (k0, k1) = (kop_achter + kop_naar, kop_voor + kop_naar);
    let (h0, h1) = (kop_onder + kop_zak, kop_boven + kop_zak);
    let (h0, h1) = if h0 < 0.0 { (0.0, h1 - h0) } else { (h0, h1) };
    doos((k0, k1), (-kop_half, kop_half), (h0, h1), c);
    match look.soort {
        Soort::Hond => {
            doos((k1, k1 + 3.0), (-2.5, 2.5), (h0 + 1.0, h0 + 5.0), licht);
            // Flaporen opzij van de kop.
            for (s0, s1) in [(-kop_half - 1.0, -kop_half), (kop_half, kop_half + 1.0)] {
                doos((k0 + 2.0, k0 + 6.0), (s0, s1), (h0 + 2.0, h1 - 1.0), donker);
            }
        }
        Soort::Kat => {
            doos((k1, k1 + 1.5), (-2.0, 2.0), (h0 + 1.0, h0 + 4.0), licht);
            // Puntoren boven op de kop.
            for (s0, s1) in [(-kop_half, -kop_half + 3.0), (kop_half - 3.0, kop_half)] {
                doos((k0 + 2.0, k0 + 5.0), (s0, s1), (h1, h1 + 4.0), c);
            }
        }
    }

    let mut shape = ShapeBuilder::new();
    blok::draw(&mut shape, &dozen);

    // Het gezicht: oogjes en een neus, alleen als de kop naar ons toe
    // staat.
    if kant.naar_voren() {
        let ogen_h = h1 - 4.0;
        let dicht = frame.houding == Houding::Slapen;
        for s in [-2.5, 2.5] {
            let (x, y) = kant.plek(k1, s);
            let at = blok::point(x, y, ogen_h);
            if dicht {
                shape.quad(
                    at + Vec2::new(-1.0, 0.0),
                    at + Vec2::new(1.0, 0.0),
                    at + Vec2::new(1.0, 1.0),
                    at + Vec2::new(-1.0, 1.0),
                    INK,
                );
            } else {
                shape.quad(
                    at + Vec2::new(-1.0, -1.0),
                    at + Vec2::new(1.0, -1.0),
                    at + Vec2::new(1.0, 2.0),
                    at + Vec2::new(-1.0, 2.0),
                    INK,
                );
            }
        }
        let neus_f = match look.soort {
            Soort::Hond => k1 + 3.0,
            Soort::Kat => k1 + 1.5,
        };
        let (x, y) = kant.plek(neus_f, 0.0);
        let at = blok::point(x, y, h0 + 4.0);
        shape.quad(
            at + Vec2::new(-1.0, -1.0),
            at + Vec2::new(1.0, -1.0),
            at + Vec2::new(1.0, 1.0),
            at + Vec2::new(-1.0, 1.0),
            INK,
        );
    }
    shape
}

/// Het bakje met brokjes voor een dier dat eet, voor de kop.
pub fn bakje_shape(kant: Kant, soort: Soort) -> ShapeBuilder {
    let k1 = maten(soort).kop.1 + 4.0;
    let (x0, y0) = kant.plek(k1, -4.0);
    let (x1, y1) = kant.plek(k1 + 7.0, 4.0);
    let mut shape = ShapeBuilder::new();
    let bak = Color::srgb(0.851, 0.353, 0.290);
    let brok = Color::srgb(0.659, 0.439, 0.231);
    let (xm0, ym0) = kant.plek(k1 + 1.5, -2.5);
    let (xm1, ym1) = kant.plek(k1 + 5.5, 2.5);
    blok::draw(
        &mut shape,
        &[
            blok((x0, x1), (y0, y1), (0.0, 3.0), bak),
            blok((xm0, xm1), (ym0, ym1), (3.0, 4.0), brok),
        ],
    );
    shape
}

/// Hoe hoog de kop van een dier komt, voor het naamkaartje en de tekens
/// erboven.
pub fn kop_hoogte(soort: Soort) -> f32 {
    maten(soort).kop.4 + 4.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elk_dier_in_elke_houding_tekent() {
        for soort in Soort::ALL {
            for kleur in 0..DIER_KLEUREN {
                let look = DierLook { soort, kleur };
                for kant in [Kant::PlusX, Kant::PlusY, Kant::MinX, Kant::MinY] {
                    for houding in [
                        Houding::Staan,
                        Houding::Zitten,
                        Houding::Liggen,
                        Houding::Slapen,
                    ] {
                        let frame = DierFrame {
                            kant,
                            houding,
                            ..DierFrame::default()
                        };
                        let shape = dier_shape(look, frame);
                        assert!(shape.triangle_count() > 30, "{soort:?} {houding:?}");
                        let (min, max) = shape.bounds().expect("iets getekend");
                        // Kleiner dan een avatar, en op de vloer.
                        assert!(max.y < 40.0 && min.y > -30.0, "{min} {max}");
                    }
                }
            }
        }
    }

    #[test]
    fn een_kwartslag_verder_is_na_vier_keer_rond() {
        let mut kant = Kant::PlusY;
        for _ in 0..4 {
            kant = kant.verder();
        }
        assert_eq!(kant, Kant::PlusY);
        assert!(Kant::van(Direction::SouthWest).naar_voren());
        assert!(!Kant::van(Direction::North).naar_voren());
    }

    /// Schrijft plaatjes van alle dieren naar `target/dieren.ppm`, om te
    /// kijken: `cargo test -p pixelplein-client dier::tests::plaatjes --
    /// --ignored`.
    #[test]
    #[ignore = "maakt een plaatje om naar te kijken"]
    fn plaatjes() {
        use crate::icoon::paint_window;
        use bevy::math::UVec2;
        let cel = UVec2::new(64, 56);
        let houdingen = [
            Houding::Staan,
            Houding::Zitten,
            Houding::Liggen,
            Houding::Slapen,
        ];
        let kanten = [Kant::PlusY, Kant::PlusX, Kant::MinX, Kant::MinY];
        let kolommen = houdingen.len() * kanten.len();
        let rijen = usize::from(DIER_KLEUREN) * 2;
        let (w, h) = (cel.x as usize * kolommen, cel.y as usize * rijen);
        let mut beeld = vec![0u8; w * h * 4];
        for (r, (soort, kleur)) in Soort::ALL
            .iter()
            .flat_map(|&s| (0..DIER_KLEUREN).map(move |k| (s, k)))
            .enumerate()
        {
            for (k, (houding, kant)) in houdingen
                .iter()
                .flat_map(|&h| kanten.iter().map(move |&k| (h, k)))
                .enumerate()
            {
                let frame = DierFrame {
                    kant,
                    houding,
                    eet: false,
                    ..DierFrame::default()
                };
                let shape = dier_shape(DierLook { soort, kleur }, frame);
                let px = paint_window(&shape, cel, Vec2::new(0.0, 8.0), 1.0);
                for y in 0..cel.y as usize {
                    for x in 0..cel.x as usize {
                        let from = (y * cel.x as usize + x) * 4;
                        let to = ((r * cel.y as usize + y) * w + k * cel.x as usize + x) * 4;
                        let a = px[from + 3];
                        let bg = [213u8, 231, 237];
                        for i in 0..3 {
                            let v = (u16::from(px[from + i]) * u16::from(a)
                                + u16::from(bg[i]) * (255 - u16::from(a)))
                                / 255;
                            beeld[to + i] = u8::try_from(v).unwrap_or(255);
                        }
                        beeld[to + 3] = 255;
                    }
                }
            }
        }
        // Een PPM: zonder extra crate, en elk tekenprogramma opent het.
        let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
        ppm.extend(beeld.chunks(4).flat_map(|p| [p[0], p[1], p[2]]));
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/dieren.ppm");
        std::fs::write(path, ppm).expect("plaatje schrijven");
    }
}
