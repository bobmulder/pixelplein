//! Wat je in het Uiterlijk-venster kunt kiezen, los van hoe het venster
//! eruitziet ([`crate::editor`]). Elke knop in het venster is één
//! [`Keuze`]: een huidskleur, een kapsel, een shirt uit je kledingkast, de
//! kleur van dat shirt. [`kies`] zet een keuze in een uiterlijk, [`gekozen`]
//! zegt of een uiterlijk die keuze heeft, en [`rijen`] geeft per tabblad de
//! rijen met keuzes, met alleen de kleding die je hebt.
//!
//! Haar staat los van de rest: een andere huid- of kledingkleur verandert
//! het nooit. Voor een oud account zonder eigen haar zet de eerste keuze
//! het haar vast dat het tot dan toe had.

use pixelplein_protocol::kleding::{Stuk, Vak, kleding};
use pixelplein_protocol::{
    Appearance, BODY_COLOURS, Eyes, HAARKLEUREN, HAARSTIJLEN, Haar, Hat, Pattern, SKIN_TONES,
};
use pixelplein_tekst::{Tekst, tekst};

use crate::figuur::{HAIR_COLOURS, kleur_van};
use crate::kleding::MijnKleding;
use crate::palette;
use crate::portret::Crop;
use bevy::color::Color;

/// Eén knop in het Uiterlijk-venster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keuze {
    Huid(u8),
    Ogen(Eyes),
    Kapsel(u8),
    Haarkleur(u8),
    /// De kleur van het effen shirt (zonder shirt uit de kledingkast).
    Kleur(u8),
    Patroon(Pattern),
    /// Een hoofddeksel dat iedereen heeft; zet een hoed uit de kast af.
    Hoed(Hat),
    /// Het stuk met dit nummer in dit vak, of niets (`None`).
    Stuk(Vak, Option<u16>),
    /// Kleur `.1` van het stuk dat in dit vak zit.
    StukKleur(Vak, u8),
}

/// Hoe een knop eruitziet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Beeld {
    /// Een kleurrondje.
    Rondje(Color),
    /// Een plaatje van je eigen avatar met deze keuze.
    Plaatje(Crop),
}

/// Een rij in het venster: een kop en de keuzes.
#[derive(Debug, Clone, PartialEq)]
pub struct Rij {
    pub kop: &'static str,
    pub keuzes: Vec<(Keuze, Beeld)>,
}

/// De tabbladen van het venster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Lijf,
    Kleding,
    Extra,
}

impl Tab {
    pub const ALL: [Self; 3] = [Self::Lijf, Self::Kleding, Self::Extra];

    pub fn naam(self) -> &'static str {
        match self {
            Self::Lijf => Tekst::Lijf,
            Self::Kleding => Tekst::Kleding,
            Self::Extra => Tekst::TabExtra,
        }
        .tekst()
    }
}

/// `look` met keuze `keuze`. Een stuk komt in de kleur die je al droeg als
/// je die hebt, anders in de eerste kleur die je hebt.
pub fn kies(look: Appearance, keuze: Keuze, kast: &MijnKleding) -> Appearance {
    let haar = look.haar_of_afgeleid();
    // Het haar staat vast, ook voor een oud account met afgeleid haar.
    let mut next = Appearance {
        haar: Some(haar),
        ..look
    };
    match keuze {
        Keuze::Huid(n) => next.skin = n,
        Keuze::Ogen(eyes) => next.eyes = eyes,
        Keuze::Kapsel(stijl) => next.haar = Some(Haar { stijl, ..haar }),
        Keuze::Haarkleur(kleur) => next.haar = Some(Haar { kleur, ..haar }),
        Keuze::Kleur(n) => next.body = n,
        Keuze::Patroon(pattern) => next.pattern = pattern,
        Keuze::Hoed(hat) => {
            next.hat = hat;
            next.kleding.hoofd = None;
        }
        Keuze::Stuk(vak, None) => next.kleding.set(vak, None),
        Keuze::Stuk(vak, Some(id)) => {
            let nu = look.kleding.get(vak).filter(|s| s.id == id);
            let stuk = nu
                .map(|s| s.kleur)
                .into_iter()
                .chain(kleuren_van(id, kast))
                .map(|kleur| Stuk { id, kleur })
                .find(|s| kast.heeft(*s));
            if let Some(stuk) = stuk {
                next.kleding.set(vak, Some(stuk));
            }
        }
        Keuze::StukKleur(vak, kleur) => {
            if let Some(nu) = look.kleding.get(vak) {
                let stuk = Stuk { id: nu.id, kleur };
                if kast.heeft(stuk) {
                    next.kleding.set(vak, Some(stuk));
                }
            }
        }
    }
    // Verandert er verder niets, dan blijft alles zoals het was.
    if (Appearance {
        haar: Some(haar),
        ..look
    }) == next
    {
        return look;
    }
    next
}

