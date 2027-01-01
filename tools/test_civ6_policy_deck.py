#!/usr/bin/env python3
"""The deck of policy cards the control mod sends to a live game.

A change of government leaves cards in their slots and takes their effects away until they
are slotted again. The deck then goes out whole, and not one missing card at a time.
"""

from __future__ import annotations

import unittest
from pathlib import Path

try:
    from lupa.lua51 import LuaRuntime
except ImportError:
    LuaRuntime = None

MOD = Path(__file__).resolve().parent / "civ6_control/mod/CivvisControlAgent.lua"

# A government of two slots, either of which takes any card.
HOST = """
turn, government, sent, held = 1, 0, {}, { [0] = -1, [1] = -1 }
local names = { [0] = "POLICY_A", [1] = "POLICY_B", [2] = "POLICY_C" }
GameInfo = { Policies = {}, GovernmentSlots = { [0] = { GovernmentSlotType = "SLOT_WILDCARD" } } }
for index, name in pairs(names) do
    GameInfo.Policies[index] = {
        Index = index, Hash = index, PolicyType = name, GovernmentSlotType = "SLOT_WILDCARD",
    }
    GameInfo.Policies[name] = GameInfo.Policies[index]
end
culture = {
    GetNumPolicySlots = function() return 2 end,
    GetSlotType = function() return 0 end,
    GetSlotPolicy = function(_, slot) return held[slot] end,
    GetCurrentGovernment = function() return government end,
    IsPolicyObsolete = function(_, hash) return obsolete == hash end,
    IsPolicyUnlocked = function() return true end,
    IsPolicyBanned = function() return false end,
    CanPolicyBeSlotted = function() return true end,
    PolicyChangeMade = function() return false end,
    GetCostToUnlockPolicies = function() return 0 end,
    RequestPolicyChanges = function(_, clear, add)
        local cards = 0
        for _ in pairs(add) do cards = cards + 1 end
        sent[#sent + 1] = #clear .. " cleared, " .. cards .. " placed"
        return true
    end,
}
cfg = {}
player = { GetCulture = function() return culture end }
function try(call, otherwise)
    local ok, value = pcall(call)
    if ok and value ~= nil then return value end
    return otherwise
end
function emit() end
function resolveType(rows, name)
    for index = 0, 2 do
        if rows[index].PolicyType == name then return rows[index], name end
    end
end
function fillPolicies() end
"""


def cut(source: str, start: str, end: str) -> str:
    begin = source.index(start)
    return source[begin : source.index(end, begin)]


@unittest.skipUnless(LuaRuntime, "lupa is not installed")
class PolicyDeck(unittest.TestCase):
    def setUp(self) -> None:
        source = MOD.read_text(encoding="utf-8")
        state = cut(source, "CivvisPolicy = {", "-- Per-city production")
        arm = cut(source, '\n\tif kind == "policy_deck" then', '\n\tif kind == "policy" then')
        self.lua = LuaRuntime()
        self.lua.execute(
            HOST
            + state
            + "function order(verb)\n\tlocal kind, row, pid = 'policy_deck', {}, 0\n"
            + arm
            + "\nend\n"
        )

    def order(self, turn: int, deck: str, held: tuple[int, int]) -> tuple[str, list[str]]:
        """Ask for `deck` on `turn` with the cards `held` in the two slots."""
        self.lua.execute(f"turn, sent = {turn}, {{}}; held[0], held[1] = {held[0]}, {held[1]}")
        _, why = self.lua.eval(f"order('{deck}')")
        return why, list(self.lua.eval("sent").values())

    def test_a_missing_card_is_placed_alone_under_the_same_government(self) -> None:
        whole = ["2 cleared, 2 placed"]
        self.assertEqual(self.order(1, "POLICY_A,POLICY_B", (-1, -1)), ("policy_deck", whole))
        repair = ("policy_deck_repair", ["1 cleared, 1 placed"])
        self.assertEqual(self.order(2, "POLICY_A,POLICY_B", (0, -1)), repair)
        applied = ("policy_deck_already_applied", [])
        self.assertEqual(self.order(3, "POLICY_A,POLICY_B", (0, 1)), applied)

    def test_a_new_government_has_the_whole_deck_slotted_again(self) -> None:
        whole = ("policy_deck", ["2 cleared, 2 placed"])
        for held in ((0, -1), (0, 1)):
            with self.subTest(held=held):
                self.setUp()
                self.order(1, "POLICY_A,POLICY_B", (-1, -1))
                self.lua.execute("government = 1")
                self.assertEqual(self.order(2, "POLICY_A,POLICY_B", held), whole)
                applied = ("policy_deck_already_applied", [])
                self.assertEqual(self.order(3, "POLICY_A,POLICY_B", (0, 1)), applied)

    def test_a_civic_replacing_a_card_needs_one_confirmation(self) -> None:
        self.order(1, "POLICY_A,POLICY_B", (-1, -1))
        self.lua.execute("obsolete = 0")
        self.assertEqual(self.order(2, "POLICY_C,POLICY_B", (2, 1)), ("policy_deck", ["2 cleared, 2 placed"]))
        self.assertEqual(self.order(3, "POLICY_C,POLICY_B", (2, 1)), ("policy_deck_already_applied", []))


if __name__ == "__main__":
    unittest.main()
