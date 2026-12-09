// Het beheerpaneel van Pixelplein. Alles wat spelers schreven, komt er als
// tekst in (textContent), nooit als HTML.
"use strict";

const SLEUTEL = "pixelplein-beheer-token";
const tz = new Date().getTimezoneOffset();
let token = sessionStorage.getItem(SLEUTEL);

// ---------- hulpjes ----------

function el(tag, attrs, ...kinderen) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") node.className = v;
    else if (k === "style") node.style.cssText = v; // via CSSOM: mag onder de CSP, een style-attribuut niet
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v === true ? "" : String(v));
  }
  for (const kind of kinderen.flat()) {
    if (kind === null || kind === undefined || kind === false) continue;
    node.append(kind instanceof Node ? kind : document.createTextNode(String(kind)));
  }
  return node;
}

const getal = (n) => (n === null || n === undefined ? "–" : Number(n).toLocaleString("nl-NL"));
const tijd = (s) => new Date(s * 1000).toLocaleTimeString("nl-NL", { hour: "2-digit", minute: "2-digit" });
const datum = (s) => new Date(s * 1000).toLocaleDateString("nl-NL", { day: "numeric", month: "short" });
const wanneer = (s) => {
  if (!s) return "–";
  const d = new Date(s * 1000);
  const vandaag = new Date();
  return d.toDateString() === vandaag.toDateString() ? "vandaag " + tijd(s) : datum(s) + " " + tijd(s);
};

class Uitgelogd extends Error {}

async function api(pad, body) {
  const res = await fetch("/api/beheer/" + pad, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token, tz, ...(body || {}) }),
  });
  const data = await res.json().catch(() => ({}));
  if (res.status === 401) {
    toonInloggen("Log opnieuw in.");
    throw new Uitgelogd();
  }
  if (!res.ok) throw new Error(data.fout || data.message || "Er ging iets mis (" + res.status + ").");
  return data;
}

function venster(titel, kleur, inhoud, rechts) {
  return el("section", { class: "win" },
    el("div", { class: "bar " + kleur }, el("span", {}, titel), rechts ? el("span", { class: "rechts" }, rechts) : null),
    inhoud);
}

function kop(titel, uitleg, ...extra) {
  return el("header", { class: "kop" }, el("div", {}, el("h1", {}, titel), el("p", { class: "stil" }, uitleg)), ...extra);
}

function tegel(k, v, s, kleur, href) {
  return el(href ? "a" : "div", { class: "sec tegel " + (kleur || ""), href }, el("div", { class: "k" }, k), el("div", { class: "v" }, v), el("div", { class: "s" }, s));
}

function staven(waarden, kleur) {
  const max = Math.max(1, ...waarden.map((w) => w.v));
  return el("div", { class: "sec staaf" }, waarden.map((w) =>
    el("div", { title: w.t + ": " + getal(w.v), style: `height:${Math.max(2, (w.v / max) * 140)}px;background:${kleur || "#68ABCB"}` })));
}

function balken(rijen, kleur) {
  const max = Math.max(1, ...rijen.map((r) => Math.abs(r.v)));
  return el("div", { class: "binnen" }, rijen.length ? rijen.map((r) =>
    el("div", { class: "balk" }, el("span", { title: r.k }, r.k),
      el("div", { class: "spoor" }, el("div", { style: `width:${(Math.abs(r.v) / max) * 100}%;background:${kleur}` })),
      el("span", {}, getal(r.v)))) : el("div", { class: "stil" }, "Nog niets."));
}

function tabel(koppen, rijen) {
  return el("div", { class: "sec tabel" }, el("table", {},
    el("thead", {}, el("tr", {}, koppen.map((k) => el("th", {}, k)))),
    el("tbody", {}, rijen.length ? rijen.map((r) => el("tr", {}, r.map((c) => el("td", {}, c))))
      : el("tr", {}, el("td", { colspan: koppen.length, class: "stil" }, "Niets gevonden.")))));
}

function spelerLink(naam) {
  return el("a", { href: "#spelers/" + encodeURIComponent(naam) }, naam);
}

const WAT = {
  demp: "gedempt", ontdemp: "demping opgeheven", wegsturen: "weggestuurd", ban: "ban uit plek",
  ban_overal: "ban overal", ban_opgeheven: "ban opgeheven", melding_afgehandeld: "melding afgehandeld",
  inzage_prive: "privégesprek gelezen", whiteboard_gewist: "whiteboard gewist",
  filter_erbij: "filterwoord erbij", filter_weg: "filterwoord weg", filter_uit: "filterwoord uit",
  filter_aan: "filterwoord weer aan", filter_voorstel_af: "filtervoorstel afgewezen",
  ai_waarschuwing: "AI: waarschuwing", ai_demping: "AI: gedempt", ai_ban: "AI: ban", ai_teruggedraaid: "AI-actie teruggedraaid",
  gastenboek_gewist: "gastenboekbericht gewist", ai_pauze: "AI gepauzeerd", ai_hervat: "AI hervat",
  ai_spelregels: "spelregels AI aangepast", ai_sleutel_gemaakt: "AI-sleutel gemaakt", ai_sleutel_ingetrokken: "AI-sleutel ingetrokken",
};

const AI_WAT = {
  waarschuw: "Gewaarschuwd", demp: "Gedempt", ban: "Ban", melding_afgehandeld: "Melding afgehandeld",
  gastenboek_gewist: "Gastenboekbericht gewist", filtervoorstel: "Filterwoord voorgesteld",
};

