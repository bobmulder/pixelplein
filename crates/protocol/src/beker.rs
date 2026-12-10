//! Bekers met een opschrift: wie mag bouwen, graveert er één keer een
//! korte tekst op; de naam van wie graveerde en de datum staan er vanzelf
//! bij. Iedereen in de plek kan het lezen (dubbelklik op de beker).

use serde::{Deserialize, Serialize};

/// Zo lang is een opschrift hoogstens, in tekens.
pub const OPSCHRIFT_LENGTE: usize = 40;

/// Wat er op een beker staat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opschrift {
    /// De tekst, door het woordfilter.
    pub tekst: String,
    /// Wie hem graveerde.
    pub door: String,
    /// Wanneer, in seconden sinds 1970.
    pub op: i64,
}

/// Een opschrift zoals het bewaard wordt: zonder spaties aan de randen,
/// zonder regeleinden en hoogstens [`OPSCHRIFT_LENGTE`] tekens. `None`
/// als er niets overblijft.
pub fn opgeschoond(tekst: &str) -> Option<String> {
    let tekst: String = tekst
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(OPSCHRIFT_LENGTE)
        .collect();
    let tekst = tekst.trim().to_owned();
    (!tekst.is_empty()).then_some(tekst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn een_opschrift_wordt_opgeschoond() {
        assert_eq!(
            opgeschoond("  Kampioen\n2026 "),
            Some("Kampioen 2026".into())
        );
        assert_eq!(opgeschoond(" \t "), None);
        let lang = "a".repeat(OPSCHRIFT_LENGTE + 10);
        assert_eq!(
            opgeschoond(&lang).map(|t| t.chars().count()),
            Some(OPSCHRIFT_LENGTE)
        );
    }
}
