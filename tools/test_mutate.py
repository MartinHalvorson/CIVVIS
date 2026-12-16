"""`tools/mutate.py`: the edits it makes, and that it makes them somewhere
that is not the tree, with tests that cannot sign in to anything."""

from __future__ import annotations

import ast
import contextlib
import hashlib
import io
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from pathlib import Path
from unittest import mock

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

import mutate  # noqa: E402

THING = '''\
def grade(score):
    if score >= 90:
        return "A"
    if score >= 50:
        return "pass"
    return "fail"
'''

#: Holds the three grades and neither boundary; and says where it was run.
TEST_THING = '''\
import os
import sys
import unittest
from pathlib import Path

import thing


class Grades(unittest.TestCase):
    def test_grades(self):
        self.assertEqual([thing.grade(95), thing.grade(60), thing.grade(10)], ["A", "pass", "fail"])


class WhereItRuns(unittest.TestCase):
    def test_signed_out(self):
        env = os.environ
        if "OUTER_HOME" not in env:
            self.skipTest("run by hand")
        for name in ("MUTATE_FAKE_TOKEN", "GH_TOKEN", "SSH_AUTH_SOCK", "SOME_API_KEY", "A_SECRET_OF_MINE",
                     "DB_PASSWORD", "GIT_ASKPASS"):
            self.assertNotIn(name, env)
        self.assertEqual(env["KEPT_AS_IT_WAS"], "yes")
        self.assertNotEqual(env["HOME"], env["OUTER_HOME"])
        self.assertLessEqual({path.name for path in Path(env["HOME"]).iterdir()}, {"gh", ".gitconfig"})
        self.assertEqual(list(Path(env["GH_CONFIG_DIR"]).iterdir()), [])
        self.assertEqual((env["GIT_CONFIG_NOSYSTEM"], env["GIT_TERMINAL_PROMPT"], env["GIT_SSH_COMMAND"]),
                         ("1", "0", "false"))
        self.assertTrue(sys.flags.dont_write_bytecode)

    def test_in_a_copy_with_no_repository(self):
        if "OUTER_ROOT" not in os.environ:
            self.skipTest("run by hand")
        root = Path(__file__).resolve().parent.parent
        self.assertNotEqual(root, Path(os.environ["OUTER_ROOT"]).resolve())
        self.assertEqual(Path.cwd().resolve(), root)
        self.assertFalse((root / ".git").exists())
        self.assertFalse((root / "target").exists())
        self.assertFalse((root / "tools" / "__pycache__").exists())
        self.assertEqual((root / "docs" / "note.md").read_text(), "the rest of the tree\\n")


if __name__ == "__main__":
    unittest.main()
'''

CALC = '''\
def double(n):
    return n + n
'''

#: A plain script, as the tests in `beta/` are: asserts, and an exit code.
CALC_TEST = '''\
import pathlib

import calc

assert pathlib.Path.cwd().name == "beta", pathlib.Path.cwd()
assert calc.double(0) == 0
print("ok")
'''

LOOP = '''\
def count(n):
    i = 0
    while i < n:
        i += 1
    return i
'''

TEST_LOOP = '''\
import unittest

import loop


class Counts(unittest.TestCase):
    def test_counts(self):
        self.assertEqual((loop.count(3), loop.count(0)), (3, 0))
'''


def tree(root: Path, files: dict) -> None:
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")


def snapshot(root: Path) -> dict:
    return {path.relative_to(root).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(root.rglob("*")) if path.is_file()}


class Terminal(io.StringIO):
    def isatty(self) -> bool:
        return True


def mutated(root: Path, *arguments: str, env: dict | None = None, slack: int = 10, tty: bool = False):
    """`main` on `root`: its exit code, what it printed, every edit's result
    (None when it wrote none), and the scratch folders it made."""
    made: list = []
    real = tempfile.mkdtemp

    def recording(*args, **kwargs):
        made.append(Path(real(*args, **kwargs)))
        return str(made[-1])

    out, err = io.StringIO(), (Terminal() if tty else io.StringIO())
    with tempfile.TemporaryDirectory() as where:
        report = Path(where) / "report.json"
        with mock.patch.object(mutate.tempfile, "mkdtemp", side_effect=recording), \
                mock.patch.object(mutate, "SLACK", slack), mock.patch.dict(os.environ, env or {}), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = mutate.main([*arguments, "--json", str(report)], root=root)
        results = json.loads(report.read_text(encoding="utf-8")) if report.is_file() else None
    return code, out.getvalue() + err.getvalue(), results, made


def gone(case: unittest.TestCase, pids: list) -> None:
    """Each of `pids`, started by a test, is no longer running (within two
    seconds); one that is, is killed and the case fails."""
    for pid in pids:
        for _ in range(100):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                break
            time.sleep(0.02)
        else:
            os.kill(pid, 9)
            case.fail(f"{pid}, started by a test, was still running after the test")


def kinds(source: str, lines=None) -> list:
    return [(edit.line, edit.kind) for edit in mutate.edits(source, lines)]


def texts(source: str, lines=None) -> list:
    return [edit.made(source) for edit in mutate.edits(source, lines)]