/// Of `look` keuze `keuze` heeft.
pub fn gekozen(look: &Appearance, keuze: Keuze) -> bool {
    let haar = look.haar_of_afgeleid();
    match keuze {
        Keuze::Huid(n) => look.skin == n,
        Keuze::Ogen(eyes) => look.eyes == eyes,
        Keuze::Kapsel(stijl) => haar.stijl == stijl,
        Keuze::Haarkleur(kleur) => haar.kleur == kleur,
        Keuze::Kleur(n) => look.body == n,
        Keuze::Patroon(pattern) => look.pattern == pattern,
        Keuze::Hoed(hat) => look.kleding.hoofd.is_none() && look.hat == hat,
        Keuze::Stuk(vak, id) => look.kleding.get(vak).map(|s| s.id) == id,
        Keuze::StukKleur(vak, kleur) => look.kleding.get(vak).is_some_and(|s| s.kleur == kleur),
    }
}

/// De naam van een keuze, voor de tooltip.
pub fn naam(keuze: Keuze) -> String {
    match keuze {
        Keuze::Huid(n) => tekst!(Tint, n = n + 1),
        Keuze::Kapsel(n) => tekst!(KapselN, n = n + 1),
        Keuze::Haarkleur(n) | Keuze::StukKleur(_, n) => tekst!(KleurN, n = n + 1),
        Keuze::Kleur(n) => palette::BODY_NAMES
            .get(usize::from(n))
            .map_or("?", |name| name.tekst())
            .to_owned(),
        Keuze::Ogen(eyes) => match eyes {
            Eyes::Dots => Tekst::Stipjes,
            Eyes::Round => Tekst::Rond,
            Eyes::Sleepy => Tekst::Slaperig,
            Eyes::Happy => Tekst::Blij,
        }
        .tekst()
        .to_owned(),
        Keuze::Patroon(pattern) => match pattern {
            Pattern::Plain => Tekst::Effen,
            Pattern::Stripes => Tekst::Strepen,
            Pattern::Dots => Tekst::Stippen,
        }
        .tekst()
        .to_owned(),
        Keuze::Hoed(hat) => match hat {
            Hat::None => Tekst::Niets,
            Hat::Cap => Tekst::Pet,
            Hat::Beanie => Tekst::Muts,
            Hat::Crown => Tekst::Kroontje,
            Hat::Headphones => Tekst::Koptelefoon,
        }
        .tekst()
        .to_owned(),
        Keuze::Stuk(Vak::Boven, None) => Tekst::EffenShirt.tekst().to_owned(),
        Keuze::Stuk(_, None) => Tekst::Uittrekken.tekst().to_owned(),
        Keuze::Stuk(_, Some(id)) => kleding()
            .get(id)
            .map_or_else(|| "?".to_owned(), |k| k.name.clone()),
    }
}

/// De kleuren van stuk `id` die je hebt, op volgorde.
fn kleuren_van(id: u16, kast: &MijnKleding) -> Vec<u8> {
    let colours = kleding().get(id).map_or(0, |k| k.colours);
    (0..=colours)
        .filter(|&kleur| kast.heeft(Stuk { id, kleur }))
        .collect()
}

/// De nummers van de stukken die je hebt in `vak`, in de volgorde van de
/// Markt, elk één keer.
fn stukken_in(vak: Vak, kast: &MijnKleding) -> Vec<u16> {
    let alles = kast.alles();
    kleding()
        .iter()
        .filter(|k| k.vak() == vak && alles.iter().any(|s| s.id == k.id))
        .map(|k| k.id)
        .collect()
}

/// Het plaatje bij een stuk in `vak`.
fn crop_van(vak: Vak) -> Crop {
    match vak {
        Vak::Hoofd => Crop::Head,
        Vak::Boven | Vak::Jas | Vak::Extra => Crop::Romp,
        Vak::Onder | Vak::Schoenen => Crop::Benen,
    }
}

