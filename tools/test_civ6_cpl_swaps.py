"""Exercise luxury proposals from the same generated Lua as a private game."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import install, rivals  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None


class PremierOffers(unittest.TestCase):
    def test_private_build_keeps_the_gameplay_marker(self):
        trial = rivals.trial_files()
        self.assertTrue(any("CIVVIS_CPL_UNASSISTED" in text for text in trial.values()))

    @unittest.skipIf(LuaRuntime is None, "also exercised by the Lua 5.1 workshop tests")
    def test_both_trade_policies_in_the_generated_report(self):
        payload = rivals.files()
        path = install.MOD_SOURCE / "workshop_swaps_test.lua"
        rt = LuaRuntime()
        rt.globals().built = rt.table_from(payload)
        rt.globals().arg = rt.table_from({0: str(path)})
        rt.execute(path.read_text(encoding="utf-8"))
        original = payload["CivvisReport.lua"]
        self.assertIn(rivals.trial_names(original), rivals.trial_files().values())


if __name__ == "__main__":
    unittest.main()
