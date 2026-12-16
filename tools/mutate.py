#!/usr/bin/env python3
"""Which edits to a Python change no test would notice.

    python3 tools/mutate.py --changed
    python3 tools/mutate.py beta/live_check.py
    python3 tools/mutate.py tools/ci_gate.py:243-281
    python3 tools/mutate.py beta/held_versions.py --all --test beta/held_versions_test.py

A test that passes says the code does what the test asks. It does not say
the test asks much. This makes one small edit at a time to the lines you
changed (a `<` for a `<=`, an `and` for an `or`, a condition turned round, a
statement left out) and runs the tests after each. An edit the tests notice
is a line they hold. An edit they do not notice is printed: either a place
the tests do not hold the code to, or an edit that changes nothing a caller
could see.

WHY IT IS HERE. On 2026-12-15 two changes to the site's publishing scripts
were each given to a second model to review, with the diff and nothing
else, and each time it wrote a runner like this one from nothing before it
could start. Between them the two runs tried 385 edits and found 47 places
where the tests, all passing, held the code to nothing: a fixture whose
version string repeated itself, so that "begins with" and "contains" could
not be told apart; a list that was remembered when it was a word or a
number; a time limit that the second half of a loop did not keep. Each got
a check that same day. The runner is the part worth keeping.

WHAT IT CHANGES. Nothing of yours. The edits are made in a copy of the tree
in the system's temporary folder, each is undone before the next, and the
copy is deleted at the end. Doing this by hand in the worktree you are about
to ship is how a half-restored file gets committed.

  * The copy is the whole checkout without `.git` and the build folder. On
    a Mac it shares the checkout's disk (copy-on-write: under a second, and
    no space until a file changes); where the disk cannot do that it is a
    real copy, the size of the checkout, once for each of `--jobs`. A file
    or a test is named by its path from the root of the tree, or whole; one
    outside the tree, or reached by a link that leads out of it, is refused:
    an edit is written to the copy by that path.
  * THE TESTS RUN SIGNED OUT. An edit can turn round the very condition
    that keeps a script from merging, pushing or deploying, and the tests
    then run that script. So they are given a home folder that is new and
    empty, no variable whose name says token, secret, password or key, or
    whose value is an address with a password in it, none of git's own (a hook in a worktree sets `GIT_DIR`, and a test that
    commits in a folder of its own would commit to the repository it
    names), no `gh` login, no git credential helper and no ssh. Git keeps
    your name and address, so a test that commits in a folder of its own
    still can. It is not a sandbox: a test that looks for your home folder
    by your user name, not by `HOME`, finds it.
  * A test that needs more than that (the repository, a login) does not
    pass in the copy before any edit. In a `tools/test_*.py` the tests that
    do not pass are named and left out, and the edits are told by the rest
    of the file; any other test script is named and not run.
  * The tests are run with `python3 -B`: a test run leaves compiled files
    behind, and one left from an edit of the same length made in the same
    second is run in place of the file that was put back.
  * Each test runs in its own process group with a time limit (four times
    what it took unedited, and ten seconds). At the limit it is killed with
    everything it started, in its group or in a session of its own; what a
    test that ends by itself leaves running is killed with its group, or,
    in a session of its own, at the end of the run. An edit that makes a
    loop endless counts as noticed. Ctrl-C, SIGTERM or SIGHUP stops the
    tests too and deletes the copy.
  * Before a file's edits are tried, the file is broken outright. If the
    tests still pass, they do not run that file from the copy at all (they
    start another program, or read another tree), nothing they say of it
    would mean anything, and it is said and skipped.

WHAT IT TRIES. By default the lines of each file that differ from where the
branch left `origin/main`, committed or not; `--all` or a range
(`file:10-80`) says otherwise. On those lines: each comparison swapped for
its neighbour, `and`/`or`, `not` dropped, `in`/`is` turned round,
`True`/`False`, `+`/`-`, each whole number plus one, `break`/`continue`,
`min`/`max`, `any`/`all`, `startswith`/`endswith`, the condition of each
`if` and `while` negated, each `return` made to return `None`, and each
plain statement (a call, an assignment) left out. Text in quotes and
comments is left alone: wording is not logic. An edit that does not compile
is not tried. A line that ends `# pragma: no mutate` is left alone.

WHICH TESTS, AND HOW. With none named, each file gets the tests beside it by
name (`x.py` has `x_test.py` and `test_x.py`, in its own folder and in
`tools/` and `beta/`), and with none of those, the few tests that import it
or name it. `--test` names them yourself. Each is run the way the gate runs
it: a `tools/test_*.py` as `unittest discover` finds it from the root, a
test in `beta/` as a script from `beta/`. A file of `unittest` cases stops
at its first failure, which is all that is asked of it here.

A test file that takes half a minute is run after every edit, so name the
part of it that matters: after the path and a space, for a `tools/` test,
words that the tests to run have in their names, and for a script whatever
the script takes.

    python3 tools/mutate.py tools/civvis_collab.py --test "tools/test_civvis_collab.py RegistryTurn"
    python3 tools/mutate.py beta/live_check.py --test "beta/live_check_test.py Budget"

READING WHAT IT PRINTS. Each line it prints is an edit the tests did not
notice, with the line as it is and as it was edited. Ask of each: could a
caller tell? If so the tests are missing a check, and the edit is the bug
that check would catch. If not (a default nobody passes, an order that does
not matter, a second guard behind a first, the wording of a message) leave
it. Expect some of each. This never fails a build and is not part of the
gate: it exits 0 unless you ask for `--strict`.

It is for Python, where a test file runs in a second or two. The Rust suite
takes minutes to build for every edit; nothing here helps with that.
"""

