"""Eleven jobs check out the tree without evidence archives they do not need.

`docs/eval` and `docs/gene_screens` are the record of finished experiments.
On 2026-12-23 they were 1,765 MB of the tree's 1,920 MB, and grew by some
70 MB a day. Every job downloaded and wrote all of it: a median of 50 s and up
to 98 s a job, 15% of all the runner time of the hour measured. A job that
compiles Rust, checks the Lua or reads the history opens none of it.

Nine leave out both. Two more, `repository-ratchets` and `published-build`, read
the screens (`genes.py check`; the site's pages) and leave out `docs/eval`
alone: 573 MB on 2026-12-24, 557 of it already compressed, so what was left of
the 42 s their checkouts took was mostly a download nothing opened.

`collaboration-policy` still takes the whole tree: `eval_manifest.py` reads the
rounds, and `test_no_personal_information.py` unpacks every new archive.

The risk of a job whose tree is not the repository's is a file that is there
for everybody and missing on the runner. So this holds, on anybody's machine:

* the nine leave out the same two directories, the two only `docs/eval`, and
  nothing else;
* every archive file the Rust sources name is one they keep, or one that is
  only cited and never opened;
* no script those jobs run reads the archives, nor, for the two, any module
  such a script imports.

A job that comes to need them drops the `sparse-checkout` lines and its name
here. A Rust test that reads one more file adds it to `KEPT` and to the nine.
"""

import ast
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

from test_ci_gate import workflow_jobs

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"

ARCHIVES = ("docs/eval", "docs/gene_screens")
#: Archive files a test opens, checked out all the same.
KEPT = ("docs/eval/2026-11-05-same-turn-wall-handoff.native.json",)
#: Archive files the Rust sources print the name of and never open.
CITED = ("docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md",)

LEAN = {
    "tests.yml": ("cargo-test", "rust-unit-tests-second", "rust-target-tests",
                  "rust-warnings", "control-mod"),
    "speed.yml": ("paired-cost", "paired-cost-baseline"),
    "quality.yml": ("rust-quality",),
    "overwrite-guard.yml": ("overwrite-guard",),
}
#: The jobs that read `docs/gene_screens` and leave out `docs/eval` alone.
WITH_SCREENS = {"tests.yml": ("repository-ratchets", "published-build")}
WITH_SCREENS_PATTERNS = ["/*", "!/docs/eval/"]
#: Modules those two import that name `docs/eval` and do not open it there.
NAMES_ONLY = {
    "tools/eval_manifest.py": "`civvis_collab.py` reads its list of outputs; only `--check` reads the rounds",
    "beta/download_page_test.py": "asks which folders the published download leaves out",
}
PATTERNS = ["/*", *(f"!/{directory}/" for directory in ARCHIVES),
            *(f"/{path}" for path in KEPT)]
READS_AN_ARCHIVE = re.compile(r"docs/(?:eval|gene_screens)\b|[\"'](?:eval|gene_screens)[\"']")


def lean_jobs(which=LEAN):
    for workflow, names in which.items():
        jobs = workflow_jobs(WORKFLOWS / workflow)
        for name in names:
            yield workflow, name, jobs[name]


def sparse_patterns(job: str):
    """What a job's checkout asks for, or None when it takes the whole tree."""
    found = re.search(r"(?m)^          sparse-checkout: \|\n((?:            \S.*\n?)+)", job)
    return [line.strip() for line in found.group(1).splitlines()] if found else None


def scripts_of(job: str):
    """The repository's scripts a job runs, by itself or through an action."""
    for action in re.findall(r"uses: \./(\S+)", job):
        job += (ROOT / action / "action.yml").read_text(encoding="utf-8")
    return set(re.findall(r"(?:tools|beta)/[\w/]+\.(?:py|sh|lua)", job))


def imported_with(scripts):
    """`scripts` and every module of `tools/` and `beta/` they import, however
    far down. An import inside a function counts."""
    found, left = {}, [ROOT / script for script in sorted(scripts)]
    while left:
        path = left.pop()
        if path in found:
            continue
        tree = found[path] = ast.parse(path.read_text(encoding="utf-8"))
        names = set()
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                names.update(name.name for name in node.names)
            elif isinstance(node, ast.ImportFrom) and node.module:
                names.add(node.module)
                names.update(f"{node.module}.{name.name}" for name in node.names)
        for name in names:
            for folder in ("tools", "beta", "."):
                module = ROOT / folder / (name.replace(".", "/") + ".py")
                if module.is_file():
                    left.append(module)
    return found


def names_eval(tree) -> bool:
    """Whether code, and not a comment or a docstring, names `docs/eval`."""
    prose = {id(node.body[0].value) for node in ast.walk(tree)
             if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef))
             and node.body and isinstance(node.body[0], ast.Expr)}
    return any(isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in prose
               and (node.value == "eval" or re.search(r"docs/eval\b", node.value))
               for node in ast.walk(tree))


