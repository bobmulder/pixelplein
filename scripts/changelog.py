#!/usr/bin/env python3
"""Werkt docs/CHANGELOG.md bij met de gemergde PR's die er nog niet in staan.

Per dag (Nederlandse tijd) één kopje, nieuwste dag bovenaan; per PR één
regel in gewone taal. De tekst komt uit een regel in de PR-beschrijving:

    Wat is nieuw: Je kunt nu een gastenboek bijhouden in je plek.

Zonder die regel wordt het de titel van de PR. `Wat is nieuw: -` laat de PR
weg. Begint de tekst met "Achter de schermen:", dan staat hij wel in de
changelog maar niet in het venster "Wat is nieuw" in het spel.

Het script mag vaker draaien: een PR die er al staat (herkend aan "(#nr)"),
slaat het over. Zo vult een volgende uitrol ook de regels aan van een uitrol
die is overgeslagen.

Gebruik: scripts/changelog.py [--pagina's N] [pad naar CHANGELOG.md]
Nodig: gh (ingelogd, of GH_TOKEN) en GITHUB_REPOSITORY of de standaard repo.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from datetime import date, datetime
from zoneinfo import ZoneInfo

REPO = os.environ.get("GITHUB_REPOSITORY", "bobmulder/pixelplein")
TZ = ZoneInfo("Europe/Amsterdam")

MAANDEN = [
    "januari", "februari", "maart", "april", "mei", "juni",
    "juli", "augustus", "september", "oktober", "november", "december",
]
DAGEN = ["Maandag", "Dinsdag", "Woensdag", "Donderdag", "Vrijdag", "Zaterdag", "Zondag"]

KOP = re.compile(r"^## (?:\w+ )?(\d{1,2}) (\w+) (\d{4})\s*$")
NUMMER = re.compile(r"\(#(\d+)\)\s*$")
WAT_IS_NIEUW = re.compile(r"^\s*\**wat is nieuw\**\s*:\**\s*(.+?)\s*$", re.IGNORECASE | re.MULTILINE)

VOORWOORD = """# Wat is er nieuw in Pixelplein

Hier staat wat er op welke dag is uitgebracht. Elke regel is één update die op de testserver (https://pixelplein.madebybob.dev) is gezet, nieuwste bovenaan. Regels die beginnen met *Achter de schermen* veranderen niets aan het spel zelf, maar wel aan hoe het gebouwd, beveiligd of uitgerold wordt.

Deze lijst wordt bij elke uitrol vanzelf aangevuld (zie `scripts/changelog.py`). In het spel staat hetzelfde onder de knop **Wat is nieuw** rechtsboven.
"""


def kop(d: date) -> str:
    return f"## {DAGEN[d.weekday()]} {d.day} {MAANDEN[d.month - 1]} {d.year}"


def lees(pad: str) -> tuple[str, dict[date, list[str]]]:
    """Het voorwoord en de regels per dag."""
    if not os.path.exists(pad):
        return VOORWOORD, {}
    voorwoord: list[str] = []
    dagen: dict[date, list[str]] = {}
    huidig: list[str] | None = None
    with open(pad, encoding="utf-8") as f:
        for regel in f.read().splitlines():
            m = KOP.match(regel)
            if m and m.group(2).lower() in MAANDEN:
                d = date(int(m.group(3)), MAANDEN.index(m.group(2).lower()) + 1, int(m.group(1)))
                huidig = dagen.setdefault(d, [])
            elif huidig is None:
                voorwoord.append(regel)
            elif regel.strip():
                huidig.append(regel)
    return "\n".join(voorwoord).strip() + "\n", dagen


def schrijf(pad: str, voorwoord: str, dagen: dict[date, list[str]]) -> None:
    delen = [voorwoord.rstrip() + "\n"]
    for d in sorted(dagen, reverse=True):
        delen.append(kop(d) + "\n\n" + "\n".join(dagen[d]) + "\n")
    with open(pad, "w", encoding="utf-8") as f:
        f.write("\n".join(delen))


def tekst_van(pr: dict) -> str | None:
    """De regel voor deze PR, of None als hij weg moet blijven."""
    m = WAT_IS_NIEUW.search(pr.get("body") or "")
    tekst = m.group(1).strip().strip("*").strip() if m else pr["title"].strip()
    if tekst in ("-", "—", "geen", "Geen"):
        return None
    tekst = NUMMER.sub("", tekst).strip()
    return tekst[:1].upper() + tekst[1:]


def gemergde_prs(paginas: int) -> list[dict]:
    prs: list[dict] = []
    for pagina in range(1, paginas + 1):
        uit = subprocess.run(
            [
                "gh", "api",
                f"repos/{REPO}/pulls?state=closed&base=main&sort=updated&direction=desc"
                f"&per_page=100&page={pagina}",
            ],
            check=True, capture_output=True, text=True,
        ).stdout
        deel = json.loads(uit)
        prs += [p for p in deel if p.get("merged_at")]
        if len(deel) < 100:
            break
    return prs


def main() -> int:
    args = sys.argv[1:]
    paginas = 1
    if args and args[0].startswith("--pagina"):
        paginas = int(args[1])
        args = args[2:]
    pad = args[0] if args else "docs/CHANGELOG.md"

    voorwoord, dagen = lees(pad)
    al_er = {
        int(m.group(1))
        for regels in dagen.values()
        for r in regels
        if (m := NUMMER.search(r))
    }
    nieuw = [p for p in gemergde_prs(paginas) if p["number"] not in al_er]
    # Oudste eerst, zodat de nieuwste bovenaan zijn dag komt.
    nieuw.sort(key=lambda p: p["merged_at"])
    toegevoegd = 0
    for pr in nieuw:
        tekst = tekst_van(pr)
        if tekst is None:
            continue
        gemerged = datetime.fromisoformat(pr["merged_at"].replace("Z", "+00:00")).astimezone(TZ)
        dagen.setdefault(gemerged.date(), []).insert(0, f"- {tekst} (#{pr['number']})")
        toegevoegd += 1
    if toegevoegd:
        schrijf(pad, voorwoord, dagen)
    print(f"{toegevoegd} regel(s) toegevoegd aan {pad}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
