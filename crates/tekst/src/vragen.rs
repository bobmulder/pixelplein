//! De vragen van de Quiz. Elke vraag heeft drie antwoorden; het eerste is
//! het goede. De server husselt de antwoorden voor hij ze laat zien.
//!
//! Een nieuwe vraag: één regel erbij. Houd de antwoorden kort (ze staan
//! naast elkaar op het bord) en zonder accenten, want het lettertype van
//! het spel heeft die niet.

/// Eén vraag met drie antwoorden; het eerste antwoord is goed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vraag {
    pub vraag: &'static str,
    pub antwoorden: [&'static str; 3],
}

const fn v(
    vraag: &'static str,
    goed: &'static str,
    fout: &'static str,
    ook_fout: &'static str,
) -> Vraag {
    Vraag {
        vraag,
        antwoorden: [goed, fout, ook_fout],
    }
}

/// Alle vragen.
pub const VRAGEN: &[Vraag] = &[
    v("Hoeveel poten heeft een spin?", "Acht", "Zes", "Tien"),
    v(
        "Wat is de hoofdstad van Nederland?",
        "Amsterdam",
        "Den Haag",
        "Rotterdam",
    ),
    v(
        "Welke planeet staat het dichtst bij de zon?",
        "Mercurius",
        "Venus",
        "Mars",
    ),
    v("Hoeveel minuten zitten er in een uur?", "60", "100", "30"),
    v(
        "Welk dier is het grootste van de wereld?",
        "Blauwe vinvis",
        "Olifant",
        "Giraffe",
    ),
    v(
        "Welke kleur krijg je als je blauw en geel mengt?",
        "Groen",
        "Paars",
        "Oranje",
    ),
    v(
        "Hoeveel dagen heeft een schrikkeljaar?",
        "366",
        "365",
        "364",
    ),
    v("Wat is H2O?", "Water", "Zout", "Zuurstof"),
    v(
        "Welke rivier stroomt door Parijs?",
        "Seine",
        "Rijn",
        "Donau",
    ),
    v(
        "Hoeveel spelers staan er per team op een voetbalveld?",
        "11",
        "9",
        "12",
    ),
    v("Wat is 7 keer 8?", "56", "54", "64"),
    v(
        "Welk land heeft de vorm van een laars?",
        "Italie",
        "Spanje",
        "Griekenland",
    ),
    v(
        "Hoe heet de ster in het midden van ons zonnestelsel?",
        "De zon",
        "Poolster",
        "Sirius",
    ),
    v("Welk dier legt eieren?", "Kip", "Koe", "Hond"),
    v("Hoeveel kanten heeft een zeshoek?", "6", "5", "8"),
    v(
        "Welke oceaan is het grootst?",
        "Stille Oceaan",
        "Atlantische",
        "Indische",
    ),
    v(
        "Waar zitten de meeste botten van je lichaam?",
        "Handen en voeten",
        "Rug",
        "Hoofd",
    ),
    v(
        "Welk instrument heeft 88 toetsen?",
        "Piano",
        "Gitaar",
        "Viool",
    ),
    v(
        "Wat is het snelste landdier?",
        "Jachtluipaard",
        "Leeuw",
        "Paard",
    ),
    v("Hoeveel continenten zijn er?", "7", "5", "9"),
    v(
        "Welke maand heeft de minste dagen?",
        "Februari",
        "April",
        "November",
    ),
    v(
        "Uit welk land komt de pizza?",
        "Italie",
        "Frankrijk",
        "Amerika",
    ),
    v(
        "Wat is de hoogste berg ter wereld?",
        "Mount Everest",
        "Mont Blanc",
        "Kilimanjaro",
    ),
    v(
        "Welk gas ademen wij in om te leven?",
        "Zuurstof",
        "Stikstof",
        "Helium",
    ),
    v("Hoeveel harten heeft een octopus?", "Drie", "Een", "Twee"),
    v("Wat is 100 gedeeld door 4?", "25", "20", "40"),
    v("Welke kleur heeft een smaragd?", "Groen", "Rood", "Blauw"),
    v("Hoe heet een baby-kangoeroe?", "Joey", "Kalf", "Welp"),
    v(
        "In welk land staan de piramides van Gizeh?",
        "Egypte",
        "Mexico",
        "Peru",
    ),
    v(
        "Welk metaal is vloeibaar bij kamertemperatuur?",
        "Kwik",
        "IJzer",
        "Goud",
    ),
    v("Hoeveel snaren heeft een gewone gitaar?", "6", "4", "8"),
    v("Wat eet een panda vooral?", "Bamboe", "Vis", "Gras"),
    v(
        "Hoeveel seconden zitten er in een minuut?",
        "60",
        "100",
        "50",
    ),
    v(
        "In welk land staat de Eiffeltoren?",
        "Frankrijk",
        "Belgie",
        "Duitsland",
    ),
    v(
        "Welke vogel kan achteruit vliegen?",
        "Kolibrie",
        "Mus",
        "Meeuw",
    ),
    v(
        "Wat is het grootste orgaan van je lichaam?",
        "Huid",
        "Hart",
        "Lever",
    ),
    v(
        "Hoe heet de maan van de aarde?",
        "De maan",
        "Titan",
        "Europa",
    ),
    v("Hoeveel benen heeft een insect?", "Zes", "Acht", "Vier"),
    v("Welk getal komt na 99?", "100", "990", "909"),
    v(
        "Waar is een thermometer voor?",
        "Temperatuur",
        "Gewicht",
        "Lengte",
    ),
    v(
        "Welke dag komt na vrijdag?",
        "Zaterdag",
        "Donderdag",
        "Zondag",
    ),
    v(
        "Welk dier heeft een slurf?",
        "Olifant",
        "Neushoorn",
        "Nijlpaard",
    ),
    v("Wat is bevroren water?", "IJs", "Stoom", "Dauw"),
    v(
        "Hoeveel kleuren heeft de regenboog?",
        "Zeven",
        "Vijf",
        "Negen",
    ),
    v(
        "Welke planeet heeft de bekendste ringen?",
        "Saturnus",
        "Jupiter",
        "Neptunus",
    ),
    v("Wat maakt een bij?", "Honing", "Melk", "Zijde"),
    v(
        "Welk land won het WK voetbal van 2022?",
        "Argentinie",
        "Frankrijk",
        "Brazilie",
    ),
    v("Hoeveel is 12 plus 15?", "27", "25", "37"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elke_vraag_is_netjes() {
        assert!(VRAGEN.len() >= 30, "genoeg vragen voor afwisseling");
        for vraag in VRAGEN {
            assert!(vraag.vraag.ends_with('?'), "{}", vraag.vraag);
            assert!(vraag.vraag.is_ascii(), "geen accenten: {}", vraag.vraag);
            for (i, antwoord) in vraag.antwoorden.iter().enumerate() {
                assert!(antwoord.is_ascii(), "geen accenten: {antwoord}");
                assert!(antwoord.chars().count() <= 20, "kort: {antwoord}");
                assert!(
                    !vraag.antwoorden[..i].contains(antwoord),
                    "twee keer {antwoord}"
                );
            }
        }
    }
}
