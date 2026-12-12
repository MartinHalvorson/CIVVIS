"""The provenance fetch brings a ledger commit without its evidence archives.

`collaboration-policy.yml` and `tests.yml` check out one shallow commit and
then fetch each clean source commit `docs/gene_ledger.json` names, so that
`tools/genes.py` can read the gene registry as that commit had it. A plain
`--depth=1` fetch brings the commit's whole tree. That was free while the
evidence archives at those commits were byte for byte the ones at HEAD; after
#6961 rewrote every archive it was about 2.2 GB a run, 65-99 s of a job with
a ten-minute limit.

This runs the step the workflows run, as they wrote it, against a real
shallow checkout, and holds the two halves of the bargain: the source file is
readable at the fetched commit, and the old archive never arrived.
"""

from pathlib import Path
import json
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest

WORKFLOWS = Path(__file__).resolve().parents[1] / ".github" / "workflows"
STEP = re.compile(
    r"- name: Fetch clean source revisions[^\n]*\n(?P<body>.*?)\n(?P<indent> +)PY\n", re.S
)


def step_script(workflow: str) -> str:
    """The Python the step feeds to `python3 -`, dedented."""
    found = STEP.search((WORKFLOWS / workflow).read_text())
    if not found:
        raise AssertionError(f"{workflow} has no provenance fetch step")
    _, _, script = found.group("body").partition("python3 - <<'PY'\n")
    return textwrap.dedent(script) + "\n"


class TheProvenanceFetch(unittest.TestCase):
    def git(self, repo, *args):
        return subprocess.check_output(
            ["git", "-C", str(repo), *args], text=True, stderr=subprocess.PIPE
        ).strip()

    def test_the_source_is_readable_and_the_old_archive_stays_behind(self):
        for workflow in ("collaboration-policy.yml", "tests.yml"):
            with self.subTest(workflow=workflow), tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                origin = root / "origin"
                origin.mkdir()
                self.git(origin, "init", "-q", "-b", "main")
                self.git(origin, "config", "user.name", "Provenance fixture")
                self.git(origin, "config", "user.email", "fixture@example.invalid")
                self.git(origin, "config", "uploadpack.allowFilter", "true")
                self.git(origin, "config", "uploadpack.allowAnySHA1InWant", "true")
                registry = origin / "src" / "ai" / "advanced" / "genes.rs"
                registry.parent.mkdir(parents=True)
                registry.write_text("// the registry as the screen's binary had it\n")
                (origin / "evidence.tar.xz").write_bytes(bytes(range(256)) * 512)
                self.git(origin, "add", ".")
                self.git(origin, "commit", "-q", "-m", "The commit a screen played")
                played = self.git(origin, "rev-parse", "HEAD")
                old_archive = self.git(origin, "rev-parse", "HEAD:evidence.tar.xz")
                # HEAD holds a different archive under the same name, as it
                # does once the archives have been rewritten.
                registry.write_text("// the registry today\n")
                (origin / "evidence.tar.xz").write_bytes(bytes(reversed(range(256))) * 512)
                (origin / "docs").mkdir()
                (origin / "docs" / "gene_ledger.json").write_text(json.dumps({
                    "sources": [
                        {"path": "a-screen.json", "build": {"commit": played}},
                        {"path": "taken-on-trust.json", "unverified": True,
                         "build": {"commit": "0" * 40}},
                    ],
                    "reporting_batches": [{"path": "a-batch.json", "build": {"commit": played}}],
                }))
                self.git(origin, "add", ".")
                self.git(origin, "commit", "-q", "-m", "Today")
                head = self.git(origin, "rev-parse", "HEAD")

                # What actions/checkout leaves: one commit, every blob of it,
                # and no partial clone.
                runner = root / "runner"
                runner.mkdir()
                self.git(runner, "init", "-q")
                self.git(runner, "remote", "add", "origin", origin.as_uri())
                self.git(runner, "fetch", "-q", "--no-tags", "--depth=1", "origin", head)
                self.git(runner, "checkout", "-q", "FETCH_HEAD")

                ran = subprocess.run(
                    [sys.executable, "-"], input=step_script(workflow), text=True,
                    cwd=runner, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                )
                self.assertEqual(ran.returncode, 0, ran.stdout)

                missing = self.git(runner, "rev-list", "--objects", "--missing=print", played)
                self.assertIn("?" + old_archive, missing.splitlines(),
                              "the fetch brought the commit's archive with it")
                self.assertEqual(
                    self.git(runner, "show", f"{played}:src/ai/advanced/genes.rs"),
                    "// the registry as the screen's binary had it",
                )
                # Reading the source did not drag the archive in after it.
                missing = self.git(runner, "rev-list", "--objects", "--missing=print", played)
                self.assertIn("?" + old_archive, missing.splitlines())


if __name__ == "__main__":
    unittest.main()
