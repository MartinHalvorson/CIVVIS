#!/usr/bin/env python3
"""No page reads a field its engine does not send.

A frame of the browser's engine leaves out what no page reads of a unit and
of a city (`no_page_reads` in src/obs.rs): 74 of a turn's 513 KB, nearly all of
it zeros. A page that starts to read one would find `undefined` there, on
civvis.ai only, and nothing would say so.

The Rust suite holds the list to what is really left out. It does not run for
a change to a page, so the pages are held to the list here.
"""
from __future__ import annotations

import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent


def unsent(source: str) -> list[str]:
    """The names in `UNSENT`, as src/server/tests.rs lists them."""
    listed = re.search(r"const UNSENT: \[&str; (\d+)\] = \[(.*?)\];", source, re.S)
    assert listed, "src/server/tests.rs has no list UNSENT"
    names = re.findall(r'"(\w+)"', listed[2])
    assert len(names) == int(listed[1]), "the list UNSENT was not read whole"
    return names


def read_by(text: str, names: list[str]) -> set[str]:
    return set(names) & set(re.findall(r"\w+", text))


class WhatIsNotSent(unittest.TestCase):
    def test_no_page_reads_it(self) -> None:
        names = unsent((ROOT / "src/server/tests.rs").read_text(encoding="utf-8"))
        self.assertGreater(len(names), 20)
        pages = [page for folder, find in ((ROOT / "web", "rglob"), (ROOT / "beta", "glob"))
                 for kind in ("*.js", "*.html") for page in getattr(folder, find)(kind)]
        self.assertGreater(len(pages), 30)
        for page in pages:
            found = read_by(page.read_text(encoding="utf-8"), names)
            self.assertFalse(
                found, f"{page.relative_to(ROOT)} reads {sorted(found)}, which the browser's engine leaves "
                "out: take it from the `no_page_reads` fields in src/obs.rs and src/game.rs, and from UNSENT")

    def test_a_page_that_reads_one_is_found(self) -> None:
        names = ["can_strike", "free_upkeep"]
        self.assertEqual(read_by("if (city.can_strike) aim(city);", names), {"can_strike"})
        self.assertEqual(read_by("const {free_upkeep: free} = unit", names), {"free_upkeep"})
        self.assertEqual(read_by("city.can_strike_twice", names), set())


if __name__ == "__main__":
    unittest.main()
