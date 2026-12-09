//! The visitekaartje: a click on an avatar shows who that is. A player
//! with an account has a short line of their own (the *zin*), the day they
//! joined Pixelplein and how many Plekken they have. Guests have no
//! kaartje on the server; the client shows their name only.

use serde::{Deserialize, Serialize};

use pixelplein_tekst::{Tekst, tekst};

use crate::UserId;

/// Longest zin, counted in characters.
pub const MAX_ZIN_CHARS: usize = 60;

/// Pluimen die een speler per dag aan anderen mag geven (UTC-dag).
pub const PLUIMEN_PER_DAG: u32 = 3;

/// Knopen die de ontvanger per pluim krijgt.
pub const PLUIM_KNOPEN: u32 = 1;

/// Hoeveel pluimen per dag de ontvanger Knopen opleveren. Daarboven telt
/// de pluim wel op het kaartje, maar komt er geen Knoop meer bij: zo levert
/// een stel extra accounts weinig op.
pub const PLUIM_KNOPEN_PER_DAG: u32 = 10;

/// Wat in `transactions` staat bij de Knoop voor een gekregen pluim. Het
/// venster "Wat je verdiende" telt alles wat met `pluim` begint als
/// bron Pluimen.
pub const PLUIM_REDEN: &str = "pluim:gekregen";

/// What the server tells about a player with an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kaartje {
    pub user: UserId,
    pub name: String,
    /// Their own short line; empty when they wrote none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zin: String,
    /// When the account was made, in seconds since 1970 (UTC).
    pub since: i64,
    /// How many Plekken they own.
    pub plekken: u32,
    /// Hoeveel pluimen ze in totaal kregen.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pluimen: u32,
    /// Of wie het kaartje vroeg, hun vandaag al een pluim gaf.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pluim_gegeven: bool,
    /// Hoeveel pluimen wie het kaartje vroeg, vandaag nog mag geven.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pluimen_over: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// `text` as a zin: control characters out, spaces trimmed, at most
/// [`MAX_ZIN_CHARS`]. `None` when it is too long. An empty zin clears it.
pub fn clean_zin(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim();
    (cleaned.chars().count() <= MAX_ZIN_CHARS).then(|| cleaned.to_owned())
}

/// The day `since` (seconds since 1970, UTC) in words, such as
/// `8 december 2026`.
pub fn day_text(since: i64) -> String {
    const MONTHS: [Tekst; 12] = [
        Tekst::Januari,
        Tekst::Februari,
        Tekst::Maart,
        Tekst::April,
        Tekst::Mei,
        Tekst::Juni,
        Tekst::Juli,
        Tekst::Augustus,
        Tekst::September,
        Tekst::Oktober,
        Tekst::November,
        Tekst::December,
    ];
    let (year, month, day) = civil_from_days(since.div_euclid(86_400));
    let month = MONTHS[(month - 1) as usize].tekst();
    tekst!(Datum, day, month, year)
}

/// Year, month (1 to 12) and day of the month of a day number counted
/// from 1 January 1970 (the algorithm of Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_in_dutch() {
        assert_eq!(day_text(0), "1 januari 1970");
        // 8 December 2026, 18:00 UTC.
        assert_eq!(day_text(1_796_752_800), "8 december 2026");
        // A leap day.
        assert_eq!(day_text(951_782_400), "29 februari 2000");
        assert_eq!(day_text(-1), "31 december 1969");
    }

    #[test]
    fn a_zin_is_trimmed_and_kept_short() {
        assert_eq!(clean_zin("  Hoi!\n "), Some("Hoi!".to_owned()));
        assert_eq!(clean_zin(""), Some(String::new()));
        assert_eq!(
            clean_zin(&"a".repeat(MAX_ZIN_CHARS)).map(|z| z.len()),
            Some(60)
        );
        assert_eq!(clean_zin(&"a".repeat(MAX_ZIN_CHARS + 1)), None);
    }
}
