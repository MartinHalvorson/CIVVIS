"""Exercise the quality gate against a real filtered Git clone."""

from pathlib import Path
import os
import subprocess
import tempfile
import textwrap
import unittest

import rust_quality as quality

WORKFLOW = Path(__file__).resolve().parents[1] / ".github/workflows/quality.yml"


class FilteredQualityCheckoutTests(unittest.TestCase):
    def git(self, repo, *args):
        return subprocess.check_output(
            ["git", "-C", str(repo), *args], text=True, stderr=subprocess.PIPE
        ).strip()

    def test_full_ancestry_and_quality_scope_survive_missing_historical_blobs(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            source = root / "source"
            source.mkdir()
            self.git(source, "init", "-b", "main")
            self.git(source, "config", "user.name", "Quality fixture")
            self.git(source, "config", "user.email", "fixture@example.invalid")
            self.git(source, "config", "uploadpack.allowFilter", "true")
            (source / "src").mkdir()
            (source / "src/main.rs").write_text("fn main() { println!(\"old\"); }\n")
            (source / "retired-capture.bin").write_bytes(bytes(range(256)) * 256)
            self.git(source, "add", ".")
            self.git(source, "commit", "-m", "Original source and retired capture")
            retired = self.git(source, "rev-parse", "HEAD:retired-capture.bin")
            old_rust = self.git(source, "rev-parse", "HEAD:src/main.rs")
            self.git(source, "rm", "retired-capture.bin")
            self.git(source, "commit", "-m", "Retire the capture")
            base = self.git(source, "rev-parse", "HEAD")
            self.git(source, "checkout", "-b", "feature")
            (source / "src/main.rs").write_text("fn main() { println!(\"new\"); }\n")
            self.git(source, "commit", "-am", "Own Rust change")
            feature = self.git(source, "rev-parse", "HEAD")
            self.git(source, "checkout", "main")
            (source / "src/unrelated.rs").write_text("pub fn unrelated() {}\n")
            self.git(source, "add", "src/unrelated.rs")
            self.git(source, "commit", "-m", "Advance trunk independently")
            trunk = self.git(source, "rev-parse", "HEAD")
            self.git(source, "checkout", "-b", "synthetic")
            self.git(source, "merge", "--no-ff", "feature", "-m", "PR test merge")
            synthetic = self.git(source, "rev-parse", "HEAD")
            self.git(source, "checkout", "feature")
            self.git(source, "merge", "--no-ff", "main", "-m", "Local trunk merge")
            local_merge = self.git(source, "rev-parse", "HEAD")
            self.git(source, "checkout", "main")
            clones = []
            for name, options in [("full", []), ("filtered", ["--filter=blob:none"])]:
                clone = root / name
                subprocess.run(
                    ["git", "clone", "--no-checkout", *options, source.as_uri(), str(clone)],
                    check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                )
                clones.append(clone)
            filtered = clones[1]
            self.assertEqual(self.git(filtered, "rev-parse", "--is-shallow-repository"), "false")
            self.assertEqual(self.git(filtered, "config", "remote.origin.partialclonefilter"), "blob:none")
            missing = self.git(filtered, "rev-list", "--objects", "--all", "--missing=print")
            self.assertIn("?" + retired, missing.splitlines())
            # Stale PR base, ordinary push, and reversed local merge parents.
            for head, expected_base in [(synthetic, trunk), (feature, base), (local_merge, trunk)]:
                with self.subTest(head=head):
                    observed = []
                    for clone in clones:
                        self.git(clone, "checkout", "--detach", head)
                        if clone == filtered and head == synthetic:
                            missing = self.git(clone, "rev-list", "--objects", "--all", "--missing=print")
                            self.assertIn("?" + old_rust, missing.splitlines())
                        resolved = quality.revision(clone, base, "HEAD^")
                        actual_base = quality.merge_base(clone, resolved, head)
                        self.assertEqual(actual_base, expected_base)
                        observed.append((
                            quality.changed_rust_files(clone, actual_base, head),
                            {str(p.relative_to(clone)): ranges for p, ranges in
                             quality.changed_line_ranges(clone, actual_base, head).items()},
                        ))
                    self.assertEqual(observed[0], observed[1])
                    self.assertEqual(observed[1][0], [Path("src/main.rs")])
                    self.assertTrue(observed[1][1])
                    if head == synthetic:
                        # actions/checkout fetches the merge and its parents,
                        # without origin/main or the stale event base.
                        shallow = root / "shallow"
                        self.git(root, "clone", "--depth=2", "--filter=blob:none",
                                 "--branch=synthetic", source.as_uri(), str(shallow))
                        self.assertEqual(self.git(shallow, "rev-list", "--count", "HEAD"), "3")
                        self.assertEqual(self.run_changes(shallow, feature), "")
                        self.run_changes(shallow, trunk, success=False)
                        resolved = quality.revision(shallow, None, "HEAD^")
                        actual_base = quality.merge_base(shallow, resolved, synthetic)
                        self.assertEqual(actual_base, trunk)
                        self.assertEqual(quality.changed_rust_files(shallow, actual_base, head), observed[0][0])
                        ranges = quality.changed_line_ranges(shallow, actual_base, head)
                        self.assertEqual({str(p.relative_to(shallow)): r for p, r in ranges.items()}, observed[0][1])
            # Quality diffs fetched the old Rust source, not an unrelated archive.
            missing = self.git(filtered, "rev-list", "--objects", "--all", "--missing=print")
            self.assertIn("?" + retired, missing.splitlines())
            self.assertNotIn("?" + old_rust, missing.splitlines())
            # An unavailable historical Rust blob must fail, never turn the
            # quality scope into an empty successful diff.
            unavailable = root / "unavailable"
            subprocess.run(
                ["git", "clone", "--no-checkout", "--filter=blob:none",
                 source.as_uri(), str(unavailable)],
                check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            )
            self.git(unavailable, "checkout", "--detach", synthetic)
            self.git(unavailable, "remote", "set-url", "origin", (root / "missing").as_uri())
            with self.assertRaises(RuntimeError):
                quality.changed_line_ranges(unavailable, trunk, synthetic)

    def run_changes(self, repo, head, *, success=True):
        steps = WORKFLOW.read_text().split("        id: changes\n", 1)[1].split("\n      - ", 1)[0]
        script = textwrap.dedent(steps.split("        run: |\n", 1)[1])
        output = repo.parent / "output"
        output.write_text("")
        result = subprocess.run(["bash", "-c", script], cwd=repo, capture_output=True, text=True,
                                env={**os.environ, "PR_HEAD": head, "GITHUB_OUTPUT": str(output)})
        self.assertEqual(result.returncode == 0, success, result.stdout + result.stderr)
        return output.read_text().strip()

    def test_only_a_merge_without_rust_changes_skips_setup(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory).resolve() / "source"
            repo.mkdir()
            self.git(repo, "init", "-b", "main")
            self.git(repo, "config", "user.name", "Quality fixture")
            self.git(repo, "config", "user.email", "fixture@example.invalid")
            self.git(repo, "commit", "--allow-empty", "-m", "Base")
            self.git(repo, "checkout", "-b", "feature")
            (repo / "note.md").write_text("A note")
            self.git(repo, "add", "note.md")
            self.git(repo, "commit", "-m", "Write a note")
            feature = self.git(repo, "rev-parse", "HEAD")
            self.run_changes(repo, feature, success=False)
            self.git(repo, "checkout", "main")
            self.git(repo, "merge", "--no-ff", "feature", "-m", "Test merge")
            self.assertEqual(self.run_changes(repo, feature), "no_rust=true")

    def test_workflow_retains_history_on_dispatch_and_always_runs_quality(self):
        workflow = WORKFLOW.read_text()
        self.assertIn("filter: blob:none", workflow)
        self.assertIn("fetch-depth: ${{ github.event_name == 'pull_request' && 2 || 0 }}", workflow)
        self.assertIn("PR_HEAD: ${{ github.event.pull_request.head.sha }}", workflow)
        self.assertNotIn("QUALITY_BASE:", workflow)
        self.assertEqual(workflow.count("if: steps.changes.outputs.no_rust != 'true'"), 2)
        check = workflow.split("      - name: Check changed Rust files\n")[1]
        self.assertNotIn("if:", check)
        self.assertIn("run: python3 tools/rust_quality.py", check)


if __name__ == "__main__":
    unittest.main()
