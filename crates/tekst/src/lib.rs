//! Alle teksten die spelers van Pixelplein zien, in één tabel.
//!
//! De tabel staat in [`tabel.rs`](tabel): één regel per tekst, met een sleutel
//! en de tekst in het Nederlands. Engels kan er per regel achter; tot die er
//! staat valt Engels terug op het Nederlands. Zo kan een vertaling stukje bij
//! beetje groeien zonder dat er ooit een lege knop in beeld komt.
//!
//! Gebruik:
//!
//! ```
//! use pixelplein_tekst::{Tekst, tekst};
//!
//! let knop: &str = Tekst::Sluit.tekst();
//! let name = "Saar";
//! let zin: String = tekst!(BeltAan, name);
//! assert_eq!(zin, "Saar belt aan.");
//! let zin = tekst!(OpWegNaar, room = "Het Plein");
//! assert_eq!(zin, "Op weg naar Het Plein...");
//! ```

use std::fmt::{Display, Write as _};
use std::sync::atomic::{AtomicU8, Ordering};

pub mod tabel;
pub mod vragen;

pub use tabel::Tekst;

/// Een taal waarin Pixelplein zijn teksten kan tonen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Taal {
    #[default]
    Nl,
    En,
}

impl Taal {
    pub const ALLE: [Taal; 2] = [Taal::Nl, Taal::En];

    /// De taalcode, zoals `nl` of `en`.
    pub fn code(self) -> &'static str {
        match self {
            Taal::Nl => "nl",
            Taal::En => "en",
        }
    }

    /// De taal bij een code als `nl`, `en` of `en-GB`; onbekend wordt `None`.
    pub fn uit_code(code: &str) -> Option<Taal> {
        let hoofd = code.split(['-', '_']).next().unwrap_or("");
        Taal::ALLE
            .into_iter()
            .find(|t| t.code().eq_ignore_ascii_case(hoofd))
    }
}

static TAAL: AtomicU8 = AtomicU8::new(0);

/// De taal waarin [`Tekst::tekst`] en [`tekst!`] nu werken.
pub fn taal() -> Taal {
    match TAAL.load(Ordering::Relaxed) {
        1 => Taal::En,
        _ => Taal::Nl,
    }
}

/// Zet de taal voor dit hele programma.
pub fn zet_taal(taal: Taal) {
    let waarde = match taal {
        Taal::Nl => 0,
        Taal::En => 1,
    };
    TAAL.store(waarde, Ordering::Relaxed);
}

/// Bouwt de enum [`Tekst`] en zijn tabellen uit `Sleutel: "nl" / "en"`-regels.
#[doc(hidden)]
#[macro_export]
macro_rules! teksten {
    ($($sleutel:ident : $nl:literal $(/ $en:literal)?),* $(,)?) => {
        /// Eén tekst uit de tabel. Zie [`crate::tabel`] voor de inhoud.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Tekst {
            $($sleutel),*
        }

        impl Tekst {
            /// Alle teksten, in de volgorde van de tabel.
            pub const ALLE: &'static [Tekst] = &[$(Tekst::$sleutel),*];

            /// De naam van de sleutel, zoals `"Sluit"`.
            pub fn sleutel(self) -> &'static str {
                match self {
                    $(Tekst::$sleutel => stringify!($sleutel)),*
                }
            }

            /// De Nederlandse tekst.
            pub fn nl(self) -> &'static str {
                match self {
                    $(Tekst::$sleutel => $nl),*
                }
            }

            /// De Engelse tekst, als die er al is.
            pub fn en(self) -> Option<&'static str> {
                match self {
                    $(Tekst::$sleutel => $crate::teksten!(@en $($en)?)),*
                }
            }
        }
    };
    (@en) => { None };
    (@en $en:literal) => { Some($en) };
}

impl Tekst {
    /// De tekst in de huidige taal (zie [`zet_taal`]).
    pub fn tekst(self) -> &'static str {
        self.in_taal(taal())
    }

    /// De tekst in `taal`; ontbreekt die vertaling, dan het Nederlands.
    pub fn in_taal(self, taal: Taal) -> &'static str {
        match taal {
            Taal::Nl => self.nl(),
            Taal::En => self.en().unwrap_or_else(|| self.nl()),
        }
    }

    /// De tekst in de huidige taal met elke `{naam}` ingevuld uit `waarden`.
    /// Makkelijker via [`tekst!`].
    pub fn met(self, waarden: &[(&str, &dyn Display)]) -> String {
        vul_in(self.tekst(), waarden)
    }
}

impl Display for Tekst {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.tekst())
    }
}

/// De namen tussen `{` en `}` in `tekst`, in volgorde.
pub fn plekhouders(tekst: &str) -> Vec<&str> {
    let mut namen = Vec::new();
    let mut rest = tekst;
    while let Some(begin) = rest.find('{') {
        let na = &rest[begin + 1..];
        let Some(eind) = na.find('}') else { break };
        namen.push(&na[..eind]);
        rest = &na[eind + 1..];
    }
    namen
}

/// Vult elke `{naam}` in `tekst` in met de waarde uit `waarden`. Een naam
/// zonder waarde blijft staan zoals hij is, zodat het opvalt.
pub fn vul_in(tekst: &str, waarden: &[(&str, &dyn Display)]) -> String {
    let mut uit = String::with_capacity(tekst.len() + 16);
    let mut rest = tekst;
    while let Some(begin) = rest.find('{') {
        uit.push_str(&rest[..begin]);
        let na = &rest[begin + 1..];
        let Some(eind) = na.find('}') else {
            rest = &rest[begin..];
            break;
        };
        let naam = &na[..eind];
        match waarden.iter().find(|(n, _)| *n == naam) {
            Some((_, waarde)) => {
                let _ = write!(uit, "{waarde}");
            }
            None => {
                debug_assert!(false, "geen waarde voor {{{naam}}} in {tekst:?}");
                uit.push('{');
                uit.push_str(naam);
                uit.push('}');
            }
        }
        rest = &na[eind + 1..];
    }
    uit.push_str(rest);
    uit
}

