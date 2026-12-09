//! The Markt (design M10): which spul is for sale and for how many Knopen,
//! read from `assets/data/markt.ron` (built in, like the catalogue), and
//! what a player owns.

use serde::{Deserialize, Serialize};

use crate::{Catalogue, ItemId};

/// The Markt file, as built in.
pub const MARKT_RON: &str = include_str!("../../../assets/data/markt.ron");

/// Knopen a new account starts with.
pub const START_KNOPEN: u32 = 200;

/// Knopen for the first visit of each day (UTC) with an account.
pub const DAY_BONUS: u32 = 25;

/// Knopen for every [`PAY_INTERVAL_SECS`] an account spends in a plek.
pub const PAY: u32 = 5;

/// How long an account stays in a plek for one [`PAY`]: ten minutes.
pub const PAY_INTERVAL_SECS: u64 = 600;

/// Most [`PAY`]s one account earns per day (UTC), so 30 Knopen a day.
pub const PAYS_PER_DAY: u32 = 6;

/// Most Knopen one account can hold.
pub const MAX_KNOPEN: u32 = 1_000_000;

/// Most items one rugzak holds.
pub const MAX_RUGZAK: usize = 500;

/// One page of the Markt.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MarktPage {
    pub name: String,
    pub offers: Vec<Offer>,
    /// Een pagina van Kleding (uit `kleding.ron`), niet van spul.
    #[serde(default)]
    pub kleding: bool,
}

/// One kind of spul for sale.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Offer {
    /// A key from the catalogue.
    pub def: String,
    /// In Knopen.
    pub price: u32,
}

/// Everything for sale, by page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Markt {
    pages: Vec<MarktPage>,
}

impl Markt {
    /// Reads a Markt in the format of `markt.ron`; every offer must be
    /// spul from `catalogue`, sold once, for a positive price.
    pub fn parse(text: &str, catalogue: &Catalogue) -> Result<Self, String> {
        let pages: Vec<MarktPage> = ron::from_str(text).map_err(|e| e.to_string())?;
        let mut seen = Vec::new();
        for page in &pages {
            if page.offers.is_empty() {
                return Err(format!("page {} is empty", page.name));
            }
            for offer in &page.offers {
                if catalogue.get(&offer.def).is_none() {
                    return Err(format!("{} is not in the catalogue", offer.def));
                }
                if offer.price == 0 || offer.price > MAX_KNOPEN {
                    return Err(format!("{} has an odd price", offer.def));
                }
                if seen.contains(&offer.def.as_str()) {
                    return Err(format!("{} is for sale twice", offer.def));
                }
                seen.push(offer.def.as_str());
            }
        }
        Ok(Self { pages })
    }

    /// The built-in Markt, met daarachter de pagina's van Kleding.
    pub fn builtin() -> Self {
        match Self::parse(MARKT_RON, &Catalogue::builtin()) {
            Ok(mut markt) => {
                markt
                    .pages
                    .extend(crate::kleding::kleding().paginas().iter().map(|p| {
                        MarktPage {
                            name: p.name.clone(),
                            offers: p
                                .stukken
                                .iter()
                                .filter(|k| !k.is_gratis())
                                .map(|k| Offer {
                                    def: k.def_key(),
                                    price: k.price,
                                })
                                .collect(),
                            kleding: true,
                        }
                    }));
                markt
            }
            // Checked by a test; never happens in a build that passed it.
            Err(err) => panic!("assets/data/markt.ron is invalid: {err}"),
        }
    }

    pub fn pages(&self) -> &[MarktPage] {
        &self.pages
    }

    /// What `def` costs, if it is for sale. Every colour of an item costs
    /// the same; whether `def` comes in that colour is for the catalogue.
    pub fn price(&self, def: &str) -> Option<u32> {
        let def = crate::catalogue::split_colour(def).0;
        self.pages
            .iter()
            .flat_map(|p| &p.offers)
            .find(|o| o.def == def)
            .map(|o| o.price)
    }
}

/// An item in a rugzak: owned, not placed in a Plek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RugzakItem {
    pub id: ItemId,
    /// A key from the catalogue.
    pub def: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_markt_sells_every_kind_of_spul() {
        let catalogue = Catalogue::builtin();
        Markt::parse(MARKT_RON, &catalogue).expect("markt.ron parses");
        let markt = Markt::builtin();
        for def in catalogue.iter().filter(|d| d.for_everyone()) {
            assert!(
                markt.price(&def.key).is_some(),
                "{} is not for sale",
                def.key
            );
        }
        assert!(markt.pages().iter().all(|p| p.name.is_ascii()));
        assert_eq!(markt.price("stoel"), Some(10));
        assert_eq!(markt.price("kasteel"), None);
        for def in catalogue.iter().filter(|d| d.pad_only) {
            assert_eq!(markt.price(&def.key), None, "{} is pad-spul", def.key);
        }
        assert_eq!(
            markt.price("stoel#2"),
            Some(10),
            "every colour costs the same"
        );
        let kleding = markt.pages().iter().filter(|p| p.kleding).count();
        assert_eq!(kleding, crate::kleding::kleding().paginas().len());
        assert!(
            markt.pages().last().is_some_and(|p| p.kleding),
            "Kleding komt na het spul"
        );
        assert!(markt.price("kleding/zonnebril#3").is_some());
    }

    #[test]
    fn bad_markten_are_refused() {
        let catalogue = Catalogue::builtin();
        for text in [
            r#"[(name: "A", offers: [(def: "kasteel", price: 3)])]"#,
            r#"[(name: "A", offers: [(def: "stoel", price: 0)])]"#,
            r#"[(name: "A", offers: [(def: "stoel", price: 3), (def: "stoel", price: 4)])]"#,
            r#"[(name: "A", offers: [])]"#,
            "geen ron",
        ] {
            assert!(Markt::parse(text, &catalogue).is_err(), "{text}");
        }
    }
}
