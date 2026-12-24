"""Ten jobs check out the tree without the evidence archives, and none needs them.

`docs/eval` and `docs/gene_screens` are the record of finished experiments.
On 2026-12-23 they were 1,765 MB of the tree's 1,920 MB, and grew by some
70 MB a day. Every job downloaded and wrote all of it: a median of 50 s and up
to 98 s a job, 15% of all the runner time of the hour measured. A job that
compiles Rust, checks the Lua or reads the history opens none of it.

`repository-ratchets` and `collaboration-policy` read the notes of `docs/eval`
and a few of the self-play reports (`eval_manifest.py`, `genes.py check`), so
they leave out the archives and the reports and bring back the ones they read
(`tools/checkout_reports.py`). The site's pages are made from the archives. Of
the two jobs that may test them (`published-build` and `cargo-test`), the one
that does brings the rest of the tree when it knows, all but the compressed
archives of `docs/eval` (`.github/actions/site-checks`).

The risk of a job whose tree is not the repository's is a file that is there
for everybody and missing on the runner. So this holds, on anybody's machine:

* the ten leave out the same two directories, and nothing else;
* every archive file the Rust sources name is one they keep, or one that is
  only cited and never opened;
* no script those jobs run reads the archives.

A job that comes to need them drops the `sparse-checkout` lines and its name
here. A Rust test that reads one more file adds it to `KEPT` and to the ten.
"""

from pathlib import Path
import re
import subprocess
import tempfile
import unittest

import checkout_reports
from test_ci_gate import workflow_jobs

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"

ARCHIVES = ("docs/eval", "docs/gene_screens")
#: Archive files a test opens, checked out all the same.
KEPT = ("docs/eval/2026-11-05-same-turn-wall-handoff.native.json",)
#: Archive files the Rust sources print the name of and never open.
CITED = ("docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md",)

LEAN = {
    "tests.yml": ("cargo-test", "rust-unit-tests-second", "rust-unit-tests-third",
                  "rust-unit-tests-fourth", "rust-target-tests", "rust-warnings",
                  "control-mod", "published-build"),
    "speed.yml": ("paired-cost", "paired-cost-baseline"),
    "quality.yml": ("rust-quality",),
    "overwrite-guard.yml": ("overwrite-guard",),
}
PATTERNS = ["/*", *(f"!/{directory}/" for directory in ARCHIVES),
            *(f"/{path}" for path in KEPT)]
#: The jobs that leave out the reports and archives and bring back what they read.
READS_SOME = (("tests.yml", "repository-ratchets"), ("collaboration-policy.yml", "collaboration-policy"))
READS_AN_ARCHIVE = re.compile(r"docs/(?:eval|gene_screens)\b|[\"'](?:eval|gene_screens)[\"']")


def lean_jobs():
    for workflow, names in LEAN.items():
        jobs = workflow_jobs(WORKFLOWS / workflow)
        for name in names:
            yield workflow, name, jobs[name]


def sparse_patterns(job: str):
    """What a job's checkout asks for, or None when it takes the whole tree."""
    found = re.search(r"(?m)^          sparse-checkout: \|\n((?:            \S.*\n?)+)", job)
    return [line.strip() for line in found.group(1).splitlines()] if found else None


class LeanCheckoutTests(unittest.TestCase):
    def test_the_ten_leave_out_the_archives_and_nothing_else(self):
        for workflow, name, job in lean_jobs():
            with self.subTest(workflow=workflow, job=name):
                self.assertEqual(sparse_patterns(job), PATTERNS)
                # Cone mode takes directories, and would read these as names.
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)

    def test_no_other_job_of_these_workflows_leaves_them_out(self):
        for workflow, names in LEAN.items():
            for name, job in workflow_jobs(WORKFLOWS / workflow).items():
                if name not in names:
                    with self.subTest(workflow=workflow, job=name):
                        self.assertNotEqual(sparse_patterns(job), PATTERNS)

    def test_the_sites_checks_bring_all_but_the_archives_before_anything_reads(self):
        checks = (ROOT / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8")
        steps = re.sub(r"(?m)^ *#.*\n", "", checks).split("  steps:\n", 1)[1].split("    - name: ")[1:]
        archives = [pattern for pattern in checkout_reports.LEFT_OUT if pattern.startswith(f"/{checkout_reports.ARCHIVES}/")]
        self.assertEqual(len(archives), 2)
        self.assertEqual(steps[0], "Bring the reports the pages are made from\n      shell: bash\n      run: git sparse-checkout set --no-cone '/*' "
                         + " ".join(f"'!{pattern}'" for pattern in archives) + "\n")

    def test_the_two_that_read_some_reports_bring_them_before_anything_reads(self):
        for workflow, name in READS_SOME:
            with self.subTest(workflow=workflow, job=name):
                job = workflow_jobs(WORKFLOWS / workflow)[name]
                self.assertEqual(sparse_patterns(job), ["/*", *(f"!{pattern}" for pattern in checkout_reports.LEFT_OUT)])
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)
                ran = re.findall(r"python3 ((?:tools|beta)/\w+\.py)", re.sub(r"(?m)^ *#.*$", "", job))
                self.assertEqual(ran[0], "tools/checkout_reports.py")

    def test_the_policy_check_has_every_report_when_it_answers_for_the_tree(self):
        """`CIVVIS_CHANGED_FILES` is what narrows the personal-information
        check. The step comes after it is set, and without it asks for all."""
        job = workflow_jobs(WORKFLOWS / "collaboration-policy.yml")["collaboration-policy"]
        listed = job.index('echo "CIVVIS_CHANGED_FILES=')
        brought = job.index('run: python3 tools/checkout_reports.py $([ -n "$CIVVIS_CHANGED_FILES" ] || echo --all)\n')
        self.assertLess(listed, brought)
        self.assertLess(brought, job.index("run: python3 tools/run_tool_tests.py\n"))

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
            text = job
            for action in re.findall(r"uses: \./(\S+)", job):
                text += (ROOT / action / "action.yml").read_text(encoding="utf-8")
            scripts = set(re.findall(r"(?:tools|beta)/[\w/]+\.(?:py|sh|lua)", text))
            for script in sorted(scripts):
                with self.subTest(workflow=workflow, job=name, script=script):
                    source = (ROOT / script).read_text(encoding="utf-8")
                    code = "\n".join(line for line in source.splitlines()
                                     if not line.lstrip().startswith("#"))
                    self.assertIsNone(READS_AN_ARCHIVE.search(code))


if __name__ == "__main__":
    unittest.main()
