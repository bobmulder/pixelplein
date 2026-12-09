//! Bewaakt dat teksten voor spelers in de tabel staan en niet los in de code.
//!
//! De test leest de broncode van client, server en protocol en zoekt naar
//! tekst tussen aanhalingstekens die op een zin lijkt: twee woorden of meer,
//! of één woord met een hoofdletter. Code in `#[cfg(test)]`, logregels en
//! SQL tellen niet mee. Wat overblijft moet in `crates/tekst/src/tabel.rs`,
//! of, als het echt niet voor spelers is, in [`MAG_LOS`] hieronder.

use std::collections::BTreeSet;
use std::fs;

use pixelplein_tekst::{Tekst, plekhouders};
use std::path::{Path, PathBuf};

/// Teksten die spelers niet zien (of die geen vertaling horen te krijgen) en
/// dus los in de code mogen staan.
const MAG_LOS: &[&str] = &[
    // Merknaam en HTTP.
    "Pixelplein",
    "Accept",
    "Content-Type",
    "text/plain; charset=utf-8",
    "GET /health HTTP/1.1\\r\\nHost: localhost\\r\\nConnection: close\\r\\n\\r\\n",
    // Fouten voor ontwikkelaars bij het laden van data.
    "item {} appears twice",
    "item {} has an odd size",
    "item {} has an odd height",
    "item {} must be flat and walkable",
    "wall item {} must be one long, height 0 and only hang",
    "item {} has odd colours",
    "item {} has odd states",
    "gate {} must be one tile, walkable and take nothing on top",
    "only teleporters come in pairs, not {}",
    "page {} is empty",
    "{} is not in the catalogue",
    "{} has an odd price",
    "{} is for sale twice",
    "page {} has an odd length",
    "{} has an odd or duplicate id",
    "{} has an odd or duplicate key",
    "{} has too many colours",
    "frame of {bytes} bytes exceeds {MAX_FRAME_BYTES}",
    "invalid message: {reason}",
    "client speaks protocol {}, server speaks {PROTOCOL_VERSION}",
    "nieuwe plek niet gevonden",
    "refused: {code:?}",
    "database: {err}",
    "{addr}: {err}",
    // Een chatregel in een melding: alleen naam en tekst.
    "{name}: {text}",
    // Een chatballon: alleen naam en tekst, met ruimte eromheen.
    " {name}: {text} ",
    " {name}: {} ",
    // De opdrachtregel van de server, voor wie hem beheert.
    "{addr} antwoordt niet",
    "{addr} is niet gezond: {}",
    "Pixelplein-server v{} luistert op http://{}",
    "geen browserclient in {}; bouw hem met `trunk build --release`",
    "gebruik: pixelplein-server beheerder NAAM [weg]",
    "{name} is nu beheerder.",
    "{name} is geen beheerder meer.",
    "gebruik: pixelplein-server knopen NAAM AANTAL",
    "{name} heeft nu {balance} Knopen.",
    "Er is geen account dat {name} heet.",
    // Het begin van een regel in docs/CHANGELOG.md die niet in het spel komt.
    "Achter de schermen",
    // Back-ups maken en controleren (deploy/README.md).
    "gebruik: pixelplein-server backup MAP [AANTAL] [SOORT]",
    "AANTAL moet een getal groter dan 0 zijn.",
    "Back-up gemaakt: {} ({} kB)",
    "Back-up mislukt: {err}",
    "gebruik: pixelplein-server controleer BESTAND",
    "gebruik: pixelplein-server flag [NAAM aan|uit|beheerders]",
    "{} staat nu: {}.",
    "In orde: {} accounts en {} plekken.",
    "Niet in orde: {err}",
    "soort {kind:?}: alleen kleine letters, cijfers en '-'",
    "pad van de back-up is geen tekst",
    "{} is geen bestand",
    "database is beschadigd: {}",
    "gebruik: pixelplein-server knopen NAAM AANTAL",
    "{name} heeft nu {balance} Knopen.",
    // Namen en omschrijvingen van de Pleinplekken: die staan als gewone
    // plekken in de database, zoals de plekken van spelers.
    "Het Plein",
    "Het grote plein in het midden van de stad.",
    "De Proefplek",
    "Hier mag iedereen spul neerzetten.",
    "Kleurvlak",
    "Kleur met je team zoveel mogelijk tegels in 90 seconden.",
    "Koffiehuis Het Kopje",
    "Koffie aan de bar, een plaatje op de jukebox.",
    "Het Stadspark",
    "Bomen, een fontein en bankjes in de zon.",
    "De Lounge",
    "Diepe stoelen, zachte muziek en een aquarium.",
    "De Speelhal",
    "Kasten vol spelletjes, muziek, en de ingangen van Kleurvlak, Stoelendans en de Quiz.",
    "Stoelendans",
    "Als de muziek stopt, zoek een stoel. Wie er geen heeft, valt af.",
    "De Quiz",
    "Loop naar het vak met het goede antwoord. Wie de meeste goed heeft, wint.",
    "De Leeszaal",
    "Boeken, een globe en een rustig plekje om te praten.",
    "Buitenbad De Plons",
    "Omkleden, in de rij, springen. De kant geeft cijfers.",
];