class LeanCheckoutTests(unittest.TestCase):
    def test_the_nine_leave_out_the_archives_and_nothing_else(self):
        for workflow, name, job in lean_jobs():
            with self.subTest(workflow=workflow, job=name):
                self.assertEqual(sparse_patterns(job), PATTERNS)
                # Cone mode takes directories, and would read these as names.
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)

    def test_the_two_that_read_the_screens_leave_out_the_rounds(self):
        for workflow, name, job in lean_jobs(WITH_SCREENS):
            with self.subTest(workflow=workflow, job=name):
                self.assertEqual(sparse_patterns(job), WITH_SCREENS_PATTERNS)
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)

    def test_nothing_the_two_run_names_the_rounds(self):
        for workflow, name, job in lean_jobs(WITH_SCREENS):
            scripts = scripts_of(job)
            if "beta/run_tests.py" in scripts:
                # It runs what it finds: every test, and what builds the site.
                scripts |= {str(path.relative_to(ROOT)) for path in (ROOT / "beta").glob("*.py")}
            read = imported_with(scripts)
            self.assertGreater(len(read), 10, "the scripts were not found")
            self.assertNotIn("tools/eval_manifest.py", scripts, "it reads the rounds when it is run")
            named = {str(path.relative_to(ROOT)) for path, tree in read.items() if names_eval(tree)}
            with self.subTest(workflow=workflow, job=name):
                self.assertLessEqual(named, set(NAMES_ONLY),
                                     "the job's checkout has no docs/eval: drop its `sparse-checkout` lines, "
                                     "or add the script to NAMES_ONLY if it does not open it")

    def test_a_name_in_prose_is_not_a_reading(self):
        self.assertFalse(names_eval(ast.parse('"""See docs/eval."""\n# docs/eval\nx = "docs/eval_manifest.json"')))
        self.assertTrue(names_eval(ast.parse('def f():\n    """x"""\n    return "docs/eval/a.md"')))
        self.assertTrue(names_eval(ast.parse('ROOT / "docs" / "eval"')))

    def test_no_other_job_of_these_workflows_leaves_them_out(self):
        for workflow, names in LEAN.items():
            for name, job in workflow_jobs(WORKFLOWS / workflow).items():
                if name not in names:
                    with self.subTest(workflow=workflow, job=name):
                        self.assertNotEqual(sparse_patterns(job), PATTERNS)

    def test_git_reads_the_patterns_as_meant(self):
        """`git` itself says which files the patterns take, on this tree."""
        def git(*args, **kwargs):
            return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, **kwargs)

        with tempfile.TemporaryDirectory() as directory:
            rules = Path(directory) / "rules"
            rules.write_text("\n".join(PATTERNS) + "\n", encoding="utf-8")
            tracked = git("ls-files", "-z", check=True).stdout
            taken = git("sparse-checkout", "check-rules", "-z", "--no-cone",
                        "--rules-file", str(rules), input=tracked)
        if b"usage: git sparse-checkout" in taken.stderr:
            self.skipTest("`git sparse-checkout check-rules` came with Git 2.41")
        self.assertEqual(taken.returncode, 0, taken.stderr)
        files = set(filter(None, tracked.decode().split("\0")))
        left_out = files - set(filter(None, taken.stdout.decode().split("\0")))
        archived = {path for path in files if path.startswith(tuple(f"{d}/" for d in ARCHIVES))}
        self.assertEqual(left_out, archived - set(KEPT))
        self.assertLessEqual(set(KEPT), files)

    def test_rust_opens_no_archive_file_that_is_left_out(self):
        named = {}
        for folder in ("src", "tests", "benches"):
            for source in sorted((ROOT / folder).rglob("*.rs")):
                for number, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
                    if line.lstrip().startswith("//"):
                        continue
                    for path in re.findall(r"docs/(?:eval|gene_screens)/[\w./{}-]*", line):
                        named.setdefault(path, f"{source.relative_to(ROOT)}:{number}")
        self.assertLessEqual(set(KEPT), set(named), "a file kept for a test that is gone")
        for path, where in named.items():
            with self.subTest(path=path, where=where):
                self.assertIn(path, KEPT + CITED,
                              "the Rust jobs check out without this file: add it to KEPT here "
                              "and to the `sparse-checkout` lists, or to CITED if it is not opened")

    def test_no_script_these_jobs_run_reads_an_archive(self):
        for workflow, name, job in lean_jobs():
            for script in sorted(scripts_of(job)):
                with self.subTest(workflow=workflow, job=name, script=script):
                    source = (ROOT / script).read_text(encoding="utf-8")
                    code = "\n".join(line for line in source.splitlines()
                                     if not line.lstrip().startswith("#"))
                    self.assertIsNone(READS_AN_ARCHIVE.search(code))


if __name__ == "__main__":
    unittest.main()
