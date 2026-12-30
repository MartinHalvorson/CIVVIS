from pathlib import Path
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civvis_push_guard as guard
import commit_identity


ZERO = "0" * 40
OLD = "1" * 40
NEW = "2" * 40
BRANCH = "agent/render-win-02/codex-47/task-20260724T005500Z-a31f"


class PushGuardTests(unittest.TestCase):
    def validate(self, remote_ref, *, local_sha=NEW, remote_sha=ZERO, ancestor=True):
        calls = []

        def is_ancestor(older, newer):
            calls.append((older, newer))
            return ancestor

        error = guard.validate_push_update(
            "refs/heads/local",
            local_sha,
            remote_ref,
            remote_sha,
            is_ancestor,
        )
        return error, calls

    def test_every_main_update_is_rejected(self):
        error, _ = self.validate("refs/heads/main")
        self.assertIn("main", error)
        error, _ = self.validate("refs/heads/main", local_sha=ZERO, remote_sha=OLD)
        self.assertIn("main", error)

    def test_ledger_branch_is_append_only(self):
        # Created once, fast-forwarded thereafter; never deleted or rewound.
        error, calls = self.validate("refs/heads/ledger")
        self.assertIsNone(error)
        self.assertEqual(calls, [])
        error, calls = self.validate("refs/heads/ledger", remote_sha=OLD)
        self.assertIsNone(error)
        self.assertEqual(calls, [(OLD, NEW)])
        error, _ = self.validate("refs/heads/ledger", remote_sha=OLD, ancestor=False)
        self.assertIn("append-only", error)
        error, _ = self.validate("refs/heads/ledger", local_sha=ZERO, remote_sha=OLD)
        self.assertIn("append-only", error)
        # The allowance is the one exact ref, not a prefix.
        error, _ = self.validate("refs/heads/ledger-2")
        self.assertIn("development branch", error)

    def test_valid_new_task_branch_is_allowed(self):
        error, calls = self.validate(f"refs/heads/{BRANCH}")
        self.assertIsNone(error)
        self.assertEqual(calls, [])

    def test_a_new_branch_that_spells_a_name_is_rejected_and_an_old_one_is_not(self):
        import test_no_personal_information as rules

        named = f"refs/heads/agent/mbp-m5-max-128/claude-{rules.GIVEN}-61/task-20261212T060632Z-7ca9"
        error, _ = self.validate(named)
        self.assertEqual(error, guard.NAMED_BRANCH)
        self.assertFalse(list(rules.findings(guard.NAMED_BRANCH.encode())))
        # The same branch already on the remote has a pull request to finish.
        error, _ = self.validate(named, remote_sha=OLD)
        self.assertIsNone(error)

    def test_a_hook_that_cannot_read_the_rules_refuses_nothing(self):
        import test_no_personal_information as rules

        named = f"agent/mbp-m5-max-128/claude-{rules.GIVEN}-61/task-20261212T060632Z-7ca9"
        self.assertTrue(guard.names_somebody(named))
        self.assertFalse(guard.names_somebody(BRANCH))
        with mock.patch.object(guard.subprocess, "run", side_effect=OSError("no git")):
            self.assertFalse(guard.names_somebody(named))
        nowhere = mock.Mock(stdout="/nonexistent/worktree\n")
        with mock.patch.object(guard.subprocess, "run", return_value=nowhere):
            self.assertFalse(guard.names_somebody(named))

    def test_experiment_pause_ends_with_each_sessions_original_drafts(self):
        machine = "mbp-m4-max-128-1"
        agent = "antigravity-dominate"
        target = dict(headRefName=f"agent/{machine}/{agent}/work", isDraft=True, number=11604)
        unrelated = [
            dict(target, number=10767), dict(target, number=11605),
            dict(target, isDraft=False), dict(target, isCrossRepository=True),
            dict(target, headRefName=f"agent/{machine}/{agent}-other/work"),
            dict(target, headRefName=f"agent/other/{agent}/work"),
            dict(target, headRefName=f"agent/{machine}/antigravity-mastery/work", number=10850),
        ]
        self.assertIsNone(guard.experiment_pause(machine, agent, unrelated))
        self.assertIsNone(guard.experiment_pause(machine, "antigravity-apex", [target]))
        error = guard.experiment_pause(machine, agent, [target, *unrelated, dict(target, number=10768)])
        self.assertIn("#10768, #11604", error)
        self.assertNotIn("#10850", error)

    @mock.patch.object(guard, "names_somebody", return_value=False)
    def test_only_first_push_of_new_opt_in_needs_the_queue(self, _names):
        branch = BRANCH.replace("render-win-02/codex-47", "mbp-m4-max-128-1/antigravity-mastery")
        ref = "refs/heads/" + branch
        old = 'Gene { tag: "existing", kind: Kind::OptIn },'
        new = old + 'Gene { tag: "experiment", kind: Kind::OptIn },'
        draft = dict(headRefName=branch, number=11387, isDraft=True)

        def answer(*strings):
            return [subprocess.CompletedProcess([], 0, text) for text in strings]

        with mock.patch.object(guard.subprocess, "run") as run:
            self.assertIsNone(self.validate(ref, remote_sha=OLD)[0])
            self.assertIsNone(self.validate(ref, local_sha=ZERO, remote_sha=OLD)[0])
            self.assertIsNone(self.validate("refs/heads/" + BRANCH)[0])
            run.assert_not_called()
            run.side_effect = answer(OLD, old, old)
            self.assertIsNone(self.validate(ref)[0])
            self.assertFalse(any(c.args[0][0] == "gh" for c in run.call_args_list))
            run.side_effect = answer(OLD, new, old, json.dumps([draft]))
            self.assertIn("#11387", self.validate(ref)[0])
            self.assertIn("is:draft head:agent/mbp-m4-max-128-1/antigravity-mastery/",
                          run.call_args.args[0])
            run.side_effect = answer(OLD, new, old, "[]")
            self.assertIsNone(self.validate(ref)[0])
            run.side_effect = [*answer(OLD, new, old), OSError("offline")]
            self.assertIn("Cannot verify", self.validate(ref)[0])

    def test_combining_drafts_for_hosted_games_cannot_introduce_another_rule(self):
        branch = BRANCH.replace("render-win-02/codex-47/task",
                                "mbp-m4-max-128-1/antigravity-dominate/batch10-eval")
        draft = dict(headRefName=branch, headRefOid=OLD, number=11269,
                     isDraft=True, isCrossRepository=False)
        rule = 'Gene { tag: "existing", kind: Kind::OptIn },'
        other = 'Gene { tag: "another", kind: Kind::OptIn },'
        for added, paused in [(rule, False), (rule + other, True)]:
            answers = [subprocess.CompletedProcess([], 0, text)
                       for text in (OLD, added, "", json.dumps([draft]), rule)]
            with mock.patch.object(guard.subprocess, "run", side_effect=answers) as run:
                self.assertEqual(bool(guard.new_experiment_error(branch, NEW)), paused)
                self.assertIn(OLD, run.call_args.args[0])

    def test_malformed_new_branch_is_rejected(self):
        error, _ = self.validate("refs/heads/feature/shared")
        self.assertIn("development branch must match", error)

    def test_non_main_branch_deletion_is_allowed_for_cleanup(self):
        error, _ = self.validate(
            "refs/heads/legacy/shared", local_sha=ZERO, remote_sha=OLD
        )
        self.assertIsNone(error)

    def test_fast_forward_is_allowed_and_rewrite_is_rejected(self):
        remote_ref = f"refs/heads/{BRANCH}"
        error, calls = self.validate(remote_ref, remote_sha=OLD)
        self.assertIsNone(error)
        self.assertEqual(calls, [(OLD, NEW)])
        error, _ = self.validate(remote_ref, remote_sha=OLD, ancestor=False)
        self.assertIn("non-fast-forward", error)

    def test_non_branch_refs_are_untouched(self):
        error, calls = self.validate("refs/tags/v1", remote_sha=OLD)
        self.assertIsNone(error)
        self.assertEqual(calls, [])