const MAPPEN: &[&str] = &["client/src", "server/src", "protocol/src"];

/// Bestanden van het beheerpaneel en de AI-moderator: alleen beheerders (en
/// de AI) lezen die teksten, in het Nederlands, net als de pagina's in
/// `crates/server/beheer/`. Spelers zien ze nooit.
const ALLEEN_BEHEER: &[&str] = &[
    "server/src/beheer.rs",
    "server/src/filterbeheer.rs",
    "server/src/aimod.rs",
    "server/src/mcp.rs",
];

const SQL: &[&str] = &[
    "SELECT ", "INSERT ", "UPDATE ", "DELETE ", "BEGIN ", "WHERE ", "CREATE ", "VACUUM ", "PRAGMA ",
];

/// Regels waarvan de tekst niet bij spelers komt.
const NIET_VOOR_SPELERS: &[&str] = &[
    "tracing::",
    "info!",
    "warn!",
    "error!",
    "debug!",
    "trace!",
    "expect(",
    "panic!",
    "assert",
    "unreachable!",
    "include_str!",
    "#[",
];

#[test]
fn alle_teksten_voor_spelers_staan_in_de_tabel() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut los = Vec::new();
    for map in MAPPEN {
        for bestand in rs_bestanden(&crates.join(map)) {
            let pad = bestand.to_string_lossy().replace('\\', "/");
            if ALLEEN_BEHEER.iter().any(|b| pad.ends_with(b)) {
                continue;
            }
            let bron = fs::read_to_string(&bestand).expect("bron leesbaar");
            let bron = bron.split("#[cfg(test)]").next().unwrap_or("");
            for (nr, regel) in bron.lines().enumerate() {
                let kaal = regel.trim_start();
                if kaal.starts_with("//") || NIET_VOOR_SPELERS.iter().any(|n| kaal.contains(n)) {
                    continue;
                }
                for tekst in letterlijke_teksten(regel) {
                    if lijkt_op_zin(tekst) && !MAG_LOS.contains(&tekst) {
                        los.push(format!("{}:{}: {tekst:?}", bestand.display(), nr + 1));
                    }
                }
            }
        }
    }
    assert!(
        los.is_empty(),
        "Deze teksten staan los in de code. Zet ze in crates/tekst/src/tabel.rs \
         en gebruik Tekst:: of tekst!():\n{}",
        los.join("\n")
    );
}

fn rs_bestanden(map: &Path) -> Vec<PathBuf> {
    let mut uit = Vec::new();
    let Ok(lijst) = fs::read_dir(map) else {
        return uit;
    };
    for item in lijst.flatten() {
        let pad = item.path();
        if pad.is_dir() {
            uit.extend(rs_bestanden(&pad));
        } else if pad.extension().is_some_and(|e| e == "rs") {
            uit.push(pad);
        }
    }
    uit.sort();
    uit
}

/// De stukken tussen aanhalingstekens op één regel (zonder raw strings).
fn letterlijke_teksten(regel: &str) -> Vec<&str> {
    let mut uit = Vec::new();
    let bytes = regel.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            // Een char als '"' overslaan.
            if let Some(eind) = regel[i + 1..].find('\'')
                && eind <= 2
            {
                i += eind + 2;
                continue;
            }
        }
        if bytes[i] == b'"' {
            let begin = i + 1;
            let mut j = begin;
            while j < bytes.len() && bytes[j] != b'"' {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            if j >= bytes.len() {
                break;
            }
            uit.push(&regel[begin..j]);
            i = j + 1;
        } else {
            i += 1;
        }
    }
    uit
}

fn lijkt_op_zin(tekst: &str) -> bool {
    if SQL.iter().any(|s| tekst.trim_start().starts_with(s)) {
        return false;
    }
    let woorden: Vec<&str> = tekst
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
        .collect();
    let lange = woorden.iter().filter(|w| w.chars().count() >= 2).count();
    let een_woord_met_hoofdletter = woorden.len() == 1
        && tekst.trim_end_matches(['.', '!', '?']) == woorden[0]
        && woorden[0].chars().next().is_some_and(char::is_uppercase)
        && woorden[0].chars().skip(1).all(char::is_lowercase);
    let zin = tekst.contains(' ') && lange >= 2 && woorden.iter().any(|w| w.chars().count() >= 3);
    zin || een_woord_met_hoofdletter
}

