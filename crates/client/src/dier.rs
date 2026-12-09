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

/// Wat voor oren.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Oor {
    /// Flaporen opzij van de kop, `lang` naar beneden.
    Flap { lang: f32 },
    /// Puntoren boven op de kop, `hoog`; met kwastjes (lynx).
    Punt { hoog: f32, kwast: bool },
    /// Lange oren van een konijn: rechtop of hangend langs de kop.
    Lepel { rechtop: bool },
}

/// Wat voor staart.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Staart {
    /// Een hondenstaart die schuin omhoog staat en kwispelt.
    Kwispel,
    /// Een dikke, lage pluimstaart (herder).
    Pluim,
    /// Een lange kattenstaart rechtop, `dik` breed.
    Kat { dik: f32 },
    /// Een stompje (lynx).
    Stomp,
    /// Een krul op de rug (mopshond).
    Krul,
    /// Een bolletje (konijn, poedel).
    Bol,
    /// Een lange paardenstaart die naar beneden hangt.
    Paard,
}

/// Het lijf, de poten, de kop en de rest, als blokjes.
struct Maten {
    /// Lijf: van achter naar voren, breedte, van onder naar boven.
    lijf: (f32, f32, f32, f32, f32),
    poot: f32,
    kop: (f32, f32, f32, f32, f32),
    /// Hoe ver de snuit voor de kop uitsteekt, en hoe breed die is.
    snuit: (f32, f32),
    oor: Oor,
    staart: Staart,
    /// Bolletjes op de kop en de poten (poedel).
    bollen: bool,
    /// Donkere snuit, oren, poten en staart (siamees).
    punten: bool,
    /// Een lange hals met manen (paard).
    hals: bool,
    /// Witte sokken boven de hoeven (trekpaard).
    sokken: bool,
}

