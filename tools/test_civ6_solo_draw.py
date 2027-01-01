"""A Workshop draw must survive starting the app, stopping it and loading a save."""
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_solo as app  # noqa: E402
from civ6_control import install, rivals, solo, workshop  # noqa: E402

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None


def table():
    return app.Table(Path("run"), "test", Path("db"), Path("bin"), [], {}, lambda _: None, named=True)


class CompleteDraw(unittest.TestCase):
    def test_shared_deal_is_advertised_only_for_named_apps(self):
        for named in (False, True):
            base = solo.seat_sets({"SoloNamed": named}, {})[workshop.BASE_SEAT]
            self.assertEqual(bool(base.get("SoloSharedDeal")), named)

    def test_confirmed_roles_cannot_be_redrawn(self):
        event = dict(lineup="mixed", saved_plans={"1": "jack", "3": "holy"},
                     complete_plans=True, open=["religious"], no_religion=[1])
        with patch.object(app.Table, "openings", side_effect=AssertionError("redrawn")):
            self.assertEqual(table().goals([1, 3], event), {1: "civvis", 3: "religious"})
        for bad in (None, {}, {"1": "jack"}, {"1": "jack", "3": "holy", "5": "jack"},
                    {"1": "holy", "3": "jack"}, {"1": "swing", "3": "holy"},
                    {"1": "forward", "3": "jack"}, {"1": ["jack"], "3": "holy"}):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "inconsistent Workshop"):
                table().goals([1, 3], dict(event, saved_plans=bad))


@unittest.skipIf(LuaRuntime is None, "requires Lua 5.1 via lupa")
class DrawInteroperability(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        lua = cls.lua = LuaRuntime(unpack_returned_tuples=True)
        # Supply the same public facts to each seat without building a
        # simulated map. Execute the actual strategy reader and Mark's
        # encoder for every roster, including the shipped deterministic RNG.
        lua.globals().game = rivals.own_ai()["CivvisRivals.lua"]
        lua.globals().mark = (install.MOD_SOURCE / "CivvisSoloMark.lua").read_text(encoding="utf-8")
        lua.globals().lanes = lua.table_from(solo.planner_lanes())
        lua.execute(r"""
            local function quiet() end
            local env = setmetatable({
                GameConfiguration={IsAnyMultiplayer=function() return false end,
                                   GetValue=function() return "firaxis" end},
                ExposedMembers={}, Players={},
                CivvisControlConfig={SoloNamed=true,SoloDeploymentLanes=lanes},
                ContextPtr={SetUpdate=quiet},
                Events=setmetatable({},{__index=function() return {Add=quiet} end}),
                GameEvents=setmetatable({},{__index=function() return {Add=quiet} end}),
            }, {__index=_G})
            local setup = setfenv(assert(loadstring(game..[[
                return function(mode, seats, seed, enabled, barred, saved)
                    assigned, exclusions, fresh = {}, {}, nil
                    settings = {mode=mode, seed=seed, enabled=enabled}
                    for _, id in ipairs(seats) do
                        assigned[id], exclusions[id] = true, barred[id] == true
                        Players[id] = {GetProperty=function(_,key)
                            if key == memoryKey then return saved[id] end
                        end}
                    end
                    return workshopAgent
                end
            ]])),env)()
            local packet = setfenv(assert(loadstring(mark.."\nreturn workshopGoals")),env)()
            function draw(mode, seats, seed, enabled, barred, saved)
                local pick = setup(mode, seats, seed, enabled, barred, saved)
                local expected = {}
                for _, id in ipairs(seats) do expected[id] = pick(id, seats) end
                env.ExposedMembers.CivvisRivalsAgent = pick
                env.CivvisControlConfig.SoloSharedDeal = true
                local current, data = packet(seats, mode)
                env.CivvisControlConfig.SoloSharedDeal = nil
                local old, legacy = packet(seats, mode)
                return expected, current, data, old, legacy
            end
        """)

    def compare(self, mode, ids, seed, opened, excluded, saved=None):
        lua = self.lua
        races = {app.AGENT_FOR_GOAL[app.RACES[k]]: True for k in opened}
        names, current, data, old, legacy = lua.globals().draw(
            mode, lua.table_from(ids), seed, lua.table_from(races),
            lua.table_from(dict.fromkeys(excluded, True)), lua.table_from(saved or {}))
        expected = dict(names)
        self.assertEqual(set(expected), set(ids))
        self.assertEqual(current, mode)
        for version, choice, rows in (("current", current, data), ("legacy", old, legacy)):
            event = dict(lineup=choice, seats=ids, seed=str(seed), open=opened, no_religion=excluded)
            event.update(json.loads('{"packet":true' + rows + '}'))
            if version == "legacy":
                # Pre-change named apps ignore the complete_plans field.
                # Exercise the original saved_plans or site_agents reader.
                event.pop("complete_plans", None)
            self.assertEqual(event.get("selected_lineup", choice), mode)
            worker = table()
            worker.seat(event, None)
            self.assertEqual(worker.brains.workshop_agents, expected, (version, event))
            self.assertEqual(worker.brains.treatments, [])
        return expected

    @patch.object(app.hotseat.Brains, "start_all", lambda _: None)
    def test_all_victory_masks_and_computer_counts(self):
        cases = 0
        for mode in app.GOAL_LINEUPS:
            for count in range(1, (6 if mode == "split" else 11) + 1):
                ids = list(range(1, 2 * count, 2)) if mode == "split" else list(range(1, count + 1))
                for seed in (0, 1, -1, 41, 4294967295):
                    for mask in range(1 << len(app.RACES)):
                        opened = [k for i, k in enumerate(app.RACES) if mask & 1 << i]
                        for barred in ([], ids, ids[1:], ids[::2]):
                            self.compare(mode, ids, seed, opened, barred)
                            cases += 1
        self.assertEqual(cases, 35840)

    @patch.object(app.hotseat.Brains, "start_all", lambda _: None)
    def test_score_keeps_its_identity_after_switching_to_science(self):
        for mode in ("mixed", "split"):
            names = self.compare(mode, [1, 3, 5], 0, list(app.RACES), [], {1: "tally|moonshot|160|0"})
            self.assertEqual(names[1], "tally")

    @patch.object(app.hotseat.Brains, "start_all", lambda _: None)
    def test_saved_active_roles_take_precedence_even_on_an_older_app(self):
        ids = [1, 3, 5]
        saved = {1: "tourist|swing|41|0", 3: "moonshot|holy|7|2", 5: "holy|siege|31|43"}
        for mode in app.GOAL_LINEUPS:
            for seed in (0, 42):
                names = self.compare(mode, ids, seed, list(app.RACES), [], saved)
                self.assertEqual(names, {1: "swing", 3: "holy", 5: "siege"})
                names = self.compare(mode, ids, seed, ["religious"], [1, 3], saved)
                self.assertNotIn("holy", [names[1], names[3]])


if __name__ == "__main__":
    unittest.main()
