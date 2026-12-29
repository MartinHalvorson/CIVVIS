"""Bulk copies in the Single Player planner must have WebAssembly memmove semantics."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_workshop_planner import (  # noqa: E402
    Builder, DATA, I64, PAGES, ROOT, TOOLS, compare_pages, const, finish, get, i32,
)


def copy(module, dest, source, size):
    code = dest + source + size + b"\xfc\x0a\x00\x00" + const(I64, 0)
    return module.add(ROOT, I64, [], code)


def request(root, arg=0, seat=0):
    return (seat, struct.pack("<II", root + 1, arg) + bytes(24))


@TOOLS
class Copies(unittest.TestCase):
    def test_forward_overlap_across_partial_words(self):
        module = Builder(bytes(range(256)) * 16)
        requests = []
        # Reinitialize the window on a fresh seat for each pair. A close
        # overlap can rewrite the low bytes of the final four-byte load.
        for d in range(4):
            for gap in range(1, 5):
                seat = 4 * d + gap
                root = copy(module, i32(DATA + d), i32(DATA + d + gap), get(0))
                for size in (*range(12), 255, 256, 257):
                    requests.extend([request(root, size, seat), (seat, bytes(32))])
        answers, _ = compare_pages(finish(module), requests)
        self.assertNotIn("trap", answers)

    def test_trap_before_writing_even_for_an_invalid_empty_range(self):
        module = Builder(bytes(range(256)))
        end = PAGES[0] * 65536
        requests = []
        for d, s, n in ((DATA, end - 4, 8), (end - 4, DATA, 8),
                        (DATA + 1, end - 5, 6), (end - 5, DATA + 1, 6), (end + 4, end, 0),
                        (end, end + 4, 0), (0, 0, 0xfffffffc)):
            requests.extend([request(copy(module, i32(d), i32(s), i32(n))), (0, bytes(32))])
        requests.append(request(copy(module, i32(end), i32(end), i32(0))))
        answers, _ = compare_pages(finish(module), requests)
        self.assertEqual(answers[:-1:2], ["trap"] * 7)
        self.assertNotEqual(answers[-1], "trap")


if __name__ == "__main__":
    unittest.main()
