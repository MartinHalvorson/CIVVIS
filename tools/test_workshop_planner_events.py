"""The events the Workshop's planner does without are ones it never reads.

Its controller keeps some kinds from it, and it cuts its own log when a turn is over."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "tools/civ6_control/mod"
# Fields of many records, and the reply's own list. Only a comparison with an
# event's kind counts for these.
FIELDS = {"orders", "turn"}
# How the log is searched, with what is searched for.
SEARCH = re.compile(r"\b(?:line_ranges_containing(?:_rc)?|lines_containing|lines_through)\(\s*&?(?:self\.)?raw\w*,\s*([^;]*?)\)")
# The readers that ask for more than one kind of event. They may meet a board of
# an earlier turn, and each was checked against what is left of one.
CHECKED = {
    # The board asked for, or a log without a turn, which the planner never has.
    "mirror.rs requested_state", "mirror.rs latest_state_range_bounded",
    "mirror.rs latest_state_range_scan", "mirror.rs latest_state_value_bounded",
    "mirror.rs state_from_events", "host_log.rs ledger_evidence_and_states",
    # Only the receipts between the last two boards of this same turn.
    "arrival.rs discarded", "zone_stops.rs check_receipts", "discarded_rebase.rs abandoned",
    # Refusals, which stay in the log. Their kind is handed over, or a reason is looked for.
    "mirror.rs refusals_of_kind_through", "mirror.rs recent_host_item_refusals",
    "mirror.rs refused_policies_through", "mirror.rs refused_pantheons_through",
    "native_builder_denials.rs before", "held_steps.rs before", "host_log.rs indexed_events",
    # Looks up the action, then accepts only a gp receipt on the requested turn.
    "military_retirements.rs read",
    # What a cut board still says: era and climate.
    "era_history.rs through", "climate_history.rs note_rivals",
    # Read once, while the board is whole, and remembered.
    "great_people_used.rs read", "competition_prizes.rs read", "dedication_history.rs through",
    "previewed_cards.rs through",
    # Only a capture frame from this turn, before Keep City clears captured_from.
    "captured_wonders.rs confirm_transfers",
    # Only the previews of this same turn.
    "mirror.rs host_previews_on",
}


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
    def test_only_barter_reads_successes_back_from_the_controller(self):
        # The worker still sends every verdict. Only successful buys need
        # the return trip. Check writers and retention separately so a new
        # reader in one of those same files cannot slip through.
        for file, source in readers():
            if "order_verified" not in source:
                continue
            if file == "embedded_history.rs":
                source = re.sub(r"const SETTLED: .*?= \[.*?\];", "", source, flags=re.S)
            elif file == "verification.rs":
                source = re.sub(r"const VERDICT_ROW_KINDS: .*?= &\[.*?\];", "", source, flags=re.S)
                source = source.replace('("order_verified", order.label())', "")
            elif file == "host_ledgers.rs":
                source = re.sub(r'Some\("order_failed" \| "order_verified"\)\s+'
                                r'if text\("order_kind"\) == Some\("buy"\) =>', "", source)
            self.assertNotIn("order_verified", source,
                             f"Check port.discards in CivvisSoloEmbedded.lua for a new reader in {file}")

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

    def test_every_reader_of_earlier_boards_knows_that_the_planner_cuts_them(self):
        agent = (MOD / "CivvisControlAgent.lua").read_text(encoding="utf-8")
        kinds = set(re.findall(r'\bemit\("(\w+)"', agent))
        self.assertGreater(len(kinds), 100)
        history = (ROOT / "src/mirror/embedded_history.rs").read_text(encoding="utf-8")
        settled = re.findall(r'"(\w+)"', re.search(r"const SETTLED: .*?= \[(.*?)\];", history, re.S).group(1))
        self.assertGreater(len(settled), 5)
        whole = kinds - {"state", *settled}
        self.assertIn("gp", whole, "military_retirements reads the full disband receipt")
        found = set()
        # A reader of one of the other kinds finds all of them, in full.
        for file, source in readers():
            for call in SEARCH.finditer(source):
                kind = re.fullmatch(r'"(?:\\")?(\w+)(?:\\")?"', call.group(1).strip())
                if kind and kind.group(1) in whole:
                    continue
                names = re.findall(r"\bfn (\w+)", source[:call.start()])
                found.add(f"{file} {names[-1]}")
        # The loyalty of the plots is only ever asked for on its own board.
        found.discard("settlement_loyalty.rs read")
        helpers = {f"mirror.rs {name}" for name in ("lines_containing", "lines_through", "line_ranges_containing")}
        self.assertEqual(found - helpers - CHECKED, set(), """
This looks for something that a board of an earlier turn may say. The app keeps
its whole log, but the planner inside the game cuts a board down when its turn is
over (src/mirror/embedded_history/record.rs), so the two would play differently.
Read each board once, while it is new, as climate_history::Kept does, or keep the
field in Record. Give `look` in src/mirror/embedded_history/tests.rs a row with
it, and add the reader to CHECKED here.""")
        self.assertEqual(CHECKED - found, set(), "no longer there")


if __name__ == "__main__":
    unittest.main()