fn maten(look: DierLook) -> Maten {
    let gewoon_hond = Maten {
        lijf: (-8.0, 7.0, 4.0, 5.0, 12.0),
        poot: 3.0,
        kop: (5.0, 14.0, 5.0, 9.0, 19.0),
        snuit: (3.0, 2.5),
        oor: Oor::Flap { lang: 0.0 },
        staart: Staart::Kwispel,
        bollen: false,
        punten: false,
        hals: false,
        sokken: false,
    };
    let gewoon_kat = Maten {
        lijf: (-7.0, 6.0, 3.5, 5.0, 11.0),
        poot: 2.5,
        kop: (4.0, 13.0, 5.0, 8.0, 17.0),
        snuit: (1.5, 2.0),
        oor: Oor::Punt {
            hoog: 4.0,
            kwast: false,
        },
        staart: Staart::Kat { dik: 1.0 },
        bollen: false,
        punten: false,
        hals: false,
        sokken: false,
    };
    let konijn = Maten {
        lijf: (-6.0, 5.0, 4.0, 3.0, 11.0),
        poot: 2.5,
        kop: (3.0, 11.0, 4.5, 7.0, 15.0),
        snuit: (1.0, 1.5),
        oor: Oor::Lepel { rechtop: true },
        staart: Staart::Bol,
        bollen: false,
        punten: false,
        hals: false,
        sokken: false,
    };
    let paard = Maten {
        lijf: (-12.0, 10.0, 5.0, 14.0, 24.0),
        poot: 3.5,
        kop: (12.0, 19.0, 3.5, 25.0, 31.0),
        snuit: (4.0, 3.0),
        oor: Oor::Punt {
            hoog: 3.0,
            kwast: false,
        },
        staart: Staart::Paard,
        bollen: false,
        punten: false,
        hals: true,
        sokken: false,
    };
    match (look.soort, look.ras) {
        // Tekkel: lang en laag, met lange flaporen.
        (Soort::Hond, 1) => Maten {
            lijf: (-11.0, 8.0, 3.5, 3.0, 9.0),
            poot: 2.0,
            kop: (6.0, 14.0, 4.5, 6.0, 15.0),
            snuit: (4.0, 2.0),
            oor: Oor::Flap { lang: 3.0 },
            ..gewoon_hond
        },
        // Herder: groot, met staande oren en een pluimstaart.
        (Soort::Hond, 2) => Maten {
            lijf: (-9.0, 8.0, 4.5, 7.0, 14.0),
            poot: 3.5,
            kop: (6.0, 15.0, 5.0, 11.0, 21.0),
            snuit: (4.0, 2.5),
            oor: Oor::Punt {
                hoog: 5.0,
                kwast: false,
            },
            staart: Staart::Pluim,
            ..gewoon_hond
        },
        // Poedel: bolletjes op de kop, de poten en de staart.
        (Soort::Hond, 3) => Maten {
            lijf: (-7.0, 6.0, 3.5, 6.0, 12.0),
            oor: Oor::Flap { lang: 2.0 },
            staart: Staart::Bol,
            bollen: true,
            ..gewoon_hond
        },
        // Mopshond: klein en breed, platte snuit en een krulstaart.
        (Soort::Hond, 4) => Maten {
            lijf: (-6.0, 6.0, 4.5, 4.0, 11.0),
            poot: 2.5,
            kop: (4.0, 12.0, 5.5, 8.0, 17.0),
            snuit: (1.0, 3.0),
            staart: Staart::Krul,
            ..gewoon_hond
        },
        // Langhaar: dik en pluizig, met een brede staart.
        (Soort::Kat, 1) => Maten {
            lijf: (-7.0, 6.0, 4.5, 4.0, 12.0),
            kop: (4.0, 13.0, 6.0, 8.0, 17.0),
            staart: Staart::Kat { dik: 2.0 },
            ..gewoon_kat
        },
        // Siamees: slank, met donkere punten.
        (Soort::Kat, 2) => Maten {
            lijf: (-7.0, 6.0, 3.0, 5.0, 10.5),
            oor: Oor::Punt {
                hoog: 5.0,
                kwast: false,
            },
            punten: true,
            ..gewoon_kat
        },
        // Lynx: kwastjes op de oren en een stompje.
        (Soort::Kat, 3) => Maten {
            poot: 3.0,
            oor: Oor::Punt {
                hoog: 5.0,
                kwast: true,
            },
            staart: Staart::Stomp,
            ..gewoon_kat
        },
        (Soort::Hond, _) => gewoon_hond,
        (Soort::Kat, _) => gewoon_kat,
        // Hangoor: de oren hangen langs de kop.
        (Soort::Konijn, 1) => Maten {
            oor: Oor::Lepel { rechtop: false },
            ..konijn
        },
        (Soort::Konijn, _) => konijn,
        // Pony: klein en stevig.
        (Soort::Paard, 1) => Maten {
            lijf: (-9.0, 7.0, 4.5, 10.0, 19.0),
            poot: 3.5,
            kop: (9.0, 15.0, 3.5, 19.0, 25.0),
            snuit: (3.0, 2.5),
            ..paard
        },
        // Trekpaard: groot en zwaar, met witte sokken.
        (Soort::Paard, 2) => Maten {
            lijf: (-13.0, 11.0, 6.0, 15.0, 27.0),
            poot: 4.5,
            kop: (13.0, 21.0, 4.0, 27.0, 34.0),
            snuit: (4.0, 3.5),
            sokken: true,
            ..paard
        },
        (Soort::Paard, _) => paard,
    }
}