function logRegel(r) {
  return [wanneer(r.op), el("span", { class: "tag papier" }, WAT[r.wat] || r.wat),
    r.over || "–",
    [r.minuten ? (r.minuten >= 1440 ? Math.round(r.minuten / 1440) + " dagen" : r.minuten + " min") : "", r.waarom].filter(Boolean).join(" · ") || "",
    r.plek || "", r.door || "automatisch"];
}

// ---------- pagina's ----------

const PAGINAS = {};

PAGINAS.overzicht = async () => {
  const d = await api("overzicht");
  document.getElementById("navmeldingen").hidden = !d.openMeldingen;
  document.getElementById("navmeldingen").textContent = d.openMeldingen;
  const uren = d.onlinePerUur.map((u) => ({ t: tijd(u.uur), v: u.online }));
  const s = d.server;
  return [
    kop("Overzicht", new Date().toLocaleDateString("nl-NL", { weekday: "long", day: "numeric", month: "long" }) + " · wat er nu speelt"),
    el("section", { class: "tegels", "aria-label": "Cijfers" },
      tegel("Online nu", getal(d.online), "in " + getal(d.plekken) + " plekken"),
      tegel("Spelers vandaag", getal(d.spelersVandaag), "met een account", "", "#statistieken"),
      tegel("Nieuwe accounts", getal(d.nieuweAccounts), "vandaag"),
      tegel("Chatregels", getal(d.chatVandaag), "vandaag · " + getal(d.gefilterdVandaag) + " gefilterd", "", "#chats"),
      tegel("Knopen in omloop", getal(d.knopenInOmloop), (d.knopenVandaag >= 0 ? "+" : "") + getal(d.knopenVandaag) + " vandaag", "geel", "#knopen"),
      tegel("Open meldingen", getal(d.openMeldingen), d.openMeldingen ? "wachten op afhandeling" : "niets open", d.openMeldingen ? "roze" : "", "#meldingen")),
    el("div", { class: "rij" },
      venster("Online, laatste 24 uur", "groen", el("div", { class: "binnen" },
        uren.length ? [staven(uren), el("div", { class: "as" }, el("span", {}, uren[0].t), el("span", {}, "nu"))]
          : el("div", { class: "stil" }, "De eerste metingen komen binnen een minuut na de start van de server."))),
      venster("Drukste plekken nu", "blauw", d.drukst.length
        ? el("ul", { class: "lijst" }, d.drukst.map((p) => el("li", {}, el("a", { href: "#chats/" + p.id }, p.naam), el("b", {}, getal(p.bezoekers)))))
        : el("div", { class: "leeg" }, "Niemand online."))),
    el("div", { class: "rij" },
      venster("Net gebeurd", "papier", el("div", { class: "binnen" }, tabel(["Wanneer", "Wat", "Over", "Details", "Waar", "Door"], d.logboek.map(logRegel)))),
      venster("Server", "lucht", s ? el("ul", { class: "lijst" },
        el("li", {}, el("span", {}, "Processor"), el("b", {}, (s.cpu / 10).toFixed(1) + "%")),
        el("li", {}, el("span", {}, "Geheugen"), el("b", {}, getal(Math.round(s.geheugenKb / 1024)) + " MB")),
        el("li", {}, el("span", {}, "Database"), el("b", {}, getal(Math.round(s.databaseKb / 1024)) + " MB")),
        el("li", {}, el("span", {}, "Langste tick"), el("b", {}, (s.tickUs / 1000).toFixed(1) + " ms")),
        el("li", {}, el("span", {}, "Gemeten"), el("b", {}, tijd(s.op))))
        : el("div", { class: "leeg" }, "Nog geen meting."))),
  ];
};

PAGINAS.meldingen = async () => {
  const d = await api("meldingen");
  const lijst = el("div", { class: "binnen" });
  if (!d.meldingen.length) lijst.append(el("div", { class: "stil" }, "Er staan geen meldingen open."));
  for (const m of d.meldingen) {
    const knop = el("button", { class: "b g klein", type: "button" }, "Afgehandeld");
    const kaart = el("div", { class: "sec binnen" },
      el("div", {}, el("span", { class: "tag roze" }, m.reden), " ", el("b", {}, m.over ? spelerLink(m.over) : "–"),
        " gemeld door ", spelerLink(m.door), " in ", m.plek || "een privégesprek", ", ", wanneer(m.op)),
      el("div", { class: "chat" }, m.chat.map((r) => el("div", { class: "regel" }, r))),
      el("div", { class: "knoppen" }, knop));
    knop.addEventListener("click", async () => {
      knop.disabled = true;
      await api("melding", { id: m.id });
      kaart.remove();
    });
    lijst.append(kaart);
  }
  return [kop("Meldingen", "Straks handelt de AI-moderator deze af; tot dan kun je ze hier zelf afhandelen."),
    venster("Open · " + d.meldingen.length, "roze", lijst)];
};

function chatRegel(r) {
  const cls = "regel" + (r.getypt ? " filter" : "") + (r.soort === "fluister" ? " fluister" : "");
  const wat = { zeg: "", roep: "roept: ", denk: "denkt: ", omroep: "omroep: ", fluister: "fluistert tegen " + (r.tegen || "?") + ": " }[r.soort] || "";
  return el("div", { class: cls }, el("span", { class: "t" }, wanneer(r.op)),
    el("span", {}, el("b", {}, spelerLink(r.van)), " ", wat, r.tekst, r.getypt ? el("span", { class: "getypt" }, "getypt: " + r.getypt) : null));
}

