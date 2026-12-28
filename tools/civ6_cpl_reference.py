#!/usr/bin/env python3
"""Check a Premier League Season 6 plain-text export against the reviewed rulebook.

Only the public document ID, revision, headings and digests are kept.
No network traffic unless explicitly asked to read the current export.
"""

import argparse
import hashlib
from http.client import HTTPException
import json
from pathlib import Path
import unicodedata
from urllib.request import urlopen

DOCUMENT = "https://docs.google.com/document/d/1G4CEnAM3qLMDKWBM_rNCj13OM_JgxmLDoYFZbcNdoVM/"
REVISION = "2026-10-02"
LIMIT = 1_000_000
SECTIONS = {
    "CPL Civ Premier League": "0bbe8b21f1066e859b1d024b9c34d6f6691d166065dbbb13b4ea29f303f5ff6d",
    "Team Rosters": "ddc32629bc967a945219eeff3aa3d7ddebd637e0aa70dfd221dea58ce00951ec",
    "Mods": "8a518607a8b265f4f8a210036d12e780083b74e1b56121a4b74f987095484e93",
    "Scheduling and Starting a Game": "7979af533e66550c20dae10143621f8d85ba0a9f03fe46bf03fc5eb10994b83f",
    "Creating the lobby": "8d9262fef8aa21b82e580c7eb62e98a67354b432bdc3c9b32ba8878bfa8ceacd",
    "Game settings": "2065449f2a82cad147d96c241ab0f6b420c1a552545ac66e37d8afa4a735430a",
    "Joining the lobby": "87107d3a391477ac91229da25e5a3259a1826d5ad429ff18017aac9b726d5c9c",
    "Map Pool, Bans, Draft": "842186f0c9f28a57ea70a865cf8e6810b280ee4d2bcd5b1ed1afb08295289b5b",
    "Technical remap": "438c2c9af4dc39a0baccab1a52db35de53706e5786dc4cea797824861dc302c9",
    "Remaps": "44724f9b401171542d38dfb20a491583243216713c3b8ded824cb2e06800f7a7",
    "City, religion, or player names": "e6cf370a6a838a383a7a27aea3ef5cc4668ee9daa6334807c902665b9815d39a",
    "Technical Issues": "071d8344243c85cc34c56b69990c5cdbd7214463ddd50dc96be2d3e84b1d9801",
    "Game Reporting": "875c34d51195dffa45c5cb27cc6f070a95271e322614b36f5a52bf8ff69f8806",
    "Banned Exploits": "a33a4196604f52daaef382b4752e1432130aed2dbac6137defe9de8b6b223119",
    "Allowed Exploits": "b4e9dbdee84afaec2bbf9d4e7c1b19a2e8641dd0d15a3f461e40945c9cbcbcaf",
    "Casters": "b7347a5f1488d4c14613df4511163fb76cc0db49113a432133b8ada356258eb6",
    "Penalties": "9f828a4f14eeb6f6fc61cf528e1dbfcc161d5727bda8f7ffebb92c8e8e888c56",
    "CPL CWC Qualification Tournament": "d3cbb57dc7495c0bc2ab6ff444e4443ebc8bd1a1fb434bd2ff221cd3c855ff6b"
}


def summarize(raw: bytes) -> dict[str, str]:
    """Ignore layout differences. Every word belongs to one section."""
    if not raw or len(raw) > LIMIT:
        raise ValueError("empty or oversized Premier export")
    text = unicodedata.normalize("NFC", raw.decode("utf-8-sig"))
    paragraphs = [" ".join(line.split()) for line in text.splitlines() if line.strip()]
    headings = set(SECTIONS)
    order = [line for line in paragraphs if line in headings]
    if order != list(SECTIONS) or paragraphs[0] != order[0]:
        raise ValueError("unrecognized or reordered Premier headings. Check the plain-text export and season")
    locations = [i for i, line in enumerate(paragraphs) if line in headings] + [len(paragraphs)]
    return {name: hashlib.sha256(" ".join(paragraphs[a:b]).encode()).hexdigest()
            for name, a, b in zip(order, locations, locations[1:])}


def check(source: str | None) -> dict:
    if source is None:
        return {"checked": False}
    online = source == "current"
    if online:
        try:
            with urlopen(DOCUMENT + "export?format=txt", timeout=25) as response:
                raw = response.read(LIMIT + 1)
        except HTTPException as error:
            raise ValueError("incomplete Premier export") from error
    else:
        with Path(source).open("rb") as stream:
            raw = stream.read(LIMIT + 1)
    found = summarize(raw)
    changes = [name for name, value in found.items() if SECTIONS[name] != value]
    if changes:
        raise ValueError("Premier rulebook changed in " + ", ".join(changes)
                         + ". Review the rule changes before qualifying")
    return dict(checked=True, document=DOCUMENT, revision=REVISION, sections=len(found),
                source="current" if online else "file", export_sha256=hashlib.sha256(raw).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="path to a plain-text export or 'current' to fetch the public document")
    args = parser.parse_args()
    try:
        print(json.dumps(check(args.source), sort_keys=True))
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
