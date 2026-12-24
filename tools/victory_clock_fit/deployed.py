#!/usr/bin/env python3
"""Which fitted clock table is the deployed site showing?

    deployed.py [COMMIT ...]

For the public lane (/) and the test lane (/test/) of the site: the commit its `build.json`
names, and for this checkout's table and the table at each COMMIT, how many of the table's
model constants the engine served there (`civvis.wasm`) holds. A model's bias is written
into the engine's data as a 64-bit float, so a table is in an engine only if it was compiled
into it. Two tables can share constants (a refit of one fit leaves the other's models as they
were), so the count is given twice: of all the table's constants, and of those no other
table named here has.

A lane shows a table once every one of that table's constants is in its engine.
"""
import json
import os
import re
import struct
import subprocess
import sys
import urllib.request

ORIGIN = "https://civvis.pages.dev/"
LANES = ("", "test/")
REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TABLE = "src/ai/advanced/victory_portfolio/clock_model.rs"


def biases(table):
    """Every fitted model's bias in a table's source; an unfitted regime's is zero."""
    return [float(value) for value in re.findall(r"^\s+bias: (-?[0-9.e-]+),", table, re.M)
            if float(value) != 0.0]


def own(tables):
    """Each table's constants that no other table of `tables` (name -> source) has."""
    found = {name: biases(text) for name, text in tables.items()}
    return {name: [value for value in values
                   if not any(value in other for key, other in found.items() if key != name)]
            for name, values in found.items()}


def held(engine, constants):
    """How many of `constants` the engine's bytes hold."""
    return sum(struct.pack("<d", value) in engine for value in constants)


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0 (site check)"})
    with urllib.request.urlopen(request, timeout=120) as handle:
        return handle.read()


def main():
    with open(os.path.join(REPO, TABLE)) as handle:
        tables = {"this checkout": handle.read()}
    for commit in sys.argv[1:]:
        tables[commit] = subprocess.run(["git", "-C", REPO, "show", f"{commit}:{TABLE}"],
                                        capture_output=True, text=True, check=True).stdout
    apart = own(tables)
    for lane in LANES:
        commit = json.loads(fetch(ORIGIN + lane + "build.json"))["commit"]
        engine = fetch(ORIGIN + lane + "civvis.wasm")
        print(f"/{lane} serves {commit[:10]}")
        for name, text in tables.items():
            every = biases(text)
            print(f"   {name}: {held(engine, every)} of its {len(every)} model constants are in the "
                  f"engine ({held(engine, apart[name])} of the {len(apart[name])} it alone has)")


if __name__ == "__main__":
    main()
