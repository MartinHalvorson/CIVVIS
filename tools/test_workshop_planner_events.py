"""The events the Workshop controller keeps from the planner are ones it never reads."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "tools/civ6_control/mod"
# Fields of many records, and the reply's own list. Only a comparison with an
# event's kind counts for these.
FIELDS = {"orders", "turn"}


def readers():
    """The planner's code that reads its journal, without the tests."""
    paths = [ROOT / "src/mirror.rs", ROOT / "src/bin/civvis_orders.rs",
             *(ROOT / "src/mirror").rglob("*.rs"), *(ROOT / "src/bin/civvis_orders").rglob("*.rs")]
    for path in paths:
        if "test" not in path.name:
            source = path.read_text(encoding="utf-8")
            source = re.sub(r"^#\[cfg\(test\)\]\n[^\n]*\{\n.*?^\}", "", source, flags=re.M | re.S)
            yield path.name, re.sub(r"//.*", "", source)


class PlannerEventsTest(unittest.TestCase):
    def test_no_reader_asks_for_an_event_the_controller_drops(self):
        controller = (MOD / "CivvisSoloEmbedded.lua").read_text(encoding="utf-8")
        unread = re.search(r"for kind in \(\[\[(.*?)\]\]\):gmatch", controller, re.S).group(1).split()
        self.assertGreater(len(unread), 10)
        self.assertEqual(unread, sorted(set(unread)))
        agent = (MOD / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        code = list(readers())
        self.assertGreater(len(code), 50)
        # Pretend to drop a kind that is read, so a check that finds nothing
        # because it looks in the wrong place cannot pass.
        for kind, found in [(k, False) for k in unread] + [("host_move", True), ("order_failed", True)]:
            with self.subTest(kind=kind):
                self.assertIn(f'"{kind}"', agent, "the exporter no longer has this event")
                name = rf'\\?"{kind}\\?"'
                if kind in FIELDS:
                    name = rf"kind[^;\n]*(?:[=!]=|Some\()\s*{name}"
                hits = [file for file, source in code if re.search(name, source)]
                self.assertEqual(bool(hits), found, hits)


if __name__ == "__main__":
    unittest.main()