/// Het figuurtje van `look` in `frame`, met de pootjes op de oorsprong.
pub fn dier_shape(look: DierLook, frame: DierFrame) -> ShapeBuilder {
    let kant = frame.kant;
    let mut frame = frame;
    if look.soort == Soort::Paard && frame.houding == Houding::Zitten {
        // Een paard gaat niet zitten: het blijft staan.
        frame.houding = Houding::Staan;
    }
    let c = vacht(look.kleur);
    // Snuit en buik lichter; oren en staartpunt donkerder of lichter, zodat
    // ook een witte en een zwarte vacht vorm houden.
    let licht = light(c, 0.45);
    let donker = shade(c, 0.25);
    let m = maten(look);
    // Siamees: snuit, oren, poten en staart veel donkerder.
    let punt = if m.punten { shade(c, 0.6) } else { c };
    let oor_kleur = if m.punten { punt } else { donker };
    let snuit_kleur = if m.punten { punt } else { licht };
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
                doos((fx + d, fx + p + d), (sx, sx + p), (0.0, onder + 1.0), punt);
                if m.sokken {
                    doos(
                        (fx + d - 0.5, fx + p + d + 0.5),
                        (sx - 0.5, sx + p + 0.5),
                        (0.0, 4.0),
                        licht,
                    );
                }
                if m.hals {
                    // Donkere hoeven.
                    doos((fx + d, fx + p + d), (sx, sx + p), (0.0, 1.5), INK);
                }
                if m.bollen {
                    doos(
                        (fx + d - 0.5, fx + p + d + 0.5),
                        (sx - 0.5, sx + p + 0.5),
                        (1.0, 3.5),
                        licht,
                    );
                }
            }
        }
        Houding::Zitten => {
            // Voorpoten recht, achterpoten gevouwen onder het lijf.
            for sx in [-half, half - p] {
                doos((voor - p, voor), (sx, sx + p), (0.0, onder + 2.0), punt);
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
    let ligt = matches!(frame.houding, Houding::Liggen | Houding::Slapen);
    match m.staart {
        Staart::Kwispel if ligt => doos(
            (achter - 5.0, achter),
            (-1.0 + zij, 1.0 + zij),
            (lijf_onder, lijf_onder + 2.0),
            c,
        ),
        Staart::Kwispel => doos(
            (achter - 3.0, achter),
            (-1.0 + zij, 1.0 + zij),
            (lijf_boven - 3.0, lijf_boven + 3.0),
            c,
        ),
        Staart::Pluim => doos(
            (achter - 6.0, achter),
            (-1.5 + zij, 1.5 + zij),
            (lijf_onder - 1.0, lijf_boven - 3.0),
            donker,
        ),
        Staart::Kat { dik } if ligt => doos(
            (achter - 1.0, voor - 4.0),
            (half, half + 1.0 + dik),
            (lijf_onder, lijf_onder + 1.0 + dik),
            oor_kleur,
        ),
        Staart::Kat { dik } => {
            let top = lijf_boven + 8.0;
            doos(
                (achter - 1.0 - dik, achter),
                (-dik + zij, dik + zij),
                (lijf_onder + 2.0, top - 2.0),
                punt,
            );
            doos(
                (achter - 1.0 - dik, achter),
                (-dik + zij, dik + zij),
                (top - 2.0, top),
                oor_kleur,
            );
        }
        Staart::Stomp => doos(
            (achter - 2.0, achter),
            (-1.0 + zij, 1.0 + zij),
            (lijf_boven - 3.0, lijf_boven),
            donker,
        ),
        Staart::Krul => doos(
            (achter + 1.0, achter + 4.0),
            (-1.5 + zij, 1.5 + zij),
            (lijf_boven, lijf_boven + 3.0),
            licht,
        ),
        Staart::Bol => doos(
            (achter - 3.0, achter),
            (-1.5 + zij, 1.5 + zij),
            (lijf_boven - 4.0, lijf_boven - 1.0),
            licht,
        ),
        Staart::Paard if ligt => doos(
            (achter - 8.0, achter),
            (-1.5 + zij, 1.5 + zij),
            (0.0, 2.0),
            donker,
        ),
        Staart::Paard => doos(
            (achter - 3.0, achter),
            (-1.5 + zij, 1.5 + zij),
            ((lijf_onder - 6.0).max(0.0), lijf_boven - 1.0),
            donker,
        ),
    }

    // De kop, groot en vierkant, met snuit en oren.
    let (k0, k1) = (kop_achter + kop_naar, kop_voor + kop_naar);
    let (h0, h1) = (kop_onder + kop_zak, kop_boven + kop_zak);
    let (h0, h1) = if h0 < 0.0 { (0.0, h1 - h0) } else { (h0, h1) };
    if m.hals {
        // De hals schuin omhoog van de borst naar de kop, met manen.
        // Twee blokken: van de borst omhoog, en schuin naar voren tot
        // achter de kop.
        let onder = (lijf_boven - 6.0).min(h0);
        let midden = (onder + h1) / 2.0;
        doos((voor - 6.0, voor), (-2.5, 2.5), (onder, midden + 2.0), c);
        doos(
            (voor - 3.0, k0 + 2.0),
            (-2.5, 2.5),
            (midden - 2.0, h1 - 1.0),
            c,
        );
        doos(
            (voor - 7.0, voor - 5.0),
            (-1.0, 1.0),
            (onder + 3.0, midden + 3.0),
            donker,
        );
        doos((voor - 4.0, k0), (-1.0, 1.0), (h1 - 1.0, h1 + 1.0), donker);
    }
    doos((k0, k1), (-kop_half, kop_half), (h0, h1), c);
    let (snuit, snuit_half) = m.snuit;
    doos(
        (k1, k1 + snuit),
        (-snuit_half, snuit_half),
        (h0 + 1.0, h0 + 5.0),
        snuit_kleur,
    );
    match m.oor {
        Oor::Flap { lang } => {
            // Flaporen opzij van de kop.
            for (s0, s1) in [(-kop_half - 1.0, -kop_half), (kop_half, kop_half + 1.0)] {
                doos(
                    (k0 + 2.0, k0 + 6.0),
                    (s0, s1),
                    ((h0 + 2.0 - lang).max(0.0), h1 - 1.0),
                    oor_kleur,
                );
            }
        }
        Oor::Punt { hoog, kwast } => {
            // Puntoren boven op de kop.
            for (s0, s1) in [(-kop_half, -kop_half + 3.0), (kop_half - 3.0, kop_half)] {
                doos((k0 + 2.0, k0 + 5.0), (s0, s1), (h1, h1 + hoog), oor_kleur);
                if kwast {
                    let mid = (s0 + s1) / 2.0;
                    doos(
                        (k0 + 3.0, k0 + 4.0),
                        (mid - 0.5, mid + 0.5),
                        (h1 + hoog, h1 + hoog + 2.0),
                        INK,
                    );
                }
            }
        }
        Oor::Lepel { rechtop: true } => {
            for (s0, s1) in [(-3.0, -1.0), (1.0, 3.0)] {
                doos((k0 + 1.0, k0 + 4.0), (s0, s1), (h1, h1 + 9.0), c);
                doos(
                    (k0 + 3.5, k0 + 4.0),
                    (s0 + 0.5, s1 - 0.5),
                    (h1 + 1.0, h1 + 8.0),
                    licht,
                );
            }
        }
        Oor::Lepel { rechtop: false } => {
            for (s0, s1) in [(-kop_half - 1.5, -kop_half), (kop_half, kop_half + 1.5)] {
                doos(
                    (k0 + 1.0, k0 + 5.0),
                    (s0, s1),
                    ((h0 - 2.0).max(0.0), h1 + 1.0),
                    donker,
                );
            }
        }
    }
    if m.bollen {
        // Een kuif op de kop en een bolletje boven elke poot.
        doos((k0 + 1.0, k0 + 6.0), (-3.0, 3.0), (h1, h1 + 3.0), licht);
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
        let neus_f = k1 + m.snuit.0;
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
pub fn bakje_shape(kant: Kant, look: DierLook) -> ShapeBuilder {
    let k1 = maten(look).kop.1 + 4.0;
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
pub fn kop_hoogte(look: DierLook) -> f32 {
    let m = maten(look);
    let oor = match m.oor {
        Oor::Lepel { rechtop: true } => 9.0,
        Oor::Punt { hoog, kwast } => hoog + if kwast { 2.0 } else { 0.0 },
        _ => 0.0,
    };
    m.kop.4 + oor.max(4.0)
}

/// Hoe hoog de rug van een dier is: daar zit wie erop rijdt.
pub fn rug_hoogte(look: DierLook) -> f32 {
    maten(look).lijf.4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elk_dier_in_elke_houding_tekent() {
        for (soort, ras) in Soort::ALL
            .into_iter()
            .flat_map(|s| (0..s.rassen()).map(move |r| (s, r)))
        {
            for kleur in 0..DIER_KLEUREN {
                let look = DierLook { soort, kleur, ras };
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
                        // Kleiner dan een avatar (een paard is groter), en
                        // op de vloer.
                        let hoog = if soort.rijdbaar() { 60.0 } else { 40.0 };
                        assert!(max.y < hoog && min.y > -30.0, "{min} {max}");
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
        // Elk ras in een lichte en een donkere vacht.
        let looks: Vec<DierLook> = Soort::ALL
            .into_iter()
            .flat_map(|soort| (0..soort.rassen()).map(move |ras| (soort, ras)))
            .flat_map(|(soort, ras)| [0, 3].map(|kleur| DierLook { soort, kleur, ras }))
            .collect();
        let rijen = looks.len();
        let (w, h) = (cel.x as usize * kolommen, cel.y as usize * rijen);
        let mut beeld = vec![0u8; w * h * 4];
        for (r, &look) in looks.iter().enumerate() {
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
                let shape = dier_shape(look, frame);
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