/// De rij met stukken voor `vak`: niets (of een effen shirt) en elk stuk
/// dat je hebt (geen rij als je niets hebt), en daaronder de kleuren van het stuk dat je aanhebt, als
/// je er meer dan één van hebt.
fn kast_rijen(vak: Vak, kop: &'static str, look: &Appearance, kast: &MijnKleding) -> Vec<Rij> {
    let crop = crop_van(vak);
    let stukken = stukken_in(vak, kast);
    // Een vak waar je nog niets voor hebt, laat het venster weg.
    if stukken.is_empty() {
        return Vec::new();
    }
    let mut keuzes = vec![(Keuze::Stuk(vak, None), Beeld::Plaatje(crop))];
    keuzes.extend(
        stukken
            .into_iter()
            .map(|id| (Keuze::Stuk(vak, Some(id)), Beeld::Plaatje(crop))),
    );
    let mut rijen = vec![Rij { kop, keuzes }];
    if let Some(rij) = kleur_rij(vak, look, kast) {
        rijen.push(rij);
    }
    rijen
}

/// De kleuren van het stuk dat in `vak` zit, als je er meer dan één hebt.
fn kleur_rij(vak: Vak, look: &Appearance, kast: &MijnKleding) -> Option<Rij> {
    let nu = look.kleding.get(vak)?;
    let def = kleding().get(nu.id)?;
    let kleuren = kleuren_van(nu.id, kast);
    (kleuren.len() > 1).then(|| Rij {
        kop: Tekst::KleurVanStuk.tekst(),
        keuzes: kleuren
            .into_iter()
            .map(|kleur| {
                let stuk = Stuk { id: nu.id, kleur };
                (
                    Keuze::StukKleur(vak, kleur),
                    Beeld::Rondje(kleur_van(stuk, def.kleur)),
                )
            })
            .collect(),
    })
}

/// Alle rijen van tabblad `tab`, voor `look` en wat er in `kast` hangt.
pub fn rijen(tab: Tab, look: &Appearance, kast: &MijnKleding) -> Vec<Rij> {
    let head = Beeld::Plaatje(Crop::Head);
    match tab {
        Tab::Lijf => vec![
            Rij {
                kop: Tekst::Huid.tekst(),
                keuzes: (0..SKIN_TONES)
                    .map(|n| {
                        let kleur = palette::SKIN_TONES[usize::from(n) % palette::SKIN_TONES.len()];
                        (Keuze::Huid(n), Beeld::Rondje(kleur))
                    })
                    .collect(),
            },
            Rij {
                kop: Tekst::VakHaar.tekst(),
                keuzes: (0..HAARSTIJLEN).map(|n| (Keuze::Kapsel(n), head)).collect(),
            },
            Rij {
                kop: Tekst::Haarkleur.tekst(),
                keuzes: (0..HAARKLEUREN)
                    .map(|n| {
                        let kleur = HAIR_COLOURS[usize::from(n) % HAIR_COLOURS.len()];
                        (Keuze::Haarkleur(n), Beeld::Rondje(kleur))
                    })
                    .collect(),
            },
            Rij {
                kop: Tekst::Ogen.tekst(),
                keuzes: Eyes::ALL.map(|e| (Keuze::Ogen(e), head)).to_vec(),
            },
        ],
        Tab::Kleding => {
            let mut rijen = kast_rijen(Vak::Boven, Tekst::VakBoven.tekst(), look, kast);
            // Het effen shirt heeft een eigen kleur en patroon; onder een
            // jurk is er geen shirt.
            let jurk = look
                .kleding
                .onder
                .and_then(|s| kleding().get(s.id))
                .is_some_and(|k| k.model.is_jurk());
            if look.kleding.boven.is_none() && !jurk {
                rijen.push(Rij {
                    kop: Tekst::KleurVanStuk.tekst(),
                    keuzes: (0..BODY_COLOURS)
                        .map(|n| {
                            let kleur =
                                palette::BODY_COLOURS[usize::from(n) % palette::BODY_COLOURS.len()];
                            (Keuze::Kleur(n), Beeld::Rondje(kleur))
                        })
                        .collect(),
                });
                rijen.push(Rij {
                    kop: Tekst::Patroon.tekst(),
                    keuzes: Pattern::ALL
                        .map(|p| (Keuze::Patroon(p), Beeld::Plaatje(Crop::Romp)))
                        .to_vec(),
                });
            }
            rijen.extend(kast_rijen(Vak::Jas, Tekst::VakJas.tekst(), look, kast));
            rijen.extend(kast_rijen(Vak::Onder, Tekst::VakOnder.tekst(), look, kast));
            rijen.extend(kast_rijen(
                Vak::Schoenen,
                Tekst::VakSchoenen.tekst(),
                look,
                kast,
            ));
            rijen
        }
        Tab::Extra => {
            let mut hoeden: Vec<(Keuze, Beeld)> = Hat::ALL.map(|h| (Keuze::Hoed(h), head)).to_vec();
            hoeden.extend(
                stukken_in(Vak::Hoofd, kast)
                    .into_iter()
                    .map(|id| (Keuze::Stuk(Vak::Hoofd, Some(id)), head)),
            );
            let mut rijen = vec![Rij {
                kop: Tekst::VakHoofd.tekst(),
                keuzes: hoeden,
            }];
            rijen.extend(kleur_rij(Vak::Hoofd, look, kast));
            rijen.extend(kast_rijen(Vak::Extra, Tekst::VakExtra.tekst(), look, kast));
            rijen
        }
    }
}