from __future__ import annotations

import argparse
import ast
import bisect
import concurrent.futures
import hashlib
import io
import json
import os
import re
import shlex
import shutil
import signal
import site
import subprocess
import sys
import tempfile
import threading
import time
import tokenize
import warnings
from dataclasses import dataclass
from pathlib import Path
from typing import Dict, List, Mapping, Optional, Sequence, Set, Tuple

REPO = Path(__file__).resolve().parent.parent

#: Never in the copy. `.git`: a test that runs git in the copy must not be
#: handed the real repository to run it on.
LEFT_OUT = (".git", "target", "node_modules")

#: The most edits tried unless `--limit` says otherwise.
LIMIT = 400
#: A test's time limit: this many times what it took unedited, and this
#: many seconds.
TIMES, SLACK = 4, 10
#: With no test by its name, a file gets the tests that mention it when
#: there are this few. More than that and the file is everybody's.
MENTIONS = 4

#: How long a test may take before any edit.
HALF_HOUR = 1800
WHY_NOT = "The copy has no `.git`, and the tests are signed out of everything."

#: Run in the copy for a `tools/` test. The tests are the ones `python3 -m
#: unittest discover -s tools -p NAME` finds from the root, which is how
#: `tools/run_tool_tests.py` runs them; what this adds is leaving some out
#: (the ones a file lists, and the ones with none of the words in their
#: names), stopping at the first failure, and writing down which failed.
CASES = '''\
import json
import os
import sys
import unittest

start, pattern, leave_out, report, *words = sys.argv[1:]
sys.path[0] = os.getcwd()  # where `python3 -m unittest` looks first
left = set(json.load(open(leave_out, encoding="utf-8"))) if leave_out != "-" else set()


def each(suite):
    for one in suite:
        if isinstance(one, unittest.TestSuite):
            yield from each(one)
        else:
            yield one


kept = [one for one in each(unittest.defaultTestLoader.discover(start, pattern))
        if one.id() not in left and (not words or any(word in one.id() for word in words))]
result = unittest.TextTestRunner(failfast=report == "-").run(unittest.TestSuite(kept))
if report != "-":
    failing = {case.id() for case, _ in result.failures + result.errors} | {case.id() for case in result.unexpectedSuccesses}
    with open(report, "w", encoding="utf-8") as out:
        json.dump({"ran": result.testsRun, "failing": sorted(failing), "skipped": len(result.skipped)}, out)
# A test that skipped asked nothing: a file of them all skipped holds nothing.
sys.exit(0 if result.testsRun > len(result.skipped) and result.wasSuccessful() else 1)
'''

#: A variable with one of these in its name is not handed to a test: one
#: that signs in or names a file that does, the folder it was started from
#: (`PWD`, often the tree), and every one of git's own. A hook in a linked
#: worktree runs with `GIT_DIR` and `GIT_INDEX_FILE` set, and a test that
#: commits in a folder of its own would commit to the real repository with
#: them; `GIT_CONFIG_GLOBAL` and `GIT_CONFIG_COUNT` can hand it a credential
#: helper.
SIGNS_IN = re.compile(
    r"TOKEN|SECRET|PASSWORD|PASSWD|API_?KEY|CREDENTIAL|ASKPASS|(^|_)(KEY|PAT|PWD|PASS|PASSPHRASE|AUTH|COOKIE)(_|$)"
    r"|^(SSH_|GH_|XDG_|GIT_|AWS_)|^(KUBECONFIG|NETRC|CURL_HOME|DOCKER_CONFIG|GNUPGHOME|CLOUDSDK_CONFIG|BOTO_CONFIG|OLDPWD)$",
    re.IGNORECASE)

#: A value that signs in whatever its variable is called: an address with a
#: name and a password in it (`DATABASE_URL`, a proxy that asks for one).
SIGNS_IN_BY_VALUE = re.compile(r"[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@", re.IGNORECASE)

#: Each test is handed two variables named this and a name of their own, one
#: its own and one the run's, and passes them on to all it starts. A test
#: stopped at its time limit takes with it whatever has its mark, in
#: whichever group or session that went to; a test that ends by itself takes
#: its group, and at the end of the run whatever has the run's mark is
#: stopped. Names of their own, not values: a test that runs this tool (its
#: own tests do) adds its tests' marks to its own, and they go with it.
MARK = "MUTATE_RUN_"
LIVE: Dict[int, str] = {}  # the tests running now: process number, and its mark
LIVE_LOCK = threading.Lock()
STOPPING = threading.Event()  # set when the run is stopped: no test starts after it

