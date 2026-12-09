#!/usr/bin/env python3
"""Maakt de meubelcatalogus: een pagina met al het spul, de kleding en de
huisdieren van Pixelplein, getekend met de code van het spel zelf.

    python3 scripts/catalogus.py            # bouwt alles opnieuw
    python3 scripts/catalogus.py --json x   # gebruikt een al gemaakte x.json

Stap 1 draait `cargo run --example catalogus` (crates/client/examples/
catalogus.rs): die tekent elk ding in elke kleur, draairichting en stand en
schrijft de pixels met de gegevens naar JSON. Stap 2 (dit script) legt de
plaatjes op een paar grote PNG-vellen en schrijft target/catalogus/ vol:
index.html (uit scripts/catalogus/index.html), data.json en vel-*.png.
Die map is de artifact; zie AGENTS.md hoe je hem opnieuw publiceert.

Alleen de standaardbibliotheek van Python.
"""

import argparse
import json
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
UIT = ROOT / "target" / "catalogus"
VEL_BREED = 2048
VEL_HOOG = 2048
TUSSEN = 1


def png(breed: int, hoog: int, rgba: bytearray) -> bytes:
    rij = breed * 4
    raw = b"".join(b"\x00" + bytes(rgba[y * rij:(y + 1) * rij]) for y in range(hoog))

    def blok(soort: bytes, data: bytes) -> bytes:
        return (struct.pack(">I", len(data)) + soort + data
                + struct.pack(">I", zlib.crc32(soort + data) & 0xFFFFFFFF))

    kop = struct.pack(">IIBBBBB", breed, hoog, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + blok(b"IHDR", kop)
            + blok(b"IDAT", zlib.compress(raw, 9)) + blok(b"IEND", b""))


class Vellen:
    """Legt plaatjes op rijen (planken) in vellen van VEL_BREED breed."""

    def __init__(self):
        self.vellen = []  # (pixels, gebruikte hoogte)
        self.x = self.y = self.plank = 0
        self.nieuw()
        self.gezien = {}

    def nieuw(self):
        self.vellen.append(bytearray(VEL_BREED * VEL_HOOG * 4))
        self.x = self.y = self.plank = 0

    def leg(self, w: int, h: int, hexdata: str):
        """Zet een plaatje neer; geeft [vel, x, y]. Gelijke plaatjes delen een plek."""
        if hexdata in self.gezien:
            return self.gezien[hexdata]
        if self.x + w > VEL_BREED:
            self.x, self.y, self.plank = 0, self.y + self.plank + TUSSEN, 0
        if self.y + h > VEL_HOOG:
            self.nieuw()
        vel = self.vellen[-1]
        data = bytes.fromhex(hexdata)
        for r in range(h):
            begin = ((self.y + r) * VEL_BREED + self.x) * 4
            vel[begin:begin + w * 4] = data[r * w * 4:(r + 1) * w * 4]
        plek = [len(self.vellen) - 1, self.x, self.y]
        self.gezien[hexdata] = plek
        self.x += w + TUSSEN
        self.plank = max(self.plank, h)
        return plek

    def vervang(self, reeks, vellen):
        """Vervangt in een geschilderde reeks de pixels door plekken op een vel."""
        if not reeks or not reeks.get("w"):
            return reeks
        reeks["beelden"] = [vellen.leg(reeks["w"], reeks["h"], b) for b in reeks["beelden"]]
        return reeks

    def schrijf(self, map_: Path) -> list:
        namen = []
        for i, vel in enumerate(self.vellen):
            hoog = VEL_HOOG if i < len(self.vellen) - 1 else self.y + self.plank + TUSSEN
            naam = f"vel-{i}.png"
            (map_ / naam).write_bytes(png(VEL_BREED, hoog, vel[:hoog * VEL_BREED * 4]))
            namen.append({"naam": naam, "w": VEL_BREED, "h": hoog})
        return namen


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--json", help="een al gemaakte uitvoer van het voorbeeld")
    args = ap.parse_args()
    UIT.mkdir(parents=True, exist_ok=True)
    bron = Path(args.json) if args.json else UIT / "ruw.json"
    if not args.json:
        subprocess.run(["cargo", "run", "-q", "-p", "pixelplein-client", "--example",
                        "catalogus", "--", str(bron)], cwd=ROOT, check=True)
    data = json.loads(bron.read_text())
    vellen = Vellen()
    for groep in ("spul", "kleding", "dieren"):
        for ding in data[groep]:
            ding["kleuren"] = [vellen.vervang(k, vellen) for k in ding["kleuren"]]
            if ding.get("standen"):
                vellen.vervang(ding["standen"], vellen)
    for oud in UIT.glob("vel-*.png"):
        oud.unlink()
    data["vellen"] = vellen.schrijf(UIT)
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT,
                            capture_output=True, text=True).stdout.strip()
    datum = subprocess.run(["git", "log", "-1", "--format=%cs"], cwd=ROOT,
                           capture_output=True, text=True).stdout.strip()
    data["bron"] = {"commit": commit, "datum": datum}
    (UIT / "data.json").write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")))
    shutil.copy(ROOT / "scripts" / "catalogus" / "index.html", UIT / "index.html")
    if not args.json and bron.exists():
        bron.unlink()
    totaal = sum(len(d["kleuren"]) for g in ("spul", "kleding", "dieren") for d in data[g])
    print(f"{len(data['spul'])} spul, {len(data['kleding'])} kleding, {len(data['dieren'])} dieren, "
          f"{totaal} kleurreeksen op {len(data['vellen'])} vel(len) in {UIT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