/// Een heel nieuw uiterlijk, met kleding uit `kast`. `pick(n)` geeft een
/// toevalsgetal onder `n`. Zwemkleding blijft zoals hij is (dat beslist de
/// server), en het wordt nooit hetzelfde als `nu`.
pub fn verras(nu: Appearance, kast: &MijnKleding, mut pick: impl FnMut(u32) -> u32) -> Appearance {
    for _ in 0..16 {
        let seed = (u64::from(pick(u32::MAX)) << 16) | u64::from(pick(1 << 16));
        let mut next = Appearance {
            swim: nu.swim,
            ..Appearance::from_seed(seed)
        };
        // Per vak: hoe vaak er iets uit de kast aan gaat, op 4.
        for (vak, kans) in [
            (Vak::Boven, 3),
            (Vak::Onder, 3),
            (Vak::Schoenen, 3),
            (Vak::Jas, 1),
            (Vak::Hoofd, 1),
            (Vak::Extra, 1),
        ] {
            let ids = stukken_in(vak, kast);
            if ids.is_empty() || pick(4) >= kans {
                continue;
            }
            let id = ids[pick(ids.len() as u32) as usize];
            let kleuren = kleuren_van(id, kast);
            if kleuren.is_empty() {
                continue;
            }
            let kleur = kleuren[pick(kleuren.len() as u32) as usize];
            next.kleding.set(vak, Some(Stuk { id, kleur }));
        }
        if next != nu {
            return next;
        }
    }
    nu
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stuk_in(
        vak: Vak,
        gratis: bool,
    ) -> Option<&'static pixelplein_protocol::kleding::Kledingstuk> {
        kleding()
            .iter()
            .find(|k| k.vak() == vak && k.is_gratis() == gratis)
    }

    #[test]
    fn haar_blijft_staan_als_huid_of_kleur_verandert() {
        let kast = MijnKleding::default();
        let oud = Appearance {
            haar: None,
            ..Appearance::default()
        };
        let haar = oud.haar_of_afgeleid();
        // De eerste keuze zet het haar vast dat je had.
        let look = kies(oud, Keuze::Huid((oud.skin + 1) % SKIN_TONES), &kast);
        assert_eq!(look.haar, Some(haar));
        let look = kies(look, Keuze::Kleur(5), &kast);
        let look = kies(look, Keuze::Ogen(Eyes::Happy), &kast);
        assert_eq!(look.haar_of_afgeleid(), haar);
        // Kapsel en haarkleur staan los van elkaar.
        let look = kies(look, Keuze::Kapsel(7), &kast);
        assert_eq!(look.haar_of_afgeleid().kleur, haar.kleur);
        let look = kies(look, Keuze::Haarkleur(2), &kast);
        assert_eq!(look.haar, Some(Haar { stijl: 7, kleur: 2 }));
        assert!(gekozen(&look, Keuze::Kapsel(7)));
        assert!(look.is_valid());
    }

    #[test]
    fn alleen_kleding_die_je_hebt_staat_erin() {
        let leeg = MijnKleding::default();
        let gekocht = stuk_in(Vak::Jas, false).expect("een jas te koop");
        let look = Appearance::default();
        let jassen = |kast: &MijnKleding| -> Vec<Keuze> {
            rijen(Tab::Kleding, &look, kast)
                .into_iter()
                .flat_map(|r| r.keuzes)
                .map(|(k, _)| k)
                .collect()
        };
        assert!(!jassen(&leeg).contains(&Keuze::Stuk(Vak::Jas, Some(gekocht.id))));
        let kast = MijnKleding(vec![Stuk {
            id: gekocht.id,
            kleur: 0,
        }]);
        assert!(jassen(&kast).contains(&Keuze::Stuk(Vak::Jas, Some(gekocht.id))));
        // Een gratis shirt heeft iedereen.
        let shirt = stuk_in(Vak::Boven, true).expect("een gratis shirt");
        assert!(jassen(&leeg).contains(&Keuze::Stuk(Vak::Boven, Some(shirt.id))));
        // Kiezen kan alleen wat je hebt.
        assert_eq!(
            kies(look, Keuze::Stuk(Vak::Jas, Some(gekocht.id)), &leeg),
            look
        );
        let aan = kies(look, Keuze::Stuk(Vak::Jas, Some(gekocht.id)), &kast);
        assert!(gekozen(&aan, Keuze::Stuk(Vak::Jas, Some(gekocht.id))));
        assert!(!gekozen(&aan, Keuze::Stuk(Vak::Jas, None)));
        let uit = kies(aan, Keuze::Stuk(Vak::Jas, None), &kast);
        assert_eq!(uit.kleding.jas, None);
    }

    #[test]
    fn een_shirt_krijgt_zijn_kleuren_en_het_effen_shirt_verdwijnt() {
        let kast = MijnKleding::default();
        let shirt = stuk_in(Vak::Boven, true).expect("een gratis shirt");
        let look = kies(
            Appearance::default(),
            Keuze::Stuk(Vak::Boven, Some(shirt.id)),
            &kast,
        );
        let alle: Vec<Keuze> = rijen(Tab::Kleding, &look, &kast)
            .into_iter()
            .flat_map(|r| r.keuzes)
            .map(|(k, _)| k)
            .collect();
        assert!(!alle.contains(&Keuze::Kleur(0)), "geen effen kleur meer");
        if shirt.colours > 0 {
            assert!(alle.contains(&Keuze::StukKleur(Vak::Boven, 1)));
            let rood = kies(look, Keuze::StukKleur(Vak::Boven, 1), &kast);
            assert_eq!(rood.kleding.boven.map(|s| s.kleur), Some(1));
        }
    }

    #[test]
    fn een_gewone_hoed_zet_een_hoed_uit_de_kast_af() {
        let hoed = stuk_in(Vak::Hoofd, false).expect("een hoed te koop");
        let kast = MijnKleding(vec![Stuk {
            id: hoed.id,
            kleur: 0,
        }]);
        let op = kies(
            Appearance::default(),
            Keuze::Stuk(Vak::Hoofd, Some(hoed.id)),
            &kast,
        );
        assert!(!gekozen(&op, Keuze::Hoed(op.hat)));
        let pet = kies(op, Keuze::Hoed(Hat::Cap), &kast);
        assert_eq!(pet.kleding.hoofd, None);
        assert!(gekozen(&pet, Keuze::Hoed(Hat::Cap)));
    }

    #[test]
    fn verras_me_kiest_alleen_wat_je_hebt() {
        let kast = MijnKleding::default();
        let mut x: u32 = 7;
        let mut pick = |n: u32| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (x >> 8) % n.max(1)
        };
        let mut look = Appearance::default();
        let mut aan = 0;
        for _ in 0..50 {
            let next = verras(look, &kast, &mut pick);
            assert_ne!(next, look);
            assert!(next.is_valid());
            assert!(next.kleding.stukken().all(|s| kast.heeft(s)));
            aan += next.kleding.stukken().count();
            look = next;
        }
        assert!(aan > 0, "soms gaat er gratis kleding aan");
    }

    #[test]
    fn elke_keuze_heeft_een_naam_die_het_lettertype_kent() {
        let kast = MijnKleding(
            kleding()
                .iter()
                .map(|k| Stuk { id: k.id, kleur: 0 })
                .collect(),
        );
        let look = Appearance::default();
        for tab in Tab::ALL {
            for rij in rijen(tab, &look, &kast) {
                assert!(!rij.keuzes.is_empty(), "{}", rij.kop);
                for (keuze, _) in rij.keuzes {
                    let name = naam(keuze);
                    assert!(!name.is_empty() && name != "?", "{keuze:?}");
                }
            }
        }
    }
}