PAGINAS.chats = async (arg) => {
  const plekken = (await api("plekken")).plekken;
  const gekozen = arg ? Number(arg) : (plekken[0] && plekken[0].id);
  const zoekveld = el("input", { class: "fld", "aria-label": "Zoek in alle chats", placeholder: "Zoek in alle chats", style: "width:280px;max-width:100%" });
  const uitkomst = el("div", {});
  const zoek = async () => {
    const q = zoekveld.value.trim();
    uitkomst.replaceChildren();
    if (!q) return;
    const d = await api("chat", { zoek: q });
    uitkomst.append(venster(`"${q}" · ${d.regels.length + d.prive.length} treffers`, "geel", el("div", { class: "binnen" },
      el("div", { class: "sec chat" }, d.regels.length ? d.regels.map(chatRegel) : el("div", { class: "leeg" }, "Niet in de plekken.")),
      d.prive.length ? el("div", { class: "sec chat" }, d.prive.map((p) => el("div", { class: "regel" }, el("span", { class: "t" }, wanneer(p.op)),
        el("span", {}, el("b", {}, p.van), " → ", el("a", { href: "#prive/" + encodeURIComponent(p.van) + "/" + encodeURIComponent(p.aan) }, p.aan), ": ", p.tekst)))) : null)));
  };
  zoekveld.addEventListener("keydown", (e) => { if (e.key === "Enter") zoek(); });
  const kiezer = el("div", { class: "kies" }, plekken.length ? plekken.map((p) =>
    el("a", { class: "keuze" + (p.id === gekozen ? " aan" : ""), href: "#chats/" + p.id, style: "text-decoration:none" },
      el("span", { class: "naam" }, el("b", {}, p.naam), el("small", {}, getal(p.regels) + " regels in 24 uur")),
      p.bezoekers ? el("span", { class: "tag groen" }, p.bezoekers) : null))
    : el("div", { class: "stil" }, "Nog geen chat in de laatste 24 uur."));
  const plek = plekken.find((p) => p.id === gekozen);
  const chatbox = el("div", { class: "sec chat" });
  let oudste = null;
  const meer = el("button", { class: "b klein", type: "button" }, "Eerder");
  const laad = async (voor) => {
    if (gekozen === undefined) return;
    const d = await api("chat", { plek: gekozen, voor });
    if (!d.regels.length) { meer.disabled = true; if (!voor) chatbox.append(el("div", { class: "leeg" }, "Nog niets gezegd.")); return; }
    oudste = d.regels[0].id;
    chatbox.prepend(...d.regels.map(chatRegel));
    if (!voor) chatbox.scrollTop = chatbox.scrollHeight;
  };
  meer.addEventListener("click", () => laad(oudste));
  await laad();
  const persoon = el("input", { class: "fld", "aria-label": "Privégesprekken van speler", placeholder: "Naam van een speler" });
  const gesprekken = el("div", {});
  const zoekGesprekken = async () => {
    gesprekken.replaceChildren();
    const naam = persoon.value.trim();
    if (!naam) return;
    try {
      const d = await api("gesprekken", { speler: naam });
      gesprekken.append(d.gesprekken.length ? el("ul", { class: "lijst" }, d.gesprekken.map((g) => el("li", {},
        el("a", { href: "#prive/" + encodeURIComponent(d.speler) + "/" + encodeURIComponent(g.met) }, g.met),
        el("span", { class: "stil" }, getal(g.berichten) + " · " + wanneer(g.laatst)))))
        : el("div", { class: "stil" }, "Geen privégesprekken."));
    } catch (e) { if (!(e instanceof Uitgelogd)) gesprekken.append(el("p", { class: "fout" }, e.message)); }
  };
  persoon.addEventListener("keydown", (e) => { if (e.key === "Enter") zoekGesprekken(); });
  return [
    kop("Chats", "Alle chat in plekken, 30 dagen terug, ook wat het filter tegenhield. Wie een privégesprek opent, staat in het logboek.",
      zoekveld, el("button", { class: "b bl", type: "button", onclick: zoek }, "Zoek overal")),
    uitkomst,
    el("div", { class: "rij" },
      el("div", { style: "flex:1 1 280px;display:flex;flex-direction:column;gap:22px" },
        venster("Plekken", "lucht", kiezer),
        venster("Privé", "paars", el("div", { class: "binnen" }, persoon, el("button", { class: "b klein", type: "button", onclick: zoekGesprekken }, "Toon gesprekken"), gesprekken))),
      el("div", { class: "breed" }, venster(plek ? plek.naam : "Chat", "blauw", el("div", { class: "binnen" }, meer, chatbox,
        el("div", { class: "stil" }, "Roze: het filter haalde iets weg; eronder wat er getypt werd. Schuin: gefluisterd."))))),
  ];
};

PAGINAS.prive = async (arg) => {
  const [a, b] = (arg || "").split("/").map(decodeURIComponent);
  const d = await api("prive", { a, b });
  return [kop("Privégesprek", d.a + " en " + d.b + ". Dat je dit las, staat in het logboek.", el("a", { class: "b", href: "#chats" }, "Terug naar chats")),
    venster(d.a + " · " + d.b, "paars", el("div", { class: "binnen" }, el("div", { class: "sec chat" },
      d.berichten.length ? d.berichten.map((m) => el("div", { class: "regel" }, el("span", { class: "t" }, wanneer(m.op)), el("span", {}, el("b", {}, m.van), " ", m.tekst)))
        : el("div", { class: "leeg" }, "Geen berichten."))))];
};