class TheEdits(unittest.TestCase):
    def test_a_comparison_gets_its_neighbour(self):
        self.assertEqual(texts("x = a < b\n"), ["pass\n", "x = a <= b\n"])
        for sign, other in (("==", "!="), ("!=", "=="), ("<=", "<"), (">", ">="), (">=", ">")):
            self.assertIn(f"x = a {other} b\n", texts(f"x = a {sign} b\n"), sign)

    def test_and_or_true_false_break_continue(self):
        self.assertIn("x = a or b\n", texts("x = a and b\n"))
        self.assertIn("x = a and b\n", texts("x = a or b\n"))
        self.assertIn("x = False\n", texts("x = True\n"))
        self.assertIn("for a in b:\n    continue\n", texts("for a in b:\n    break\n"))
        self.assertIn("for a in b:\n    break\n", texts("for a in b:\n    continue\n"))

    def test_not_is_dropped_wherever_it_stands(self):
        self.assertIn("x = a\n", texts("x = not a\n"))
        self.assertIn("x = a in b\n", texts("x = a not in b\n"))
        self.assertIn("x = a is b\n", texts("x = a is not b\n"))

    def test_in_and_is_are_turned_round_but_a_loop_keeps_its_in(self):
        self.assertIn("x = a not in b\n", texts("x = a in b\n"))
        self.assertIn("x = a is not b\n", texts("x = a is b\n"))
        self.assertEqual(kinds("for a in b:\n    pass\n"), [])
        self.assertEqual(kinds("for (a, c) in b:\n    pass\n"), [])
        # A comprehension: its own `in` stays, the test after it does not.
        self.assertEqual(kinds("x = [a for a in b if a in c]\n"), [(1, "the statement left out"), (1, "in for not in")])
        self.assertIn("x = [a for a in b if a not in c]\n", texts("x = [a for a in b if a in c]\n"))
        self.assertIn("x = [a for a in [c for c in d] if a not in e]\n", texts("x = [a for a in [c for c in d] if a in e]\n"))

    def test_a_sign_between_two_things_is_swapped_and_one_before_a_thing_is_not(self):
        self.assertIn("x = a - b\n", texts("x = a + b\n"))
        self.assertIn("x = a + 1\n", texts("x = a - 1\n"))
        self.assertIn("x = f(a) + g[0] - 2\n", texts("x = f(a) - g[0] - 2\n"))
        self.assertIn("x -= 1\n", texts("x += 1\n"))
        for unary in ("x = -1\n", "x = f(-a)\n", "x = [a, -b]\n", "def f():\n    return -a\n", "x = a if b else -c\n"):
            self.assertFalse([kind for _, kind in kinds(unary) if kind in ("- for +", "+ for -")], unary)

    def test_a_whole_number_is_one_more(self):
        self.assertIn("x = a[1]\n", texts("x = a[0]\n"))
        self.assertIn("x = 1001\n", texts("x = 1_000\n"))
        self.assertEqual(kinds("x = 1.5\n"), [(1, "the statement left out")])
        self.assertEqual(kinds("x = 0x10\n"), [(1, "the statement left out")])

    def test_wording_is_not_logic(self):
        """Nothing in quotes, in a comment or in a docstring is edited."""
        source = 'def f():\n    """a < b and not c, 3 times"""\n    x = "a == b or 10"  # if x >= 4: break\n'
        self.assertEqual(kinds(source), [(3, "the statement left out")])

    def test_min_max_any_all_only_where_they_are_called(self):
        self.assertIn("x = max(a, b)\n", texts("x = min(a, b)\n"))
        self.assertIn("x = all(a)\n", texts("x = any(a)\n"))
        self.assertIn("x = a.endswith(b)\n", texts("x = a.startswith(b)\n"))
        for left in ("min = 3\n", "x = f(max=3)\n", "x = a.min()\n", "x = a.any\n", "x = startswith\n"):
            self.assertEqual([kind for _, kind in kinds(left) if " for m" in kind or " for a" in kind or "with" in kind],
                             [], left)

    def test_a_condition_is_turned_round(self):
        self.assertIn("if not (a and b):\n    pass\n", texts("if a and b:\n    pass\n"))
        self.assertIn("while not (a):\n    pass\n", texts("while a:\n    pass\n"))
        self.assertIn("if a:\n    pass\nelif not (b):\n    pass\n", texts("if a:\n    pass\nelif b:\n    pass\n"))

    def test_a_return_returns_nothing(self):
        self.assertEqual(texts("def f():\n    return a\n"), ["def f():\n    return None\n"])
        self.assertEqual(kinds("def f():\n    return None\n"), [])
        self.assertEqual(kinds("def f():\n    return\n"), [])

    def test_a_plain_statement_is_left_out(self):
        self.assertEqual(texts("f(a)\n"), ["pass\n"])
        self.assertEqual(texts("x = a\n"), ["pass\n"])
        self.assertIn("def f():\n    pass\n    return a\n", texts("def f():\n    a.sort()\n    return a\n"))
        # Not a docstring, not a bare name, not a declaration with its type.
        self.assertEqual(kinds('"""the file"""\n\nclass A:\n    """a class"""\n\n    name: str = "a"\n'), [])

    def test_only_the_lines_asked_for(self):
        self.assertEqual({line for line, _ in kinds(THING)}, {2, 3, 4, 5, 6})
        self.assertEqual({line for line, _ in kinds(THING, {4})}, {4})
        self.assertEqual(kinds(THING, {4}), [(4, "the if turned round"), (4, ">= for >"), (4, "50 for 51")])
        self.assertEqual(kinds(THING, set()), [])
        self.assertEqual(kinds(THING, {1, 99}), [])
        # In the file's order: what `--limit` keeps is spread over the file by it.
        self.assertEqual([line for line, _ in kinds(THING)], [2, 2, 2, 3, 4, 4, 4, 5, 6])

    def test_a_file_that_begins_with_a_blank_line(self):
        self.assertEqual(kinds("\nx = a < b\n"), [(2, "the statement left out"), (2, "< for <=")])

    def test_a_line_can_ask_to_be_left_alone(self):
        self.assertEqual(kinds("x = a < b  # pragma: no mutate\ny = a < b\n"),
                         [(2, "the statement left out"), (2, "< for <=")])

    def test_what_is_shown_is_the_whole_of_the_lines_the_edit_is_in(self):
        source = "total = add(\n    1,\n    2,\n)\nrest = 3\n"
        by_kind = {edit.kind: edit for edit in mutate.edits(source, {1, 2})}
        self.assertEqual((by_kind["the statement left out"].was, by_kind["the statement left out"].now),
                         ("total = add(\n    1,\n    2,\n)", "pass"))
        self.assertEqual((by_kind["1 for 2"].line, by_kind["1 for 2"].was, by_kind["1 for 2"].now), (2, "    1,", "    2,"))
        last = mutate.edits("x = 1")  # no line end at the end of the file
        self.assertEqual([(edit.was, edit.now) for edit in last], [("x = 1", "pass"), ("x = 1", "x = 2")])

    def test_letters_of_more_than_one_byte_do_not_move_an_edit(self):
        source = 's = "żółw 🐢"; f(a)\nif s == "é" and a < b:\n    pass\n'
        made = texts(source)
        self.assertIn('s = "żółw 🐢"; pass\nif s == "é" and a < b:\n    pass\n', made)
        self.assertIn('s = "żółw 🐢"; f(a)\nif not (s == "é" and a < b):\n    pass\n', made)
        self.assertIn('s = "żółw 🐢"; f(a)\nif s == "é" and a <= b:\n    pass\n', made)

    def test_every_edit_compiles_and_changes_the_file(self):
        """On a real file: this tool's own."""
        source = (TOOLS / "mutate.py").read_text(encoding="utf-8")
        every = mutate.edits(source)
        self.assertGreater(len(every), 300)
        self.assertEqual(len({(edit.start, edit.end, edit.put) for edit in every}), len(every))
        for edit in mutate.spread(every, 60):
            made = edit.made(source)
            self.assertNotEqual(made, source)
            compile(made, "<edited>", "exec", dont_inherit=True)
            self.assertIn(edit.was, source)
            self.assertIn(edit.now, made)
        # Every `in` that compares gets its edit, and no loop's `in` does: here, and in this file's own long lines.
        for text in (source, Path(__file__).read_text(encoding="utf-8")):
            compares = sum(1 for node in ast.walk(ast.parse(text)) if isinstance(node, ast.Compare)
                           for op in node.ops if isinstance(op, ast.In))
            self.assertEqual(sum(1 for edit in mutate.edits(text) if edit.kind == "in for not in"), compares)

    def test_an_edit_that_would_not_compile_is_not_made(self):
        # `continue` for this `break` is no loop's: Python refuses it in a
        # `finally` before 3.8 and nowhere now, so the case is made by hand.
        with mock.patch.dict(mutate.WORDS, {"lambda": "def"}):
            self.assertEqual(kinds("f = lambda: 1\n"), [(1, "the statement left out"), (1, "1 for 2")])

    def test_a_file_that_is_not_python_has_no_edits(self):
        self.assertEqual(mutate.edits("def f(:\n"), [])
        self.assertEqual(mutate.edits(""), [])
        # Python ends a line at a lone `\r`: the lines would be counted wrong, and an edit put on the wrong one.
        self.assertEqual(mutate.edits("x = 1\ry = a < b\nz = 2\n"), [])