FLEET = "285244636+martbot-1@users.noreply.github.com"
MINE = "owner@example.invalid"
PARTNER = "partner@example.invalid"
PRE_POLICY = "2026-07-23T12:00:00Z"
POST_POLICY = "2026-12-01T12:00:00Z"


def commit(author=FLEET, committer=FLEET, message="subject\n"):
    return ("a" * 40, "Name", author, "Name", committer, message)


class IdentityTests(unittest.TestCase):
    allowed = set(guard.ACCOUNT_NOREPLY) | {MINE}

    def errors(self, *commits):
        return guard.identity_errors(commits, self.allowed)

    def test_the_hook_copy_agrees_with_the_pull_request_policy(self):
        # The hook runs from .git/hooks and cannot import commit_identity.
        self.assertEqual(set(guard.ACCOUNT_NOREPLY),
                         set(commit_identity.ACCOUNT_NOREPLY))
        self.assertEqual(tuple(guard.ALLOWED_ACCOUNT_IDS), tuple(commit_identity.ALLOWED_ACCOUNT_IDS))
        self.assertEqual(guard.ID_NOREPLY_RE.pattern, commit_identity.ID_NOREPLY_RE.pattern)
        self.assertEqual(guard.TRAILER_RE.pattern, commit_identity.TRAILER_RE.pattern)
        self.assertEqual(guard.TRAILER_RE.flags, commit_identity.TRAILER_RE.flags)
        self.assertIn(commit_identity.FLEET_IDENTITY["GIT_AUTHOR_EMAIL"],
                      guard.ACCOUNT_NOREPLY)

    def test_the_owner_is_known_by_number_not_by_name(self):
        numbered = "%d+any-login@users.noreply.github.com" % guard.ALLOWED_ACCOUNT_IDS[0]
        self.assertEqual(self.errors(commit(author=numbered, committer=numbered)), [])
        self.assertTrue(self.errors(commit(author="999+any-login@users.noreply.github.com")))

    def test_a_clone_committing_as_a_personal_mailbox_is_told_not_refused(self):
        mailbox = "someone@" "gmail.com"
        mine = commit(author=mailbox, committer=mailbox)
        # Its own address vouches for it, so the push is not refused...
        self.assertEqual(guard.identity_errors([mine], self.allowed | {mailbox}), [])
        # ...and the note names the commits made under it,
        self.assertEqual(len(guard.personal_mailbox_notes([mine, commit()], {mailbox})), 1)
        # but never main's older commits, which a shallow clone lists as unpushed.
        self.assertEqual(guard.personal_mailbox_notes([mine], {FLEET}), [])
        self.assertEqual(guard.personal_mailbox_notes([commit()], {FLEET, MINE}), [])

    def test_a_noreply_address_that_spells_a_name_is_told_as_a_mailbox_is(self):
        import test_no_personal_information as rules

        named = f"12+{rules.GIVEN}{rules.FAMILY}@users.noreply.github.com"
        mine = commit(author=named, committer=named)
        self.assertEqual(len(guard.personal_mailbox_notes([mine, commit()], {named, FLEET})), 1)
        self.assertEqual(guard.personal_mailbox_notes([commit()], {FLEET}), [])
        self.assertFalse(list(rules.findings(guard.PERSONAL_MAILBOX_FIX.encode())))

    def test_fleet_and_configured_identities_pass(self):
        message = ("subject\n\nCo-authored-by: Claude Opus 5.5 <noreply@anthropic.com>\n"
                   f"Co-Authored-By: me <{MINE.upper()}>\n")
        self.assertEqual(self.errors(commit(), commit(author=MINE, message=message)), [])

    def test_a_placeholder_author_or_committer_is_refused(self):
        errors = self.errors(commit(author="x@x"), commit(committer="d@d"))
        self.assertEqual(len(errors), 2)
        self.assertIn("authored by 'Name <x@x>'", errors[0])
        self.assertIn("committed by 'Name <d@d>'", errors[1])

    def test_web_flow_may_commit_but_never_author(self):
        self.assertEqual(self.errors(commit(committer=guard.WEB_FLOW_EMAIL)), [])
        self.assertEqual(len(self.errors(commit(author=guard.WEB_FLOW_EMAIL))), 1)

    def test_a_foreign_co_author_is_refused(self):
        errors = self.errors(commit(message="subject\n\nco-authored-by: draft <d@d>\n"))
        self.assertEqual(len(errors), 1)
        self.assertIn("Co-authored-by: draft <d@d>", errors[0])

    def test_command_line_config_cannot_vouch_for_itself(self):
        env = {"PATH": "/bin", "GIT_CONFIG_PARAMETERS": "'user.email'='d@d'",
               "GIT_CONFIG_COUNT": "1", "GIT_CONFIG_KEY_0": "user.email",
               "GIT_CONFIG_VALUE_0": "d@d", "GIT_DIR": "/repo/.git"}
        self.assertEqual(guard.config_environment(env),
                         {"PATH": "/bin", "GIT_DIR": "/repo/.git"})