PAGINAS.knopen = async (arg) => {
  const d = await api("knopen", arg ? { speler: decodeURIComponent(arg) } : {});
  const erbij = d.perSoort.filter((s) => s.som > 0).map((s) => ({ k: s.soort, v: s.som }));
  const eraf = d.perSoort.filter((s) => s.som < 0).map((s) => ({ k: s.soort, v: -s.som }));
  const dagen = d.perDag.map((p) => ({ t: datum(p.dag), v: Math.max(0, p.erbij - p.eraf) }));
  const zoek = el("input", { class: "fld", "aria-label": "Mutaties van speler", placeholder: "Mutaties van speler", value: arg ? decodeURIComponent(arg) : "" });
  zoek.addEventListener("keydown", (e) => { if (e.key === "Enter") location.hash = "#knopen/" + encodeURIComponent(zoek.value.trim()); });
  const totaalErbij = erbij.reduce((a, b) => a + b.v, 0), totaalEraf = eraf.reduce((a, b) => a + b.v, 0);
  return [
    kop("Knopen", "Elke Knoop die erbij komt of eraf gaat, met waarom.", zoek),
    el("section", { class: "tegels" },
      tegel("In omloop", getal(d.omloop), "bij " + getal(d.accounts) + " accounts", "geel"),
      tegel("Erbij vandaag", "+" + getal(totaalErbij), ""),
      tegel("Uitgegeven vandaag", "-" + getal(totaalEraf), ""),
      tegel("Gemiddeld saldo", getal(d.accounts ? Math.round(d.omloop / d.accounts) : 0), "")),
    el("div", { class: "rij" }, venster("Erbij vandaag, per bron", "groen", balken(erbij, "#4AC07A")), venster("Eraf vandaag, per soort", "terra", balken(eraf, "#D85A40"))),
    el("div", { class: "rij" },
      venster("Netto erbij per dag, 14 dagen", "geel", el("div", { class: "binnen" }, dagen.length ? staven(dagen, "#FFD84A") : el("div", { class: "stil" }, "Nog niets."))),
      venster("Opvallend", "roze", el("div", { class: "binnen" }, d.opvallend.length ? d.opvallend.map((o) => el("div", { class: "sec binnen" }, o.tekst)) : el("div", { class: "stil" }, "Niets bijzonders.")))),
    el("div", { class: "rij" },
      venster("Meest gekocht vandaag", "oranje", el("ul", { class: "lijst" }, d.markt.length ? d.markt.map((m) => el("li", {}, el("span", {}, m.spul), el("b", {}, getal(m.aantal)))) : el("li", {}, "Nog niets."))),
      venster("Hoogste saldo", "goud", el("ul", { class: "lijst" }, d.rijkst.map((r) => el("li", {}, spelerLink(r.speler), el("b", {}, getal(r.knopen))))))),
    venster(arg ? "Mutaties van " + decodeURIComponent(arg) : "Alle mutaties", "papier", el("div", { class: "binnen" },
      tabel(["Wanneer", "Speler", "Knopen", "Waarom"], d.mutaties.map((m) => [wanneer(m.op), spelerLink(m.speler),
        el("b", { style: "color:" + (m.delta > 0 ? "#2C7A4F" : m.delta < 0 ? "#A14136" : "inherit") }, (m.delta > 0 ? "+" : "") + getal(m.delta)), m.reden])))),
  ];
};

PAGINAS.statistieken = async (arg) => {
  const dagen = Number(arg) || 30;
  const d = await api("statistieken", { dagen });
  const periode = el("div", { class: "knoppen", role: "group", "aria-label": "Periode" },
    [7, 30, 365].map((n) => el("a", { class: "b" + (n === dagen ? " bl" : ""), href: "#statistieken/" + n }, n === 365 ? "1 jaar" : n + " dagen")));
  const warm = el("div", { class: "warm" });
  const tel = {}; let max = 1;
  for (const [wd, h, n] of d.uren) { tel[wd + "-" + h] = n; max = Math.max(max, n); }
  const tinten = ["#FFFFFF", "#E6F2F7", "#A9D2E3", "#68ABCB", "#3A6AB0"];
  ["ma", "di", "wo", "do", "vr", "za", "zo"].forEach((naam, wd) => {
    warm.append(el("span", {}, naam));
    for (let h = 0; h < 24; h++) {
      const n = tel[wd + "-" + h] || 0;
      warm.append(el("div", { title: `${naam} ${h}:00 · ${n} bezoeken`, style: "background:" + tinten[n ? Math.min(4, 1 + Math.floor((n / max) * 3.99)) : 0] }));
    }
  });
  const lijst = (rijen) => el("ul", { class: "lijst" }, rijen.length ? rijen.map(([k, v]) => el("li", {}, el("span", {}, k), el("b", {}, getal(v)))) : el("li", {}, "Nog niets."));
  const pct = (p) => (p === null ? "–" : p + "%");
  const s = d.server;
  const m = d.metingen;
  return [
    kop("Statistieken", "Uit de eigen database en de server zelf; geen andere dienst.", periode),
    el("div", { class: "rij" },
      el("div", { class: "breed" }, venster("Spelers per dag", "groen", el("div", { class: "binnen" },
        d.spelersPerDag.length ? staven(d.spelersPerDag.map((p) => ({ t: datum(p.dag), v: p.spelers }))) : el("div", { class: "stil" }, "Nog geen gegevens."),
        el("div", { class: "stil" }, "Nieuwe accounts in deze periode: " + getal(d.nieuwPerDag.reduce((a, b) => a + b.nieuw, 0)))))),
      venster("Komen ze terug?", "paars", el("div", { class: "tegels", style: "padding:14px" },
        tegel("Na 1 dag", pct(d.terug.dag2), ""), tegel("Na 7 dagen", pct(d.terug.week), ""), tegel("Na 30 dagen", pct(d.terug.maand), "")))),
    venster("Drukste uren (plekbezoeken)", "blauw", el("div", { class: "binnen" }, warm, el("div", { class: "as", style: "margin-left:30px" }, el("span", {}, "00"), el("span", {}, "06"), el("span", {}, "12"), el("span", {}, "18"), el("span", {}, "23")))),
    el("div", { class: "rij" },
      venster("Plekken", "papier", lijst(d.plekken.map((p) => [p.naam, p.bezoeken]))),
      venster("Spul", "oranje", lijst(d.spul.map((p) => [p.spul, p.aantal]))),
      venster("Gewonnen spellen", "roze", lijst(d.spellen.map((p) => [p.spel, p.gewonnen])))),
    el("div", { class: "rij" },
      el("div", { class: "breed" }, venster("Online per uur, 7 dagen", "lucht", el("div", { class: "binnen" }, m.length ? staven(m.map((u) => ({ t: wanneer(u.uur), v: u.online })), "#8ADCF0") : el("div", { class: "stil" }, "Nog geen metingen.")))),
      venster("Telemetrie", "lucht", el("ul", { class: "lijst" },
        el("li", {}, el("span", {}, "Processor"), el("b", {}, s.cpu === null ? "–" : (s.cpu / 10).toFixed(1) + "%")),
        el("li", {}, el("span", {}, "Geheugen"), el("b", {}, s.geheugenKb === null ? "–" : getal(Math.round(s.geheugenKb / 1024)) + " MB")),
        el("li", {}, el("span", {}, "Database"), el("b", {}, s.databaseKb === null ? "–" : getal(Math.round(s.databaseKb / 1024)) + " MB")),
        el("li", {}, el("span", {}, "Langste tick (48 uur)"), el("b", {}, (s.tickMaxUs / 1000).toFixed(1) + " ms")),
        el("li", {}, el("span", {}, "Meeste berichten per minuut"), el("b", {}, getal(s.berichtenPiek)))))),
  ];
};

