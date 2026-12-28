"""The sync job's checkouts follow `main`, also while its slow checks run."""

import os
import shutil
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

SYNC = Path(__file__).with_name("civvis_sync.sh")


def git(where, *args):
    return subprocess.run(["git", "-C", str(where), *args], check=True,
                          capture_output=True, text=True).stdout.strip()


@unittest.skipUnless(shutil.which("zsh"), "the job is a zsh script")
class SyncFollowsMain(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(temporary.cleanup)
        self.tmp = Path(temporary.name)
        self.home, self.bin = self.tmp / "home", self.tmp / "bin"
        self.home.mkdir()
        self.bin.mkdir()
        remote, self.seed = self.tmp / "remote.git", self.tmp / "seed"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(remote)], check=True)
        subprocess.run(["git", "init", "-q", "-b", "main", str(self.seed)], check=True)
        for key, value in (("user.name", "Sync Test"), ("user.email", "sync@example.invalid")):
            git(self.seed, "config", key, value)
        git(self.seed, "remote", "add", "origin", str(remote))
        self.push("one")
        self.root = self.home / "CIVVIS"
        subprocess.run(["git", "clone", "-q", str(remote), str(self.root)], check=True)
        git(self.root, "config", "fetch.prune", "true")
        self.spectator = self.home / "civvis-spectator-src"
        git(self.root, "worktree", "add", "-q", "--detach", str(self.spectator))

    def push(self, name):
        (self.seed / name).write_text(name, encoding="utf-8")
        git(self.seed, "add", name)
        git(self.seed, "commit", "-q", "-m", name)
        git(self.seed, "push", "-q", "origin", "main")
        return git(self.seed, "rev-parse", "HEAD")

    def stub(self, name, script):
        path = self.bin / name
        path.write_text("#!/bin/sh\n" + script, encoding="utf-8")
        path.chmod(0o755)

    def start(self, **env):
        return subprocess.Popen(
            ["zsh", str(SYNC)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
            env={**os.environ, "HOME": str(self.home), **env,
                 "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}"})

    def heads(self):
        return {git(self.root, "rev-parse", "HEAD"), git(self.spectator, "rev-parse", "HEAD")}

    def wait_for(self, reached):
        for _ in range(600):
            if reached():
                return True
            time.sleep(0.05)
        return False

    def test_a_merge_during_the_slow_checks_reaches_both_checkouts(self):
        # The pull request list stands in for the slow checks: it answers only
        # once the test lets it.
        waiting, go = self.tmp / "waiting", self.tmp / "go"
        self.stub("gh", f'touch "{waiting}"\nwhile [ ! -e "{go}" ]; do sleep 0.05; done\n')
        second = self.push("two")
        sweep = self.start(CIVVIS_SYNC_FOLLOW_SECONDS="0.2")
        try:
            self.assertTrue(self.wait_for(waiting.exists), "the sweep never got to its checks")
            self.assertEqual(self.heads(), {second})
            third = self.push("three")
            followed = self.wait_for(lambda: self.heads() == {third})
        finally:
            go.touch()
            said = sweep.communicate(timeout=60)[0]
        self.assertTrue(followed, said)
        self.assertNotIn("FAILED", said)
        # And nothing goes on following once the sweep is over.
        fourth = self.push("four")
        time.sleep(1)
        self.assertNotIn(fourth, self.heads())

    def test_only_a_running_game_holds_its_checkout(self):
        self.stub("gh", "exit 0\n")
        first = git(self.root, "rev-parse", "HEAD")
        second = self.push("two")
        root = self.root
        for line, held in (
                (f"/usr/bin/python3 {root}/tools/civ6_play.py --tag civvis-1", True),
                (f"python3 -u tools/civ6_brain.py --bin {root}/target/ci/civvis_orders", True),
                (f"{root}/target/ci/civvis_orders --mirror /runs/x", True),
                (f"/bin/zsh -c cd {root} && cargo build --bin civvis_orders", False),
                (f"-zsh -l -c python3 {root}/tools/civ6_play.py --help", False),
                (f"bash -lc grep civvis_orders {root}/AGENTS.md", False),
                (f"python3 {root}/tools/civvis_collab.py start x --path src/bin/civvis_orders.rs",
                 False)):
            with self.subTest(line):
                git(self.root, "reset", "-q", "--hard", first)
                self.stub("ps", f"cat <<'LINES'\n/sbin/launchd\n{line}\nLINES\n")
                said = self.start().communicate(timeout=60)[0]
                self.assertEqual(git(self.root, "rev-parse", "HEAD"), first if held else second, said)
                self.assertEqual("CIVVIS is 1 behind but a live Civ 6 run" in said, held, said)

    def test_supervisor_follows_main_itself_until_it_exits(self):
        self.stub("gh", "exit 0\n")
        first = git(self.spectator, "rev-parse", "HEAD")
        second = self.push("two")
        script = self.spectator / "tools/spectator_supervisor.py"
        for line in (f"/Frameworks/Python.app/Contents/MacOS/Python {script} --port 8766",
                     f"python3.12 -u {script} --prepare-once",
                     "python3 tools/spectator_supervisor.py --players 6"):
            with self.subTest(line):
                self.stub("ps", f"cat <<'LINES'\n/sbin/launchd\n{line}\nLINES\n")
                said = self.start().communicate(timeout=60)[0]
                self.assertEqual(git(self.root, "rev-parse", "HEAD"), second, said)
                self.assertEqual(git(self.spectator, "rev-parse", "HEAD"), first, said)
                self.assertIn("spectator supervisor", said)
        self.stub("ps", f"cat <<'LINES'\n/bin/zsh -c python3 {script}\n"
                       f"python3 -c print {script}\npython3 {script}.bak\n"
                       f"python3 {self.home}/other/tools/spectator_supervisor.py\nLINES\n")
        said = self.start().communicate(timeout=60)[0]
        self.assertEqual(self.heads(), {second}, said)

    def test_main_moving_on_during_a_checkout_is_not_a_failure(self):
        # Another process fetches a newer main just before the checkout.
        self.stub("gh", "exit 0\n")
        second = self.push("two")
        real, once = shutil.which("git"), self.tmp / "once"
        self.stub("git", f'''case "$*" in *"status --porcelain"*)
  if [ -e "{once}" ]; then rm "{once}"; "{real}" -C "{self.root}" fetch -q origin; fi;;
esac
if [ ! -e "{once}" ] && [ -e "{once}.armed" ]; then
  case "$*" in *"rev-parse origin/main"*) rm "{once}.armed"; "{real}" "$@"
    touch "{once}"; "{real}" -C "{self.seed}" push -q origin next:main; exit 0;;
  esac
fi
exec "{real}" "$@"
''')
        git(self.seed, "checkout", "-q", "-b", "next")
        (self.seed / "three").write_text("three", encoding="utf-8")
        git(self.seed, "add", "three")
        git(self.seed, "commit", "-q", "-m", "three")
        Path(f"{once}.armed").touch()
        sweep = self.start()
        # Ends with the checks, and not a follower's 15-minute nap later.
        said = sweep.communicate(timeout=60)[0]
        self.assertEqual(sweep.returncode, 1, "the fixture has no worktree audit")
        self.assertFalse(once.exists() or Path(f"{once}.armed").exists(), "main never moved")
        self.assertNotIn("FAILED", said)
        self.assertEqual(self.heads(), {second}, said)

    def test_a_branch_closed_out_during_the_sweep_does_not_stop_the_branch_check(self):
        for branch in ("closed", "stranded"):
            tree = self.tmp / branch
            git(self.root, "worktree", "add", "-q", "-b", branch, str(tree))
            (tree / branch).write_text(branch, encoding="utf-8")
            git(tree, "add", branch)
            git(tree, "-c", "user.name=Sync Test", "-c", "user.email=sync@example.invalid",
                "commit", "-q", "-m", branch)
        # The branches are listed after the pull requests; the fetch of the
        # pull refs is the step between the list and the question.
        real = shutil.which("git")
        self.stub("gh", "exit 0\n")
        self.stub("git", f'''case "$*" in *"refs/pull/"*)
  "{real}" -C "{self.root}" worktree remove --force "{self.tmp / "closed"}"
  "{real}" -C "{self.root}" branch -q -D closed;;
esac
exec "{real}" "$@"
''')
        said = self.start().communicate(timeout=60)[0]
        self.assertNotIn("could not ask", said)
        self.assertIn("NO PR: stranded", said)
        self.assertNotIn("NO PR: closed", said)


if __name__ == "__main__":
    unittest.main()