@unittest.skipIf(os.name == "nt", "runs the hook through its shebang")
class InstalledHookTests(unittest.TestCase):
    """The guard as git runs it: a copy in the clone's hooks directory."""

    BRANCH = "refs/heads/agent/m/a/task-20261203T000000Z-abcd"

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        # Hermetic: no inherited GIT_* (a test run from inside a hook has
        # GIT_DIR set), no user or system config.
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(HOME=str(root), XDG_CONFIG_HOME=str(root),
                        GIT_CONFIG_NOSYSTEM="1")
        self.remote = root / "remote.git"
        self.clone = root / "clone"
        self.run_git(root, "init", "-q", "--bare", "-b", "main", str(self.remote))
        self.run_git(root, "init", "-q", "-b", "main", str(self.clone))
        self.git("config", "user.name", "Owner")
        self.git("config", "user.email", MINE)
        self.git("config", "commit.gpgsign", "false")
        self.git("remote", "add", "origin", str(self.remote))
        self.base = self.commit("base", identity=("martbot-1", FLEET))
        self.git("push", "-q", "origin", "HEAD:refs/heads/main")
        self.git("fetch", "-q", "origin")
        hook = self.clone / ".git" / "hooks" / "pre-push"
        shutil.copyfile(Path(guard.__file__), hook)
        hook.chmod(0o755)

    def run_git(self, cwd, *args, check=True):
        return subprocess.run(("git", *args), cwd=cwd, env=self.env,
                              capture_output=True, text=True, check=check)

    def git(self, *args, check=True):
        return self.run_git(self.clone, *args, check=check)

    def commit(self, name, identity=None, message=None, date=None, committer=None):
        (self.clone / f"{name}.txt").write_text(name, encoding="utf-8")
        self.git("add", f"{name}.txt")
        override = ("-c", f"user.name={identity[0]}", "-c", f"user.email={identity[1]}") \
            if identity else ()
        env = dict(self.env)
        if date:
            env.update(GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
        if committer:
            env.update(GIT_COMMITTER_NAME="Committer", GIT_COMMITTER_EMAIL=committer)
        subprocess.run(("git", *override, "commit", "-q", "-m", message or name),
                       cwd=self.clone, env=env, capture_output=True, text=True, check=True)
        return self.git("rev-parse", "HEAD").stdout.strip()

    def land_on_main(self, *args, **kwargs):
        """A commit on GitHub's main, then this clone back at the base."""
        sha = self.commit(*args, **kwargs)
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/heads/main")
        self.git("fetch", "-q", "origin")
        self.git("reset", "-q", "--hard", self.base)
        return sha

    def push(self, ref, *config):
        return self.git(*config, "push", "origin", f"HEAD:{ref}", check=False)

    def on_remote(self, ref):
        return self.run_git(self.remote, "rev-parse", "-q", "--verify", ref,
                            check=False).stdout.strip()

    def test_a_rescue_ref_push_under_a_placeholder_is_refused(self):
        # The 2026-11-05 route: a combo worktree's own commits, rescued as-is.
        self.commit("combo", identity=("combo", "x@x"))
        pushed = self.push("refs/civvis/wip/combo")
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("authored by 'combo <x@x>'", pushed.stderr)
        self.assertIn("--reset-author", pushed.stderr)
        self.assertEqual(self.on_remote("refs/civvis/wip/combo"), "")

    def test_a_task_branch_is_checked_too(self):
        self.commit("draft", identity=("draft", "d@d"))
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("<d@d>", pushed.stderr)

    def test_pushing_with_c_user_email_does_not_vouch_for_it(self):
        self.commit("combo", identity=("combo", "x@x"))
        pushed = self.push("refs/civvis/wip/combo", "-c", "user.email=x@x")
        self.assertNotEqual(pushed.returncode, 0)

    def test_a_foreign_co_author_is_refused(self):
        self.commit("work", message="work\n\nCo-authored-by: draft <d@d>\n")
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("Co-authored-by: draft <d@d>", pushed.stderr)

    def test_the_clones_own_identity_and_the_fleet_pass(self):
        self.commit("mine")
        self.commit("fleet", identity=("martbot-1", FLEET),
                    message="fleet\n\nCo-authored-by: Claude <noreply@anthropic.com>\n")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertNotEqual(self.on_remote(self.BRANCH), "")

    def with_a_quality_tool(self, text, name="rust_quality"):
        (self.clone / "tools").mkdir(exist_ok=True)
        (self.clone / "tools" / f"{name}.py").write_text(text, encoding="utf-8")

    def with_a_pull_request(self):
        """`civvis_collab.py` as it is, and a `gh` that knows one pull request;
        what is returned gives that one its description."""
        tools = Path(guard.__file__).parent
        self.with_a_quality_tool((tools / "civvis_collab.py").read_text(encoding="utf-8"),
                                 "civvis_collab")
        programs = self.clone.parent / "bin"
        programs.mkdir()
        gh = programs / "gh"
        self.env["PATH"] = f"{programs}{os.pathsep}{self.env['PATH']}"

        def described(text):
            row = {"number": 9, "body": text}
            gh.write_text(f"#!/bin/sh\ncat <<'EOF'\n{json.dumps([row])}\nEOF\n", encoding="utf-8")
            gh.chmod(0o755)

        return described

    @unittest.skipIf(os.name == "nt", "the stand-in for gh is a shell script")
    def test_recent_work_of_another_deleted_without_a_word_stops_the_push(self):
        """The guard, the tool and git as they are: `main` gained forty lines in
        a pull request a moment ago, and this branch deletes them."""
        described = self.with_a_pull_request()
        tools = Path(guard.__file__).parent
        self.with_a_quality_tool((tools / "overwrite_guard.py").read_text(encoding="utf-8"),
                                 "overwrite_guard")
        lens = self.clone / "lens.txt"
        lens.write_text("".join(f"lens line {n}\n" for n in range(40)), encoding="utf-8")
        self.git("add", "lens.txt", "tools/overwrite_guard.py")
        self.git("commit", "-q", "-m", "Add the lens panel (#1109)")
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/heads/main")
        self.git("fetch", "-q", "origin")
        lens.write_text("another design\n", encoding="utf-8")
        self.git("commit", "-q", "-am", "Replace the lens panel")
        claim = "## Ownership claim\n\n- Claimed paths: `lens.txt`\n"
        described(claim)
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn(f"CIVVIS PUSH REJECTED: {self.BRANCH}: PR #9 deletes 40 recent lines from #1109 "
                      "(Add the lens panel (#1109)).", pushed.stderr)
        self.assertIn("civvis_collab.py supersedes 1109\n", pushed.stderr)
        self.assertEqual(self.on_remote(self.BRANCH), "")
        described(f"{claim}\nSupersedes: #1109\n")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertNotEqual(self.on_remote(self.BRANCH), "")

    def test_a_file_the_pull_request_does_not_claim_stops_the_push(self):
        self.with_a_quality_tool("def claim_refusal(repo, branch, tip):\n"
                                 "    return f'{repo.name} {branch} {tip} is not claimed'\n",
                                 "civvis_collab")
        tip = self.commit("mine")
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        branch = self.BRANCH.removeprefix("refs/heads/")
        self.assertIn(f"CIVVIS PUSH REJECTED: {self.BRANCH}: clone {branch} {tip} is not claimed",
                      pushed.stderr)
        self.assertEqual(self.on_remote(self.BRANCH), "")
        # A rescue has no pull request, and a deletion sends no file.
        self.assertEqual(self.push("refs/civvis/wip/mine").returncode, 0)
        self.git("push", "-q", "--no-verify", "origin", f"HEAD:{self.BRANCH}")
        self.assertEqual(self.git("push", "origin", f":{self.BRANCH}", check=False).returncode, 0)

    def test_a_claim_that_cannot_be_read_stops_nothing(self):
        for at, text in enumerate(("", "not python(", "def claim_refusal(repo, branch, tip):\n    raise ValueError\n",
                                   "def claim_refusal(repo, branch, tip):\n    return ''\n")):
            with self.subTest(tool=text):
                self.with_a_quality_tool(text, "civvis_collab")
                self.commit(f"mine-{at}")
                pushed = self.push(self.BRANCH)
                self.assertEqual(pushed.returncode, 0, pushed.stderr)
                self.assertNotIn("Traceback", pushed.stderr)

    @unittest.skipIf(os.name == "nt", "the stand-in for gh is a shell script")
    def test_the_tool_itself_answers_the_hook(self):
        """`civvis_collab.py` as it is, and a `gh` that knows one pull request."""
        described = self.with_a_pull_request()

        def claims(paths):
            described(f"## Ownership claim\n\n- Claimed paths: {paths}\n")

        claims("`other.txt`")
        self.commit("mine")
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("PR #9 does not claim mine.txt", pushed.stderr)
        self.assertIn("civvis_collab.py claim mine.txt", pushed.stderr)
        claims("`other.txt`, `mine.txt`")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertNotEqual(self.on_remote(self.BRANCH), "")

    def test_layout_the_gate_will_refuse_is_a_note_and_the_push_goes_on(self):
        self.with_a_quality_tool("def layout_advice(repo):\n    return f'run `rustfmt` in {repo.name}'\n")
        self.commit("mine")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertIn("NOTE, the push goes on: run `rustfmt` in clone", pushed.stderr)
        self.assertNotEqual(self.on_remote(self.BRANCH), "")

    def test_a_rule_without_its_record_is_a_note_beside_the_layouts(self):
        self.with_a_quality_tool("def layout_advice(repo):\n    return 'layout'\n")
        self.with_a_quality_tool("def record_advice(repo):\n    return f'no record in {repo.name}'\n",
                                 "gene_fires")
        self.commit("mine")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertIn("NOTE, the push goes on: layout\n", pushed.stderr)
        self.assertIn("NOTE, the push goes on: no record in clone\n", pushed.stderr)
        self.assertNotEqual(self.on_remote(self.BRANCH), "")
        # A tool that gives up as a program does stops nothing either.
        self.with_a_quality_tool("def record_advice(repo):\n    raise SystemExit('no screens')\n",
                                 "gene_fires")
        self.commit("more")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)
        self.assertNotIn("no screens", pushed.stderr)

    def test_every_adviser_is_a_question_its_tool_answers(self):
        tools = Path(guard.__file__).parent
        for tool, question in guard.ADVISERS:
            self.assertIn(f"\ndef {question}(repo: Path, trunk: str = \"origin/main\") -> str:\n",
                          (tools / f"{tool}.py").read_text(encoding="utf-8"))

    def test_a_note_that_cannot_be_made_stops_nothing(self):
        for at, text in enumerate((None, "def layout_advice(repo):\n    raise ValueError\n", "not python(", "",
                     "def layout_advice(repo):\n    return ''\n")):
            with self.subTest(tool=text):
                if text is not None:
                    self.with_a_quality_tool(text)
                self.commit(f"mine-{at}")
                pushed = self.push(self.BRANCH)
                self.assertEqual(pushed.returncode, 0, pushed.stderr)
                self.assertNotIn("NOTE", pushed.stderr)
                self.assertNotIn("Traceback", pushed.stderr)

    def test_history_github_already_has_is_not_rechecked(self):
        # main carries old placeholder commits that can no longer be rewritten;
        # building on main must not trip on them.
        self.commit("old", identity=("civvis", "civvis@local"), date=PRE_POLICY)
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/heads/main")
        self.git("fetch", "-q", "origin")
        self.commit("new")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)

    def test_an_address_main_credited_since_the_policy_is_proven(self):
        # A shallow clone cannot prove an older main commit is on GitHub, so it
        # is checked; martbot-1's own address must not be refused on a machine
        # whose user.email is the owner's.
        merged = self.land_on_main("squash", identity=("martbot-1", PARTNER),
                                   date=POST_POLICY, committer=guard.WEB_FLOW_EMAIL)
        self.git("cherry-pick", merged)
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)

    def test_main_before_the_policy_proves_nothing(self):
        old = self.land_on_main("old", identity=("civvis", "civvis@local"), date=PRE_POLICY)
        self.git("cherry-pick", old)
        pushed = self.push(self.BRANCH)
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("<civvis@local>", pushed.stderr)

    def test_a_main_committer_is_not_proven_as_an_author(self):
        self.land_on_main("merged", date=POST_POLICY, committer="gh@example.invalid")
        self.commit("forged", identity=("GitHub", "gh@example.invalid"))
        self.assertNotEqual(self.push(self.BRANCH).returncode, 0)

    def test_a_rescue_mirror_does_not_excuse_its_own_commits(self):
        # 2026-12-03: a rescue pushed these before the check existed and
        # mirrored the ref locally; GitHub's copy was then re-credited. The
        # worktree still holds the originals, and a later snapshot on top must
        # not carry them out again on the strength of the stale local mirror.
        old = self.commit("combo", identity=("combo", "x@x"))
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/civvis/wip/combo")
        self.git("update-ref", "refs/civvis/wip/combo", old)
        self.run_git(self.remote, "update-ref", "refs/civvis/wip/combo", self.base)
        self.commit("snapshot", identity=("martbot-1", FLEET))
        pushed = self.push("refs/civvis/wip/combo")
        self.assertNotEqual(pushed.returncode, 0)
        self.assertIn("<x@x>", pushed.stderr)
        self.assertEqual(self.on_remote("refs/civvis/wip/combo"), self.base)

    def test_what_the_ref_already_holds_on_github_is_not_rechecked(self):
        # Nothing new reaches GitHub by extending a ref past commits it holds.
        self.commit("combo", identity=("combo", "x@x"))
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/civvis/wip/combo")
        self.commit("snapshot", identity=("martbot-1", FLEET))
        pushed = self.push("refs/civvis/wip/combo")
        self.assertEqual(pushed.returncode, 0, pushed.stderr)

    def test_an_address_the_machine_vouches_for_passes(self):
        self.commit("picked", identity=("Owner", "second@example.invalid"))
        self.assertNotEqual(self.push(self.BRANCH).returncode, 0)
        self.git("config", "--add", guard.ALLOWED_EMAIL_KEY, "Second@example.invalid")
        pushed = self.push(self.BRANCH)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)

    def test_a_deletion_sends_nothing_to_check(self):
        self.commit("combo", identity=("combo", "x@x"))
        self.git("push", "-q", "--no-verify", "origin", "HEAD:refs/civvis/wip/combo")
        pushed = self.git("push", "origin", ":refs/civvis/wip/combo", check=False)
        self.assertEqual(pushed.returncode, 0, pushed.stderr)


if __name__ == "__main__":
    unittest.main()