PAGINAS.spelers = async (arg) => {
  if (arg) return spelerPagina(decodeURIComponent(arg));
  const zoek = el("input", { class: "fld", "aria-label": "Zoek een speler", placeholder: "Zoek op naam", style: "width:280px;max-width:100%" });
  const uitkomst = el("div", { class: "binnen" });
  const doe = async () => {
    const d = await api("spelers", { zoek: zoek.value });
    uitkomst.replaceChildren(tabel(["Naam", "Sinds", "Status"], d.spelers.map((s) => [spelerLink(s.naam), datum(s.sinds),
      [s.online ? el("span", { class: "tag groen" }, "online") : null, s.geband ? el("span", { class: "tag terra" }, "geband") : null, s.rol === "beheerder" ? el("span", { class: "tag blauw" }, "beheerder") : null]])));
  };
  zoek.addEventListener("keydown", (e) => { if (e.key === "Enter") doe(); });
  await doe();
  return [kop("Spelers", "Zoek op naam. Alles wat je hier doet, komt in het logboek.", zoek, el("button", { class: "b bl", type: "button", onclick: doe }, "Zoek")),
    venster("Spelers", "blauw", uitkomst)];
};

async function spelerPagina(naam) {
  const s = await api("speler", { naam });
  const status = el("div", { class: "knoppen" },
    s.online ? el("span", { class: "tag groen" }, "online") : el("span", { class: "tag grijs" }, "offline"),
    s.gedemptMinuten ? el("span", { class: "tag geel" }, "gedempt · nog " + s.gedemptMinuten + " min") : null,
    s.geband ? el("span", { class: "tag terra" }, "geband tot " + (s.geband > 9e9 ? "altijd" : wanneer(s.geband))) : null,
    s.rol === "beheerder" ? el("span", { class: "tag blauw" }, "beheerder") : null);
  const melding = el("p", { class: "fout", role: "alert" });
  const dagen = el("select", { class: "fld", "aria-label": "Hoe lang" },
    [["1", "1 dag"], ["7", "7 dagen"], ["30", "30 dagen"], ["-1", "altijd"]].map(([v, t]) => el("option", { value: v }, t)));
  const ban = async (n) => {
    if (!confirm(n === 0 ? "Ban van " + s.naam + " opheffen?" : s.naam + " bannen?")) return;
    try { await api("ban", { naam: s.naam, dagen: n }); route(); }
    catch (e) { if (!(e instanceof Uitgelogd)) melding.textContent = e.message; }
  };
  const acties = el("div", { class: "knoppen" },
    el("a", { class: "b bl", href: "#chats" }, "Chats"),
    el("a", { class: "b", href: "#knopen/" + encodeURIComponent(s.naam) }, "Knopen"),
    s.geband ? el("button", { class: "b g", type: "button", onclick: () => ban(0) }, "Ban opheffen")
      : [dagen, el("button", { class: "b t", type: "button", onclick: () => ban(Number(dagen.value)) }, "Ban")]);
  const gesprekken = await api("gesprekken", { speler: s.naam });
  const chat = await api("chat", { speler: s.naam });
  return [
    kop(s.naam, "Sinds " + datum(s.sinds) + " · laatst gezien " + wanneer(s.laatst) + (s.email ? " · e-mail " + s.email : ""), el("a", { class: "b", href: "#spelers" }, "Alle spelers")),
    venster(s.naam, "blauw", el("div", { class: "binnen" }, status, s.zin ? el("div", { class: "stil" }, "“" + s.zin + "”") : null, acties, melding,
      el("div", { class: "tegels" }, tegel("Knopen", getal(s.knopen), ""), tegel("Plekken", getal(s.plekken.length), ""), tegel("Vrienden", getal(s.vrienden), ""),
        tegel("Gemeld", getal(s.meldingenOver.length), "keer"), tegel("Zelf gemeld", getal(s.meldingenDoor), "keer")))),
    el("div", { class: "rij" },
      venster("Meldingen over " + s.naam, "roze", el("div", { class: "binnen" }, tabel(["Wanneer", "Reden", "Door", "Waar", ""],
        s.meldingenOver.map((m) => [wanneer(m.op), m.reden, m.door, m.plek, m.afgehandeld ? "afgehandeld" : el("b", {}, "open")])))),
      venster("Logboek", "papier", el("div", { class: "binnen" }, tabel(["Wanneer", "Wat", "Over", "Details", "Waar", "Door"], s.logboek.map(logRegel))))),
    el("div", { class: "rij" },
      el("div", { class: "breed" }, venster("Chat in plekken", "lucht", el("div", { class: "binnen" }, el("div", { class: "sec chat" }, chat.regels.length ? chat.regels.map(chatRegel) : el("div", { class: "leeg" }, "Niets gezegd in 30 dagen."))))),
      venster("Privégesprekken", "paars", gesprekken.gesprekken.length ? el("ul", { class: "lijst" }, gesprekken.gesprekken.map((g) => el("li", {},
        el("a", { href: "#prive/" + encodeURIComponent(s.naam) + "/" + encodeURIComponent(g.met) }, g.met), el("span", { class: "stil" }, getal(g.berichten)))))
        : el("div", { class: "leeg" }, "Geen."))),
  ];
}

