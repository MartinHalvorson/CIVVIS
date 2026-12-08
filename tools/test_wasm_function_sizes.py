#!/usr/bin/env python3
"""tools/wasm_function_sizes.py reads a module's function bodies, names them, and gates their size."""
from __future__ import annotations

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import wasm_function_sizes as sizes  # noqa: E402


def leb(value: int) -> bytes:
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        out.append(byte | (0x80 if value else 0))
        if not value:
            return bytes(out)


def section(number: int, payload: bytes) -> bytes:
    return bytes([number]) + leb(len(payload)) + payload


def module(body_nops: list[int]) -> bytes:
    """One imported function, then one defined function per entry, each `nop` that many times."""
    types = section(1, leb(1) + b"\x60\x00\x00")
    imports = section(2, leb(1) + leb(1) + b"m" + leb(1) + b"f" + b"\x00" + leb(0))
    functions = section(3, leb(len(body_nops)) + b"".join(leb(0) for _ in body_nops))
    bodies = []
    for nops in body_nops:
        body = b"\x00" + b"\x01" * nops + b"\x0b"  # no locals, the nops, end
        bodies.append(leb(len(body)) + body)
    code = section(10, leb(len(bodies)) + b"".join(bodies))
    return b"\0asm\x01\0\0\0" + types + imports + functions + code


class FunctionSizesTest(unittest.TestCase):
    def test_bodies_are_measured_after_the_imported_functions(self) -> None:
        data = module([10, 40000, 3])
        self.assertEqual(sizes.function_sizes(data), [(1, 12), (2, 40002), (3, 5)])

    def test_summary_ranks_the_largest_and_counts_the_big_ones(self) -> None:
        data = module([10, 70000, 40000])
        result = sizes.summary(data, {2: "_RNvNtCs8kGN4srvS8J_6civvis3obs8obs_impl"}, 2)
        self.assertEqual(result["functions"], 3)
        self.assertEqual(result["over_64kb"], 1)
        self.assertEqual(result["over_32kb"], 2)
        self.assertEqual([row["index"] for row in result["largest"]], [2, 3])
        self.assertEqual(result["largest"][0]["name"], "civvis::obs::obs_impl")
        self.assertEqual(result["largest"][1]["name"], "#3")

    def test_the_gate_fails_on_a_body_over_the_limit_and_names_it(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "m.wasm"
            path.write_bytes(module([10, 70000]))
            names = Path(folder) / "functions.map"
            names.write_text("0:f\n1:small\n2:_ZN6civvis3big17h0123456789abcdefE\n", encoding="utf-8")
            err = io.StringIO()
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(err):
                self.assertEqual(sizes.main([str(path), "--map", str(names), "--max-kb", "64"]), 1)
                self.assertEqual(sizes.main([str(path), "--map", str(names), "--max-kb", "80"]), 0)
            self.assertIn("civvis::big", err.getvalue())

    def test_rust_symbols_read_as_paths(self) -> None:
        self.assertEqual(
            sizes.readable("_RNvMsg_NtNtCs8kGN4srvS8J_6civvis2ai8advancedNtB5_10AdvancedAi15take_turn_inner"),
            "civvis::ai::advanced::AdvancedAi::take_turn_inner")
        self.assertEqual(
            sizes.readable("_ZN6civvis2ai8advanced10AdvancedAi15take_turn_inner17h0123456789abcdefE"),
            "civvis::ai::advanced::AdvancedAi::take_turn_inner")
        self.assertEqual(sizes.readable("dlmalloc"), "dlmalloc")

    def test_a_file_that_is_not_a_module_is_refused(self) -> None:
        with self.assertRaises(ValueError):
            sizes.function_sizes(b"not wasm at all")


if __name__ == "__main__":
    unittest.main()
