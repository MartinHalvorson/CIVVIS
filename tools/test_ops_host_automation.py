#!/usr/bin/env python3
"""The host-side verification automation installs from the tracked tree.

Until 2026-08-28 the pieces that keep a Mac playing verification games — the
operator's launch wrapper, the `civvis-games` switch, the run-retention job and
their launchd agents — lived only in one machine's home directory:
`~/civvis-verified-head-launcher.zsh`, `~/bin/civvis-games`,
`~/.local/bin/civvis_run_prune.sh`, two hand-written plists and a block of
`export`s in `~/.zprofile`. No other host could install them, no CI run had
ever executed them, and every one named that machine's home directory outright
— the class of defect `test_ops_portability.py` exists to stop. These tests
hold the tracked replacements to the contract that makes them shareable.

The scripts are zsh, which macOS ships and the Linux CI runner does not; those
tests skip there rather than assert about a shell the target host is guaranteed
to have and the runner is guaranteed not to. The plist templates and the static
contracts are checked everywhere.
"""

from __future__ import annotations

import os
import plistlib
import re
import shutil
import subprocess
import sys
import time
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

TOOLS = Path(__file__).resolve().parent
OPS = TOOLS / "ops"
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

import civvis_collab  # noqa: E402

WRAPPER = OPS / "civvis-verified-head-launcher.sh"
SWITCH = OPS / "civvis-games.sh"
PRUNE = OPS / "civvis-run-prune.sh"
WORKTREE_PRUNE = OPS / "civvis-worktree-prune.sh"
INSTALLER = OPS / "civvis-install-host-automation.sh"
LABELS = ("com.civvis.keepplaying", "com.civvis.run-prune", "com.civvis.worktree-prune")
TEMPLATES = {label: REPO / "deploy" / f"{label}.plist" for label in LABELS}
GITHUB = "https://github.com/someone/CIVVIS.git"
HAS_ZSH = shutil.which("zsh") is not None
# The same rule as test_ops_portability.HARDCODED_HOME, restated rather than
# imported: importing that module here would re-register its cases under this
# one's name.
HARDCODED_HOME = re.compile(r"/Users/(?!\$)[A-Za-z][A-Za-z0-9._-]*/")


def zsh(script: Path, *args: str, env=None, timeout: int = 90):
    return subprocess.run(["zsh", str(script), *args], env=env,
                          capture_output=True, text=True, timeout=timeout)


def clean_env(**extra: str) -> dict:
    """The caller's environment minus every CIVVIS_* export, plus `extra`."""
    env = {k: v for k, v in os.environ.items() if not k.startswith("CIVVIS_")}
    env.update(extra)
    return env


def make_tree(root: Path, origin=GITHUB, branch: str = "scratch") -> Path:
    """A buildable-looking git tree with the given origin, on `branch`."""
    root.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "init", "-q", "-b", branch, str(root)],
                   check=True, capture_output=True)
    if origin:
        subprocess.run(["git", "-C", str(root), "remote", "add", "origin", origin],
                       check=True, capture_output=True)
    (root / "Cargo.toml").write_text('[package]\nname = "stub"\n')
    return root


class NothingNamesAHome(unittest.TestCase):
    """A script that names its author's home directory installs nowhere else."""

    def test_the_five_scripts_derive_their_paths(self):
        for script in (WRAPPER, SWITCH, PRUNE, WORKTREE_PRUNE, INSTALLER):
            executable = [line for line in script.read_text().splitlines()
                          if not line.lstrip().startswith("#")]
            hits = [hit for line in executable for hit in HARDCODED_HOME.findall(line)]
            self.assertEqual(hits, [], f"{script.name} names a home directory")
        for script in (WRAPPER, SWITCH, INSTALLER):
            self.assertIn("OPS=${0:A:h}", script.read_text(),
                          f"{script.name} calls siblings and must derive the tracked ops directory")

    def test_the_link_name_is_the_one_the_keeper_honours(self):
        """Three files agree on one name, and civvis_collab is the authority.

        The keeper is handed `--supervisor <wrapper>` only when
        LADDER_OPERATOR_WRAPPER exists; the installer creates that name and
        the switch opens it. A rename in any one of them silently splits the
        keeper's loop from the operator's.
        """
        name = civvis_collab.LADDER_OPERATOR_WRAPPER.name
        for script in (INSTALLER, SWITCH, WRAPPER):
            self.assertIn(name, script.read_text(),
                          f"{script.name} does not name {name}")

    def test_the_templates_render_to_valid_plists_that_do_not_run_the_loop(self):
        for label, template in TEMPLATES.items():
            raw = template.read_text()
            self.assertIn("__HOME__", raw)
            self.assertIn("__OPS__", raw)
            rendered = raw.replace("__HOME__", "/x/home").replace("__OPS__", "/x/ops")
            data = plistlib.loads(rendered.encode("utf-8"))
            self.assertEqual(data["Label"], label)
            self.assertEqual(data["ProgramArguments"][0], "/bin/zsh")
            self.assertTrue(data["ProgramArguments"][1].startswith("/x/ops/"))
            self.assertEqual(data["EnvironmentVariables"]["HOME"], "/x/home")
            self.assertTrue(data["StandardOutPath"].startswith("/x/home/"))
            # A LaunchAgent cannot install the control mod, so it cannot play
            # (test_ops_portability.ManagedServicesCanBeUpdated).
            self.assertNotIn("civvis-game-supervisor.sh", rendered)
            self.assertNotIn("civvis-ladder-terminal-launcher.sh", rendered)
        keep = plistlib.loads(TEMPLATES["com.civvis.keepplaying"].read_text()
                              .replace("__HOME__", "/h").replace("__OPS__", "/o")
                              .encode("utf-8"))
        self.assertEqual(keep["StartInterval"], 300)
        self.assertEqual(keep["ProgramArguments"][-1], "ensure")
        prune = plistlib.loads(TEMPLATES["com.civvis.run-prune"].read_text()
                               .replace("__HOME__", "/h").replace("__OPS__", "/o")
                               .encode("utf-8"))
        self.assertEqual(prune["StartInterval"], 3600)
        self.assertNotIn("StartCalendarInterval", prune)
        worktree_prune = plistlib.loads(TEMPLATES["com.civvis.worktree-prune"].read_text()
                                         .replace("__HOME__", "/h").replace("__OPS__", "/o")
                                         .encode("utf-8"))
        self.assertEqual(worktree_prune["StartInterval"], 3600)
        self.assertEqual(worktree_prune["ProgramArguments"][-1],
                         "/o/civvis-worktree-prune.sh")
        self.assertNotIn("StartCalendarInterval", worktree_prune)


class _Host:
    """A throwaway home with a game tree, a pin, a policy slot and a stub launcher."""

    def __init__(self, raw: str):
        self.home = Path(raw)
        self.tree = make_tree(self.home / "tree")
        self.pin = self.home / "pin"
        self.pin.write_text("head\n")
        self.intent = self.home / ".civvis-operator-intent"
        self.intent.write_text("running\n")
        self.policy = self.home / "policy"
        self.log = self.home / "ladder.log"
        self.out = self.home / "stub-env"
        self.stub = self.home / "stub.sh"
        self.stub.write_text('#!/bin/zsh\nenv > "$STUB_OUT"\nprint -r -- stub-ran\n')
        self.stub.chmod(0o755)

    def env(self, **extra: str) -> dict:
        # ⚠ Both detached guards stay off here. A wrapper test has a temporary
        # HOME; leaving either guard behind there once made every later pass
        # contend for macOS Automation after the test deleted its lock.
        env = clean_env(HOME=str(self.home), CIVVIS_PINFILE=str(self.pin),
                        CIVVIS_VERIFICATION_POLICY=str(self.policy),
                        CIVVIS_LADDER_LOG=str(self.log),
                        CIVVIS_LADDER_LAUNCHER=str(self.stub),
                        CIVVIS_OPERATOR_INTENT_FILE=str(self.intent),
                        CIVVIS_FOREGROUND_GUARD="0",
                        CIVVIS_TERMINAL_WINDOW_GUARD="0",
                        STUB_OUT=str(self.out))
        env.update(extra)
        return env

    def write_policy(self, *lines: str, tree=None) -> None:
        head = f"CIVVIS_HEAD_REPO={tree or self.tree}"
        self.policy.write_text("".join(f"{line}\n" for line in (head, *lines)))

    def launched(self) -> dict:
        return dict(line.split("=", 1) for line in self.out.read_text().splitlines()
                    if "=" in line)

    def logged(self) -> str:
        return self.log.read_text() if self.log.exists() else ""


