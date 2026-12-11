#!/usr/bin/env python3
"""The "LLMs as human players" checkbox and its Future work TODO go together.

Operator, 2026-12-10: "we should allow for LLMs to act as "human players
too" - credit to deepminder (i think?) for the work there. we can have a
checkbox and a Future Work TODO".

The feature is not built yet. The New game panel shows the checkbox
`#llmplayers`, disabled and marked Later, and `docs/ROADMAP.md`'s Future work
section has the TODO for it. This test keeps the two in step: the box stays
disabled while the TODO is unticked, and the day the feature ships the box
is enabled and the TODO ticked in the same change.
"""
from __future__ import annotations

import re
import unittest
from html.parser import HTMLParser
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
INDEX = REPO / "web" / "index.html"
ROADMAP = REPO / "docs" / "ROADMAP.md"
TODO = re.compile(r"^- \[(?P<done>[ x])\] \*\*TODO: LLMs as human players\.\*\*", re.M)


class LabelOf(HTMLParser):
    """Finds the `<label>` that wraps the input with the given id."""

    def __init__(self, wanted: str) -> None:
        super().__init__(convert_charrefs=True)
        self.wanted = wanted
        self.labels: list[dict] = []
        self.found: dict | None = None

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag == "label":
            self.labels.append({"attrs": attrs, "text": [], "input": None})
        elif tag == "input" and attrs.get("id") == self.wanted:
            if self.labels:
                self.labels[-1]["input"] = attrs

    def handle_data(self, data):
        for label in self.labels:
            label["text"].append(data)

    def handle_endtag(self, tag):
        if tag == "label" and self.labels:
            label = self.labels.pop()
            if label["input"] is not None and self.found is None:
                self.found = label


def llm_players_label() -> dict | None:
    parser = LabelOf("llmplayers")
    parser.feed(INDEX.read_text(encoding="utf-8"))
    return parser.found


class LlmPlayersTest(unittest.TestCase):
    def test_the_checkbox_is_on_the_new_game_panel(self):
        html = INDEX.read_text(encoding="utf-8")
        panel = html.index('<div id="newgame-options">')
        self.assertGreater(html.index('id="llmplayers"'), panel)
        label = llm_players_label()
        self.assertIsNotNone(label, "#llmplayers is not inside a <label>")
        self.assertEqual(label["input"].get("type"), "checkbox")
        text = " ".join("".join(label["text"]).split())
        self.assertIn("LLMs as human players", text)
        self.assertIn("credit: DeepMind", text)

    def test_the_roadmap_has_the_todo_with_its_credit(self):
        roadmap = ROADMAP.read_text(encoding="utf-8")
        self.assertIn("\n## Future work\n", roadmap)
        future = roadmap.split("\n## Future work\n", 1)[1].split("\n## ", 1)[0]
        found = TODO.search(future)
        self.assertIsNotNone(found, "the Future work TODO for LLMs as human players is missing")
        self.assertIn("`#llmplayers`", future)
        self.assertIn("DeepMind", future)

    def test_the_checkbox_is_disabled_exactly_while_the_todo_is_open(self):
        label = llm_players_label()
        found = TODO.search(ROADMAP.read_text(encoding="utf-8"))
        self.assertIsNotNone(label)
        self.assertIsNotNone(found)
        open_todo = found.group("done") == " "
        disabled = "disabled" in label["input"]
        later = "Later" in "".join(label["text"])
        self.assertEqual(disabled, open_todo,
                         "enable #llmplayers and tick its ROADMAP TODO in the same change")
        self.assertEqual(later, open_todo,
                         "#llmplayers says Later exactly while its ROADMAP TODO is open")


if __name__ == "__main__":
    unittest.main()