SWAPS = {
    "==": "!=", "!=": "==", "<": "<=", "<=": "<", ">": ">=", ">=": ">",
    "+=": "-=", "-=": "+=",
}
WORDS = {
    "and": "or", "or": "and", "True": "False", "False": "True",
    "break": "continue", "continue": "break",
}
CALLED = {
    "min": "max", "max": "min", "any": "all", "all": "any",
    "startswith": "endswith", "endswith": "startswith",
}
#: A `+` or `-` after one of these words has nothing on its left.
BEFORE_A_SIGN = {
    "return", "in", "is", "not", "and", "or", "if", "else", "elif", "while", "yield", "lambda", "assert", "del", "for",
    "await", "raise", "from", "import", "case", "match",
}
A_TEST = re.compile(r"(^|/)(test_[^/]*|[^/]*_test)\.py$")
NO_MUTATE = "pragma: no mutate"


@dataclass(frozen=True)
class Edit:
    """One edit: the line it is on, what kind it is, the lines as they were
    and as they are with it, and where in the file it goes."""

    line: int
    kind: str
    was: str
    now: str
    start: int
    end: int
    put: str

    def made(self, source: str) -> str:
        """`source` with this edit made."""
        return source[:self.start] + self.put + source[self.end:]


def edits(source: str, lines: Optional[Set[int]] = None) -> List[Edit]:
    """Every edit this tries on `lines` of `source` (all of them when None):
    each one that changes the file and still compiles, in the file's order."""
    with warnings.catch_warnings():  # what the compiler has to say of the file is not news here
        warnings.simplefilter("ignore")
        return _edits(source, lines)


def _edits(source: str, lines: Optional[Set[int]]) -> List[Edit]:
    if re.search("\r(?!\n)", source):
        return []  # Python ends a line at a lone `\r`, and the lines here are counted by `\n`
    try:
        tree = ast.parse(source)
        tokens = list(tokenize.generate_tokens(io.StringIO(source).readline))
    except (SyntaxError, ValueError, tokenize.TokenError):
        return []
    text_lines = source.split("\n")
    starts = [0, 0]  # where each line starts, by its number (1 first)
    for text in text_lines:
        starts.append(starts[-1] + len(text) + 1)

    def wanted(line: int) -> bool:
        return (lines is None or line in lines) and not text_lines[line - 1].rstrip().endswith(NO_MUTATE)

    def at(line: int, column: int) -> int:  # tokenize counts a column in characters
        return starts[line] + column

    def at_bytes(line: int, column: int) -> int:  # and ast in bytes of UTF-8
        return starts[line] + len(text_lines[line - 1].encode("utf-8")[:column].decode("utf-8", errors="ignore"))

    found: List[Tuple[int, int, str, int, int, str]] = []  # line, column, kind, from, to, what goes there

    # --- by the words and signs on a line
    meaningful = [token for token in tokens if token.type not in (
        tokenize.COMMENT, tokenize.NL, tokenize.NEWLINE, tokenize.INDENT, tokenize.DEDENT, tokenize.ENCODING,
        tokenize.ENDMARKER)]
    depth = 0
    loops: List[int] = []  # the bracket depth of each `for` still waiting for its `in`
    for index, token in enumerate(meaningful):
        kind, text, (line, column), (end_line, end_column), _ = token
        previous = meaningful[index - 1] if index else None
        following = meaningful[index + 1] if index + 1 < len(meaningful) else None
        start, end = at(line, column), at(end_line, end_column)
        if kind in (tokenize.OP, tokenize.NAME, tokenize.NUMBER) and source[start:end] != text:
            return []  # a file whose lines this does not count as Python does
        if kind == tokenize.OP:
            if text in ("(", "[", "{"):
                depth += 1
            elif text in (")", "]", "}"):
                depth -= 1
            if not wanted(line):
                continue
            if text in SWAPS:
                found.append((line, column, f"{text} for {SWAPS[text]}", start, end, SWAPS[text]))
            elif text in ("+", "-") and previous is not None and (
                    previous.type in (tokenize.NUMBER, tokenize.STRING)
                    or (previous.type == tokenize.NAME and previous.string not in BEFORE_A_SIGN)
                    or previous.string in (")", "]", "}")):
                other = "-" if text == "+" else "+"
                found.append((line, column, f"{text} for {other}", start, end, other))
        elif kind == tokenize.NAME:
            if text == "for":
                loops.append(depth)
            a_loops = text == "in" and bool(loops) and loops[-1] == depth
            if a_loops:
                loops.pop()
            if not wanted(line):
                continue
            if text in WORDS:
                found.append((line, column, f"{text} for {WORDS[text]}", start, end, WORDS[text]))
            elif text in CALLED and following is not None and following.string == "(" and not (
                    text in ("min", "max", "any", "all") and previous is not None and previous.string == "."):
                found.append((line, column, f"{text} for {CALLED[text]}", start, end, CALLED[text]))
            elif text == "not" and following is not None:
                # `not x` for `x`, `not in` for `in`, `is not` for `is`.
                found.append((line, column, "not dropped", start, at(*following.start), ""))
            elif text == "in" and not a_loops and not (previous is not None and previous.string == "not"):
                found.append((line, column, "in for not in", start, end, "not in"))
            elif text == "is" and following is not None and following.string != "not":
                found.append((line, column, "is for is not", start, end, "is not"))
        elif kind == tokenize.NUMBER and wanted(line) and re.fullmatch(r"[0-9][0-9_]*", text):
            found.append((line, column, f"{text} for {int(text) + 1}", start, end, str(int(text) + 1)))

    # --- by what a statement is
    docstrings = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)) and node.body:
            first = node.body[0]
            if isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str):
                docstrings.add(id(first))

    def span(node: ast.AST) -> Tuple[int, int]:
        return at_bytes(node.lineno, node.col_offset), at_bytes(node.end_lineno, node.end_col_offset)

    for node in ast.walk(tree):
        line = getattr(node, "lineno", None)
        if line is None or not wanted(line):
            continue
        if isinstance(node, (ast.If, ast.While)):
            start, end = span(node.test)
            word = "if" if isinstance(node, ast.If) else "while"
            found.append((line, node.col_offset, f"the {word} turned round", start, end, f"not ({source[start:end]})"))
        elif isinstance(node, ast.Return) and node.value is not None and not (
                isinstance(node.value, ast.Constant) and node.value.value is None):
            start, end = span(node.value)
            found.append((line, node.col_offset, "returns None", start, end, "None"))
        elif isinstance(node, (ast.Assign, ast.AugAssign)) or (
                isinstance(node, ast.Expr) and isinstance(node.value, (ast.Call, ast.Await)) and id(node) not in docstrings):
            start, end = span(node)
            found.append((line, node.col_offset, "the statement left out", start, end, "pass"))

    # An edit compiles if the statement it is in does, at the file's top
    # level: the whole of a five-thousand-line file is not compiled for each.
    firsts = [min([node.lineno] + [one.lineno for one in getattr(node, "decorator_list", [])]) for node in tree.body]
    lasts = [node.end_lineno for node in tree.body]

    def compiles(start: int, end: int, put: str) -> bool:
        index = bisect.bisect_right(firsts, source.count("\n", 0, start) + 1) - 1
        if index < 0 or source.count("\n", 0, end) + 1 > lasts[index]:
            return False
        first, last = starts[firsts[index]], min(starts[lasts[index] + 1], len(source))
        try:
            compile(source[first:start] + put + source[end:last], "<edited>", "exec", dont_inherit=True)
        except (SyntaxError, ValueError):
            return False
        return True

    made: List[Edit] = []
    seen = set()
    for line, _, kind, start, end, put in sorted(found, key=lambda one: (one[0], one[1], one[2])):
        if (start, end, put) in seen or source[start:end] == put or start < starts[line] or not compiles(start, end, put):
            continue
        seen.add((start, end, put))
        first, last = starts[line], min(starts[source.count("\n", 0, end) + 2] - 1, len(source))
        made.append(Edit(line, kind, source[first:last], source[first:start] + put + source[end:last], start, end, put))
    return made