/// Een tekst uit de tabel in de huidige taal, met de `{namen}` ingevuld.
///
/// `tekst!(Sleutel)` geeft een `&'static str`; met waarden komt er een
/// `String` uit. Een waarde schrijf je als `naam = uitdrukking`, of als `naam`
/// alleen wanneer er een variabele met die naam is.
#[macro_export]
macro_rules! tekst {
    ($sleutel:ident) => {
        $crate::Tekst::$sleutel.tekst()
    };
    ($sleutel:ident, $($naam:ident $(= $waarde:expr)?),+ $(,)?) => {
        {
            // In een eigen `let`, zodat de verwijzingen niet blijven leven tot
            // na een `.await` verderop in dezelfde regel.
            let tekst: ::std::string::String = $crate::Tekst::$sleutel.met(&[
                $((stringify!($naam), &$crate::tekst!(@waarde $naam $(= $waarde)?) as &dyn ::std::fmt::Display)),+
            ]);
            tekst
        }
    };
    (@waarde $naam:ident) => { $naam };
    (@waarde $naam:ident = $waarde:expr) => { $waarde };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeSet, HashSet};
    use std::sync::Mutex;

    /// Tests die de taal van het programma lezen of zetten, wachten op elkaar.
    static TAAL_SLOT: Mutex<()> = Mutex::new(());

    #[test]
    fn geen_lege_of_slordige_teksten() {
        for t in Tekst::ALLE {
            for (taal, tekst) in [("nl", Some(t.nl())), ("en", t.en())] {
                let Some(tekst) = tekst else { continue };
                assert!(!tekst.trim().is_empty(), "{} ({taal}) is leeg", t.sleutel());
                assert_eq!(
                    tekst.trim(),
                    tekst,
                    "{} ({taal}) begint of eindigt met spaties",
                    t.sleutel()
                );
            }
        }
    }

    #[test]
    fn geen_dubbele_teksten() {
        let mut gezien = HashSet::new();
        for t in Tekst::ALLE {
            assert!(
                gezien.insert(t.nl()),
                "{:?} staat twee keer in de tabel; gebruik één sleutel",
                t.nl()
            );
        }
    }

    #[test]
    fn plekhouders_zijn_gewone_namen() {
        for t in Tekst::ALLE {
            let tekst = t.nl();
            assert_eq!(
                tekst.matches('{').count(),
                tekst.matches('}').count(),
                "{}: haakjes kloppen niet",
                t.sleutel()
            );
            for naam in plekhouders(tekst) {
                assert!(
                    !naam.is_empty() && naam.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                    "{}: {{{naam}}} is geen naam",
                    t.sleutel()
                );
            }
        }
    }

    #[test]
    fn vertalingen_gebruiken_dezelfde_plekhouders() {
        for t in Tekst::ALLE {
            let Some(en) = t.en() else { continue };
            let nl: BTreeSet<_> = plekhouders(t.nl()).into_iter().collect();
            let en: BTreeSet<_> = plekhouders(en).into_iter().collect();
            assert_eq!(nl, en, "{}: andere {{namen}} in het Engels", t.sleutel());
        }
    }

    #[test]
    fn engels_valt_terug_op_nederlands() {
        for t in Tekst::ALLE {
            assert_eq!(t.in_taal(Taal::En), t.en().unwrap_or(t.nl()));
            assert_eq!(t.in_taal(Taal::Nl), t.nl());
        }
    }

    #[test]
    fn sleutels_kloppen() {
        assert_eq!(Tekst::Sluit.sleutel(), "Sluit");
        assert_eq!(Tekst::Sluit.nl(), "Sluit");
        assert_eq!(
            Tekst::ALLE.len(),
            Tekst::ALLE.iter().collect::<HashSet<_>>().len()
        );
    }

    #[test]
    fn invullen() {
        let _slot = TAAL_SLOT.lock().unwrap_or_else(|e| e.into_inner());
        let name = "Saar";
        assert_eq!(tekst!(BeltAan, name), "Saar belt aan.");
        assert_eq!(
            tekst!(BeltAanEnMeer, name, n = 2),
            "Saar belt aan (en nog 2 meer)."
        );
        assert_eq!(tekst!(Sluit), "Sluit");
        assert_eq!(
            vul_in("{a} en {b} en {a}", &[("a", &1), ("b", &"twee")]),
            "1 en twee en 1"
        );
        assert_eq!(vul_in("geen haakjes", &[]), "geen haakjes");
        assert_eq!(vul_in("open { haakje", &[]), "open { haakje");
    }

    #[test]
    fn taalcodes() {
        assert_eq!(Taal::uit_code("en-GB"), Some(Taal::En));
        assert_eq!(Taal::uit_code("NL"), Some(Taal::Nl));
        assert_eq!(Taal::uit_code("fr"), None);
        for t in Taal::ALLE {
            assert_eq!(Taal::uit_code(t.code()), Some(t));
        }
    }

    #[test]
    fn taal_wisselen() {
        let _slot = TAAL_SLOT.lock().unwrap_or_else(|e| e.into_inner());
        zet_taal(Taal::En);
        assert_eq!(taal(), Taal::En);
        assert_eq!(Tekst::Sluit.tekst(), Tekst::Sluit.in_taal(Taal::En));
        zet_taal(Taal::Nl);
        assert_eq!(taal(), Taal::Nl);
    }
}
