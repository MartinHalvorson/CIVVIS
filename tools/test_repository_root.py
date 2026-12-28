#!/usr/bin/env python3
"""The repository's root holds its front matter and nothing else.

A scratch file written at the root of a worktree is one `git commit -a` away
from `main`, and nobody reviews it there: on 2026-12-25 a saved pull request
text (`live10140.md`, #10140) and a pickle of one session's test runs
(`s54.pkl`, #10054) were merged within the hour, both even claimed as paths of
their pull requests. Scratch work belongs outside the worktree.

What the root holds is told by its form, so a new document or Cargo file needs
no entry here: dot files, documents in capitals, Cargo's own files and
`build.rs`. A pickle has no place in any folder: it cannot be read in a review,
and reading one runs what it says.
"""

from __future__ import annotations

from pathlib import Path
import re
import subprocess
import unittest

ROOT = Path(__file__).resolve().parent.parent
FRONT_MATTER = re.compile(r"\..+|[A-Z][A-Z_]*(\.md)?|Cargo\.(toml|lock)|build\.rs")
PICKLES = (".pkl", ".pickle")


def strays(tracked: list[str]) -> list[str]:
    """The tracked files that are scratch by where they are or what they are."""
    return [
        name
        for name in tracked
        if name.endswith(PICKLES) or ("/" not in name and not FRONT_MATTER.fullmatch(name))
    ]


class TheRoot(unittest.TestCase):
    def test_no_scratch_file_is_tracked(self):
        listed = subprocess.run(
            ["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True, text=True
        ).stdout
        tracked = [name for name in listed.split("\0") if name]
        self.assertIn("Cargo.toml", tracked)
        self.assertEqual(
            strays(tracked), [], "scratch files: `git rm` them, and keep such work outside the worktree"
        )

    def test_the_two_that_were_merged_are_caught(self):
        self.assertEqual(
            strays(["live10140.md", "s54.pkl", "tools/runs.pickle", "README.md", "build.rs",
                    ".gitignore", "Cargo.lock", "THIRD_PARTY_NOTICES.md", "docs/notes.md"]),
            ["live10140.md", "s54.pkl", "tools/runs.pickle"],
        )


if __name__ == "__main__":
    unittest.main()
