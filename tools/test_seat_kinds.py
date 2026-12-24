"""`Player::is_major` and `Player::is_city_state` say what kind of seat a player has.

A city-state, the Barbarians and the Free Cities sit at the same table as the
civilizations, so "is this a real opponent?" and "is this a city-state?" are
asked all over the engine and the AI. They were spelled out flag by flag more
than 800 times, in several orders, some naming two flags and some three, until
#9363. This keeps the next copy out: it reads the source, and compiles nothing.

A pull request answers for the files it changes. Two that were green apart can
still leave an old copy on `main` together (#9397 and #9371, a minute apart),
and a check of the whole tree then failed every other pull request over a line
none of them had touched. The run on `main` reads everything, and so does a
pull request that changes this file.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path
from unittest import mock

import _common

REPO = Path(__file__).resolve().parent.parent

SEAT = r"[A-Za-z_]\w*(?:\.\w+|\[[^\[\]]+\]|\([^()]*\))*?"
FLAG = re.compile(r"(!?)(?P<seat>%s)\.is_(minor|barbarian|free_city)\b" % SEAT)
#: Two or three flags of one seat, joined by `&&` or by `||`.
RUNS = [re.compile(rf"(?<![\w.\])!])!?(?P<seat>{SEAT})\.is_(?:minor|barbarian|free_city)\b"
                   rf"(?:\s*{joint}\s*!?(?P=seat)\.is_(?:minor|barbarian|free_city)\b)+")
        for joint in ("&&", r"\|\|")]

#: Copies close to lines that open pull requests were editing on 2026-12-24,
#: and the definitions in `src/game.rs`. A file may have fewer, never more.
ALLOWED = {
    "is_major": {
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
        "src/bin/gene_screen.rs": 1,
        "src/game/actions/diplomacy.rs": 2,
        "src/game/actions/legal.rs": 1,
        "src/game/barbarians.rs": 3,
        "src/game/city.rs": 1,
        "src/game/espionage.rs": 1,
        "src/game/movement.rs": 1,
        "src/game/trade_routes.rs": 1,
        "src/game.rs": 7,
    },
    "is_city_state": {
        "src/ai/advanced/city_state_quests.rs": 3,
        "src/ai/naval.rs": 1,
        "src/ai/unit_turn.rs": 1,
        "src/game/city.rs": 1,
        "src/game/city_states.rs": 2,
        "src/game/quests.rs": 2,
        "src/game/visibility.rs": 3,
        "src/game/vision_memo.rs": 1,
        "src/game.rs": 3,
    },
}


def spelled_out(text: str) -> dict[str, list[int]]:
    """The lines of `text` that spell out a test, by the method that replaces it."""
    lines: dict[str, list[int]] = {"is_major": [], "is_city_state": []}
    for run in RUNS:
        for match in run.finditer(text):
            # `!a || !b` is `a && b` the other way round, so read it as that.
            flipped = "||" in match[0]
            flags = {flag: (sign == "") != flipped for sign, _, flag in FLAG.findall(match[0])}
            comment = "//" in text[text.rfind("\n", 0, match.start()) + 1:match.start()]
            if comment or flags.get("barbarian") is not False or flags.get("free_city"):
                continue
            if "minor" in flags:
                method = "is_city_state" if flags["minor"] else "is_major"
                lines[method].append(text.count("\n", 0, match.start()) + 1)
    return {method: sorted(found) for method, found in lines.items()}


def answered_for() -> list[Path]:
    """The source files this run holds to the rule."""
    files = sorted((REPO / "src").rglob("*.rs"))
    changed = _common.pull_request_files()
    if changed is None or Path(__file__).resolve().relative_to(REPO).as_posix() in changed:
        return files
    return [path for path in files if path.relative_to(REPO).as_posix() in changed]


class SeatKindTest(unittest.TestCase):
    def test_every_spelling_is_seen_and_nothing_else(self):
        for method, spellings in {
            "is_major": ("!p.is_minor && !p.is_barbarian",
                         "!p.is_barbarian\n    && !p.is_minor\n    && !p.is_free_city",
                         "g.players[pid].is_minor || g.players[pid].is_barbarian"),
            "is_city_state": ("p.is_minor && !p.is_barbarian",
                              "!g.players[pid].is_barbarian && g.players[pid].is_minor",
                              "p.is_minor\n    && !p.is_barbarian\n    && !p.is_free_city",
                              "!p.is_minor || p.is_barbarian"),
        }.items():
            for spelled in spellings:
                with self.subTest(spelled=spelled):
                    found = spelled_out(f"let a =\n{spelled};")
                    self.assertEqual(found.pop(method), [2])
                    self.assertEqual(list(found.values()), [[]])
        for other in ("!p.is_barbarian && !p.is_free_city",  # a city-state or a civilization
                      "p.is_minor && p.is_barbarian",
                      "p.is_minor && !p.is_free_city",  # a city-state or the Barbarians
                      "!a.is_minor && !b.is_barbarian",  # two players
                      "// !p.is_minor && !p.is_barbarian",
                      "p.is_major() || p.is_city_state()"):
            with self.subTest(other=other):
                self.assertEqual(list(spelled_out(f"let a =\n{other};").values()), [[], []])

    def test_a_pull_request_answers_for_the_files_it_changes(self):
        def held(changed):
            with mock.patch.object(_common, "pull_request_files", return_value=changed):
                return [path.relative_to(REPO).as_posix() for path in answered_for()]

        everything = held(None)
        self.assertGreater(len(everything), 100)
        self.assertEqual(held({"src/game.rs", "docs/AGES.md"}), ["src/game.rs"])
        self.assertEqual(held(set()), [])
        self.assertEqual(held({"tools/test_seat_kinds.py"}), everything)

    def test_the_source_asks_the_player(self):
        for path in answered_for():
            name = path.relative_to(REPO).as_posix()
            for method, found in spelled_out(path.read_text(encoding="utf-8")).items():
                if len(found) > ALLOWED[method].get(name, 0):
                    with self.subTest(file=name, method=method):
                        self.fail(f"{name}, line {', '.join(map(str, found))}: write `player.{method}()` "
                                  f"in place of the flags (`Player::{method}`, `src/game.rs`)")


if __name__ == "__main__":
    unittest.main()
