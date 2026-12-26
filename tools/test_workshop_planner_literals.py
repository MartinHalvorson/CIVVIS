"""The heap is binary. Any byte can precede a digit in a Lua string."""
from pathlib import Path
import shutil
import subprocess
import sys
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402


class Literals(unittest.TestCase):
    def test_keep_decimal_padding_only_before_digits(self):
        self.assertEqual(planner._literal(b"\0\0\001\037"), r"\0\0\1\31")
        self.assertEqual(planner._literal(b"\x009\x0123\x1f0"), r"\0009\00123\0310")
        self.assertEqual(planner._literal(b'"\\\n5'), r'\"\\\n5')
        self.assertEqual(planner._literal(bytes(8192)), r"\0" * 8192)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_all_byte_pairs_and_a_digit_on_the_next_line(self):
        # Start the pairs just after a boundary. None straddles two strings.
        data = b"x" * 8191 + b"\0" + b"90" + b"".join(bytes((a, b)) for a in range(256) for b in range(256))
        module = SimpleNamespace(names={}, data=[(4, data)], table={}, code=[])
        script = """local pos = 4
M = {init = function(offset, s)
    assert(offset == pos)
    io.write(s)
    pos = pos + #s
end}
""" + "".join(planner._chunks(module))
        self.assertTrue(all(c == "\n" or " " <= c <= "~" for c in script))
        self.assertEqual(subprocess.check_output(["lua5.1", "-"], input=script.encode()), data)


if __name__ == "__main__":
    unittest.main()
