"""A roster index and the full product it came from, against WebAssembly."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import ROSTER_SLOT, roster_slot  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, I64, ROOT, TOOLS, compare_pages, const, finish, get, put, questions,
)


class RosterSlots(unittest.TestCase):
    @TOOLS
    def test_small_ids_sparse_masks_and_both_live_words(self):
        module = Builder()
        product = get(0) + b"\xad" + const(I64, 0x9E3779B97F4A7C15) + b"\x7e" + put(4)
        lo = get(4) + b"\xa7"
        hi = get(4) + const(I64, 32) + b"\x88\xa7"
        mask = get(1) + b"\xa7"
        roots = [
            module.add(ROOT, I64, [I64], product + tail) for tail in (
                mask + lo + hi + b"\x73\x71\xad",  # mask & (lo ^ hi)
                hi + lo + b"\x73" + mask + b"\x71\xad" + get(4) + b"\x85",
            )
        ]
        requests = questions(roots, 3711, 256)
        edges = (0, 1, 85, 128, 255, 256, 511, 2**21, 0x80000000, 0xFFFFFFFF)
        for root in roots:
            for i in range(256):
                for key, bits in ((i, 255), (37, i), (i, 0x55555555)):
                    requests.append((0, struct.pack("<IIQ", root + 1, key, bits) + bytes(16)))
            for key in edges:
                for bits in edges:
                    requests.append((0, struct.pack("<IIQ", root + 1, key, bits) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        self.assertEqual("".join(pages.values()).count("=N.roster_slot("), len(roots))

    def test_only_the_complete_pair_with_an_independent_mask(self):
        multiply = "v3,w3=N.mul64(v3,0,2135587861,2654435769)"
        slot = "s0=N.masked_xor(s0,w3,v3)"
        pair = multiply + "\n" + slot
        self.assertEqual(ROSTER_SLOT.sub(roster_slot, pair), "v3,w3,s0=N.roster_slot(v3,s0)")
        for other in (
            pair.replace("s0,w3", "v3,w3"), pair.replace("s0,w3", "w3,w3"),
            pair.replace("s0=", "v3="), pair.replace("w3,v3)", "w3,v2)"),
            pair.replace(",0,", ",w2,"), pair.replace("7861", "7860"),
            multiply + "\nM.tick(m)\n" + slot, pair + "+1", "if v4 then " + pair,
        ):
            self.assertEqual(ROSTER_SLOT.sub(roster_slot, other), other)
