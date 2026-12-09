//! Tekent alle spul, kleding en huisdieren van Pixelplein met dezelfde code
//! als het spel, en schrijft ze met hun gegevens naar één JSON-bestand voor
//! de meubelcatalogus (`scripts/catalogus.py` maakt daar de pagina van).
//!
//! `cargo run -p pixelplein-client --example catalogus -- uit.json`
//!
//! Elk plaatje is RGBA, rij voor rij van boven, als hex, op één pixel per
//! wereldeenheid (zo groot als in een plek bij de gewone zoom). De
//! draairichtingen van één ding delen hetzelfde vlak, zodat ze netjes naast
//! elkaar staan.

use bevy::math::{UVec2, Vec2};
use pixelplein_client::blok;
use pixelplein_client::dier::{DierFrame, Houding, Kant, bakje_shape, dier_shape};
use pixelplein_client::huisdieren::{ras_naam, soort_naam};
use pixelplein_client::icoon::paint_window;
use pixelplein_client::shape::ShapeBuilder;
use pixelplein_client::spul::{catalogue, flat_tile_shape, is_flat, item_shape, paspop_shape};
use pixelplein_protocol::dier::DIER_KLEUREN;
use pixelplein_protocol::kleding::{Stuk, kleding};
use pixelplein_protocol::{Commando, Interaction, ItemDef, Markt, Soort};
use serde_json::{Value, json};

/// Vrije pixels rond elk plaatje.
const RAND: f32 = 2.0;

/// De vier draairichtingen van spul.
const DRAAI: [u8; 4] = [0, 2, 4, 6];

/// De standen die een ding laat zien, met een naam voor de catalogus.
fn standen(def: &ItemDef) -> Vec<(u8, String)> {
    let reeks = |n: u8, naam: &str| -> Vec<(u8, String)> {
        std::iter::once((0, "uit".to_owned()))
            .chain((1..=n).map(|i| (i, format!("{naam} {i}"))))
            .collect()
    };
    match def.interaction {
        Interaction::Toggle => vec![(0, "uit".into()), (1, "aan".into())],
        Interaction::Dice => (1..=6).map(|i| (i, format!("{i} ogen"))).collect(),
        Interaction::Cycle(n) => reeks(n.saturating_sub(1), "stand"),
        Interaction::Play(n) => reeks(n, "speelt"),
        Interaction::Fridge | Interaction::IceCart => {
            vec![(0, "dicht".into()), (1, "open".into())]
        }
        Interaction::Bal => vec![(0, "stil".into()), (1, "rolt".into())],
        Interaction::Throw | Interaction::Punch => {
            (0..4).map(|i| (i, format!("beeld {i}"))).collect()
        }
        _ => vec![(0, String::new())],
    }
}

/// De tekening van `def` in draaiing `rot` en stand `state`, zoals in een
/// plek; platte dingen tegel voor tegel.
fn vorm(def: &ItemDef, rot: u8, state: u8) -> ShapeBuilder {
    if !is_flat(def) {
        return item_shape(def, rot, state);
    }
    let (w, l) = def.shape().size(rot);
    let mut shape = ShapeBuilder::new();
    for dx in 0..w {
        for dy in 0..l {
            let tile = flat_tile_shape(def, w, l, dx, dy, rot);
            shape.append(&tile, blok::point(f32::from(dx), f32::from(dy), 0.0));
        }
    }
    shape
}