def git(root: Path, *arguments: str) -> Optional[str]:
    """What git says, or None when it fails or there is none. Names as they
    are, not quoted, whatever `core.quotePath` the user has."""
    try:
        ran = subprocess.run(("git", "-c", "core.quotePath=false", "-C", str(root), *arguments), capture_output=True,
                             text=True, check=False)
    except OSError:
        return None
    return ran.stdout if ran.returncode == 0 else None


def base_of(root: Path) -> Optional[str]:
    """Where the branch left `origin/main`, or None with no git to ask."""
    for arguments in (("merge-base", "HEAD", "origin/main"), ("rev-parse", "--verify", "--quiet", "origin/main"),
                      ("rev-parse", "--verify", "--quiet", "HEAD")):
        said = git(root, *arguments)
        if said and said.strip():
            return said.strip()
    return None


def changed_files(root: Path, base: Optional[str]) -> List[str]:
    """Every Python file that differs from `base`, committed or not, and
    every new one git does not ignore. Not tests: nothing holds a test."""
    names: Set[str] = set()
    if base:
        names.update((git(root, "diff", "--no-ext-diff", "--name-only", "--diff-filter=d", base, "--") or "").split("\n"))
    names.update((git(root, "ls-files", "--others", "--exclude-standard") or "").split("\n"))
    return sorted(name for name in names if name.endswith(".py") and not A_TEST.search(name) and (root / name).is_file())


