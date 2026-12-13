#!/usr/bin/env python3
"""The run ledger is written as the fleet account, whatever the clone that
finished the game commits as.

The branch is public and a commit's name and address are on it for good.
Measured on the remote 2026-12-12: of its newest 100 commits, 52 carried a
personal mailbox and 15 the name and noreply address of an account named after
a person. The second kind was written after the first was fixed.
"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ladder  # noqa: E402
import test_no_personal_information as rules  # noqa: E402


class TheLedgerIsTheFleets(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo = Path(scratch.name)
        subprocess.run(("git", "init", "-q", str(self.repo)), check=True)

    def configure(self, name: str, email: str) -> None:
        for key, value in (("user.name", name), ("user.email", email)):
            subprocess.run(("git", "-C", str(self.repo), "config", key, value), check=True)

    def written_as(self, env: dict) -> str:
        """Who a commit made the way the ledger makes one is credited to."""
        full = {**os.environ, **env}
        tree = subprocess.run(("git", "-C", str(self.repo), "write-tree"), env=full,
                              capture_output=True, text=True, check=True).stdout.strip()
        commit = subprocess.run(("git", "-C", str(self.repo), "commit-tree", tree, "-m", "ledger: x"),
                                env=full, capture_output=True, text=True, check=True).stdout.strip()
        return subprocess.run(("git", "-C", str(self.repo), "log", "-1", "--format=%an <%ae> / %cn <%ce>", commit),
                              capture_output=True, text=True, check=True).stdout.strip()

    def test_a_clone_named_after_somebody_does_not_sign_the_ledger(self):
        fleet = civ6_ladder.LEDGER_IDENTITY
        for name, email in (
            ("14" + rules.FAMILY, "someone@" "gmail.com"),
            ("14" + rules.FAMILY, f"12+{rules.GIVEN}{rules.FAMILY}@users.noreply.github.com"),
            ("anybody", "anybody@example.invalid"),
        ):
            with self.subTest(email=email.split("@")[1]):
                self.configure(name, email)
                env = civ6_ladder._ledger_identity(self.repo, {})
                self.assertEqual(env, fleet)
                written = self.written_as(env)
                self.assertEqual(written, "{0} <{1}> / {0} <{1}>".format(
                    fleet["GIT_AUTHOR_NAME"], fleet["GIT_AUTHOR_EMAIL"]))
                self.assertFalse(list(rules.findings(written.encode())), written)

    def test_the_environment_does_not_sign_it_either(self):
        named = {"GIT_AUTHOR_NAME": "14" + rules.FAMILY, "GIT_AUTHOR_EMAIL": "someone@" "gmail.com",
                 "GIT_COMMITTER_NAME": "14" + rules.FAMILY, "GIT_COMMITTER_EMAIL": "someone@" "gmail.com"}
        with mock.patch.dict(os.environ, named):
            env = civ6_ladder._ledger_identity(self.repo, {})
            self.assertFalse(list(rules.findings(self.written_as(env).encode())))

    def test_an_identity_the_caller_passes_is_kept(self):
        passed = {"GIT_AUTHOR_NAME": "runner", "GIT_AUTHOR_EMAIL": "runner@example.invalid",
                  "GIT_COMMITTER_NAME": "runner", "GIT_COMMITTER_EMAIL": "runner@example.invalid"}
        self.assertEqual(civ6_ladder._ledger_identity(self.repo, dict(passed)), passed)
        self.assertEqual(civ6_ladder._ledger_identity(self.repo, {"GIT_DIR": "x"})["GIT_DIR"], "x")


if __name__ == "__main__":
    unittest.main()