/// Elke `tekst!(Sleutel, ...)` in de code geeft precies de `{namen}` mee die
/// de tekst in de tabel heeft: niet meer en niet minder.
#[test]
fn tekst_aanroepen_vullen_alle_plekhouders() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut fout = Vec::new();
    for map in MAPPEN {
        for bestand in rs_bestanden(&crates.join(map)) {
            let bron = fs::read_to_string(&bestand).expect("bron leesbaar");
            for (sleutel, namen) in tekst_aanroepen(&bron) {
                let Some(tekst) = Tekst::ALLE.iter().find(|t| t.sleutel() == sleutel) else {
                    continue; // Dan compileert de code niet; dat meldt de compiler al.
                };
                let nodig: BTreeSet<&str> = plekhouders(tekst.nl()).into_iter().collect();
                let gegeven: BTreeSet<&str> = namen.iter().map(String::as_str).collect();
                if nodig != gegeven {
                    fout.push(format!(
                        "{}: tekst!({sleutel}) krijgt {gegeven:?}, de tabel wil {nodig:?}",
                        bestand.display()
                    ));
                }
            }
        }
    }
    assert!(fout.is_empty(), "{}", fout.join("\n"));
}

/// De sleutel en de namen van elke `tekst!(...)` in `bron`.
fn tekst_aanroepen(bron: &str) -> Vec<(String, Vec<String>)> {
    let mut uit = Vec::new();
    let mut rest = bron;
    while let Some(begin) = rest.find("tekst!(") {
        rest = &rest[begin + "tekst!(".len()..];
        // Tot het haakje dat bij `tekst!(` hoort.
        let mut diepte = 1;
        let mut eind = 0;
        let mut in_tekst = false;
        let mut vorige = ' ';
        for (i, c) in rest.char_indices() {
            match c {
                '"' if vorige != '\\' => in_tekst = !in_tekst,
                '(' | '[' | '{' if !in_tekst => diepte += 1,
                ')' | ']' | '}' if !in_tekst => {
                    diepte -= 1;
                    if diepte == 0 {
                        eind = i;
                        break;
                    }
                }
                _ => {}
            }
            vorige = c;
        }
        let binnen = &rest[..eind];
        let mut delen = top_level_komma(binnen).into_iter();
        let sleutel = delen.next().unwrap_or_default().trim().to_owned();
        if sleutel.is_empty() || !sleutel.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue; // De macro zelf, of een voorbeeld in de documentatie.
        }
        let namen = delen
            .map(|d| d.split('=').next().unwrap_or_default().trim().to_owned())
            .filter(|n| !n.is_empty())
            .collect();
        uit.push((sleutel, namen));
    }
    uit
}

fn top_level_komma(tekst: &str) -> Vec<&str> {
    let mut delen = Vec::new();
    let mut diepte = 0;
    let mut begin = 0;
    let mut in_tekst = false;
    for (i, c) in tekst.char_indices() {
        match c {
            '"' => in_tekst = !in_tekst,
            '(' | '[' | '{' if !in_tekst => diepte += 1,
            ')' | ']' | '}' if !in_tekst => diepte -= 1,
            ',' if diepte == 0 && !in_tekst => {
                delen.push(&tekst[begin..i]);
                begin = i + 1;
            }
            _ => {}
        }
    }
    delen.push(&tekst[begin..]);
    delen
}

#[test]
fn herkent_zinnen() {
    assert!(lijkt_op_zin("Typ eerst je wachtwoord."));
    assert!(lijkt_op_zin("Sluit"));
    assert!(lijkt_op_zin("{name} belt aan."));
    assert!(!lijkt_op_zin("stoel"));
    assert!(!lijkt_op_zin("{scheme}://{host}"));
    assert!(!lijkt_op_zin("SELECT id FROM users WHERE name = ?"));
    assert_eq!(
        letterlijke_teksten(r#"foo("a b", '"', "c\"d")"#),
        vec!["a b", r#"c\"d"#]
    );
    assert_eq!(
        tekst_aanroepen("x = tekst!(BeltAan, name = a.b(c, d), n);"),
        vec![(
            "BeltAan".to_owned(),
            vec!["name".to_owned(), "n".to_owned()]
        )]
    );
}