def changed_lines(root: Path, base: Optional[str], name: str) -> Optional[Set[int]]:
    """The lines of `name` that are not as `base` has them: None for a file
    `base` has not got (every line), an empty set for one that is the same
    or has only lost lines."""
    if not base or git(root, "cat-file", "-e", f"{base}:{name}") is None:
        return None
    diff = git(root, "diff", "--no-color", "--no-ext-diff", "--no-textconv", "-U0", base, "--", name)
    if diff is None:
        return None
    lines: Set[int] = set()
    for hunk in re.finditer(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@", diff, re.MULTILINE):
        first, count = int(hunk.group(1)), int(hunk.group(2) if hunk.group(2) is not None else 1)
        lines.update(range(first, first + count))
    return lines


def tests_of(root: Path, name: str) -> List[str]:
    """The tests a file has by its name (`x_test.py` and `test_x.py`, in its
    own folder and in `tools/` and `beta/`), and with none of those, the
    tests in `tools/` and `beta/` that import it or name it, when they are
    few."""
    path = Path(name)
    found: List[str] = []
    for folder in dict.fromkeys((path.parent.as_posix(), "tools", "beta")):
        for candidate in (f"{path.stem}_test.py", f"test_{path.stem}.py"):
            one = (Path(folder) / candidate).as_posix()
            if (root / one).is_file() and one not in found:
                found.append(one)
    if found:
        return found
    mention = re.compile(rf"^\s*(?:import|from)\s+(?:[\w.]+\.)?{re.escape(path.stem)}\b|[\"'/]{re.escape(path.name)}[\"']",
                         re.MULTILINE)
    for folder in ("tools", "beta"):
        for test in sorted((root / folder).rglob("*.py")):
            one = test.relative_to(root).as_posix()
            if A_TEST.search(one) and mention.search(test.read_text(encoding="utf-8", errors="replace")):
                found.append(one)
    return found if len(found) <= MENTIONS else []


def clone(source: Path, target: Path) -> None:
    """`target`, which must not exist, a copy of `source` that shares its
    disk where the system can."""
    command = {"darwin": ("cp", "-cR"), "linux": ("cp", "-R", "--reflink=auto")}.get(sys.platform)
    if command:
        try:
            if subprocess.run((*command, str(source), str(target)), capture_output=True, check=False).returncode == 0:
                return
        except OSError:
            pass
        if target.is_dir() and not target.is_symlink():
            shutil.rmtree(target, ignore_errors=True)
        elif target.exists() or target.is_symlink():
            target.unlink()
    if source.is_dir() and not source.is_symlink():
        shutil.copytree(source, target, symlinks=True)
    else:
        shutil.copy2(source, target, follow_symlinks=False)


def copy_of(root: Path, where: Path) -> None:
    """The tree at `where`, with no `.git`, no build folder and no compiled
    Python."""
    for entry in sorted(root.iterdir()):
        if entry.name not in LEFT_OUT:
            clone(entry, where / entry.name)
    for folder, names, _ in os.walk(where):
        if "__pycache__" in names:
            shutil.rmtree(Path(folder) / "__pycache__", ignore_errors=True)
            names.remove("__pycache__")


def signed_out(env: Mapping[str, str], home: Path, root: Path) -> Dict[str, str]:
    """What a test is given for an environment: `env` with nothing in it
    that signs in anywhere, and `home`, made here, for a home folder."""
    (home / "gh").mkdir(parents=True, exist_ok=True)
    for key in ("user.name", "user.email"):  # so a test may commit in a folder of its own
        value = (git(root, "config", key) or "").strip()
        if value:
            subprocess.run(("git", "config", "--file", str(home / ".gitconfig"), key, value), check=False,
                           capture_output=True)
    kept = {name: value for name, value in env.items()
            if not SIGNS_IN.search(name) and not SIGNS_IN_BY_VALUE.search(value)}
    kept.setdefault("PYTHONUSERBASE", site.getuserbase())  # what `pip install --user` put there is still found
    kept.update({
        "HOME": str(home), "USERPROFILE": str(home), "XDG_CONFIG_HOME": str(home / ".config"),
        "GH_CONFIG_DIR": str(home / "gh"), "GH_PROMPT_DISABLED": "1",
        "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0", "GIT_SSH_COMMAND": "false",
        "PYTHONDONTWRITEBYTECODE": "1", "PYTHONHASHSEED": "0",
    })
    return kept


@dataclass(frozen=True)
class Ready:
    """A test that passes in the copy: what to run after an edit, the folder
    to run it from, and how long it takes with no edit made."""

    command: Tuple[str, ...]
    folder: str
    took: float


def ready(root: Path, copy: Path, scratch: Path, env: Mapping[str, str], test: str) -> Tuple[Optional[Ready], str]:
    """`test` made ready in `copy`, or None when nothing of it passes there;
    and what there is to say about it."""
    parts = shlex.split(test)
    path = Path(parts[0])
    python = [sys.executable, "-B"]

    def gave_up(code: Optional[int]) -> str:
        return "still going after half an hour" if code is None else f"exit {code}"

    if path.parts[0] == "tools" and path.name.startswith("test_"):
        cases = python + [str(scratch / "cases.py"), "tools", path.name]
        code, took = run(cases + ["-", "-", *parts[1:]], copy, env, HALF_HOUR)
        if code == 0:
            return Ready(tuple(cases + ["-", "-", *parts[1:]]), ".", took), ""
        # Which of its tests do not pass here? The rest can still tell an edit.
        tag = sha(test.encode("utf-8"))[:12]
        report, left = scratch / f"report-{tag}.json", scratch / f"left-{tag}.json"
        code, _ = run(cases + ["-", str(report), *parts[1:]], copy, env, HALF_HOUR)
        try:
            said = json.loads(report.read_text(encoding="utf-8"))
            ran, failing = int(said["ran"]), [str(one) for one in said["failing"]]
            skipped = int(said.get("skipped", 0))
        except (OSError, ValueError, KeyError, TypeError):
            return None, f"{test} is not run: it does not finish in the copy before any edit ({gave_up(code)}). {WHY_NOT}"
        if not ran:
            return None, f"{test} is not run: no test in it was found to run."
        if not failing and skipped >= ran:
            return None, f"{test} is not run: every test in it skips in the copy, so none could notice an edit. {WHY_NOT}"
        if failing and len(failing) < ran:
            left.write_text(json.dumps(failing), encoding="utf-8")
            command = cases + [str(left), "-", *parts[1:]]
            code, took = run(command, copy, env, HALF_HOUR)
            if code == 0:
                names = ", ".join(".".join(one.split(".")[-2:]) for one in failing[:3])
                return Ready(tuple(command), ".", took), (
                    f"{test}: {len(failing)} of its {ran} tests "
                    f"{'does' if len(failing) == 1 else 'do'} not pass in the copy before any edit and "
                    f"{'is' if len(failing) == 1 else 'are'} left out ({names}{', ...' if len(failing) > 3 else ''}). "
                    f"{WHY_NOT}")
        return None, (f"{test} is not run: it does not pass in the copy before any edit "
                      f"({len(failing)} of its {ran} tests fail). {WHY_NOT}")

    # A script: in `beta/` from `beta/`, as beta/run_tests.py runs it.
    folder, script = ("beta", path.name) if path.parts[0] == "beta" and len(path.parts) == 2 else (".", parts[0])
    plain = python + [script, *parts[1:]]
    tries = [plain]
    try:
        if len(parts) == 1 and "unittest.main(" in (root / path).read_text(encoding="utf-8", errors="replace"):
            tries.insert(0, plain + ["-f"])
    except OSError:
        pass
    code = None
    for command in tries:
        code, took = run(command, copy / folder, env, HALF_HOUR)
        if code == 0:
            return Ready(tuple(command), folder, took), ""
    return None, f"{test} is not run: it does not pass in the copy before any edit ({gave_up(code)}). {WHY_NOT}"


def marked(value: str) -> List[int]:
    """The processes whose environment has the mark `MARK` + `value`."""
    needle = f"{MARK}{value}=1"
    found: List[int] = []
    proc = Path("/proc")
    if proc.is_dir():
        for one in proc.iterdir():
            try:
                if one.name.isdigit() and needle.encode() in (one / "environ").read_bytes().split(b"\0"):
                    found.append(int(one.name))
            except OSError:
                pass
        return [number for number in found if number != os.getpid()]
    try:  # a Mac: `ps -E` puts each process's environment after its command
        listed = subprocess.run(("ps", "-A", "-ww", "-E", "-o", "pid=,command="), capture_output=True, text=True,
                                errors="replace", check=False).stdout
    except OSError:
        return found
    for line in listed.splitlines():
        number, _, rest = line.strip().partition(" ")
        if number.isdigit() and needle in rest.split() and int(number) != os.getpid():
            found.append(int(number))
    return found


def kill_group(leader: int) -> None:
    try:
        os.killpg(leader, signal.SIGKILL)
    except (OSError, AttributeError):  # gone already; or Windows, which has no process groups
        pass


def kill_marked(value: str) -> None:
    """Every process with the mark `value`, wherever it went."""
    for _ in range(20):
        rest = marked(value)
        if not rest:
            return
        for number in rest:
            try:
                os.kill(number, signal.SIGKILL)
            except OSError:
                pass


def stop_every_test() -> None:
    """Every test running now, and all each started; and none starts after."""
    with LIVE_LOCK:
        STOPPING.set()
        live = list(LIVE.items())
    for leader, value in live:
        kill_group(leader)
        kill_marked(value)


def run(command: Sequence[str], cwd: Path, env: Mapping[str, str], limit: float) -> Tuple[Optional[int], float]:
    """The exit code of `command` (None when it was still going at `limit`
    seconds), and how long it took. Whatever it started is killed when it
    ends, whether it ended by itself or not."""
    began = time.monotonic()
    value = os.urandom(8).hex()
    process = subprocess.Popen(command, cwd=cwd, env={**env, MARK + value: "1"}, stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    with LIVE_LOCK:
        LIVE[process.pid] = value
        halted = STOPPING.is_set()
    code: Optional[int] = None
    try:
        if not halted:
            code = process.wait(timeout=limit)
    except subprocess.TimeoutExpired:
        pass
    finally:
        if code is None:  # at its limit, or the run is stopped: all it started, wherever it went
            kill_group(process.pid)
            kill_marked(value)
            process.kill()
        process.wait()
        kill_group(process.pid)  # ended by itself: what it left behind in its group
        with LIVE_LOCK:
            LIVE.pop(process.pid, None)
    return code, time.monotonic() - began


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def in_tree(root: Path, name: str) -> Optional[str]:
    """`name` (from the root, or whole) as a path from the root once every
    link in it is followed, or None when that is not in the tree. Edits are
    written to the copy by this path: one that led out of the copy would
    write them to the tree itself, or anywhere."""
    whole = root.resolve()
    try:
        return (whole / name).resolve().relative_to(whole).as_posix()
    except (ValueError, OSError, RuntimeError):
        return None


def parse_target(text: str) -> Tuple[str, Optional[Set[int]]]:
    """`file`, or `file:FIRST-LAST`, or `file:LINE`."""
    name, _, lines = text.partition(":")
    if not lines:
        return name, None
    found = re.fullmatch(r"(\d+)(?:-(\d+))?", lines)
    if not found:
        raise ValueError(f"{text}: the lines are FIRST-LAST, as in tools/ci_gate.py:243-281")
    first, last = int(found.group(1)), int(found.group(2) or found.group(1))
    if last < first:
        raise ValueError(f"{text}: the lines are FIRST-LAST, the first not after the last")
    return name, set(range(first, last + 1))


def spread(many: List, limit: int) -> List:
    """`limit` of `many`, evenly from first to last."""
    if len(many) <= limit:
        return many
    return [many[index * len(many) // limit] for index in range(limit)]


def interrupted(number: int, frame: object) -> None:
    """SIGTERM and SIGHUP stop a run the way Ctrl-C does."""
    raise KeyboardInterrupt


def main(argv: Optional[Sequence[str]] = None, root: Path = REPO) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0],
                                     epilog="How to read what it prints: the head of tools/mutate.py.")
    parser.add_argument("files", nargs="*", metavar="FILE[:FIRST-LAST]", help="a Python file, and the lines of it to edit")
    parser.add_argument("--changed", action="store_true", help="every Python file the branch changed, tests apart")
    parser.add_argument("--all", action="store_true", help="every line of each file, not only the ones the branch changed")
    parser.add_argument("--test", action="append", default=[], metavar="TEST",
                        help="a test script to run after each edit (default: the tests beside each file by name)")
    parser.add_argument("--jobs", type=int, default=max(1, min(4, (os.cpu_count() or 2) // 2)),
                        help="how many copies to run in at once (default: %(default)s)")
    parser.add_argument("--limit", type=int, default=LIMIT, help="the most edits to try (default: %(default)s)")
    parser.add_argument("--json", type=Path, metavar="FILE", help="also write every edit and what came of it here")
    parser.add_argument("--strict", action="store_true", help="exit 1 when an edit went unnoticed")
    args = parser.parse_args(argv)

    def refuse(why: str) -> int:
        print(f"mutate: {why}", file=sys.stderr)
        return 2

    if not args.files and not args.changed:
        return refuse("name a file, or say --changed for the files this branch changed")
    base = base_of(root)
    targets: Dict[str, Optional[Set[int]]] = {}
    try:
        for text in args.files:
            name, lines = parse_target(text)
            inside = in_tree(root, name)
            if inside is None:
                return refuse(f"{name} is not in the tree at {root}")
            name = inside
            if not (root / name).is_file():
                return refuse(f"there is no {name} here")
            if lines is None and not args.all:
                lines = changed_lines(root, base, name) or None  # a file the branch has not changed: all of it
            targets[name] = lines
    except ValueError as error:
        return refuse(str(error))
    if args.changed:
        for name in changed_files(root, base):
            targets.setdefault(name, None if args.all else changed_lines(root, base, name))
        if not targets:
            return refuse("this branch changes no Python file that is not a test")

    named: List[str] = []  # each test named, by its path in the tree
    for test in args.test:
        parts = shlex.split(test) or [""]
        inside = in_tree(root, parts[0]) if parts[0] else None
        if inside is None:
            return refuse(f"{parts[0]} is not in the tree at {root}")
        named.append(shlex.join([inside, *parts[1:]]))

    # What is tried, and with which tests.
    plan: List[Tuple[str, str, List[Edit], List[str]]] = []
    for name, lines in targets.items():
        try:
            source = (root / name).read_bytes().decode("utf-8")
        except UnicodeDecodeError:
            print(f"mutate: {name} is not UTF-8; left alone")
            continue
        tests = list(named) or tests_of(root, name)
        missing = [test for test in tests if not (root / shlex.split(test)[0]).is_file()]
        if missing:
            return refuse(f"there is no test at {missing[0]}")
        if not tests:
            print(f"mutate: {name} is left alone: no test is beside it by name (name one with --test)")
            continue
        tried = edits(source, lines)
        if not tried:
            print(f"mutate: {name}: no edit applies to {'it' if lines is None else 'the lines of it that changed'}")
            continue
        plan.append((name, source, tried, tests))
    if not plan:
        return refuse("nothing to try")
    total = sum(len(tried) for _, _, tried, _ in plan)
    if total > args.limit > 0:  # evenly over every edit of every file, so never more than the limit
        chosen = spread([(index, edit) for index, (_, _, tried, _) in enumerate(plan) for edit in tried], args.limit)
        plan = [(name, source, [edit for at, edit in chosen if at == index], tests)
                for index, (name, source, _, tests) in enumerate(plan)]
        plan = [one for one in plan if one[2]]
        kept = sum(len(tried) for _, _, tried, _ in plan)
        print(f"mutate: {total} edits apply; trying {kept} of them, evenly spread (--limit {args.limit})")

    jobs = max(1, args.jobs)
    scratch = Path(tempfile.mkdtemp(prefix="civvis-mutate-")).resolve()
    results: List[dict] = []
    STOPPING.clear()
    this_run = os.urandom(8).hex()
    handlers = {}
    if threading.current_thread() is threading.main_thread():
        for number in (signal.SIGTERM, signal.SIGHUP):  # stopped as Ctrl-C stops it: tests, copy and all
            handlers[number] = signal.signal(number, interrupted)
    try:
        if root.resolve() in (scratch, *scratch.parents):
            return refuse(f"the temporary folder is inside the tree ({scratch}); point TMPDIR somewhere else")
        env = signed_out(os.environ, scratch / "home", root)
        env[MARK + this_run] = "1"
        copies = [scratch / f"copy-{number}" for number in range(jobs)]
        for copy in copies:
            copy.mkdir()
            copy_of(root, copy)

        # The tests as they are, in the copy: which pass there, and how long each takes.
        (scratch / "cases.py").write_text(CASES, encoding="utf-8")
        readied: Dict[str, Ready] = {}
        for test in dict.fromkeys(test for _, _, _, tests in plan for test in tests):
            one, note = ready(root, copies[0], scratch, env, test)
            if note:
                print(f"mutate: {note}")
            if one:
                readied[test] = one
        plan = [(name, source, tried, sorted((test for test in tests if test in readied), key=lambda test: readied[test].took))
                for name, source, tried, tests in plan]
        for name, _, _, tests in plan:
            if not tests:
                print(f"mutate: {name} is left alone: none of its tests passes in the copy")
        plan = [one for one in plan if one[3]]
        if not plan:
            return refuse("no test passes in the copy, so there is nothing to tell an edit by")

        def verdict_of(copy: Path, tests: List[str]) -> Tuple[str, Optional[str]]:
            for test in tests:
                if STOPPING.is_set():
                    return "stopped", None
                one = readied[test]
                code, _ = run(one.command, copy / one.folder, env, one.took * TIMES + SLACK)
                if code is None:
                    return "hung", test
                if code != 0:
                    return "noticed", test
            return "unnoticed", None

        # A file broken outright has to be noticed, or its tests do not run it from the copy.
        sound = []
        for name, source, tried, tests in plan:
            data = source.encode("utf-8")
            (copies[0] / name).write_bytes(b"raise SystemExit('tools/mutate.py broke this file on purpose')\n" + data)
            verdict, _ = verdict_of(copies[0], tests)
            (copies[0] / name).write_bytes(data)
            if verdict == "unnoticed":
                print(f"mutate: {name} is left alone: broken outright, its tests still pass ({', '.join(tests)}). "
                      "They do not run this file from the copy, so nothing they say of an edit to it would mean anything.")
            else:
                sound.append((name, source, tried, tests))
        plan = sound
        if not plan:
            return refuse("no file is run by its tests from the copy")

        free = list(copies)
        lock = threading.Lock()
        count = sum(len(tried) for _, _, tried, _ in plan)
        done = [0]

        def attempt(name: str, source: str, edit: Edit, tests: List[str]) -> dict:
            data = source.encode("utf-8")
            with lock:
                copy = free.pop()
            try:
                path = copy / name
                path.write_bytes(edit.made(source).encode("utf-8"))
                try:
                    verdict, by = verdict_of(copy, tests)
                finally:
                    path.write_bytes(data)
                if sha(path.read_bytes()) != sha(data):
                    raise RuntimeError(f"{path} was not put back as it was")
            finally:
                with lock:
                    free.append(copy)
                    done[0] += 1
                    if sys.stderr.isatty():
                        print(f"\r  {done[0]} of {count}", end="", file=sys.stderr, flush=True)
            return {"file": name, "line": edit.line, "kind": edit.kind, "was": edit.was, "now": edit.now,
                    "verdict": verdict, "by": by}

        with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
            waiting = [pool.submit(attempt, name, source, edit, tests)
                       for name, source, tried, tests in plan for edit in tried]
            try:
                results = [one.result() for one in waiting]
            except BaseException:  # Ctrl-C, or a signal: not one more test, and the ones running stopped
                for one in waiting:
                    one.cancel()
                stop_every_test()
                raise
        if sys.stderr.isatty():
            print("\r" + " " * 30 + "\r", end="", file=sys.stderr)
    except KeyboardInterrupt:
        print("\nmutate: stopped. The tests it was running are stopped too, and its copy of the tree is deleted.",
              file=sys.stderr)
        return 130
    finally:
        stop_every_test()
        kill_marked(this_run)  # what any test left running, in a session of its own
        STOPPING.clear()
        shutil.rmtree(scratch, ignore_errors=True)
        for number, handler in handlers.items():
            signal.signal(number, handler)

    unnoticed = [one for one in results if one["verdict"] == "unnoticed"]
    hung = sum(1 for one in results if one["verdict"] == "hung")
    files = sorted({one["file"] for one in results})
    print(f"mutate: {len(results)} edit{'' if len(results) == 1 else 's'} tried on {len(files)} "
          f"file{'' if len(files) == 1 else 's'}; the tests noticed {len(results) - len(unnoticed)}"
          + (f" ({hung} by never finishing)" if hung else "") + ".")
    for name in files:
        mine = [one for one in results if one["file"] == name]
        seen = sum(1 for one in mine if one["verdict"] != "unnoticed")
        if len(mine) >= 5 and seen * 10 <= len(mine):
            print(f"mutate: {'not one' if not seen else f'only {seen}'} of the {len(mine)} edits to {name} "
                  f"{'was' if seen < 2 else 'were'} noticed. Its tests most likely run few of the lines that were "
                  "edited: name the tests that do with --test.")
    if unnoticed:
        print(f"{len(unnoticed)} went unnoticed. Each is a place the tests do not hold the code to, or an edit no caller "
              "could tell from the code as it is:")
        for one in sorted(unnoticed, key=lambda one: (one["file"], one["line"], one["kind"])):
            print(f"\n  {one['file']}:{one['line']}  {one['kind']}")
            for text in one["was"].split("\n"):
                print(f"      - {text.strip()}")
            for text in one["now"].split("\n"):
                print(f"      + {text.strip()}")
    if args.json:
        args.json.write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
    return 1 if args.strict and unnoticed else 0


if __name__ == "__main__":
    raise SystemExit(main())
