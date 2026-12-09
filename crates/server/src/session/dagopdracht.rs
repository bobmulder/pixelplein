//! Wat een sessie doet voor de dagopdrachten: de lijst sturen, en betalen
//! als de speler iets deed dat een opdracht van vandaag is.

use std::time::Instant;

use pixelplein_protocol::ServerMsg;
use pixelplein_protocol::Teller;
use pixelplein_protocol::dagopdracht::{OpdrachtKind, van_vandaag};
use pixelplein_tekst::tekst;

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::knopen::today;

impl Session {
    /// Of er dagopdrachten zijn: in de instellingen van de server en met
    /// de feature flag.
    fn dagopdrachten_aan(&self) -> bool {
        self.state.config.dagopdrachten && self.flag_aan(pixelplein_protocol::Flag::Dagopdrachten)
    }

    /// Vandaag's opdrachten van ons account, of niets als dat niet lukt.
    pub(super) async fn dagopdrachten_lijst(&self) -> Option<ServerMsg> {
        if !self.dagopdrachten_aan() {
            return None;
        }
        let user = self.account()?;
        match self.state.db.dagopdrachten(user, today()).await {
            Ok(opdrachten) => Some(ServerMsg::Dagopdrachten { opdrachten }),
            Err(err) => {
                tracing::error!(%err, "dagopdrachten opzoeken mislukt");
                None
            }
        }
    }

    /// Antwoord op [`ClientMsg::ListDagopdrachten`](pixelplein_protocol::ClientMsg).
    pub(super) async fn list_dagopdrachten(&mut self) -> Reply {
        if self.account().is_none() {
            return needs_account();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.dagopdrachten_lijst().await {
            Some(msg) => Reply::send(msg),
            None if !self.dagopdrachten_aan() => Reply::send(ServerMsg::Dagopdrachten {
                opdrachten: Vec::new(),
            }),
            None => internal(),
        }
    }

    /// We deden `kind`. Is dat een opdracht van vandaag die nog open stond,
    /// dan komen de Knopen erbij en horen we dat. Het telt ook op de
    /// spaarpaden, en een gehaalde dagopdracht nog eens.
    pub(super) async fn opdracht(&mut self, kind: OpdrachtKind) -> Reply {
        let mut reply = self.dagopdracht(kind).await;
        let gehaald = !reply.msgs.is_empty();
        reply
            .msgs
            .extend(self.pad_stap(Teller::from(kind)).await.msgs);
        if gehaald {
            reply
                .msgs
                .extend(self.pad_stap(Teller::Dagopdracht).await.msgs);
        }
        reply
    }

    /// De dagopdracht-kant van [`opdracht`](Self::opdracht): niets als
    /// `kind` vandaag niets opleverde.
    async fn dagopdracht(&mut self, kind: OpdrachtKind) -> Reply {
        let Some(user) = self.account().filter(|_| self.dagopdrachten_aan()) else {
            return Reply::none();
        };
        let day = today();
        // Wat al gehaald is of vandaag niet telt, kost geen vraag aan de
        // database: zwaaien en praten gebeurt vaak.
        if self.gehaald.contains(&(day, kind)) || !van_vandaag(user, day).contains(&kind) {
            return Reply::none();
        }
        let gehaald = match self.state.db.haal_dagopdracht(user, day, kind).await {
            Ok(gehaald) => gehaald,
            Err(err) => {
                tracing::error!(%err, %user, "dagopdracht mislukt");
                return Reply::none();
            }
        };
        self.gehaald.insert((day, kind));
        let Some(gehaald) = gehaald else {
            return Reply::none();
        };
        let mut msgs = vec![
            ServerMsg::Wallet {
                knopen: gehaald.knopen,
                bonus: 0,
            },
            ServerMsg::Notice {
                text: tekst!(
                    DagopdrachtKlaar,
                    wat = kind.tekst(),
                    knopen = gehaald.beloning
                ),
            },
        ];
        if gehaald.alles > 0 {
            msgs.push(ServerMsg::Notice {
                text: tekst!(DagopdrachtenAllemaal, knopen = gehaald.alles),
            });
        }
        msgs.extend(self.dagopdrachten_lijst().await);
        Reply { msgs, close: false }
    }
}
