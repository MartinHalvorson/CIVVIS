"""Exercise the paired-cost workflow's actual fetch commands in local Git repos."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


WORKFLOW = Path(__file__).resolve().parents[1] / ".github/workflows/speed.yml"
# Both jobs of the workflow fetch the baseline and decide what to measure
# through this one action, so the commands exercised here are read from it.
SCOPE = Path(__file__).resolve().parents[1] / ".github/actions/paired-cost-scope/action.yml"
# The step asks this tool which commit the baseline is
# (`tools/test_ci_merged_base.py` covers the answer itself).
TOOL = Path(__file__).resolve().parent / "ci_merged_base.py"
# And these what there is to measure (`tools/test_engine_change.py`).
DECIDING = ("engine_change.py", "ci_scope.py")
# Git that never fetches a missing object when it is asked for one.
OFFLINE = dict(os.environ, GIT_NO_LAZY_FETCH="1")


def script_of(name):
    text = SCOPE.read_text()
    step = text.split(f"    - name: {name}\n", 1)[1]
    step = step.split("\n    - ", 1)[0]
    if "      run: |\n" not in step:
        return step.split("      run: ", 1)[1].split("\n", 1)[0]
    script = step.split("      run: |\n", 1)[1]
    return "\n".join(line[8:] for line in script.splitlines() if line.startswith("        "))


def baseline_step():
    return script_of("Fetch pinned paired-cost baseline")


class SpeedCheckoutTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.full = self.root / "full"
        self.full.mkdir()
        self.git(self.full, "init", "-b", "main")
        self.git(self.full, "config", "user.name", "Fixture")
        self.git(self.full, "config", "user.email", "fixture@example.invalid")
        (self.full / "historical.bin").write_bytes(b"retired history\n" * 4096)
        self.commit("historical content")
        self.historical = self.git(self.full, "rev-parse", "HEAD")
        (self.full / "historical.bin").unlink()
        (self.full / "src").mkdir()
        (self.full / "src/main.rs").write_text("baseline source\n")
        self.commit("baseline")
        self.base = self.git(self.full, "rev-parse", "HEAD")
        # The event's pinned base can precede the current merge parent. The
        # baseline is that parent: the `main` the candidate was merged with.
        (self.full / "new-base-file").write_text("main advanced\n")
        self.commit("newer main")
        self.merged_with = self.git(self.full, "rev-parse", "HEAD")
        self.git(self.full, "checkout", "-b", "feature", self.base)
        (self.full / "src/main.rs").write_text("candidate source\n")
        self.commit("candidate")
        self.head = self.git(self.full, "rev-parse", "HEAD")
        self.git(self.full, "checkout", "main")
        self.git(self.full, "merge", "--no-ff", "feature", "-m", "candidate merge")
        self.candidate = self.git(self.full, "rev-parse", "HEAD")
        self.remote = self.root / "remote.git"
        self.git(self.root, "clone", "--bare", str(self.full), str(self.remote))
        # As GitHub serves a repository: by commit, and without file contents
        # when asked for none.
        self.git(self.remote, "config", "uploadpack.allowFilter", "true")
        self.git(self.remote, "config", "uploadpack.allowAnySHA1InWant", "true")
        self.limited = self.root / "limited"
        # file:// is required: a plain local clone ignores --depth.
        self.git(self.root, "clone", "--depth=1", "--no-tags", "--single-branch",
                 self.remote.as_uri(), str(self.limited))
        self.git(self.limited, "checkout", "--detach", self.candidate)
        # The checkout carries the tool; the fixture's history does not.
        (self.limited / "tools").mkdir()
        (self.limited / "tools" / TOOL.name).write_text(TOOL.read_text())
        self.output = self.root / "github-output"

    def git(self, cwd, *args, check=True):
        return subprocess.run(["git", *args], cwd=cwd, check=check,
                              text=True, capture_output=True).stdout.strip()

    def commit(self, message):
        self.git(self.full, "add", "--all")
        self.git(self.full, "commit", "-m", message)

    def decide(self, repository, **environment):
        """The step's answer in `repository`, whose tree does not know the
        tool: a fixture that tracked it would have changed the harness."""
        (repository / "tools").mkdir(exist_ok=True)
        with open(repository / ".git/info/exclude", "a", encoding="utf-8") as excluded:
            for name in DECIDING:
                (repository / "tools" / name).write_bytes((TOOL.parent / name).read_bytes())
                excluded.write(f"/tools/{name}\n")
        self.output.write_text("")
        # The tool leaves no bytecode here: `commit` would take it, and written
        # again a second later it is a change `git checkout` will not lose.
        decided = subprocess.run(["bash", "-e", "-c", script_of("Is there anything to measure?")], cwd=repository,
                                 env=dict(os.environ, BASELINE=self.merged_with, GITHUB_OUTPUT=str(self.output),
                                          PYTHONDONTWRITEBYTECODE="1", **environment),
                                 text=True, capture_output=True)
        self.assertEqual(decided.returncode, 0, decided.stderr)
        return dict(line.split("=", 1) for line in self.output.read_text().splitlines())

    def fetch(self, base, head=None):
        self.output.write_text("")
        environment = dict(os.environ, CIVVIS_BASE_SHA=base,
                           CIVVIS_HEAD_SHA=head or self.head,
                           GITHUB_OUTPUT=str(self.output))
        return subprocess.run(["bash", "-euo", "pipefail", "-c", baseline_step()],
                              cwd=self.limited, env=environment,
                              text=True, capture_output=True)

    def baseline(self):
        """The commit the step handed to the build, as the workflow reads it."""
        (line,) = self.output.read_text().splitlines()
        return line.removeprefix("sha=")

    def test_workflow_pins_both_trees_and_scopes_the_same_build_inputs(self):
        text = WORKFLOW.read_text()
        checkouts = text.split("      - uses: actions/checkout@v4")[1:]
        # The candidate job and the baseline job each start from the candidate.
        self.assertEqual(len(checkouts), 2)
        for checkout in checkouts:
            checkout = checkout.split("\n      - ", 1)[0]
            self.assertIn("ref: ${{ github.sha }}", checkout)
            self.assertIn("fetch-depth: 1", checkout)
            self.assertNotIn("fetch-depth: 0", checkout)
        self.assertEqual(script_of("Is there anything to measure?"),
                         'python3 tools/engine_change.py "$BASELINE" >> "$GITHUB_OUTPUT"')
        self.assertIn('git checkout --detach "$BASELINE"', text)

    def test_shallow_fetch_preserves_candidate_baseline_and_return_checkout(self):
        self.assertEqual(self.git(self.limited, "rev-parse", "--is-shallow-repository"), "true")
        missing = subprocess.run(["git", "cat-file", "-e", f"{self.merged_with}^{{commit}}"],
                                 cwd=self.limited, capture_output=True)
        self.assertNotEqual(missing.returncode, 0, "baseline must begin outside the shallow clone")
        # The event still names the older commit as the base.
        result = self.fetch(self.base)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.git(self.limited, "rev-parse", "HEAD"), self.candidate)
        self.assertEqual(self.baseline(), self.merged_with)
        for revision in (self.merged_with, self.candidate):
            self.assertEqual(self.git(self.limited, "rev-parse", f"{revision}^{{tree}}"),
                             self.git(self.full, "rev-parse", f"{revision}^{{tree}}"))
        # The direct tree diff is the pull request's own change and nothing
        # the intervening main commit did: what the full-history merge-base
        # query between `main` and the pull request's head answers.
        own = self.git(self.limited, "diff", "--name-only", self.baseline(), "HEAD")
        self.assertEqual(own, "src/main.rs")
        self.assertEqual(own, self.git(self.full, "diff", "--name-only",
                                       f"{self.merged_with}...{self.head}"))
        # Against the event's base it would also have held main's change.
        self.assertIn("new-base-file", self.git(
            self.full, "diff", "--name-only", self.base, self.candidate))
        self.git(self.limited, "checkout", "--detach", self.baseline())
        self.assertEqual((self.limited / "src/main.rs").read_text(), "baseline source\n")
        self.assertEqual((self.limited / "new-base-file").read_text(), "main advanced\n")
        self.git(self.limited, "checkout", "--force", "-")
        self.assertEqual(self.git(self.limited, "rev-parse", "HEAD"), self.candidate)
        self.assertEqual((self.limited / "src/main.rs").read_text(), "candidate source\n")
        # Asked offline: the filtered fetch lets Git fetch what it is asked for.
        historical = subprocess.run(["git", "cat-file", "-e", f"{self.historical}^{{commit}}"],
                                    cwd=self.limited, env=OFFLINE, capture_output=True)
        self.assertNotEqual(historical.returncode, 0, "the retired history must remain unfetched")

    def test_the_decision_reads_the_changed_files_alone_and_the_build_gets_every_file(self):
        """The fetch brought the baseline's whole tree, 1.9 GB, for a list of
        names. Naming the change takes the contents of the files it is in,
        and git asks for those."""
        self.assertEqual(self.fetch(self.base).returncode, 0)
        absent = f"{self.merged_with}:src/main.rs"
        blob = subprocess.run(["git", "cat-file", "-e", absent], cwd=self.limited, env=OFFLINE, capture_output=True)
        self.assertNotEqual(blob.returncode, 0, "the baseline's own files were fetched")
        answer = self.decide(self.limited)
        self.assertEqual(answer["measure"], "true")
        self.assertRegex(answer["change"], "^[0-9a-f]{64}$")
        self.git(self.limited, "checkout", "--detach", self.merged_with)
        self.assertEqual((self.limited / "src/main.rs").read_text(), "baseline source\n")

    def test_the_step_measures_what_can_change_a_turn_and_nothing_else(self):
        """The step as the runner runs it, over trees that differ by the named
        files. Until 2026-12-24 a record only a chart reads was measured."""
        for files, measured in (
            (["data/research/late_marks.json"], "false"),
            (["data/tournaments.json", "beta/random.html", "docs/NOTE.md"], "false"),
            (["data/performance/turn_split.json", "data/units.json"], "true"),
            (["data/research/late_marks.json", "src/main.rs"], "true"),
            (["data/void_games.json"], "true"),
            (["tools/speed_ab.py"], "true"),
            ([], "false"),
        ):
            with self.subTest(files=files):
                self.git(self.full, "checkout", "--detach", self.merged_with)
                for name in files:
                    at = self.full / name
                    at.parent.mkdir(parents=True, exist_ok=True)
                    at.write_text("changed\n")
                if files:
                    self.commit("changed")
                answer = self.decide(self.full, GIT_NO_LAZY_FETCH="1")
                self.assertEqual(answer["measure"], measured)
                self.assertEqual(bool(answer["change"]), measured == "true")

    def test_unavailable_baseline_fails_without_changing_the_candidate(self):
        # Not this pull request's merge, so the event's base is asked for,
        # and the remote has no such commit.
        result = self.fetch("f" * 40, head="e" * 40)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.git(self.limited, "rev-parse", "HEAD"), self.candidate)
        self.assertEqual(self.output.read_text(), "")


if __name__ == "__main__":
    unittest.main()
