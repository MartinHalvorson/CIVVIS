"""No Python string holds a backslash Python does not know the meaning of.

Python keeps such a backslash as it is, with a warning nobody reads (and, one
day, an error), so a Windows path seems to work until a folder's name begins
with a letter it does know: `\\b` is a backspace and `\\n` a line break. Until
2026-12-24 a test of the hot seat's harness checked two paths mangled that way
and had never been given a real one.
"""

import ast
from pathlib import Path
import subprocess
import unittest
import warnings

ROOT = Path(__file__).resolve().parent.parent


def unknown_escapes(source: str, name: str) -> list[str]:
    """Where `source` has a backslash Python does not know the meaning of."""
    with warnings.catch_warnings(record=True) as raised:
        warnings.simplefilter("always")
        ast.parse(source, name)
    return [f"{name}:{one.lineno}: {one.message}" for one in raised if "escape sequence" in str(one.message)]


class PythonEscapes(unittest.TestCase):
    def test_no_script_has_an_escape_python_does_not_know(self) -> None:
        listed = subprocess.run(["git", "ls-files", "-z", "*.py"], cwd=ROOT, check=True, capture_output=True, text=True)
        # A job's checkout leaves out the evidence archives (`test_ci_checkouts.py`).
        scripts = [name for name in listed.stdout.split("\0") if name and (ROOT / name).is_file()]
        self.assertGreater(len(scripts), 100)
        found = [where for name in scripts for where in unknown_escapes((ROOT / name).read_text(encoding="utf-8"), name)]
        self.assertEqual(found, [], "write the backslash twice, or the string as r'...'")

    def test_one_is_found_where_it_is(self) -> None:
        self.assertEqual(len(unknown_escapes('a = 1\nb = "C:\\Windows"\n', "one.py")), 1)
        self.assertIn("one.py:2:", unknown_escapes('a = 1\nb = "C:\\Windows"\n', "one.py")[0])
        self.assertEqual(unknown_escapes('b = r"C:\\Windows"\nc = "C:\\\\Windows"\n', "two.py"), [])


if __name__ == "__main__":
    unittest.main()