PAGINAS.logboek = async () => {
  const speler = el("input", { class: "fld", "aria-label": "Over speler", placeholder: "Over speler" });
  const door = el("select", { class: "fld", "aria-label": "Door" }, el("option", { value: "" }, "Door iedereen"), el("option", { value: "automatisch" }, "Alleen automatisch"));
  const uitkomst = el("div", { class: "binnen" });
  let oudste = null;
  const regels = [];
  const meer = el("button", { class: "b klein", type: "button" }, "Ouder");
  const laad = async (verder) => {
    if (!verder) { regels.length = 0; oudste = null; }
    const d = await api("logboek", { speler: speler.value, door: door.value, voor: verder ? oudste : undefined });
    regels.push(...d.regels);
    if (d.regels.length) oudste = d.regels[d.regels.length - 1].id;
    meer.hidden = d.regels.length === 0;
    uitkomst.replaceChildren(tabel(["Wanneer", "Wat", "Over", "Details", "Waar", "Door"], regels.map(logRegel)), meer);
  };
  meer.addEventListener("click", () => laad(true));
  speler.addEventListener("keydown", (e) => { if (e.key === "Enter") laad(false); });
  door.addEventListener("change", () => laad(false));
  await laad(false);
  return [kop("Logboek", "Elke stap van beheerders, eigenaars en de automatische moderatie.", speler, door),
    venster("Alle stappen", "papier", uitkomst)];
};

PAGINAS.woordfilter = async () => {
  const d = await api("woordfilter");
  const zet = async (regel, doe) => {
    try { await api("woordfilter/zet", { regel, doe }); route(); }
    catch (e) { if (!(e instanceof Uitgelogd)) melding.textContent = e.message; }
  };
  const melding = el("p", { class: "fout", role: "alert" });

  const nieuw = el("input", { class: "fld", "aria-label": "Nieuw woord", placeholder: "woord, of begin* voor alles wat zo begint" });
  const voegToe = () => { if (nieuw.value.trim()) zet(nieuw.value, "erbij"); };
  nieuw.addEventListener("keydown", (e) => { if (e.key === "Enter") voegToe(); });

  const proef = el("input", { class: "fld", "aria-label": "Probeer een zin", placeholder: "Typ een zin of een naam" });
  const proefUit = el("div", { class: "stil" }, "Hier zie je wat het filter ermee doet. Er wordt niets bewaard.");
  const probeer = async () => {
    const r = await api("woordfilter/test", { tekst: proef.value });
    proefUit.replaceChildren(
      el("div", {}, el("b", {}, "In chat: "), r.gefilterd || "–"),
      el("div", {}, r.treffer ? "Geraakt door: " + r.treffer : "Geen woord geraakt."),
      el("div", {}, r.naam_geweigerd ? "Als naam: geweigerd." : "Als naam: mag."));
  };
  proef.addEventListener("keydown", (e) => { if (e.key === "Enter") probeer(); });

  const voorstellen = d.voorstellen.length ? tabel(["Woord", "Waarom", "Door", "Wanneer", ""], d.voorstellen.map((w) => [
    el("b", {}, w.regel), w.reden || "–", w.door || "–", wanneer(w.op),
    el("span", { class: "knoppen" },
      el("button", { class: "b klein g", type: "button", onclick: () => zet(w.regel, "erbij") }, "Aannemen"),
      el("button", { class: "b klein", type: "button", onclick: () => zet(w.regel, "afwijzen") }, "Afwijzen"))]))
    : el("div", { class: "stil" }, "Geen voorstellen. De AI-moderator zet hier woorden neer die hij vaak ziet.");

  const erbij = tabel(["Woord", "Door", "Wanneer", ""], d.erbij.map((w) => [
    el("b", {}, w.regel), w.door || "–", wanneer(w.op),
    el("button", { class: "b klein", type: "button", onclick: () => zet(w.regel, "weg") }, "Weghalen")]));

  const vast = el("div", { class: "woorden" }, d.vast.map((w) =>
    el("button", { class: "b klein" + (w.aan ? "" : " uitgezet"), type: "button", title: w.aan ? "Klik om uit te zetten" : "Klik om weer aan te zetten",
      "aria-pressed": String(w.aan), onclick: () => zet(w.regel, w.aan ? "uit" : "aan") }, w.regel)));

  return [
    kop("Woordfilter", "Pas het filter aan zonder uitrol. Het werkt meteen voor chat, privéberichten, namen en plekken. Elke wijziging staat in het logboek."),
    melding,
    el("div", { class: "rij" },
      venster("Woord erbij", "groen", el("div", { class: "binnen" }, nieuw,
        el("button", { class: "b g", type: "button", onclick: voegToe }, "Voeg toe"),
        el("div", { class: "stil" }, "Het filter leest hoofdletters, cijfers als letters (k4nk3r) en dubbele letters (kuttt) vanzelf mee."))),
      venster("Probeer het filter", "lucht", el("div", { class: "binnen" }, proef,
        el("button", { class: "b bl", type: "button", onclick: probeer }, "Probeer"), proefUit))),
    venster("Voorstellen", "paars", el("div", { class: "binnen" }, voorstellen)),
    venster("Erbij gezet", "groen", el("div", { class: "binnen" }, erbij)),
    venster("Vaste lijst", "papier", el("div", { class: "binnen" }, vast,
      el("div", { class: "stil" }, "Doorgestreept staat uit. Een * betekent: alles wat zo begint."))),
  ];
};

