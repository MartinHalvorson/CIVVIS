"""The heap is binary. Any byte can precede a digit in a Lua string."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402


class Literals(unittest.TestCase):
    def test_common_words_and_long_runs_fit_in_two_source_bytes(self):
        for block in (bytes(3), bytes(64), b"\xff" * 64, (16).to_bytes(4, "little"),
                      (32).to_bytes(4, "little"), (51).to_bytes(4, "little")):
            self.assertIsNotNone(planner._RUN.fullmatch(block))
            self.assertIn(block, planner._PACK)
        for block, code in planner._PACK.items():
            self.assertEqual(len(planner._literal(code)), 2, block)
            self.assertEqual(planner._RUN.match(block)[0], block)

    def test_binary_codes_are_unique_and_use_two_printable_bytes(self):
        self.assertEqual(len(set(planner._PACK.values())), len(planner._PACK))
        for block in (b"#", b"!", b"|", b"~", b"\x10\x00", b"\x7f\x00", b"\x80", b"\xff"):
            self.assertIsNotNone(planner._RUN.fullmatch(block), block)
            self.assertEqual(len(planner._literal(planner._PACK[block])), 2)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_compare_the_escaped_length_when_binary_data_gets_longer(self):
        # Every high byte here takes four source bytes in a decimal escape.
        # A pair is longer before quoting but shorter in the script.
        data = bytes(range(128, 255)) * 60
        script = self.round_trip(data)
        self.assertIn("M.packed{4,", script)
        self.assertLess(len(script), len(planner._quoted(data)))

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_markers_next_to_digits_and_across_piece_boundaries(self):
        blocks = b"".join(bytes((b, 0)) for b in range(1, 128)) + bytes(range(256))
        for marker in planner._PREFIXES:
            data = (blocks.ljust(8191, b"\xff") + bytes([marker]) + b"0\x00" +
                    bytes([marker]) * 8190 + b"9" + blocks + b"~#|!%" + bytes(20))
            self.round_trip(data)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_rules_text_shares_codes_with_binary_data(self):
        field = b'"construction_cost":null'
        data = (field + b"\0" * 8 + b"granary") * 720 + planner._PREFIXES * 16
        script = self.round_trip(data)
        self.assertLess(script.count("construction_cost"), 8)
        self.assertLess(len(script), len(data) // 2)
        # More distinct fields than codes. Keep uncoded fields intact.
        keys = b"".join(f'"building_{i}":true,'.encode() for i in range(420))
        overflow = (keys + planner._PREFIXES + bytes(range(256))) * 4
        self.assertEqual(self.round_trip(overflow), self.round_trip(overflow))

    def test_batches_fit_on_a_page_even_with_many_escaped_bytes(self):
        piece = bytes(8) + bytes([254]) * (8192 - 8)
        chunks = list(planner._image(SimpleNamespace(data=[(100, piece * 35)])))
        self.assertGreater(sum(row.startswith("M.packed{") for row in chunks), 1)
        self.assertTrue(all(len(row) + len(planner.BIND) + 32 <= planner.MAX_SOURCE for row in chunks))

    def test_keep_decimal_padding_only_before_digits(self):
        self.assertEqual(planner._literal(b"\0\0\001\037"), r"\0\0\1\31")
        self.assertEqual(planner._literal(b"\x009\x0123\x1f0"), r"\0009\00123\0310")
        self.assertEqual(planner._literal(b'"\\\n5'), r'\"\\\n5')
        self.assertEqual(planner._literal(bytes(8192)), r"\0" * 8192)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_all_byte_pairs_and_a_digit_on_the_next_line(self):
        # Start the pairs just after a boundary. None straddles two strings.
        data = b"x" * 8191 + b"\0" + b"90" + b"".join(bytes((a, b)) for a in range(256) for b in range(256))
        self.round_trip(data)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_runs_tildes_and_plain_slices_in_one_image(self):
        # Every run, followed by text that looks exactly like its encoding.
        # A tilde at a page boundary cannot consume the next page's first byte.
        codes = b"|".join(block + b"9" + code for block, code in planner._PACK.items())
        data = (codes.ljust(8191, b"\xff") + b"~" + b"9" * 8192
                + b'~"\\%~0' + bytes(21000) + b"\xff" * 65 + bytes(range(256)))
        script = self.round_trip(data)
        self.assertEqual(script.count("function M.packed("), 1)
        self.assertIn('M.init(8196,"9999', script)
        self.assertLess(len(script), len(data))

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_quote_each_plain_or_packed_string_for_its_own_contents(self):
        text = b"""{"description":"it's a \\"tile\\"","id":"3"}"""
        data = text.ljust(8192, b'x') + b"'" * 8192 + bytes(90) + text
        script = self.round_trip(data)
        self.assertIn("""M.init(4,'{"description":"it\\'s""", script)
        self.assertIn("""M.init(8196,"''''""", script)
        self.assertIn("M.packed{16388,'", script)
        self.assertNotIn(r'\"description\"', script)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_stop_at_a_missing_page_before_decoding_the_next(self):
        from unittest.mock import patch
        from test_workshop_planner import Builder, finish

        # The first page defines the decoder used by later pages.
        module = Builder(bytes(range(128, 255)) * 800)
        with patch.object(planner, "MAX_SOURCE", 50_000):
            pages = planner.render(finish(module))
        self.assertIn("M.packed{", pages["CivvisPlanner0001.lua"])
        for missing in (0, 1):
            code = f"""local calls, missing = 0, {missing}
function include(name)
    calls=calls+1
    if calls<=missing then dofile(name..".lua") end
end
local ok, err = pcall(dofile, "CivvisPlanner.lua")
assert(not ok and err:find("missing CIVVIS planner page"),err)
assert(calls==missing+1)
assert(not CivvisPlanner and not CivvisPlannerImage)
"""
            self.run_loader(pages, code)

        # The decoder and its dictionary are only needed while pages load.
        self.run_loader(pages, """
local memory
function include(name)
    memory = CivvisPlannerImage.M
    dofile(name..".lua")
end
dofile("CivvisPlanner.lua")
assert(CivvisPlanner and not CivvisPlannerImage)
assert(not memory.packed)
""")

    def run_loader(self, pages, code):
        with tempfile.TemporaryDirectory() as tmp:
            for name, text in pages.items():
                (Path(tmp) / name).write_text(text)
            subprocess.run(["lua5.1", "-"], cwd=tmp, input=code.encode(), check=True)

    def round_trip(self, data: bytes) -> str:
        from test_workshop_planner import lua_bytes

        module = SimpleNamespace(names={}, data=[(4, data)], table={}, code=[])
        script = """local pos = 4
M = {init = function(offset, s)
    assert(offset == pos)
    io.write(s)
    pos = pos + #s
end}
""" + "".join(planner._chunks(module))
        self.assertTrue(all(c == "\n" or " " <= c <= "~" for c in script))
        self.assertEqual(lua_bytes(script), data)
        return script


if __name__ == "__main__":
    unittest.main()