@unittest.skipUnless(HAS_ZSH, "the wrapper is zsh; this runner has no zsh")
class TheWrapperAppliesThePolicyAndNothingElse(unittest.TestCase):
    def test_defaults_when_the_policy_only_names_the_tree(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertIn("stub-ran", done.stdout)
            env = host.launched()
            self.assertEqual(env["CIVVIS_PLAY_ATTEMPTS"], "1")
            self.assertEqual(env["CIVVIS_PLAY_TIMEOUT"], "10800")
            self.assertEqual(env["CIVVIS_PLAY_TIMEOUT_CEILING"], "14400")
            self.assertEqual(env["CIVVIS_HEAD_REPO"], str(host.tree))
            self.assertEqual(env["CIVVIS_PINFILE"], str(host.pin))
            self.assertNotIn("CIVVIS_DIFFICULTY", env,
                             "absent policy leaves the rung to the ladder policy")
            self.assertNotIn("CIVVIS_RESTART_BELOW_LEADER_RATIO", env,
                             "absent policy leaves the abandon line to the harness")
            self.assertIn("launching from", host.logged())

    def test_stale_exports_never_reach_the_launcher(self):
        """The 2026-08-2x failure: a window's `export CIVVIS_STRATEGY=g40-37`."""
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            done = zsh(WRAPPER, env=host.env(
                CIVVIS_STRATEGY="g40-37", CIVVIS_WITH="barbarian-hunt",
                CIVVIS_DIFFICULTY="DIFFICULTY_DEITY",
                CIVVIS_RESTART_BELOW_LEADER_RATIO="0",
                CIVVIS_LADDER_HOST="/nowhere/host.sh",
                CIVVIS_HEAD_REPO="/a/reaped/worktree"))
            self.assertEqual(done.returncode, 0, done.stderr)
            env = host.launched()
            for key in ("CIVVIS_STRATEGY", "CIVVIS_WITH", "CIVVIS_DIFFICULTY",
                        "CIVVIS_RESTART_BELOW_LEADER_RATIO", "CIVVIS_LADDER_HOST"):
                self.assertNotIn(key, env, f"{key} leaked through the wrapper")
            self.assertEqual(env["CIVVIS_HEAD_REPO"], str(host.tree),
                             "the game tree is the policy's, not the window's")

    def test_the_policy_is_applied(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy("CIVVIS_DIFFICULTY = DIFFICULTY_KING  # the rung",
                              "CIVVIS_RESTART_BELOW_LEADER_RATIO=0",
                              "CIVVIS_PLAY_ATTEMPTS=3", "CIVVIS_VICTORY=science",
                              "", "# a comment line", "CIVVIS_PLAY_TIMEOUT=7200")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            env = host.launched()
            self.assertEqual(env["CIVVIS_DIFFICULTY"], "DIFFICULTY_KING")
            self.assertEqual(env["CIVVIS_RESTART_BELOW_LEADER_RATIO"], "0")
            self.assertEqual(env["CIVVIS_PLAY_ATTEMPTS"], "3")
            self.assertEqual(env["CIVVIS_VICTORY"], "science")
            self.assertEqual(env["CIVVIS_PLAY_TIMEOUT"], "7200")
            self.assertEqual(env["CIVVIS_PLAY_TIMEOUT_CEILING"], "14400")

    def test_an_invalid_value_refuses_and_says_so_in_the_log(self):
        cases = ("CIVVIS_DIFFICULTY=DIFFICULTY_GODLIKE",
                 "CIVVIS_RESTART_BELOW_LEADER_RATIO=1.5",
                 "CIVVIS_PLAY_ATTEMPTS=0",
                 "CIVVIS_PLAY_TIMEOUT=soon",
                 "just words")
        for bad in cases:
            with self.subTest(bad=bad), TemporaryDirectory() as raw:
                host = _Host(raw)
                host.write_policy(bad)
                done = zsh(WRAPPER, env=host.env())
                self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
                self.assertFalse(host.out.exists(), "the launcher must not run")
                self.assertIn("REFUSING", host.logged())
                # the wrapper strips whitespace before it judges a line
                self.assertIn(bad.replace(" ", "").split("=")[-1], host.logged())

    def test_an_unknown_key_is_ignored_loudly(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy("CIVVIS_STRATEGY=g40-37")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertNotIn("CIVVIS_STRATEGY", host.launched())
            self.assertIn("ignoring unknown policy key 'CIVVIS_STRATEGY'", host.logged())

    def test_a_key_the_game_tree_reads_itself_is_not_called_unknown(self):
        """Live 2026-12-11: nine "ignoring unknown policy key" lines a launch,
        for keys the climb was dealing every game from. The keys are read out of
        the tree's own modules here, as the launcher reads them out of the tree."""
        import civ6_civvis_climb as climb
        import civ6_play
        keys = sorted({*climb.SEAT_KEYS,
                       *(value for name, value in vars(civ6_play).items()
                         if name.endswith("_POLICY_KEY") and isinstance(value, str))})
        self.assertIn("CIVVIS_SEAT_RIVAL_MODS", keys)
        self.assertIn("CIVVIS_VICTORIES_OFF", keys)
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            (host.tree / "tools").symlink_to(TOOLS, target_is_directory=True)
            host.write_policy(*(f"{key}=1" for key in keys), "CIVVIS_STRATEGY=g40-37")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            said = host.logged()
            left = [line for line in said.splitlines() if "leaves to the game tree" in line]
            self.assertEqual(len(left), 1, said)
            for key in keys:
                self.assertNotIn(f"unknown policy key '{key}'", said)
                self.assertIn(key, left[0])
                self.assertNotIn(key, host.launched(), "left to the tree, not exported")
            self.assertIn("ignoring unknown policy key 'CIVVIS_STRATEGY'", said)
            self.assertNotIn("CIVVIS_STRATEGY", left[0])

    def test_the_pin_must_name_head_or_a_buildable_tree(self):
        for pin in ("/some/other/tree\n", None):
            with self.subTest(pin=pin), TemporaryDirectory() as raw:
                host = _Host(raw)
                host.write_policy()
                if pin is None:
                    host.pin.unlink()
                else:
                    host.pin.write_text(pin)
                done = zsh(WRAPPER, env=host.env())
                self.assertEqual(done.returncode, 64, done.stderr)
                self.assertIn("must contain 'head' or an absolute buildable tree",
                              host.logged())

    def test_explicit_tree_pin_reaches_the_supervisor(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            subprocess.run(["git", "-C", str(host.tree), "add", "Cargo.toml"],
                           check=True, capture_output=True)
            subprocess.run(["git", "-C", str(host.tree),
                            "-c", "user.name=Test", "-c", "user.email=test@example.test",
                            "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"],
                           check=True, capture_output=True)
            host.pin.write_text(str(host.tree) + "\n")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertEqual(host.launched()["CIVVIS_PINFILE"], str(host.pin))
            self.assertIn(f"launching from {host.tree} (pin={host.tree})",
                          host.logged())

    def test_the_origin_must_be_the_github_civvis(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            other = make_tree(host.home / "fork", origin="https://example.com/x/CIVVIS.git")
            host.write_policy(tree=other)
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 64, done.stderr)
            self.assertIn("not the GitHub CIVVIS", host.logged())
        for origin in ("git@github.com:someone/CIVVIS.git",
                       "ssh://git@github.com/someone/CIVVIS",
                       "https://github.com/someone/CIVVIS"):
            with self.subTest(origin=origin), TemporaryDirectory() as raw:
                host = _Host(raw)
                ssh = make_tree(host.home / "ssh", origin=origin)
                host.write_policy(tree=ssh)
                done = zsh(WRAPPER, env=host.env())
                self.assertEqual(done.returncode, 0, done.stderr)

    def test_a_tree_attached_to_main_is_refused(self):
        """The supervisor detaches the game tree every cycle; the freshness
        service's main_worktree() then finds no `main` and syncs nothing."""
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            attached = make_tree(host.home / "main-tree", branch="main")
            host.write_policy(tree=attached)
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 64, done.stderr)
            self.assertIn("attached to branch main", host.logged())

    def test_a_missing_launcher_is_its_own_status(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            done = zsh(WRAPPER, env=host.env(CIVVIS_LADDER_LAUNCHER=str(host.home / "absent")))
            self.assertEqual(done.returncode, 66, done.stderr)

    def test_no_wrapper_run_here_starts_a_real_guard(self):
        """The wrapper starts the foreground guard detached; a test that lets it
        would leave a real guard running in a HOME that is deleted a moment
        later. Every _Host environment must say no."""
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertNotIn("foreground guard started", host.logged())
            self.assertEqual(host.env()["CIVVIS_FOREGROUND_GUARD"], "0")
            self.assertEqual(host.env()["CIVVIS_TERMINAL_WINDOW_GUARD"], "0")

    def test_it_hands_over_to_the_sibling_launcher_by_default(self):
        text = WRAPPER.read_text()
        self.assertIn("LAUNCHER=${CIVVIS_LADDER_LAUNCHER:-$OPS/civvis-ladder-terminal-launcher.sh}",
                      text)
        self.assertIn('exec /bin/zsh "$LAUNCHER"', text)

    def test_missing_intent_refuses_before_running_the_launcher(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy()
            host.intent.unlink()
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
            self.assertFalse(host.out.exists())
            self.assertIn("verification intent is not running", host.logged())

    def test_terminal_intent_reaches_the_launcher(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy("CIVVIS_CONTROL=terminal")
            host.intent.write_text("terminal\n")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("stub-ran", done.stdout)
            self.assertNotIn("CIVVIS_CONTROL", host.logged(),
                             "a known key is not reported as unknown")

    def test_a_misspelt_control_mode_refuses(self):
        with TemporaryDirectory() as raw:
            host = _Host(raw)
            host.write_policy("CIVVIS_CONTROL=window")
            done = zsh(WRAPPER, env=host.env())
            self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
            self.assertFalse(host.out.exists())
            self.assertIn("must be terminal or unattended", host.logged())


@unittest.skipUnless(HAS_ZSH, "the installer is zsh; this runner has no zsh")
class TheInstallerWiresAHostToTheTrackedTree(unittest.TestCase):
    def _install(self, home: Path, *args: str, **extra: str):
        return zsh(INSTALLER, "--no-launchctl", *args, env=clean_env(HOME=str(home), **extra))

    def test_it_links_renders_and_seeds(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            home.mkdir()
            game = make_tree(Path(raw) / "game")
            done = self._install(home, "--head-repo", str(game),
                                 CIVVIS_DIFFICULTY="DIFFICULTY_KING", CIVVIS_CAPTURE_FREE="1",
                                 CIVVIS_PLAY_ATTEMPTS="1")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual((home / "bin" / "civvis-games").resolve(), SWITCH)
            link = home / civvis_collab.LADDER_OPERATOR_WRAPPER.name
            self.assertTrue(link.is_symlink())
            self.assertEqual(link.resolve(), WRAPPER)
            for label in LABELS:
                plist = home / "Library" / "LaunchAgents" / f"{label}.plist"
                text = plist.read_text()
                self.assertNotIn("__HOME__", text)
                self.assertNotIn("__OPS__", text)
                data = plistlib.loads(plist.read_bytes())
                self.assertEqual(data["Label"], label)
                self.assertTrue(data["ProgramArguments"][1].startswith(str(OPS) + "/"),
                                "the job must run the tracked script")
                self.assertEqual(data["EnvironmentVariables"]["HOME"], str(home))
            policy = (home / ".civvis-verification-policy").read_text()
            self.assertIn(f"CIVVIS_HEAD_REPO={game}", policy)
            self.assertIn("CIVVIS_DIFFICULTY=DIFFICULTY_KING", policy,
                          "a .zprofile-style export migrates into the policy")
            self.assertIn("CIVVIS_CAPTURE_FREE=1", policy,
                          "recording-safe mode must reach the next Terminal host")
            self.assertIn("CIVVIS_PLAY_ATTEMPTS=1", policy)
            self.assertIn("#CIVVIS_VICTORY=", policy, "unset keys are left as prompts")
            # A second run is a no-op that says so, and leaves the policy alone.
            (home / ".civvis-verification-policy").write_text(policy + "# edited by hand\n")
            again = self._install(home, "--head-repo", str(game))
            self.assertEqual(again.returncode, 0, again.stdout + again.stderr)
            self.assertIn("plist unchanged", again.stdout)
            self.assertIn("keeping", again.stdout)
            self.assertIn("# edited by hand", (home / ".civvis-verification-policy").read_text())

    def test_an_operators_own_wrapper_is_kept_unless_told(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            home.mkdir()
            game = make_tree(Path(raw) / "game")
            own = home / civvis_collab.LADDER_OPERATOR_WRAPPER.name
            own.write_text("#!/bin/zsh\nexec true\n")
            done = self._install(home, "--head-repo", str(game))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertFalse(own.is_symlink(), "an operator's own wrapper survives")
            self.assertIn("--replace-wrapper", done.stdout)
            done = self._install(home, "--head-repo", str(game), "--replace-wrapper")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertTrue(own.is_symlink())
            retired = list(home.glob(own.name + ".retired-*"))
            self.assertEqual(len(retired), 1, "the operator's copy is kept, not deleted")
            self.assertEqual(retired[0].read_text(), "#!/bin/zsh\nexec true\n")

    def test_the_pre_repo_labels_are_retired(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            agents = home / "Library" / "LaunchAgents"
            agents.mkdir(parents=True)
            old = agents / "com.oldfleet.civvis-keepplaying.plist"
            old.write_text("<plist/>")
            game = make_tree(Path(raw) / "game")
            done = self._install(home, "--head-repo", str(game))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertFalse(old.exists())
            self.assertEqual(len(list(agents.glob("com.oldfleet.civvis-keepplaying.plist.retired-*"))), 1)
            self.assertTrue((agents / "com.civvis.keepplaying.plist").is_file())

    def test_a_dry_run_changes_nothing(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            home.mkdir()
            game = make_tree(Path(raw) / "game")
            done = self._install(home, "--dry-run", "--head-repo", str(game))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("dry run", done.stdout)
            self.assertEqual(sorted(p.name for p in home.iterdir()), [],
                             "a dry run must create nothing")

    def test_a_main_tree_needs_a_separate_game_tree(self):
        """Run a COPY of the installer from a tree attached to `main`."""
        with TemporaryDirectory() as raw:
            tree = make_tree(Path(raw) / "tree", branch="main")
            (tree / "tools" / "ops").mkdir(parents=True)
            (tree / "deploy").mkdir()
            for script in (WRAPPER, SWITCH, PRUNE, WORKTREE_PRUNE, INSTALLER):
                shutil.copy2(script, tree / "tools" / "ops" / script.name)
            for label, template in TEMPLATES.items():
                shutil.copy2(template, tree / "deploy" / template.name)
            home = Path(raw) / "home"
            home.mkdir()
            copy = tree / "tools" / "ops" / INSTALLER.name
            done = zsh(copy, "--no-launchctl", env=clean_env(HOME=str(home)))
            self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
            self.assertIn("attached to branch main", done.stderr)
            game = make_tree(Path(raw) / "game")
            done = zsh(copy, "--no-launchctl", "--head-repo", str(game),
                       env=clean_env(HOME=str(home)))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual((home / "bin" / "civvis-games").resolve(),
                             (tree / "tools" / "ops" / SWITCH.name).resolve(),
                             "the links point at the tree the installer ran from")
            attached = make_tree(Path(raw) / "attached", branch="main")
            done = zsh(copy, "--no-launchctl", "--head-repo", str(attached),
                       env=clean_env(HOME=str(home)))
            self.assertEqual(done.returncode, 64, "a game tree on main is refused too")

    def test_the_clean_up_jobs_go_in_alone_from_a_main_tree(self):
        """A Mac that plays no ladder gets the two retention jobs and nothing that starts a game."""
        with TemporaryDirectory() as raw:
            tree = make_tree(Path(raw) / "tree", branch="main")
            (tree / "tools" / "ops").mkdir(parents=True)
            (tree / "deploy").mkdir()
            for script in (WRAPPER, SWITCH, PRUNE, WORKTREE_PRUNE, INSTALLER):
                shutil.copy2(script, tree / "tools" / "ops" / script.name)
            for template in TEMPLATES.values():
                shutil.copy2(template, tree / "deploy" / template.name)
            home = Path(raw) / "home"
            agents = home / "Library" / "LaunchAgents"
            agents.mkdir(parents=True)
            for name in ("keepplaying", "run-prune"):
                (agents / f"com.oldfleet.civvis-{name}.plist").write_text("<plist/>")
            done = zsh(tree / "tools" / "ops" / INSTALLER.name, "--no-launchctl", "--clean-up-only",
                       env=clean_env(HOME=str(home)))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(sorted(p.name for p in home.iterdir()), ["Library"])
            self.assertEqual(sorted(p.name for p in agents.glob("*.plist")),
                             ["com.civvis.run-prune.plist", "com.civvis.worktree-prune.plist",
                              "com.oldfleet.civvis-keepplaying.plist"])

    def test_an_ephemeral_tree_is_refused(self):
        with TemporaryDirectory() as raw:
            tree = make_tree(Path(raw) / ".civvis-batch-scratch" / "repo")
            (tree / "tools" / "ops").mkdir(parents=True)
            (tree / "deploy").mkdir()
            for script in (WRAPPER, SWITCH, PRUNE, WORKTREE_PRUNE, INSTALLER):
                shutil.copy2(script, tree / "tools" / "ops" / script.name)
            for template in TEMPLATES.values():
                shutil.copy2(template, tree / "deploy" / template.name)
            home = Path(raw) / "home"
            home.mkdir()
            done = zsh(tree / "tools" / "ops" / INSTALLER.name, "--no-launchctl",
                       env=clean_env(HOME=str(home)))
            self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
            self.assertIn("ephemeral", done.stderr)


@unittest.skipUnless(HAS_ZSH, "the switch is zsh; this runner has no zsh")
class TheSwitchIsTheTrackedOne(unittest.TestCase):
    def test_a_bad_verb_is_usage(self):
        with TemporaryDirectory() as raw:
            done = zsh(SWITCH, "bogus", env=clean_env(HOME=raw))
            self.assertEqual(done.returncode, 64)
            self.assertIn("usage:", done.stdout)

    def test_it_opens_the_operator_wrapper_when_the_host_has_one(self):
        text = SWITCH.read_text()
        self.assertIn('WRAPPER=${CIVVIS_LADDER_WRAPPER:-$HOME/'
                      + civvis_collab.LADDER_OPERATOR_WRAPPER.name + "}", text)
        self.assertIn('open -g -a Terminal "$(launcher)"', text)
        self.assertNotIn("$HOME/CIVVIS", text, "no named checkout")

    def test_retire_is_a_recorded_one_game_exit_not_the_off_teardown(self):
        text = SWITCH.read_text()
        start = text.index("retire)\n")
        end = text.index("\noff)\n", start)
        retire = text[start:end]
        self.assertIn("operator_retire.py", retire)
        self.assertIn("--runs-root \"$RUN_ROOT\"", retire)
        self.assertIn("intent_is_running", retire)
        self.assertIn("no process was stopped", retire)
        self.assertNotIn("set_intent running", retire)
        self.assertNotIn("term_wait", retire)
        self.assertNotIn("--halt --reason", retire)

    def test_retire_keeps_the_lane_intent_only_after_a_real_request(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            home.mkdir()
            fake_bin = home / "fake-bin"
            fake_bin.mkdir()
            python = fake_bin / "python3"
            python.write_text(
                "#!/bin/zsh\n"
                "if [[ \"$1\" == *gamelock.py && \"$2\" == --halt-status ]]; then exit 1; fi\n"
                "if [[ \"$1\" == *operator_retire.py ]]; then exit ${RETIRE_EXIT:-0}; fi\n"
                "exit 0\n")
            python.chmod(0o755)
            base = clean_env(HOME=str(home), CIVVIS_REPO=str(REPO),
                             PATH=str(fake_bin) + os.pathsep + os.environ["PATH"])
            (home / ".civvis-operator-intent").write_text("running\n")

            done = zsh(SWITCH, "retire", env=base)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual((home / ".civvis-operator-intent").read_text(), "running\n")
            self.assertIn("no process was stopped", done.stdout)

            (home / ".civvis-operator-intent").unlink()
            refused = zsh(SWITCH, "retire", env={**base, "RETIRE_EXIT": "7"})
            self.assertEqual(refused.returncode, 2, refused.stdout + refused.stderr)
            self.assertFalse((home / ".civvis-operator-intent").exists(),
                             "a stopped lane must not authorize a replacement")

    def test_only_the_pages_new_game_asks_for_a_restart_in_place(self):
        with TemporaryDirectory() as raw:
            home = Path(raw) / "home"
            home.mkdir()
            fake_bin = home / "fake-bin"
            fake_bin.mkdir()
            argv = home / "retire-argv"
            python = fake_bin / "python3"
            python.write_text(
                "#!/bin/zsh\n"
                "if [[ \"$1\" == *gamelock.py && \"$2\" == --halt-status ]]; then exit 1; fi\n"
                f"if [[ \"$1\" == *operator_retire.py ]]; then print -r -- \"$*\" > {argv}; exit 0; fi\n"
                "exit 0\n")
            python.chmod(0o755)
            base = clean_env(HOME=str(home), CIVVIS_REPO=str(REPO),
                             PATH=str(fake_bin) + os.pathsep + os.environ["PATH"])
            (home / ".civvis-operator-intent").write_text("running\n")

            done = zsh(SWITCH, "retire", env=base)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertNotIn("--restart", argv.read_text())
            done = zsh(SWITCH, "retire", "operator: new game",
                       env={**base, "CIVVIS_RETIRE_RESTART": "1"})
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertTrue(argv.read_text().rstrip().endswith(
                "--reason operator: new game --restart"), argv.read_text())

    def test_ensure_never_clears_a_halt_or_defaults_missing_intent_to_running(self):
        text = SWITCH.read_text()
        start = text.index("ensure)\n")
        end = text.index("\nstatus)\n", start)
        ensure = text[start:end]
        self.assertNotIn("HALT_GRACE_S", ensure)
        self.assertNotIn("halt_age_s", ensure)
        self.assertNotIn('GAMELOCK\" --resume', ensure)
        self.assertIn("intent_is_running", ensure)
        self.assertIn('halt-status', ensure)

    def test_turning_on_writes_a_head_pin_before_starting_terminal(self):
        """A wrapper refuses anything but `head`, so its launch must see it.

        A missing pin used to be treated as though it were already `head`, and
        a stale tree pin was only reset after `open` had already handed the
        wrapper to Terminal.  Both cases made the operator's `on` command look
        successful while the wrapper immediately refused its launch.
        """
        for old_pin in ("/a/stale/tree\n", None):
            with self.subTest(old_pin=old_pin), TemporaryDirectory() as raw:
                home = Path(raw) / "home"
                home.mkdir()
                agents = home / "Library" / "LaunchAgents"
                agents.mkdir(parents=True)
                for label in ("com.civvis.ladder-watchdog", "com.civvis.spectator"):
                    (agents / f"{label}.plist").write_text("<plist/>")
                pin = home / ".civvis-play-pin"
                if old_pin is not None:
                    pin.write_text(old_pin)
                wrapper = home / civvis_collab.LADDER_OPERATOR_WRAPPER.name
                wrapper.write_text("#!/bin/zsh\nexit 0\n")
                wrapper.chmod(0o755)

                fake_bin = home / "fake-bin"
                fake_bin.mkdir()
                for name, source in {
                    "python3": "#!/bin/zsh\nexit 0\n",
                    "launchctl": "#!/bin/zsh\nexit 0\n",
                    "pgrep": "#!/bin/zsh\nexit 1\n",
                    "open": ("#!/bin/zsh\n"
                             "cat \"$HOME/.civvis-play-pin\" > \"$OPEN_PIN\"\n"),
                }.items():
                    command = fake_bin / name
                    command.write_text(source)
                    command.chmod(0o755)
                open_pin = home / "pin-seen-by-terminal"
                done = zsh(
                    SWITCH,
                    "on",
                    env=clean_env(
                        HOME=str(home),
                        CIVVIS_REPO=str(REPO),
                        OPEN_PIN=str(open_pin),
                        PATH=str(fake_bin) + os.pathsep + os.environ["PATH"],
                    ),
                )
                self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
                self.assertEqual(pin.read_text(), "head\n")
                self.assertEqual(open_pin.read_text(), "head\n",
                                 "Terminal must receive a verifiable head pin")

    def _switch_host(self, raw: str, *policy: str):
        """A home whose `open` and `launchctl` only count how often they ran."""
        home = Path(raw) / "home"
        home.mkdir()
        agents = home / "Library" / "LaunchAgents"
        agents.mkdir(parents=True)
        for label in ("com.civvis.ladder-watchdog", "com.civvis.spectator"):
            (agents / f"{label}.plist").write_text("<plist/>")
        (home / ".civvis-verification-policy").write_text(
            "".join(f"{line}\n" for line in policy))
        wrapper = home / civvis_collab.LADDER_OPERATOR_WRAPPER.name
        wrapper.write_text("#!/bin/zsh\nexit 0\n")
        wrapper.chmod(0o755)
        fake_bin = home / "fake-bin"
        fake_bin.mkdir()
        for name, source in {
            # No halt stands (`--halt-status` exits 1), so only the intent can
            # hold `ensure` back.
            "python3": '#!/bin/zsh\n[[ "$*" == *--halt-status* ]] && exit 1\nexit 0\n',
            "pgrep": "#!/bin/zsh\nexit 1\n",
            "launchctl": '#!/bin/zsh\nprint -r -- "$*" >> "$HOME/launchctl-calls"\n',
            "open": '#!/bin/zsh\nprint -r -- "$*" >> "$HOME/open-calls"\n',
        }.items():
            command = fake_bin / name
            command.write_text(source)
            command.chmod(0o755)
        env = clean_env(HOME=str(home), CIVVIS_REPO=str(REPO),
                        PATH=str(fake_bin) + os.pathsep + os.environ["PATH"])

        def calls(name: str) -> int:
            log = home / f"{name}-calls"
            return len(log.read_text().splitlines()) if log.exists() else 0

        return home, env, calls

    def test_status_on_a_seat_with_no_game_yet_does_not_read_the_terminal(self):
        """Live 2026-12-11: no climb log, so a grep with no file sat on stdin."""
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw)
            self.assertFalse((home / "civvis-climb-logs").exists())
            terminal, typist = os.pipe()  # open, and nobody types
            try:
                done = subprocess.run(["zsh", str(SWITCH), "status"], env=env,
                                      stdin=terminal, capture_output=True,
                                      text=True, timeout=60)
            except subprocess.TimeoutExpired:
                self.fail("civvis-games status waited on its standard input")
            finally:
                os.close(terminal)
                os.close(typist)
            self.assertIn("== civvis game lanes ==", done.stdout)
            self.assertNotIn("live batch", done.stdout)

    def test_status_says_whether_the_mirror_is_shown_in_chrome(self):
        """Read as `follow.browser_management_enabled` reads it: only `managed`."""
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw)
            intent = home / ".civvis-mirror-browser-intent"
            for written, shown in ((None, "manual"), ("manual\n", "manual"),
                                   ("true\n", "manual"), ("managed\n", "managed")):
                with self.subTest(written=written):
                    if written is not None:
                        intent.write_text(written)
                    done = subprocess.run(["zsh", str(SWITCH), "status"], env=env,
                                          stdin=subprocess.DEVNULL, capture_output=True,
                                          text=True, timeout=60)
                    line = [text for text in done.stdout.splitlines()
                            if text.startswith("mirror:")]
                    self.assertEqual(len(line), 1, done.stdout + done.stderr)
                    self.assertIn(f"mirror:    {shown}", line[0])
                    if shown == "manual":
                        self.assertIn("printf 'managed\\n' > ~/.civvis-mirror-browser-intent",
                                      line[0])

    def test_status_says_which_wins_are_saved_and_whether_anything_saves_them(self):
        """Operator, 2026-12-11: "make sure to save lv 8 non-diplo wins to desktop".
        A host nobody asked played 85 games with an empty Desktop and said nothing."""
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw)
            # This home's `python3` answers nothing; the keeper's own status
            # is what the line prints, so that one script runs for real.
            python = home / "fake-bin" / "python3"
            python.write_text('#!/bin/zsh\n[[ "$1" == *win_clips.py ]] && exec '
                              + sys.executable + ' "$@"\n'
                              + python.read_text().split("\n", 1)[1])
            rule = home / ".civvis-win-clips"
            for written, shown in (
                (None, "off — no wins are recorded; ask with: "
                       "printf 'LEVELS=8\\nSKIP_VICTORIES=diplomatic\\n' > ~/.civvis-win-clips"),
                ("LEVELS=8\n", "off — ~/.civvis-win-clips cannot be followed: SKIP_VICTORIES= is missing"),
                ("LEVELS=8\nSKIP_VICTORIES=diplomatic\n",
                 "NOT RUNNING — Lv 8 wins except Diplomatic asked for, but no keeper is recording"),
            ):
                with self.subTest(written=written):
                    if written is not None:
                        rule.write_text(written)
                    done = subprocess.run(["zsh", str(SWITCH), "status"], env=env,
                                          stdin=subprocess.DEVNULL, capture_output=True,
                                          text=True, timeout=60)
                    line = [text for text in done.stdout.splitlines()
                            if text.startswith("win clips:")]
                    self.assertEqual(len(line), 1, done.stdout + done.stderr)
                    self.assertIn("win clips: " + shown, line[0])

    def test_terminal_control_opens_one_window_and_nothing_recovers_it(self):
        """The 2026-11-12 fault: the keeper reopened a loop the operator had closed."""
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw, "CIVVIS_CONTROL=terminal")
            intent = home / ".civvis-operator-intent"
            done = zsh(SWITCH, "on", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(intent.read_text(), "terminal\n")
            self.assertEqual(calls("open"), 1, "one Terminal window hosts the loop")
            self.assertEqual(calls("launchctl"), 0, "no background service is loaded")
            # The window is gone (pgrep finds no chain) and the keeper's own
            # command runs: it must leave the lane down.
            done = zsh(SWITCH, "ensure", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertIn("intent=terminal", done.stdout)
            self.assertIn("leaving the lanes down", done.stdout)
            self.assertEqual(calls("open"), 1, "ensure reopened a closed window")
            self.assertEqual(intent.read_text(), "terminal\n")

    def test_terminal_starter_runs_only_on_explicit_start_and_never_opens_a_window(self):
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw, "CIVVIS_CONTROL=terminal")
            starter = home / ".config/civvis/terminal-ladder-start"
            starter.parent.mkdir(parents=True)
            starter.write_text('#!/bin/zsh\n'
                               '[[ $(< "$HOME/.civvis-operator-intent") == terminal ]] || exit 88\n'
                               '[[ $(< "$HOME/.civvis-play-pin") == head ]] || exit 89\n'
                               'print -r -- "$1:$CIVVIS_LADDER_KEEP_WINDOW" >> "$HOME/starter-calls"\n'
                               'exit ${STARTER_EXIT:-0}\n')
            starter.chmod(0o755)
            done = zsh(SWITCH, "on", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual((home / "starter-calls").read_text().strip(),
                             f"{home / civvis_collab.LADDER_OPERATOR_WRAPPER.name}:1")
            done = zsh(SWITCH, "ensure", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(calls("starter"), 1)

            done = zsh(SWITCH, "on", env={**env, "STARTER_EXIT": "7"})
            self.assertEqual(done.returncode, 7, done.stdout + done.stderr)
            self.assertEqual(calls("starter"), 2)
            self.assertEqual(calls("open"), 0)
            self.assertEqual(calls("launchctl"), 0)

    def test_unattended_control_is_unchanged_and_still_recovers(self):
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw)
            done = zsh(SWITCH, "on", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual((home / ".civvis-operator-intent").read_text(), "running\n")
            self.assertGreater(calls("launchctl"), 0, "both services are ensured")
            self.assertEqual(calls("open"), 1)
            done = zsh(SWITCH, "ensure", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(calls("open"), 2, "an authorized missing loop is recovered")

    def test_unattended_mode_uses_host_starter_without_opening_a_window(self):
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw)
            starter = home / ".config/civvis/terminal-ladder-start"
            starter.parent.mkdir(parents=True)
            starter.write_text('#!/bin/zsh\n'
                               '[[ $(< "$HOME/.civvis-operator-intent") == running ]] || exit 88\n'
                               '[[ $(< "$HOME/.civvis-play-pin") == head ]] || exit 89\n'
                               'print -r -- "$1:$CIVVIS_LADDER_KEEP_WINDOW" >> "$HOME/starter-calls"\n'
                               'exit ${STARTER_EXIT:-0}\n')
            starter.chmod(0o755)

            done = zsh(SWITCH, "on", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            done = zsh(SWITCH, "ensure", env=env)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(calls("starter"), 2)
            self.assertEqual(calls("open"), 0, "configured host starter must not open Terminal")
            self.assertEqual(
                (home / "starter-calls").read_text().splitlines(),
                [f"{home / civvis_collab.LADDER_OPERATOR_WRAPPER.name}:1"] * 2,
            )

            # A failed starter must fail without falling back to `open -g -a Terminal`.
            done = zsh(SWITCH, "ensure", env={**env, "STARTER_EXIT": "9"})
            self.assertEqual(done.returncode, 9, done.stdout + done.stderr)
            done = zsh(SWITCH, "on", env={**env, "STARTER_EXIT": "7"})
            self.assertEqual(done.returncode, 7, done.stdout + done.stderr)
            self.assertEqual(calls("starter"), 4)
            self.assertEqual(calls("open"), 0)

    def test_overnight_audit_prefers_configured_host_starter(self):
        audit = (OPS / "civvis-overnight-audit.sh").read_text()
        self.assertIn("TERMINAL_STARTER=${CIVVIS_TERMINAL_STARTER:-$BASE/.config/civvis/terminal-ladder-start}", audit)
        self.assertIn("run_terminal_starter()", audit)
        self.assertIn('CIVVIS_LADDER_KEEP_WINDOW=1 "$TERMINAL_STARTER" "$target"', audit)
        self.assertIn('run_terminal_starter "$HOST_LAUNCHER"', audit)
        self.assertIn('run_terminal_starter "$MIRROR_KEEPER"', audit)

    def test_an_unknown_control_mode_turns_nothing_on(self):
        with TemporaryDirectory() as raw:
            home, env, calls = self._switch_host(raw, "CIVVIS_CONTROL=window")
            done = zsh(SWITCH, "on", env=env)
            self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
            self.assertIn("must be terminal or unattended", done.stdout)
            self.assertFalse((home / ".civvis-operator-intent").exists())
            self.assertEqual(calls("open"), 0)

    def test_only_the_window_chain_accepts_the_terminal_intent(self):
        """Discovered, not listed: a new script that accepts it must be named here."""
        accepting = sorted(
            path.name for path in OPS.glob("*.sh")
            if "(running|terminal)" in path.read_text())
        self.assertEqual(accepting, [
            # The interactive host's own child, started by nothing else and
            # starting no game. Left out by #5167, it exited at once under
            # `terminal` and the lane ran with no wedge watchdog for six days
            # (tools/test_ops_wedge_watchdog.py).
            "civvis-agent-wedge-watchdog.sh",
            "civvis-game-supervisor.sh",
            "civvis-interactive-host.sh",
            "civvis-verified-head-launcher.sh",
        ])
        text = SWITCH.read_text()
        ensure = text[text.index("ensure)\n"):text.index("\nstatus)\n")]
        self.assertNotIn("intent_is_terminal", ensure)


@unittest.skipUnless(HAS_ZSH, "the prune job is zsh; this runner has no zsh")
class RetentionKeepsWhatTheLadderReads(unittest.TestCase):
    def test_every_old_run_goes_and_ledgers_and_young_runs_stay(self):
        with TemporaryDirectory() as raw:
            root = Path(raw) / "control"
            root.mkdir()
            old = root / "civvis-old"
            legacy = root / "empire-wide-validation"
            young = root / "civvis-young"
            kept = root / "civvis-kept"
            for run in (old, legacy, young, kept):
                run.mkdir()
                (run / "events.jsonl").write_text('{"kind": "state"}\n')
            (kept / "KEEP").touch()
            snapshots = Path(raw) / "decider-snapshots"
            snapshots.mkdir()
            old_snapshot = snapshots / old.name
            young_snapshot = snapshots / young.name
            orphan_snapshot = snapshots / "civvis-orphan"
            for snapshot in (old_snapshot, young_snapshot, orphan_snapshot):
                snapshot.mkdir()
                (snapshot / "civvis_orders").write_bytes(b"decider")
            now = time.time()
            os.utime(old, (now - 25 * 3600, now - 25 * 3600))
            os.utime(legacy, (now - 26 * 3600, now - 26 * 3600))
            os.utime(kept, (now - 99 * 3600, now - 99 * 3600))
            os.utime(young, (now - 23 * 3600, now - 23 * 3600))
            os.utime(old_snapshot, (now - 25 * 3600, now - 25 * 3600))
            os.utime(young_snapshot, (now - 23 * 3600, now - 23 * 3600))
            os.utime(orphan_snapshot, (now - 25 * 3600, now - 25 * 3600))
            for ledger in ("ladder.json", "civvis_ladder.jsonl"):
                (root / ledger).write_text("{}")
                os.utime(root / ledger, (now - 9 * 86400, now - 9 * 86400))
            log = Path(raw) / "prune.log"
            env = clean_env(HOME=raw, CIVVIS_RUNS_ROOT=str(root),
                            CIVVIS_RUN_PRUNE_LOG=str(log))
            dry = zsh(PRUNE, "--dry-run", env=env)
            self.assertEqual(dry.returncode, 0, dry.stderr)
            self.assertIn("would prune", dry.stdout)
            self.assertIn("civvis-old", dry.stdout)
            self.assertIn("empire-wide-validation", dry.stdout)
            self.assertNotIn("civvis-young", dry.stdout)
            self.assertIn("would prune snapshot", dry.stdout)
            self.assertTrue(old.is_dir() and legacy.is_dir(), "a dry run deletes nothing")
            self.assertTrue(old_snapshot.is_dir(), "a dry run keeps its binary copy")
            self.assertFalse(log.exists(), "a dry run writes no ledger line")

            done = zsh(PRUNE, env=env)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertFalse(old.exists())
            self.assertFalse(legacy.exists())
            self.assertTrue(young.is_dir())
            self.assertFalse(old_snapshot.exists())
            self.assertTrue(young_snapshot.is_dir())
            self.assertFalse(orphan_snapshot.exists())
            for ledger in ("ladder.json", "civvis_ladder.jsonl"):
                self.assertTrue((root / ledger).is_file(), f"{ledger} is the ladder's memory")
            self.assertIn("pruned 2 run dir(s) and 2 snapshot dir(s)",
                          log.read_text())

    def test_an_open_old_run_is_skipped_until_it_is_safe_to_remove(self):
        with TemporaryDirectory() as raw:
            root = Path(raw) / "control"
            root.mkdir()
            in_use, closed = root / "civvis-in-use", root / "civvis-closed"
            in_use.mkdir()
            closed.mkdir()
            snapshots = Path(raw) / "decider-snapshots"
            snapshots.mkdir()
            in_use_snapshot = snapshots / in_use.name
            closed_snapshot = snapshots / closed.name
            in_use_snapshot.mkdir()
            closed_snapshot.mkdir()
            now = time.time()
            os.utime(in_use, (now - 25 * 3600, now - 25 * 3600))
            os.utime(closed, (now - 25 * 3600, now - 25 * 3600))
            os.utime(in_use_snapshot, (now - 25 * 3600, now - 25 * 3600))
            os.utime(closed_snapshot, (now - 25 * 3600, now - 25 * 3600))
            fake_bin = Path(raw) / "bin"
            fake_bin.mkdir()
            lsof = fake_bin / "lsof"
            lsof.write_text("#!/bin/zsh\n[[ \"$*\" == *civvis-in-use* ]] && print -r -- 'nopen'\n")
            lsof.chmod(0o755)
            log = Path(raw) / "prune.log"
            env = clean_env(HOME=raw, CIVVIS_RUNS_ROOT=str(root),
                            CIVVIS_RUN_PRUNE_LOG=str(log),
                            PATH=str(fake_bin) + os.pathsep + os.environ["PATH"])
            done = zsh(PRUNE, env=env)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertTrue(in_use.is_dir(), "an open run is never pruned")
            self.assertFalse(closed.exists())
            self.assertTrue(in_use_snapshot.is_dir(), "a live continuation keeps its decider")
            self.assertFalse(closed_snapshot.exists())
            self.assertIn("skip in-use", log.read_text())

    def test_an_absent_root_is_a_quiet_exit(self):
        with TemporaryDirectory() as raw:
            done = zsh(PRUNE, env=clean_env(HOME=raw, CIVVIS_RUNS_ROOT=str(Path(raw) / "none")))
            self.assertEqual(done.returncode, 0)

    def test_unpublished_old_runs_are_kept_or_published_before_prune(self):
        with TemporaryDirectory() as raw:
            root = Path(raw) / "control"
            root.mkdir()
            kept = root / "civvis-offline"
            published = root / "civvis-retry-ok"
            expired = root / "civvis-expired"
            for run in (kept, published, expired):
                run.mkdir()
                (run / "summary.json").write_text("{}\n")
                (run / "ledger-publish.log").write_text("failed\n")
            now = time.time()
            os.utime(kept, (now - 25 * 3600, now - 25 * 3600))
            os.utime(published, (now - 25 * 3600, now - 25 * 3600))
            os.utime(expired, (now - 9 * 86400, now - 9 * 86400))

            # Stub civ6_ladder.py: reports all 3 pending; publish-run succeeds
            # for civvis-retry-ok and fails for civvis-offline.
            stub = Path(raw) / "stub_ladder.py"
            stub.write_text(
                "import sys\n"
                "args = sys.argv[1:]\n"
                "if 'pending' in args:\n"
                "    print('civvis-offline')\n"
                "    print('civvis-retry-ok')\n"
                "    print('civvis-expired')\n"
                "    sys.exit(0)\n"
                "if 'publish-run' in args:\n"
                "    tag = args[args.index('publish-run') + 1]\n"
                "    sys.exit(0 if tag == 'civvis-retry-ok' else 1)\n"
                "sys.exit(2)\n"
            )
            log = Path(raw) / "prune.log"
            env = clean_env(HOME=raw, CIVVIS_RUNS_ROOT=str(root),
                            CIVVIS_RUN_PRUNE_LOG=str(log),
                            CIVVIS_LADDER_SCRIPT=str(stub))
            dry = zsh(PRUNE, "--dry-run", env=env)
            self.assertEqual(dry.returncode, 0, dry.stderr)
            self.assertIn("would keep unpublished", dry.stdout)
            self.assertIn("civvis-offline", dry.stdout)
            self.assertIn("would prune", dry.stdout)
            self.assertIn("civvis-expired", dry.stdout)

            done = zsh(PRUNE, env=env)
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertTrue(kept.is_dir(), "unpublished run under cap must stay when retry fails")
            self.assertFalse(published.exists(), "run published by last-chance retry is pruned")
            self.assertFalse(expired.exists(), "unpublished run past cap is pruned to protect disk")
            text = log.read_text()
            self.assertIn("skip unpublished", text)
            self.assertIn("published before prune", text)
            self.assertIn("pruning expired unpublished", text)


@unittest.skipUnless(HAS_ZSH, "the worktree prune job is zsh; this runner has no zsh")
class FinishedWorktreesHaveBoundedRetention(unittest.TestCase):
    def test_it_calls_the_audited_reaper_after_24_hours(self):
        with TemporaryDirectory() as raw:
            repo = Path(raw) / "repo"
            ops = repo / "tools" / "ops"
            ops.mkdir(parents=True)
            script = ops / WORKTREE_PRUNE.name
            shutil.copy2(WORKTREE_PRUNE, script)
            audit = repo / "tools" / "civvis_worktree_audit.py"
            audit.write_text(
                "import os\n"
                "import sys\n"
                "from pathlib import Path\n"
                "Path(os.environ['CIVVIS_WORKTREE_PRUNE_CAPTURE']).write_text('\\n'.join(sys.argv[1:]))\n"
            )
            capture = Path(raw) / "arguments"
            # A pressure line of 0 GB is never crossed, whatever this host's disk.
            done = zsh(script, env=clean_env(CIVVIS_WORKTREE_PRUNE_CAPTURE=str(capture),
                                             CIVVIS_WORKTREE_PRUNE_PRESSURE_GB="0"))
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(capture.read_text().splitlines(), [
                "--repo", str(repo.resolve()), "--reap", "--apply", "--idle-minutes", "1440",
                "--settled-idle-minutes", "720", "--no-scan",
            ])

    def test_the_audit_can_ask_gh_from_launchds_path(self):
        """launchd's PATH is the system's folders and `gh` is in none of them
        on a Mac, so the audit could not ask whether a pull request merged,
        and said nothing about it. Where there is no `gh` the job says so.
        """
        for installed in (True, False):
            with self.subTest(gh=installed), TemporaryDirectory() as raw:
                root = Path(raw)
                ops = root / "repo" / "tools" / "ops"
                ops.mkdir(parents=True)
                shutil.copy2(WORKTREE_PRUNE, ops / WORKTREE_PRUNE.name)
                (root / "repo" / "tools" / "civvis_worktree_audit.py").write_text(
                    "import shutil\nprint('gh', shutil.which('gh'))\nprint('git', shutil.which('git'))\n")
                # The system's folders, less the `gh` a hosted runner has there.
                system, home = root / "system", root / "home"
                system.mkdir()
                for name in ("zsh", "df", "awk"):
                    (system / name).symlink_to(shutil.which(name))
                (system / "python3").symlink_to(sys.executable)
                mine = home / ".local" / "bin"
                mine.mkdir(parents=True)
                for folder in (system, mine):
                    (folder / "git").write_text("#!/bin/sh\n")
                    (folder / "git").chmod(0o755)
                if installed:
                    (mine / "gh").write_text("#!/bin/sh\n")
                    (mine / "gh").chmod(0o755)
                elif any(Path(folder, "gh").exists() for folder in ("/opt/homebrew/bin", "/usr/local/bin")):
                    continue
                done = zsh(ops / WORKTREE_PRUNE.name, env={"PATH": str(system), "HOME": str(home)})
                self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
                self.assertIn(f"gh {mine / 'gh' if installed else None}\n", done.stdout)
                self.assertIn(f"git {system / 'git'}\n", done.stdout, "the system's tools come first")
                self.assertEqual("gh is not on PATH" in done.stderr, not installed, done.stderr)

    def test_an_invalid_retention_window_refuses_before_running_the_audit(self):
        with TemporaryDirectory() as raw:
            repo = Path(raw) / "repo"
            ops = repo / "tools" / "ops"
            ops.mkdir(parents=True)
            script = ops / WORKTREE_PRUNE.name
            shutil.copy2(WORKTREE_PRUNE, script)
            audit = repo / "tools" / "civvis_worktree_audit.py"
            audit.write_text("raise SystemExit('the audit must not run')\n")
            done = zsh(script, env=clean_env(CIVVIS_WORKTREE_PRUNE_MINUTES="0"))
            self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
            self.assertIn("positive integer", done.stderr)


@unittest.skipUnless(HAS_ZSH, "the worktree prune job is zsh; this runner has no zsh")
class DiskPressureShortensTheRetentionWindow(unittest.TestCase):
    """Under the free-space line the same audit runs with the shorter window.

    The tests move the line rather than the disk: a line no volume can clear
    (10^9 GB) always reads as pressure, a line of 0 GB never does.
    """

    def run_prune(self, raw: str, **extra: str):
        repo = Path(raw) / "repo"
        ops = repo / "tools" / "ops"
        ops.mkdir(parents=True)
        script = ops / WORKTREE_PRUNE.name
        shutil.copy2(WORKTREE_PRUNE, script)
        (repo / "tools" / "civvis_worktree_audit.py").write_text(
            "import os\n"
            "import sys\n"
            "from pathlib import Path\n"
            "Path(os.environ['CIVVIS_WORKTREE_PRUNE_CAPTURE']).write_text('\\n'.join(sys.argv[1:]))\n"
        )
        capture = Path(raw) / "arguments"
        done = zsh(script, env=clean_env(CIVVIS_WORKTREE_PRUNE_CAPTURE=str(capture), **extra))
        window = None
        if capture.exists():
            arguments = capture.read_text().splitlines()
            window = arguments[arguments.index("--idle-minutes") + 1]
            self.settled = arguments[arguments.index("--settled-idle-minutes") + 1]
        return done, window

    def test_under_the_line_the_window_is_twelve_hours(self):
        with TemporaryDirectory() as raw:
            done, window = self.run_prune(raw, CIVVIS_WORKTREE_PRUNE_PRESSURE_GB="1000000000")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(window, "720")
            self.assertIn("disk pressure", done.stdout)
            self.assertIn("instead of 1440", done.stdout)
            self.assertEqual(self.settled, "60")

    def test_the_pressure_window_and_line_are_settable(self):
        with TemporaryDirectory() as raw:
            done, window = self.run_prune(raw, CIVVIS_WORKTREE_PRUNE_PRESSURE_GB="1000000000",
                                          CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES="180")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(window, "180")

    def test_pressure_never_lengthens_a_shorter_window(self):
        with TemporaryDirectory() as raw:
            done, window = self.run_prune(raw, CIVVIS_WORKTREE_PRUNE_MINUTES="600",
                                          CIVVIS_WORKTREE_PRUNE_PRESSURE_GB="1000000000")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(window, "600")
            self.assertNotIn("disk pressure", done.stdout)

    def test_above_the_line_nothing_changes(self):
        with TemporaryDirectory() as raw:
            done, window = self.run_prune(raw, CIVVIS_WORKTREE_PRUNE_PRESSURE_GB="0")
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            self.assertEqual(window, "1440")
            self.assertEqual(self.settled, "720")
            self.assertNotIn("disk pressure", done.stdout)

    def test_a_settled_window_set_by_hand_holds_with_and_without_pressure(self):
        for line in ("0", "1000000000"):
            with self.subTest(pressure_line=line), TemporaryDirectory() as raw:
                done, _ = self.run_prune(raw, CIVVIS_WORKTREE_PRUNE_PRESSURE_GB=line,
                                         CIVVIS_SETTLED_PR_IDLE_MINUTES="200")
                self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
                self.assertEqual(self.settled, "200")

    def test_an_invalid_pressure_setting_refuses_before_running_the_audit(self):
        for key, value, words in (
            ("CIVVIS_WORKTREE_PRUNE_PRESSURE_GB", "lots", "whole number"),
            ("CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES", "0", "positive integer"),
            ("CIVVIS_SETTLED_PR_IDLE_MINUTES", "0", "positive integer"),
        ):
            with self.subTest(key=key), TemporaryDirectory() as raw:
                done, window = self.run_prune(raw, **{key: value})
                self.assertEqual(done.returncode, 64, done.stdout + done.stderr)
                self.assertIn(words, done.stderr)
                self.assertIsNone(window)


if __name__ == "__main__":
    unittest.main()