const STANDEN = [["aan", "Aan"], ["beheerders", "Alleen beheerders"], ["uit", "Uit"]];

PAGINAS.flags = async () => {
  const melding = el("p", { class: "fout", role: "alert" });
  const lijst = el("div", { class: "flags" });
  const toon = (d) => lijst.replaceChildren(...d.flags.map((f) => {
    const keuzes = el("div", { class: "keuzes", role: "radiogroup", "aria-label": f.naam }, STANDEN.map(([stand, label]) =>
      el("button", { class: "b klein" + (f.stand === stand ? (stand === "uit" ? " t" : stand === "aan" ? " g" : " y") : ""), type: "button",
        role: "radio", "aria-checked": String(f.stand === stand),
        onclick: async () => {
          if (f.stand === stand) return;
          try { melding.textContent = ""; toon(await api("flags/zet", { flag: f.flag, stand })); }
          catch (e) { if (!(e instanceof Uitgelogd)) melding.textContent = e.message; }
        } }, label)));
    const wie = f.door ? "Gezet door " + f.door + (f.op ? ", " + wanneer(f.op) : "") : "Nooit veranderd";
    return el("div", { class: "sec flag" },
      el("div", { class: "flagtekst" }, el("b", {}, f.naam),
        f.stand !== f.standaard ? el("span", { class: "tag geel" }, "afwijkend") : null,
        el("div", { class: "stil" }, f.omschrijving),
        el("div", { class: "stil klein" }, wie + " · standaard: " + (STANDEN.find(([s]) => s === f.standaard) || [, f.standaard])[1].toLowerCase())),
      keuzes);
  }));
  toon(await api("flags"));
  return [kop("Flags", "Zet functies aan of uit zonder uitrol. Alleen beheerders: dan proberen jullie het eerst zelf. Het werkt meteen voor iedereen die online is."),
    melding, venster("Functies", "geel", el("div", { class: "binnen" }, lijst))];
};

