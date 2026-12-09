//! Wat een sessie doet voor de spaarpaden: de stand sturen, en een stap
//! zetten als de speler iets deed dat op een pad telt.

use std::time::Instant;

use pixelplein_protocol::spaarpad::{PUNTEN, Prijs, Teller, open_paden};
use pixelplein_protocol::{Pad, PadStand, ServerMsg};
use pixelplein_tekst::tekst;

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::knopen::today;

impl Session {
    /// Of de spaarpaden aan staan: op deze server en met de flag.
    fn spaarpad_aan(&self) -> bool {
        self.state.config.spaarpad && self.flag_aan(pixelplein_protocol::Flag::Spaarpad)
    }

    /// Hoe ver we zijn op de paden die vandaag open zijn, of niets als dat
    /// niet lukt.
    pub(super) async fn spaarpad_lijst(&self) -> Option<ServerMsg> {
        if !self.spaarpad_aan() {
            return None;
        }
        let user = self.account()?;
        let mut paden = Vec::new();
        for pad in open_paden(today()) {
            match self.state.db.spaarpad(user, pad).await {
                Ok(tellers) => paden.push(PadStand {
                    pad: pad.key(),
                    tellers,
                }),
                Err(err) => {
                    tracing::error!(%err, "spaarpad opzoeken mislukt");
                    return None;
                }
            }
        }
        Some(ServerMsg::Spaarpad { paden })
    }

    /// Antwoord op [`ClientMsg::ListSpaarpad`](pixelplein_protocol::ClientMsg).
    pub(super) async fn list_spaarpad(&mut self) -> Reply {
        if self.account().is_none() {
            return needs_account();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.spaarpad_lijst().await {
            Some(msg) => Reply::send(msg),
            None if !self.spaarpad_aan() => Reply::send(ServerMsg::Spaarpad { paden: Vec::new() }),
            None => internal(),
        }
    }

    /// We deden iets dat `teller` telt: een stap op elk open pad waar hij
    /// op staat, met wat dat opleverde.
    pub(super) async fn pad_stap(&mut self, teller: Teller) -> Reply {
        let Some(user) = self.account().filter(|_| self.spaarpad_aan()) else {
            return Reply::none();
        };
        let mut msgs = Vec::new();
        let mut veranderd = false;
        for pad in open_paden(today()) {
            // Praten en zwaaien gebeurt vaak: wat niet meer verder kan,
            // kost geen vraag aan de database.
            if self.pad_vol.contains(&(pad, teller)) {
                continue;
            }
            let Some(opdracht) = pad.opdracht(teller) else {
                self.pad_vol.insert((pad, teller));
                continue;
            };
            let stap = match self.state.db.pad_stap(user, pad, teller).await {
                Ok(Some(stap)) => stap,
                Ok(None) => {
                    // Al aan het eind: ook op een ander apparaat gehaald.
                    self.pad_vol.insert((pad, teller));
                    continue;
                }
                Err(err) => {
                    tracing::error!(%err, %user, "stap op spaarpad mislukt");
                    continue;
                }
            };
            veranderd = true;
            if let Some(niveau) = stap.niveau {
                let doel = opdracht.niveaus[niveau - 1];
                msgs.push(ServerMsg::Notice {
                    text: tekst!(
                        PadNiveauGehaald,
                        pad = pad.naam(),
                        wat = teller.tekst(doel),
                        punten = PUNTEN[niveau - 1]
                    ),
                });
                if niveau == opdracht.niveaus.len() {
                    self.pad_vol.insert((pad, teller));
                }
                // De rondleiding: na een eerste keer de volgende stap.
                if pad == Pad::Start
                    && niveau == 1
                    && let Some(volgende) = pad.volgende_stap(&stap.tellers)
                {
                    msgs.push(ServerMsg::Notice {
                        text: tekst!(PadVolgendeStap, wat = volgende.teller.tekst(1)),
                    });
                }
            }
            for (beloning, item) in stap.beloningen {
                let text = match beloning.prijs {
                    Prijs::Knopen(knopen) => {
                        tekst!(PadBeloningKnopen, pad = pad.naam(), knopen)
                    }
                    Prijs::Spul(def) => {
                        let naam = crate::room::catalogue()
                            .get(def)
                            .map_or(def, |d| d.name.as_str());
                        tekst!(PadBeloningSpul, pad = pad.naam(), naam)
                    }
                };
                msgs.push(ServerMsg::Notice { text });
                if let Some(item) = item {
                    msgs.push(ServerMsg::RugzakAdded { item });
                }
            }
            if let Some(knopen) = stap.knopen {
                msgs.push(ServerMsg::Wallet { knopen, bonus: 0 });
            }
        }
        if veranderd {
            msgs.extend(self.spaarpad_lijst().await);
        }
        Reply { msgs, close: false }
    }
}