class WhichLinesAndWhichTests(unittest.TestCase):
    def git(self, root: Path, *arguments: str) -> None:
        subprocess.run(("git", "-C", str(root), "-c", "user.name=Mutate Test", "-c", "user.email=mutate@example.invalid",
                        "-c", "commit.gpgsign=false", *arguments), check=True, capture_output=True)

    def repository(self, root: Path) -> None:
        """`origin/main` has the file; the branch changed line 2 and
        committed it, and changed line 4 and did not."""
        tree(root, {"tools/thing.py": THING, "tools/test_thing.py": TEST_THING, "tools/gone.py": "x = 1\n"})
        self.git(root, "init", "-q", "-b", "main")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-q", "-m", "as main has it")
        self.git(root, "update-ref", "refs/remotes/origin/main", "HEAD")
        (root / "tools" / "thing.py").write_text(THING.replace("90", "80"), encoding="utf-8")
        (root / "tools" / "gone.py").unlink()
        self.git(root, "commit", "-q", "-a", "-m", "the branch")
        (root / "tools" / "thing.py").write_text(THING.replace("90", "80").replace("50", "40"), encoding="utf-8")
        tree(root, {"tools/extra.py": CALC, "tools/test_extra.py": "import extra\n", "tools/notes.txt": "x\n"})
        (root / "tools" / "test_thing.py").write_text(TEST_THING + "\n", encoding="utf-8")

    def test_the_lines_a_branch_changed_committed_or_not(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            self.repository(root)
            base = mutate.base_of(root)
            self.assertEqual(mutate.changed_lines(root, base, "tools/thing.py"), {2, 4})
            self.assertIsNone(mutate.changed_lines(root, base, "tools/extra.py"), "a new file is every line")
            self.assertEqual(mutate.changed_lines(root, base, "tools/test_extra.py"), None)
            # Python, changed or new, still there, and not a test.
            self.assertEqual(mutate.changed_files(root, base), ["tools/extra.py", "tools/thing.py"])

    def test_what_git_is_set_to_print_does_not_change_the_lines(self):
        """Colour in a diff hides its `@@` lines; a name that is not ASCII is
        quoted by `git diff --name-only` unless git is told otherwise."""
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            self.repository(root)
            tree(root, {"tools/\u00e9t\u00e9.py": "x = 1\n"})
            self.git(root, "add", "tools/\u00e9t\u00e9.py")
            self.git(root, "commit", "-q", "-m", "a name")
            (root / "tools" / "\u00e9t\u00e9.py").write_text("x = 2\n", encoding="utf-8")
            for key in ("color.ui", "color.diff"):
                self.git(root, "config", key, "always")
            # Three lines in a row: one hunk, `@@ -2,3 +2,3 @@`.
            (root / "tools" / "thing.py").write_text(THING.replace("90", "80").replace('"A"', '"a"').replace("50", "40"),
                                                     encoding="utf-8")
            base = mutate.base_of(root)
            self.assertEqual(mutate.changed_lines(root, base, "tools/thing.py"), {2, 3, 4})
            self.assertEqual(mutate.changed_files(root, base), ["tools/extra.py", "tools/thing.py", "tools/\u00e9t\u00e9.py"])

    def test_changed_tries_those_lines_and_no_others(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            self.repository(root)
            (root / "tools" / "test_extra.py").write_text(
                "import unittest\nimport extra\n\nclass T(unittest.TestCase):\n    def test(self):\n"
                "        self.assertEqual(extra.double(2), 4)\n", encoding="utf-8")
            before = snapshot(root)
            code, said, results, _ = mutated(root, "--changed")
            self.assertEqual(code, 0, said)
            self.assertEqual(sorted({(one["file"], one["line"]) for one in results}),
                             [("tools/extra.py", 2), ("tools/thing.py", 2), ("tools/thing.py", 4)])
            self.assertEqual(snapshot(root), before)
            # A file named is the lines it changed too; `--all` and a range say otherwise.
            self.assertEqual({one["line"] for one in mutated(root, "tools/thing.py")[2]}, {2, 4})
            self.assertEqual({one["line"] for one in mutated(root, "tools/thing.py", "--all")[2]}, {2, 3, 4, 5, 6})
            self.assertEqual({one["line"] for one in mutated(root, "tools/thing.py:5-6")[2]}, {5, 6})

    def test_with_no_git_a_file_is_every_line_and_changed_has_nothing(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            tree(root, {"tools/thing.py": THING, "tools/test_thing.py": TEST_THING})
            self.assertIsNone(mutate.base_of(root))
            self.assertEqual(mutate.changed_files(root, None), [])
            code, said, results, _ = mutated(root, "--changed")
            self.assertEqual((code, results), (2, None))
            self.assertIn("changes no Python file", said)

    def test_a_file_has_the_tests_beside_it_by_name(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where)
            tree(root, {name: "" for name in (
                "tools/a.py", "tools/test_a.py", "beta/a_test.py", "beta/b.py", "beta/b_test.py", "beta/test_b.py",
                "tools/sub/c.py", "tools/sub/test_c.py", "tools/test_c.py", "tools/d.py", "tools/e.py")})
            self.assertEqual(mutate.tests_of(root, "tools/a.py"), ["tools/test_a.py", "beta/a_test.py"])
            self.assertEqual(mutate.tests_of(root, "beta/b.py"), ["beta/b_test.py", "beta/test_b.py"])
            self.assertEqual(mutate.tests_of(root, "tools/sub/c.py"), ["tools/sub/test_c.py", "tools/test_c.py"])
            self.assertEqual(mutate.tests_of(root, "tools/d.py"), [])
            # With none by name: the tests that import it or name it, when they are few.
            tree(root, {"tools/test_one.py": "import d\n", "beta/two_test.py": 'run("d.py")\n',
                        "tools/test_three.py": "import dd\nfrom x import d_other\n", "tools/four.py": "import d\n"})
            self.assertEqual(mutate.tests_of(root, "tools/d.py"), ["tools/test_one.py", "beta/two_test.py"])
            tree(root, {f"tools/test_many_{number}.py": "from e import thing\n" for number in range(mutate.MENTIONS + 1)})
            self.assertEqual(mutate.tests_of(root, "tools/e.py"), [], "a file every test imports has no test of its own")
            tree(root, {"tools/f.py": "", **{f"tools/test_few_{number}.py": "import f\n" for number in range(mutate.MENTIONS)}})
            self.assertEqual(len(mutate.tests_of(root, "tools/f.py")), mutate.MENTIONS)

    def test_a_test_is_run_the_way_the_gate_runs_it(self):
        """If this fails because the gate's runners changed how they start a
        test, change `ready` and `CASES` to match."""
        self.assertIn('command = [sys.executable, "-m", "unittest", "discover",\n               "-s", tools.name, "-p", name]',
                      (TOOLS / "run_tool_tests.py").read_text(encoding="utf-8"))
        self.assertIn("[sys.executable, name], cwd=beta", (REPO / "beta" / "run_tests.py").read_text(encoding="utf-8"))
        # A tools test: what `discover` finds, from the root, with the root looked in first.
        self.assertIn("unittest.defaultTestLoader.discover(start, pattern)", mutate.CASES)
        self.assertIn("sys.path[0] = os.getcwd()", mutate.CASES)
        compile(mutate.CASES, "cases.py", "exec", dont_inherit=True)
        with tempfile.TemporaryDirectory() as where:
            root, scratch = Path(where) / "tree", Path(where) / "scratch"
            tree(root, {"tools/test_x.py": TEST_LOOP, "tools/loop.py": LOOP, "tools/sub/__init__.py": "",
                        "tools/sub/test_y.py": TEST_LOOP.replace("import loop", "import loop\nimport tools.loop"),
                        "beta/x_test.py": "import unittest\n\nclass T(unittest.TestCase):\n    def test(self):\n"
                                          "        pass\n\nunittest.main()\n",
                        "beta/plain_test.py": "assert 1\n", "beta/red_test.py": "raise SystemExit(1)\n",
                        "tools/test_three.py": "import unittest\n\nclass T(unittest.TestCase):\n" + "".join(
                            f"    def test_{name}(self):\n        self.assertTrue({name == 'd'})\n" for name in "abcd")})
            tree(scratch, {"cases.py": mutate.CASES})
            python, cases = (sys.executable, "-B"), str(scratch / "cases.py")
            env = dict(os.environ)

            def readied(test: str):
                one, note = mutate.ready(root, root, scratch, env, test)
                return ((one.command, one.folder) if one else None), note

            self.assertEqual(readied("tools/test_x.py"), (((*python, cases, "tools", "test_x.py", "-", "-"), "."), ""))
            # One in a package below `tools/`, which `discover` finds too, and which may import from the root.
            self.assertEqual(readied("tools/sub/test_y.py"), (((*python, cases, "tools", "test_y.py", "-", "-"), "."), ""))
            # A script in `beta/` runs from `beta/`; one of `unittest` cases stops at its first failure.
            self.assertEqual(readied("beta/plain_test.py"), (((*python, "plain_test.py"), "beta"), ""))
            self.assertEqual(readied("beta/x_test.py"), (((*python, "x_test.py", "-f"), "beta"), ""))
            self.assertEqual(readied("beta/red_test.py"), (None, f"beta/red_test.py is not run: it does not pass in the copy "
                                                                 f"before any edit (exit 1). {mutate.WHY_NOT}"))
            # Three left out are named, all three, and no more is hinted at.
            self.assertIn("3 of its 4 tests do not pass in the copy before any edit and are left out "
                          "(T.test_a, T.test_b, T.test_c). The copy", readied("tools/test_three.py")[1])
            # What comes after a space: words in the names of a tools test, and for a script its own.
            self.assertEqual(readied("tools/test_x.py Counts"),
                             (((*python, cases, "tools", "test_x.py", "-", "-", "Counts"), "."), ""))
            self.assertEqual(readied("tools/test_x.py NoSuchTest"),
                             (None, "tools/test_x.py NoSuchTest is not run: no test in it was found to run."))
            self.assertEqual(readied("beta/plain_test.py word"), (((*python, "plain_test.py", "word"), "beta"), ""))

    def test_a_range_is_first_to_last(self):
        self.assertEqual(mutate.parse_target("a.py"), ("a.py", None))
        self.assertEqual(mutate.parse_target("a.py:7"), ("a.py", {7}))
        self.assertEqual(mutate.parse_target("a.py:7-9"), ("a.py", {7, 8, 9}))
        with self.assertRaises(ValueError):
            mutate.parse_target("a.py:seven")
        with self.assertRaises(ValueError):
            mutate.parse_target("a.py:9-7")

    def test_too_many_edits_are_thinned_evenly(self):
        self.assertEqual(mutate.spread(list(range(10)), 5), [0, 2, 4, 6, 8])
        self.assertEqual(mutate.spread(list(range(3)), 5), [0, 1, 2])


class ARun(unittest.TestCase):
    """One run over three small files, and what came of it."""

    @classmethod
    def setUpClass(cls):
        cls.where = tempfile.TemporaryDirectory()
        cls.root = Path(cls.where.name) / "tree"
        tree(cls.root, {
            "tools/thing.py": THING, "tools/test_thing.py": TEST_THING,
            "beta/calc.py": CALC, "beta/calc_test.py": CALC_TEST,
            "tools/loop.py": LOOP, "tools/test_loop.py": TEST_LOOP,
            "docs/note.md": "the rest of the tree\n", "README.md": "a tree\n",
            ".git/HEAD": "not for a test to find\n", "target/built": "big\n", "tools/__pycache__/thing.pyc": "stale\n",
        })
        cls.before = snapshot(cls.root)
        cls.code, cls.said, cls.results, cls.scratch = mutated(
            cls.root, "tools/thing.py", "beta/calc.py", "tools/loop.py", "--jobs", "2", slack=3, env={
                "MUTATE_FAKE_TOKEN": "x", "GH_TOKEN": "x", "SSH_AUTH_SOCK": "/nowhere", "SOME_API_KEY": "x",
                "A_SECRET_OF_MINE": "x", "DB_PASSWORD": "x", "GIT_ASKPASS": "x", "KEPT_AS_IT_WAS": "yes",
                "OUTER_HOME": os.path.expanduser("~"), "OUTER_ROOT": str(cls.root)})

    @classmethod
    def tearDownClass(cls):
        cls.where.cleanup()

    def of(self, name: str) -> dict:
        return {(one["line"], one["kind"]): one["verdict"] for one in self.results if one["file"] == name}

    def test_it_says_which_edits_no_test_noticed(self):
        self.assertEqual(self.code, 0, self.said)
        thing = self.of("tools/thing.py")
        self.assertEqual(len(thing), 9)
        # The tests hold the three grades and neither boundary.
        self.assertEqual({edit for edit, verdict in thing.items() if verdict == "unnoticed"},
                         {(2, ">= for >"), (2, "90 for 91"), (4, ">= for >"), (4, "50 for 51")})
        self.assertIn("mutate: 19 edits tried on 3 files; the tests noticed 14 (3 by never finishing).", self.said)
        self.assertIn("5 went unnoticed.", self.said)
        self.assertIn("\n  tools/thing.py:4  50 for 51\n      - if score >= 50:\n      + if score >= 51:\n", self.said)
        self.assertNotIn("the if turned round", self.said, "an edit that was noticed is not printed")

    def test_a_test_in_beta_is_run_as_a_script_from_beta(self):
        # `calc_test.py` fails anywhere else, and a test that fails before any edit is not run.
        self.assertEqual(self.of("beta/calc.py"), {(2, "+ for -"): "unnoticed", (2, "returns None"): "noticed"})

    def test_an_edit_that_never_ends_is_stopped_and_counts_as_noticed(self):
        loop = self.of("tools/loop.py")
        self.assertEqual(len(loop), 8)
        # Counting down for ever, not counting at all, and a loop that runs
        # while it should not (`count(0)` never comes back).
        self.assertEqual({edit for edit, verdict in loop.items() if verdict == "hung"},
                         {(3, "the while turned round"), (4, "+= for -="), (4, "the statement left out")})
        self.assertNotIn("unnoticed", loop.values())

    def test_the_tests_were_signed_out_and_in_a_copy(self):
        """`test_thing.py` fails if it can see a token, the real home folder,
        a `.git` or the tree itself; had it failed, nothing of `thing.py`
        would have been tried."""
        self.assertEqual(len(self.of("tools/thing.py")), 9, self.said)
        self.assertNotIn("is not run", self.said)

    def test_the_tree_is_as_it_was_and_the_copy_is_gone(self):
        self.assertEqual(snapshot(self.root), self.before)
        self.assertEqual(len(self.scratch), 1)
        self.assertFalse(self.scratch[0].exists())
        self.assertNotIn(self.root.resolve(), [self.scratch[0].resolve(), *self.scratch[0].resolve().parents])


class WhatItWillNotJudgeBy(unittest.TestCase):
    def setUp(self):
        where = tempfile.TemporaryDirectory()
        self.addCleanup(where.cleanup)
        self.root = Path(where.name) / "tree"
        tree(self.root, {"tools/thing.py": THING, "tools/test_thing.py": TEST_THING})

    def test_tests_that_do_not_run_the_file(self):
        """Broken outright, the file's tests still pass: they say nothing of it."""
        tree(self.root, {"tools/lonely.py": CALC})
        code, said, results, scratch = mutated(self.root, "tools/lonely.py", "--test", "tools/test_thing.py")
        self.assertEqual((code, results), (2, None))
        self.assertIn("tools/lonely.py is left alone: broken outright, its tests still pass (tools/test_thing.py)", said)
        self.assertFalse(scratch[0].exists())

    def test_a_test_that_fails_before_any_edit(self):
        tree(self.root, {"tools/test_red.py": "import unittest\nimport thing\n\nclass T(unittest.TestCase):\n"
                                              "    def test(self):\n        self.assertEqual(thing.grade(1), 'A')\n"})
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_red.py")
        self.assertEqual((code, results), (2, None))
        self.assertIn("tools/test_red.py is not run: it does not pass in the copy before any edit (1 of its 1 tests fail)",
                      said)
        self.assertIn("tools/thing.py is left alone: none of its tests passes in the copy", said)
        # Beside one that passes, the one that passes is what edits are told by.
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_red.py", "--test",
                                         "tools/test_thing.py")
        self.assertEqual((code, len(results)), (0, 9), said)
        self.assertEqual({one["by"] for one in results}, {None, "tools/test_thing.py"})
        self.assertNotIn("is left alone", said)

    def test_a_test_file_that_runs_no_tests(self):
        """The trap: a file of test cases none of which is found. Every edit
        would go 'unnoticed', and mean nothing."""
        tree(self.root, {"tools/test_none.py": "import unittest\nimport thing\n\nclass T(unittest.TestCase):\n"
                                               "    def check(self):\n        self.assertEqual(thing.grade(1), 'A')\n"})
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_none.py")
        self.assertEqual((code, results), (2, None))
        self.assertIn("tools/test_none.py is not run: no test in it was found to run.", said)

    def test_the_tests_that_cannot_pass_in_the_copy_are_left_out_and_the_rest_used(self):
        """Fourteen of the 252 test files in `tools/` have a test or a few
        that ask git about the tree, and the copy has no `.git`."""
        needs = ("class NeedsTheRepository(unittest.TestCase):\n"
                 "    def test_it_is_one(self):\n"
                 "        self.assertTrue((Path(__file__).resolve().parent.parent / '.git').exists())\n\n"
                 "    def test_it_has_a_remote(self):\n"
                 "        self.fail('fatal: not a git repository')\n\n\n")
        mixed = TEST_THING.replace("class Grades(unittest.TestCase):", needs + "class Grades(unittest.TestCase):")
        self.assertIn(needs, mixed)
        tree(self.root, {"tools/test_mixed.py": mixed, ".git/HEAD": "ref\n"})
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_mixed.py")
        self.assertEqual((code, len(results or [])), (0, 9), said)
        self.assertIn("mutate: tools/test_mixed.py: 2 of its 5 tests do not pass in the copy before any edit and are left "
                      "out (NeedsTheRepository.test_it_has_a_remote, NeedsTheRepository.test_it_is_one). The copy has no "
                      "`.git`", said)
        self.assertEqual({(one["line"], one["kind"]) for one in results if one["verdict"] == "unnoticed"},
                         {(2, ">= for >"), (2, "90 for 91"), (4, ">= for >"), (4, "50 for 51")})
        # Named by a word, the tests that cannot pass are not among the ones run, and nothing is said of them.
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_mixed.py Grades")
        self.assertEqual((code, len(results or [])), (0, 9), said)
        self.assertNotIn("left out", said)
        self.assertEqual({one["by"] for one in results}, {None, "tools/test_mixed.py Grades"})

    def test_tests_that_notice_nothing_are_said_to(self):
        tree(self.root, {"tools/test_idle.py": "import unittest\nimport thing\n\nclass T(unittest.TestCase):\n"
                                               "    def test(self):\n        self.assertTrue(callable(thing.grade))\n"})
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_idle.py")
        self.assertEqual((code, {one["verdict"] for one in results}), (0, {"unnoticed"}))
        self.assertIn("mutate: not one of the 9 edits to tools/thing.py was noticed. Its tests most likely run few of the "
                      "lines that were edited: name the tests that do with --test.", said)
        # The same of tests that run one corner of it; and nothing of the kind of tests that hold most of it.
        tree(self.root, {"tools/wide.py": "".join(f"def f{number}(a):\n    return a + {number + 1}\n" for number in range(12)),
                         "tools/test_wide.py": "import unittest\nimport wide\n\nclass T(unittest.TestCase):\n"
                                               "    def test(self):\n        self.assertEqual(wide.f0(5), 6)\n"})
        code, said, results, _ = mutated(self.root, "tools/wide.py")
        noticed = sum(1 for one in results if one["verdict"] != "unnoticed")
        self.assertEqual((code, noticed, len(results)), (0, 3, 36), said)
        self.assertIn("mutate: only 3 of the 36 edits to tools/wide.py were noticed.", said)
        self.assertNotIn("edits to tools/thing.py", mutated(self.root, "tools/thing.py")[1])

    def test_a_file_with_no_test_is_left_alone_and_a_test_named_must_be_there(self):
        tree(self.root, {"tools/lonely.py": CALC})
        code, said, results, scratch = mutated(self.root, "tools/lonely.py")
        self.assertEqual((code, results, scratch), (2, None, []))
        self.assertIn("tools/lonely.py is left alone: no test is beside it by name", said)
        code, said, _, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_nowhere.py")
        self.assertEqual(code, 2)
        self.assertIn("there is no test at tools/test_nowhere.py", said)
        self.assertEqual(mutated(self.root, "tools/nowhere.py")[0], 2)
        self.assertEqual(mutated(self.root)[0], 2)

    def test_strict_fails_on_an_unnoticed_edit_and_a_limit_thins_them(self):
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--strict", "--limit", "3")
        self.assertEqual((code, len(results)), (1, 3), said)
        self.assertIn("mutate: 9 edits apply; trying 3 of them, evenly spread (--limit 3)", said)
        self.assertEqual(mutated(self.root, "tools/thing.py:3", "--strict")[0], 0, "its one edit is noticed")
        # The limit is the most tried over every file named, not the least each file gets.
        tree(self.root, {f"tools/more{n}.py": THING for n in range(3)})
        tree(self.root, {f"tools/test_more{n}.py": TEST_THING.replace("import thing", f"import more{n} as thing")
                         for n in range(3)})
        code, said, results, _ = mutated(self.root, "tools/thing.py", *[f"tools/more{n}.py" for n in range(3)],
                                         "--limit", "2")
        self.assertEqual((code, len(results)), (0, 2), said)
        self.assertIn("mutate: 36 edits apply; trying 2 of them", said)

    def test_one_file_left_alone_leaves_the_rest_and_a_terminal_is_told_how_far(self):
        (self.root / "tools" / "latin.py").write_bytes(b"x = '\xe9'\n")
        code, said, results, _ = mutated(self.root, "tools/latin.py", "tools/thing.py", "--limit", "1", "--jobs", "0",
                                         tty=True)
        self.assertEqual((code, [one["file"] for one in results]), (0, ["tools/thing.py"]), said)
        self.assertIn("mutate: tools/latin.py is not UTF-8; left alone", said)
        self.assertIn("\r  1 of 1\r" + " " * 30 + "\r", said)

    def test_tests_that_all_skip_in_the_copy(self):
        """They pass, and ask nothing: every edit would go 'unnoticed'."""
        tree(self.root, {"tools/test_skips.py": TEST_THING.replace(
            "class Grades(unittest.TestCase):", "@unittest.skipUnless(os.environ.get('GH_TOKEN'), 'a login')\n"
                                                "class Grades(unittest.TestCase):")})
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--test", "tools/test_skips.py Grades",
                                         env={"GH_TOKEN": "not one"})
        self.assertEqual((code, results), (2, None), said)
        self.assertIn("tools/test_skips.py Grades is not run: every test in it skips in the copy", said)


class SignedOutAndStopped(unittest.TestCase):
    def test_what_a_test_is_given(self):
        with tempfile.TemporaryDirectory() as where:
            root = Path(where) / "tree"
            root.mkdir()
            subprocess.run(("git", "-C", str(root), "init", "-q"), check=True, capture_output=True)
            for key, value in (("user.name", "Mutate Test"), ("user.email", "mutate@example.invalid"),
                               ("credential.helper", "store"), ("url.ssh://example.invalid/.insteadOf", "https://x/")):
                subprocess.run(("git", "-C", str(root), "config", key, value), check=True, capture_output=True)
            home = Path(where) / "home"
            given = mutate.signed_out({
                "PATH": "/bin", "LANG": "C", "HOME": "/real/home", "GH_TOKEN": "t", "GITHUB_TOKEN": "t", "GH_HOST": "h",
                "CLOUDFLARE_API_TOKEN": "t", "OPENAI_APIKEY": "k", "AWS_SECRET_ACCESS_KEY": "k", "PGPASSWORD": "p",
                "SSH_AUTH_SOCK": "s", "SSH_ASKPASS": "a", "GIT_ASKPASS": "a", "XDG_CONFIG_HOME": "/real/config",
                "NPM_CONFIG_PASSWD": "p", "my_credentials": "c", "GITHUB_ACTIONS": "true",
                # The repository, by way of a hook in a linked worktree, and a credential helper by way of git's config.
                "GIT_DIR": "/real/.git/worktrees/w", "GIT_INDEX_FILE": "/real/index", "GIT_WORK_TREE": "/real",
                "GIT_CONFIG_GLOBAL": "/real/home/.gitconfig", "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "credential.helper",
                "GIT_CONFIG_VALUE_0": "osxkeychain", "GIT_CONFIG_PARAMETERS": "'credential.helper'='store'",
                # Sign-ins by other names, files that hold them, and the folder it was started from.
                "GITHUB_PAT": "t", "AWS_ACCESS_KEY_ID": "k", "OPENAI_KEY": "k", "MYSQL_PWD": "p", "KUBECONFIG": "/real/k",
                "NETRC": "/real/.netrc", "PWD": "/real", "OLDPWD": "/real/tools",
                # A sign-in by its value, whatever it is called.
                "DATABASE_URL": "postgres://someone:a-password@db.example.invalid/x",
                "HTTPS_PROXY": "http://someone:a-password@proxy.example.invalid:8080",
                # Not one of those, though the letters are there.
                "MANPATH": "/usr/share/man", "PYTHON_KEYRING_BACKEND": "x", "KEYBOARD": "us",
                "HOMEPAGE": "https://example.invalid/a:b@c", "NO_PROXY": "localhost",
                "HTTP_PROXY": "http://proxy.example.invalid:8080",
            }, home, root)
            self.assertEqual({name for name in given if name not in (
                "HOME", "USERPROFILE", "XDG_CONFIG_HOME", "GH_CONFIG_DIR", "GH_PROMPT_DISABLED", "GIT_CONFIG_NOSYSTEM",
                "GIT_TERMINAL_PROMPT", "GIT_SSH_COMMAND", "PYTHONDONTWRITEBYTECODE", "PYTHONHASHSEED", "PYTHONUSERBASE")},
                {"PATH", "LANG", "GITHUB_ACTIONS", "MANPATH", "PYTHON_KEYRING_BACKEND", "KEYBOARD", "HOMEPAGE", "NO_PROXY",
                 "HTTP_PROXY"})
            self.assertEqual((given["HOME"], given["GH_CONFIG_DIR"], given["XDG_CONFIG_HOME"]),
                             (str(home), str(home / "gh"), str(home / ".config")))
            self.assertEqual(list((home / "gh").iterdir()), [])
            # Git is given the name and the address, and nothing else it was set up with.
            listed = subprocess.run(("git", "config", "--file", str(home / ".gitconfig"), "--list"), check=True,
                                    capture_output=True, text=True).stdout.splitlines()
            self.assertEqual(sorted(listed), ["user.email=mutate@example.invalid", "user.name=Mutate Test"])

    @unittest.skipIf(os.name == "nt", "process groups")
    def test_a_test_that_is_stopped_takes_what_it_started_with_it(self):
        """An edit that never ends is often a test waiting on a child; the
        child must not be left running on the machine."""
        with tempfile.TemporaryDirectory() as where:
            noted = Path(where) / "pid"
            parent = textwrap.dedent(f"""\
                import subprocess, sys, time
                child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"])
                open({str(noted)!r}, "w").write(str(child.pid))
                time.sleep(120)
                """)
            began = time.monotonic()
            code, took = mutate.run([sys.executable, "-c", parent], Path(where), dict(os.environ), 1.5)
            self.assertIsNone(code)
            self.assertLess(time.monotonic() - began, 30)
            self.assertGreaterEqual(took, 1.5)
            child = int(noted.read_text())
            for _ in range(100):
                try:
                    os.kill(child, 0)
                except ProcessLookupError:
                    break
                except PermissionError:
                    self.fail("the child's number went to another user's process")
                time.sleep(0.05)
            else:
                os.kill(child, 9)
                self.fail("the child of a stopped test was still running five seconds later")
        self.assertEqual(mutate.run([sys.executable, "-c", "raise SystemExit(3)"], Path.cwd(), dict(os.environ), 30)[0], 3)

    @unittest.skipIf(os.name == "nt", "process groups")
    def test_nothing_a_test_started_outlives_it(self):
        """A child in a session of its own (as `start_new_session=True` and
        this tool's own tests make) leaves the group; one a passing test
        forgot is still in it when the test ends. Neither is left running."""
        with tempfile.TemporaryDirectory() as where:
            noted = Path(where) / "pids"
            leaves = textwrap.dedent(f"""\
                import subprocess, sys, time
                sleeper = [sys.executable, "-c", "import time; time.sleep(120)"]
                pids = [subprocess.Popen(sleeper, start_new_session=True).pid, subprocess.Popen(sleeper).pid]
                with open({str(noted)!r}, "a") as out:
                    out.write(" ".join(map(str, pids)) + "\\n")
                """)
            # At its limit: both.
            code, _ = mutate.run([sys.executable, "-c", leaves + "time.sleep(120)\n"], Path(where), dict(os.environ), 1.0)
            self.assertIsNone(code)
            gone(self, [int(pid) for pid in noted.read_text().split()])
            # Ended by itself: the one in its group, at once.
            noted.unlink()
            self.assertEqual(mutate.run([sys.executable, "-c", leaves], Path(where), dict(os.environ), 30)[0], 0)
            elsewhere, in_group = map(int, noted.read_text().split())
            gone(self, [in_group])
            os.kill(elsewhere, signal.SIGKILL)  # a run of its own would have, at its end: as here
            noted.unlink()
            root = Path(where) / "tree"
            tree(root, {"tools/thing.py": THING, "tools/test_leaves.py": textwrap.dedent(f"""\
                import unittest
                import thing

                class T(unittest.TestCase):
                    def test(self):
                        exec({leaves!r})
                        self.assertEqual(thing.grade(95), "A")
                """)})
            code, said, results, _ = mutated(root, "tools/thing.py:3", "--test", "tools/test_leaves.py")
            self.assertEqual((code, len(results)), (0, 1), said)
            gone(self, [int(pid) for pid in noted.read_text().split()])


class TheCopy(unittest.TestCase):
    @unittest.skipUnless(sys.platform in ("darwin", "linux"), "cp")
    def test_cp_makes_it_where_it_can(self):
        """Copy-on-write: a real copy of the tree for each of `--jobs` is
        gigabytes on a disk that may not have them."""
        with tempfile.TemporaryDirectory() as where:
            tree(Path(where) / "a", {"x.py": "x\n"})
            with mock.patch.object(mutate.shutil, "copytree", side_effect=AssertionError("cp worked")):
                mutate.clone(Path(where) / "a", Path(where) / "b")
            self.assertEqual(snapshot(Path(where) / "b"), snapshot(Path(where) / "a"))

    @unittest.skipIf(os.name == "nt", "links")
    def test_where_cp_fails_it_is_copied_anyway_links_and_all(self):
        with tempfile.TemporaryDirectory() as where:
            where = Path(where)
            tree(where / "a", {"x.py": "x\n", "sub/y.py": "y\n"})
            (where / "a" / "sub" / "link.py").symlink_to("y.py")
            (where / "f.py").write_text("f\n", encoding="utf-8")

            def half_done(command, **_):  # a cp that fails, leaving half a folder behind
                if Path(command[-1]).name == "b":
                    tree(Path(command[-1]), {"half": ""})
                return subprocess.CompletedProcess(command, 1)

            with mock.patch.object(mutate.subprocess, "run", side_effect=half_done):
                mutate.clone(where / "a", where / "b")
                mutate.clone(where / "f.py", where / "g.py")
            self.assertEqual(snapshot(where / "b"), snapshot(where / "a"))
            self.assertTrue((where / "b" / "sub" / "link.py").is_symlink())
            self.assertEqual((where / "g.py").read_text(encoding="utf-8"), "f\n")


class TheTreeIsNeverWritten(unittest.TestCase):
    def setUp(self):
        where = tempfile.TemporaryDirectory()
        self.addCleanup(where.cleanup)
        self.where = Path(where.name)
        self.root = self.where / "tree"
        tree(self.root, {"tools/thing.py": THING, "tools/test_thing.py": TEST_THING})

    def git(self, *arguments: str) -> str:
        return subprocess.run(("git", "-C", str(self.root), "-c", "user.name=Mutate Test", "-c",
                               "user.email=mutate@example.invalid", "-c", "commit.gpgsign=false", *arguments),
                              check=True, capture_output=True, text=True).stdout

    def test_run_from_a_hook_its_tests_do_not_reach_the_repository(self):
        """A hook in a linked worktree has GIT_DIR and GIT_INDEX_FILE set. A
        test that commits in a folder of its own, as many here do, would
        commit to the repository it names, and move its branch."""
        commits = TEST_THING.replace("class WhereItRuns(unittest.TestCase):", textwrap.dedent('''\
            class CommitsInAFolderOfItsOwn(unittest.TestCase):
                def test_commits(self):
                    import subprocess, tempfile
                    with tempfile.TemporaryDirectory() as where:
                        for arguments in (("init", "-q"), ("-c", "user.name=t", "-c", "user.email=t@example.invalid",
                                                           "commit", "-q", "--allow-empty", "-m", "a test's own")):
                            subprocess.run(("git", "-C", where, *arguments), check=True, capture_output=True)


            class WhereItRuns(unittest.TestCase):'''))
        tree(self.root, {"tools/test_thing.py": commits})
        self.git("init", "-q", "-b", "main")
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "the tree")
        refs, index = self.git("for-each-ref"), (self.root / ".git" / "index").read_bytes()
        code, said, results, _ = mutated(self.root, "tools/thing.py", "--limit", "2", env={
            "GIT_DIR": str(self.root / ".git"), "GIT_INDEX_FILE": str(self.root / ".git" / "index"),
            "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "credential.helper", "GIT_CONFIG_VALUE_0": "store"})
        self.assertEqual((code, len(results or [])), (0, 2), said)
        self.assertEqual(self.git("for-each-ref"), refs)
        self.assertEqual((self.root / ".git" / "index").read_bytes(), index)

    def test_a_file_named_whole_is_edited_in_the_copy(self):
        relative = mutated(self.root, "tools/thing.py", "--limit", "3")
        whole = mutated(self.root, str(self.root / "tools" / "thing.py"), "--test", str(self.root / "tools" / "test_thing.py"),
                        "--limit", "3")
        self.assertEqual(whole[0], 0, whole[1])
        self.assertEqual([(one["file"], one["line"], one["kind"], one["verdict"]) for one in whole[2]],
                         [(one["file"], one["line"], one["kind"], one["verdict"]) for one in relative[2]])

    @unittest.skipIf(os.name == "nt", "links")
    def test_a_file_outside_the_tree_is_not_edited(self):
        tree(self.where, {"elsewhere/other.py": CALC, "elsewhere/test_other.py": "import other\n"})
        before = snapshot(self.where / "elsewhere")
        (self.root / "tools" / "linked.py").symlink_to(self.where / "elsewhere" / "other.py")
        for named in (str(self.where / "elsewhere" / "other.py"), "../elsewhere/other.py", "tools/linked.py"):
            code, said, results, scratch = mutated(self.root, named, "--test", "tools/test_thing.py")
            self.assertEqual((code, results, scratch), (2, None, []), named)
            self.assertIn("is not in the tree at", said)
        self.assertEqual(snapshot(self.where / "elsewhere"), before)
        # A link inside the tree is followed to the file it names.
        (self.root / "tools" / "alias.py").symlink_to("thing.py")
        self.assertEqual({one["file"] for one in mutated(self.root, "tools/alias.py", "--test", "tools/test_thing.py",
                                                         "--limit", "2")[2]},
                         {"tools/thing.py"})


class Interrupted(unittest.TestCase):
    """Stopped by Ctrl-C or a signal, it stops what it started and deletes
    its copy, and does not first try every edit left."""

    @unittest.skipIf(os.name == "nt", "signals")
    def test_a_signal_stops_the_run_its_tests_and_the_copy(self):
        for number in (signal.SIGTERM, signal.SIGINT):
            with tempfile.TemporaryDirectory() as where:
                root, notes, tmp = Path(where) / "tree", Path(where) / "notes", Path(where) / "tmp"
                tmp.mkdir()
                tree(root, {"tools/mutate.py": (TOOLS / "mutate.py").read_text(encoding="utf-8"),
                            "tools/slow.py": "".join(f"def f{n}(a):\n    return a < {n}\n" for n in range(4)),
                            "tools/test_slow.py": textwrap.dedent(f"""\
                                import os, subprocess, sys, time, unittest
                                import slow

                                class T(unittest.TestCase):
                                    def test(self):
                                        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(120)"],
                                                                 start_new_session=True)
                                        with open({str(notes)!r}, "a") as out:
                                            out.write(f"{{os.getpid()}} {{child.pid}}\\n")
                                        time.sleep(0.5)
                                        self.assertTrue(slow.f0(-1))
                                """)})
                began = time.monotonic()
                # Ctrl-C as a terminal has it, even where this runs with SIGINT ignored (started in the background).
                start = ("import runpy, signal, sys; signal.signal(signal.SIGINT, signal.default_int_handler); "
                         "sys.argv = ['tools/mutate.py', 'tools/slow.py', '--jobs', '1']; "
                         "runpy.run_path('tools/mutate.py', run_name='__main__')")
                process = subprocess.Popen((sys.executable, "-B", "-c", start), cwd=root, env={**os.environ, "TMPDIR": str(tmp)},
                                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
                # The run before any edit, and the first edit's: then stop it, with a dozen edits to go.
                while (len(notes.read_text().splitlines()) if notes.exists() else 0) < 2 and time.monotonic() - began < 60:
                    time.sleep(0.05)
                process.send_signal(number)
                said, _ = process.communicate(timeout=60)
                self.assertLess(time.monotonic() - began, 8, said)
                self.assertEqual(process.returncode, 130, said)
                self.assertIn("mutate: stopped", said)
                self.assertLessEqual(len(notes.read_text().splitlines()), 3, "it went on trying edits")
                gone(self, [int(pid) for line in notes.read_text().splitlines() for pid in line.split()])
                self.assertEqual(list(tmp.iterdir()), [], "its copy of the tree was left behind")


class TheWords(unittest.TestCase):
    def test_every_option_the_head_names_is_one(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), self.assertRaises(SystemExit) as stopped:
            mutate.main(["--help"])
        self.assertEqual(stopped.exception.code, 0)
        named = set(re.findall(r"(?<![\w-])--[a-z][a-z-]*", mutate.__doc__))
        self.assertGreaterEqual(named, {"--changed", "--all", "--test", "--jobs", "--strict"})
        for option in named:
            self.assertIn(option, out.getvalue())
        # Four copies at the most, however many cores: each runs a test at a time, and some of those start more.
        out = io.StringIO()
        with mock.patch.object(mutate.os, "cpu_count", return_value=64), contextlib.redirect_stdout(out), \
                self.assertRaises(SystemExit):
            mutate.main(["--help"])
        self.assertIn("how many copies to run in at once (default: 4)", " ".join(out.getvalue().split()))

    def test_the_guide_says_it_is_there(self):
        guide = (REPO / "docs" / "VERSION_CONTROL.md").read_text(encoding="utf-8")
        self.assertIn("python3 tools/mutate.py --changed", guide)


if __name__ == "__main__":
    unittest.main()