PAGINAS.ai = async () => {
  const d = await api("ai");
  const melding = el("p", { class: "fout", role: "alert" });
  const doe = async (pad, body, opnieuw = true) => {
    try { melding.textContent = ""; const r = await api(pad, body); if (opnieuw) route(); return r; }
    catch (e) { if (!(e instanceof Uitgelogd)) melding.textContent = e.message; }
  };

  const pauze = el("button", { class: "b " + (d.gepauzeerd ? "g" : "t"), type: "button",
    onclick: () => doe("ai/pauze", { pauze: !d.gepauzeerd }) }, d.gepauzeerd ? "Hervat de AI" : "Pauzeer de AI");

  const mens = d.mens.filter((m) => !m.klaar);
  const binnen = Math.max(0, ...d.sleutels.filter((k) => !k.ingetrokken).map((k) => k.laatst_gebruikt || 0));
  const mensLijst = mens.length ? el("div", { class: "flags" }, mens.map((m) => el("div", { class: "sec flag" },
    el("div", { class: "flagtekst" }, el("b", {}, m.onderwerp), el("div", {}, m.samenvatting),
      el("div", { class: "stil klein" }, wanneer(m.op) + (m.melding ? " · melding " + m.melding : ""))),
    el("button", { class: "b klein g", type: "button", onclick: () => doe("ai/mens/klaar", { id: m.id }) }, "Klaar"))))
    : el("div", { class: "stil" }, "Niets dat op een mens wacht.");

  const acties = tabel(["Wanneer", "Wat", "Wie", "Hoe lang", "Waarom", ""], d.acties.map((a) => [
    wanneer(a.op), el("span", { class: "tag " + (a.ongedaan ? "grijs" : "paars") }, (AI_WAT[a.actie] || a.actie) + (a.ongedaan ? " (teruggedraaid)" : "")),
    a.doel ? spelerLink(a.doel) : (a.detail || (a.melding ? "melding " + a.melding : "–")),
    a.minuten ? (a.minuten >= 1440 ? Math.round(a.minuten / 1440) + " dagen" : a.minuten + " min") : "",
    a.reden + (a.actie === "waarschuw" && a.detail ? " · “" + a.detail + "”" : ""),
    a.terug_te_draaien ? el("button", { class: "b klein", type: "button", onclick: () => doe("ai/terugdraaien", { id: a.id }) }, "Terugdraaien") : ""]));

  const regels = el("textarea", { class: "fld", rows: 12, "aria-label": "Spelregels voor de AI" });
  regels.value = d.spelregels;
  const sleutelUit = el("div");
  const nieuweSleutel = async () => {
    const r = await doe("ai/sleutel", {}, false);
    if (!r) return;
    const veld = el("input", { class: "fld", readonly: true, "aria-label": "Nieuwe sleutel" });
    veld.value = r.sleutel;
    sleutelUit.replaceChildren(el("p", {}, el("b", {}, "Je ziet deze sleutel maar één keer. "),
      "Zet hem als geheim in de omgeving van de geplande taak (PIXELPLEIN_AI_SLEUTEL)."), veld);
    veld.select();
  };
  const sleutels = tabel(["Sleutel", "Gemaakt door", "Wanneer", "Laatst gebruikt", ""], d.sleutels.map((k) => [
    el("code", {}, k.begin + "…"), k.door, wanneer(k.op), k.laatst_gebruikt ? wanneer(k.laatst_gebruikt) : "nog niet",
    k.ingetrokken ? el("span", { class: "tag grijs" }, "ingetrokken")
      : el("button", { class: "b klein t", type: "button", onclick: () => doe("ai/sleutel/intrekken", { id: k.id }) }, "Intrekken")]));

  return [
    kop("AI-moderator", "Een AI handelt meldingen af binnen vaste grenzen: dempen tot een dag, bannen tot 7 dagen, "
      + d.per_uur + " acties per uur, nooit Knopen, spul, rollen of accounts, en nooit beheerders. Alles is terug te zien en (waar het kan) terug te draaien.", pauze),
    melding,
    el("div", { class: "tegels" },
      tegel("Status", d.gepauzeerd ? "Pauze" : "Actief", d.gepauzeerd ? "doet niets tot je hervat" : (binnen ? "laatst binnen " + wanneer(binnen) : "nog nooit binnen geweest"), d.gepauzeerd ? "terra" : "groen"),
      tegel("Acties dit uur", getal(d.dit_uur), "van de " + d.per_uur),
      tegel("Voor een mens", getal(mens.length), mens.length ? "wacht op jullie" : "niets open", mens.length ? "roze" : "")),
    venster("Voor een mens", "roze", el("div", { class: "binnen" }, mensLijst)),
    venster("Wat de AI deed", "paars", el("div", { class: "binnen" }, acties)),
    el("div", { class: "rij" },
      venster("Spelregels", "geel", el("div", { class: "binnen" }, regels,
        el("span", { class: "knoppen" },
          el("button", { class: "b g", type: "button", onclick: () => doe("ai/spelregels", { regels: regels.value }) }, "Bewaar"),
          el("button", { class: "b", type: "button", onclick: () => { regels.value = d.standaard; } }, "Standaard terug")),
        el("div", { class: "stil" }, "De AI leest deze regels bij elke ronde. De grenzen hierboven bewaakt de server zelf, wat hier ook staat."))),
      venster("Sleutels", "papier", el("div", { class: "binnen" }, sleutels,
        el("button", { class: "b bl", type: "button", onclick: nieuweSleutel }, "Nieuwe sleutel"), sleutelUit))),
  ];
};

// ---------- route en inloggen ----------

let bezig = 0;
async function route() {
  if (!token) return;
  const [pagina, ...rest] = (location.hash.slice(1) || "overzicht").split("/");
  const maak = PAGINAS[pagina] || PAGINAS.overzicht;
  for (const a of document.querySelectorAll(".nav")) {
    a.classList.toggle("aan", a.dataset.pagina === (pagina === "prive" ? "chats" : pagina));
    // Op de telefoon staat de rij knoppen opzij; schuif de gekozen in beeld.
    if (a.classList.contains("aan")) a.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  const inhoud = document.getElementById("inhoud");
  const mijn = ++bezig;
  try {
    const delen = await maak(rest.join("/"));
    if (mijn !== bezig) return;
    inhoud.replaceChildren(...delen);
  } catch (e) {
    if (e instanceof Uitgelogd) return;
    inhoud.replaceChildren(el("p", { class: "fout", role: "alert" }, e.message));
  }
}

function toonInloggen(tekst) {
  token = null;
  sessionStorage.removeItem(SLEUTEL);
  document.getElementById("paneel").hidden = true;
  document.getElementById("inloggen").hidden = false;
  document.getElementById("inlogfout").textContent = tekst || "";
}

async function start() {
  if (!token) return toonInloggen();
  try {
    const ik = await api("ik");
    document.getElementById("ikNaam").textContent = ik.naam;
  } catch (e) {
    if (!(e instanceof Uitgelogd)) toonInloggen(e.message);
    return;
  }
  document.getElementById("inloggen").hidden = true;
  document.getElementById("paneel").hidden = false;
  route();
}

document.addEventListener("DOMContentLoaded", () => {
  window.addEventListener("hashchange", route);
  document.getElementById("inlogform").addEventListener("submit", async (e) => {
    e.preventDefault();
    const f = new FormData(e.target);
    const res = await fetch("/api/login", { method: "POST", headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ login: f.get("login"), password: f.get("password") }) });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) { document.getElementById("inlogfout").textContent = data.message || "Inloggen lukte niet."; return; }
    token = data.token;
    sessionStorage.setItem(SLEUTEL, token);
    start();
  });
  document.getElementById("uitloggen").addEventListener("click", async () => {
    await fetch("/api/logout", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ token }) }).catch(() => {});
    toonInloggen("Je bent uitgelogd.");
  });
  start();
});
