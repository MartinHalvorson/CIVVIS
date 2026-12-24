#!/usr/bin/env python3
"""The slot a page keeps for its data (`beta/page_slot.py`)."""

from __future__ import annotations

import json
import unittest
from pathlib import Path

import page_slot

PAGE = ('<p>before</p><script type="application/json" id="one-data">null</script>'
        '<script type="application/json" id="two-data">null</script><p>after</p>')


class PageSlot(unittest.TestCase):
    def test_only_the_named_slot_changes(self):
        filled = page_slot.fill(page_slot.named("two-data"), PAGE, {"a": [1, None]})
        self.assertEqual(filled, PAGE.replace('id="two-data">null', 'id="two-data">{"a":[1,null]}'))

    def test_a_page_without_the_slot_says_so(self):
        self.assertIsNone(page_slot.fill(page_slot.named("three-data"), PAGE, {}))

    def test_nothing_in_the_record_can_close_the_script_or_be_read_as_a_pattern(self):
        slot, record = page_slot.named("one-data"), {"name": r"</script><b> \1 \g<2> é"}
        held = slot.search(page_slot.fill(slot, PAGE, record))[2]
        self.assertNotIn("<", held)
        self.assertEqual(json.loads(held), record)

    def test_every_builder_fills_its_slot_here(self):
        beta = Path(__file__).resolve().parent
        builders = [path for path in beta.glob("*.py") if not path.name.endswith("_test.py")
                    and path.name != "page_slot.py" and "page_slot." in path.read_text(encoding="utf-8")]
        self.assertGreaterEqual(len(builders), 11)
        for path in beta.glob("*.py"):
            if path.name.endswith("_test.py") or path.name == "page_slot.py":
                continue
            with self.subTest(builder=path.name):
                self.assertNotIn(r'replace("<", "\\u003c")', path.read_text(encoding="utf-8"),
                                 "fill a page's slot with page_slot.fill")


if __name__ == "__main__":
    unittest.main()
