"""`Player::is_major` is the one test for a full civilization.

A city-state, the Barbarians and the Free Cities sit at the same table as the
civilizations, so "is this a real opponent?" is asked all over the engine and
the AI. It was spelled out flag by flag 657 times, some naming two flags and
some three, until #9363. This keeps the next copy out: it reads the source,
and compiles nothing.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

FLAG = r"is_(?:minor|barbarian|free_city)\b"
SEAT = r"[A-Za-z_]\w*(?:\.\w+|\[[^\[\]]+\]|\([^()]*\))*?"
#: `!p.is_minor && !p.is_barbarian`, in any order, and with or without the third flag.
MAJOR = re.compile(rf"!(?P<seat>{SEAT})\.{FLAG}(?:\s*&&\s*!(?P=seat)\.{FLAG})+")
#: `p.is_minor || p.is_barbarian`, the same question asked the other way round.
NOT_MAJOR = re.compile(rf"(?<![\w.\])!])(?P<seat>{SEAT})\.{FLAG}(?:\s*\|\|\s*(?P=seat)\.{FLAG})+")

#: The definition itself in `src/game.rs`, and copies close to lines that open
#: pull requests were editing on 2026-12-24. A file may have fewer, never more.
ALLOWED = {
    "src/ai/advanced/adaptive_early_victory.rs": 1,
    "src/ai/advanced/contact_fleet.rs": 1,
    "src/ai/advanced/diplomacy.rs": 2,
    "src/ai/advanced/government_ladder.rs": 1,
    "src/ai/advanced/passage_waits_past_the_opening.rs": 1,
    "src/ai/advanced/production_values.rs": 1,
    "src/ai/advanced/research.rs": 2,
    "src/ai/advanced/science_road_builds.rs": 1,
    "src/ai/advanced/units/native_apostle_foothold/coverage.rs": 1,
    "src/ai/advanced/units/native_apostle_foothold.rs": 1,
    "src/ai/barbarians.rs": 1,
    "src/ai/player.rs": 1,
    "src/bin/decision_corpus.rs": 1,
    "src/bin/gene_screen.rs": 2,
    "src/game/actions/diplomacy.rs": 2,
    "src/game/actions/legal.rs": 1,
    "src/game/barbarians.rs": 3,
    "src/game/city.rs": 1,
    "src/game/espionage.rs": 1,
    "src/game/movement.rs": 1,
    "src/game/trade_routes.rs": 1,
    "src/game.rs": 7,
}


def spelled_out(text: str) -> list[int]:
    """The lines of `text` where the test for a full civilization is spelled out."""
    lines = []
    for pattern in (MAJOR, NOT_MAJOR):
        for match in pattern.finditer(text):
            before = text[text.rfind("\n", 0, match.start()) + 1:match.start()]
            if {"is_minor", "is_barbarian"} <= set(re.findall(FLAG, match[0])) and "//" not in before:
                lines.append(text.count("\n", 0, match.start()) + 1)
    return sorted(lines)


class OneMajorTest(unittest.TestCase):
    def test_every_spelling_is_seen_and_nothing_else(self):
        for spelled in ("!p.is_minor && !p.is_barbarian",
                        "!p.is_barbarian\n    && !p.is_minor\n    && !p.is_free_city",
                        "g.players[pid].is_minor || g.players[pid].is_barbarian"):
            with self.subTest(spelled=spelled):
                self.assertEqual(spelled_out(f"let a =\n{spelled};"), [2])
        for other in ("p.is_minor && !p.is_barbarian",  # a city-state
                      "!p.is_barbarian && !p.is_free_city",  # a city-state or a civilization
                      "!a.is_minor && !b.is_barbarian",  # two players
                      "// !p.is_minor && !p.is_barbarian",
                      "p.is_major()"):
            with self.subTest(other=other):
                self.assertEqual(spelled_out(f"let a =\n{other};"), [])

    def test_the_source_asks_is_major(self):
        for path in sorted((REPO / "src").rglob("*.rs")):
            name = path.relative_to(REPO).as_posix()
            found = spelled_out(path.read_text(encoding="utf-8"))
            if len(found) > ALLOWED.get(name, 0):
                with self.subTest(file=name):
                    self.fail(f"{name}, line {', '.join(map(str, found))}: write `player.is_major()` "
                              "in place of the flags (`Player::is_major`, `src/game.rs`)")


if __name__ == "__main__":
    unittest.main()