/// Schildert een rij vormen in één gedeeld vlak. Geeft breedte, hoogte en
/// per vorm de pixels als hex.
fn schilder(vormen: &[ShapeBuilder]) -> Value {
    let mut lo = Vec2::splat(f32::MAX);
    let mut hi = Vec2::splat(f32::MIN);
    for v in vormen {
        if let Some((a, b)) = v.bounds() {
            lo = lo.min(a);
            hi = hi.max(b);
        }
    }
    if lo.x > hi.x {
        return json!({"w": 0, "h": 0, "beelden": []});
    }
    lo = lo.floor() - Vec2::splat(RAND);
    hi = hi.ceil() + Vec2::splat(RAND);
    let size = (hi - lo).as_uvec2().max(UVec2::ONE);
    let centre = (lo + hi) / 2.0;
    let beelden: Vec<String> = vormen
        .iter()
        .map(|v| hex(&paint_window(v, size, centre, 1.0)))
        .collect();
    json!({"w": size.x, "h": size.y, "beelden": beelden})
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn interactie(i: Interaction) -> String {
    match i {
        Interaction::Cycle(n) => format!("Cycle({n})"),
        Interaction::Play(n) => format!("Play({n})"),
        other => format!("{other:?}"),
    }
}

fn spul(markt: &Markt) -> Vec<Value> {
    let mut uit = Vec::new();
    for def in catalogue().iter().filter(|d| !d.is_kleding()) {
        let draai: &[u8] = if def.wall { &DRAAI[..2] } else { &DRAAI };
        let state = standen(def)
            .iter()
            .map(|(s, _)| *s)
            .find(|&s| s > 0 && def.base() != "parasol")
            .unwrap_or(0);
        // Per kleur de draairichtingen, in de stand van de Markt.
        let kleuren: Vec<Value> = (0..=def.colours)
            .map(|kleur| {
                let key = if kleur == 0 {
                    def.key.clone()
                } else {
                    format!("{}#{kleur}", def.key)
                };
                let d = catalogue().get(&key).unwrap_or(def);
                let vormen: Vec<ShapeBuilder> = draai.iter().map(|&r| vorm(d, r, state)).collect();
                schilder(&vormen)
            })
            .collect();
        let st = standen(def);
        let standen_beeld = if st.len() > 1 {
            let vormen: Vec<ShapeBuilder> = st.iter().map(|(s, _)| vorm(def, 0, *s)).collect();
            let mut v = schilder(&vormen);
            v["namen"] = json!(st.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>());
            v
        } else {
            Value::Null
        };
        let te_koop = markt.pages().iter().filter(|p| !p.kleding).find_map(|p| {
            p.offers
                .iter()
                .find(|o| o.def == def.key)
                .map(|o| (p.name.clone(), o.price))
        });
        uit.push(json!({
            "key": def.key,
            "naam": def.name,
            "breed": def.width,
            "lang": def.length,
            "hoog": def.height,
            "zitten": def.sittable,
            "lopen": def.walkable,
            "stapelen": def.stackable,
            "muur": def.wall,
            "zwembad": def.pool_only,
            "eenrichting": def.one_way,
            "interactie": interactie(def.interaction),
            "pagina": te_koop.as_ref().map(|t| t.0.clone()),
            "prijs": te_koop.map(|t| t.1),
            "draai": draai,
            "kleuren": kleuren,
            "standen": standen_beeld,
        }));
    }
    uit
}

fn kleren() -> Vec<Value> {
    let mut uit = Vec::new();
    for pagina in kleding().paginas() {
        for k in &pagina.stukken {
            let kleuren: Vec<Value> = (0..=k.colours)
                .map(|kleur| {
                    let stuk = Stuk { id: k.id, kleur };
                    let vormen: Vec<ShapeBuilder> =
                        DRAAI.iter().map(|&r| paspop_shape(stuk, r)).collect();
                    schilder(&vormen)
                })
                .collect();
            uit.push(json!({
                "key": k.key,
                "naam": k.name,
                "pagina": pagina.name,
                "vak": format!("{:?}", k.vak()),
                "prijs": k.price,
                "gratis": k.is_gratis(),
                "kleuren": kleuren,
            }));
        }
    }
    uit
}

fn dieren() -> Vec<Value> {
    const KANTEN: [Kant; 4] = [Kant::PlusY, Kant::MinX, Kant::MinY, Kant::PlusX];
    let mut uit = Vec::new();
    let rassen = Soort::ALL
        .into_iter()
        .flat_map(|soort| (0..soort.rassen()).map(move |ras| (soort, ras)));
    for (soort, ras) in rassen {
        let kleuren: Vec<Value> = (0..DIER_KLEUREN)
            .map(|kleur| {
                let look = pixelplein_protocol::DierLook { soort, kleur, ras };
                let vormen: Vec<ShapeBuilder> = KANTEN
                    .iter()
                    .map(|&kant| {
                        dier_shape(
                            look,
                            DierFrame {
                                kant,
                                ..DierFrame::default()
                            },
                        )
                    })
                    .collect();
                schilder(&vormen)
            })
            .collect();
        let look = pixelplein_protocol::DierLook {
            soort,
            kleur: 0,
            ras,
        };
        let houdingen = [
            ("staan", Houding::Staan, false, 0),
            ("lopen", Houding::Staan, false, 1),
            ("kwispelen", Houding::Staan, false, 0),
            ("zitten", Houding::Zitten, false, 0),
            ("liggen", Houding::Liggen, false, 0),
            ("slapen", Houding::Slapen, false, 0),
            ("eten", Houding::Staan, true, 0),
        ];
        let mut vormen: Vec<ShapeBuilder> = houdingen
            .iter()
            .enumerate()
            .map(|(i, &(_, houding, eet, stap))| {
                dier_shape(
                    look,
                    DierFrame {
                        kant: Kant::PlusY,
                        houding,
                        stap,
                        staart: if i == 2 { 1 } else { 0 },
                        eet,
                    },
                )
            })
            .collect();
        vormen.push(bakje_shape(Kant::PlusY, look));
        let mut namen: Vec<&str> = houdingen.iter().map(|h| h.0).collect();
        namen.push("voerbakje");
        let mut standen = schilder(&vormen);
        standen["namen"] = json!(namen);
        uit.push(json!({
            "key": format!("{soort:?}-{ras}").to_lowercase(),
            "naam": format!(
                "{} ({})",
                soort_naam(soort),
                ras_naam(soort, ras).unwrap_or_default()
            ),
            "prijs": soort.prijs(),
            "kleuren": kleuren,
            "standen": standen,
            "commandos": Commando::ALL.iter().map(|c| json!({
                "naam": format!("{c:?}").to_lowercase(),
                "niveau": c.niveau(),
                "woorden": c.woorden(),
            })).collect::<Vec<_>>(),
        }));
    }
    uit
}

fn main() {
    let pad = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "catalogus.json".into());
    let markt = Markt::builtin();
    let paginas: Vec<Value> = markt
        .pages()
        .iter()
        .map(|p| json!({"naam": p.name, "kleding": p.kleding}))
        .collect();
    let alles = json!({
        "paginas": paginas,
        "spul": spul(&markt),
        "kleding": kleren(),
        "dieren": dieren(),
    });
    std::fs::write(&pad, alles.to_string()).expect("catalogus schrijven");
    eprintln!("catalogus geschreven naar {pad}");
}
