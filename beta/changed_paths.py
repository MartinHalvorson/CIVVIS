#!/usr/bin/env python3
"""What a change touches, for a test that is only worth running then.

Almost every test in `beta/` is quick and runs on every change. A few are
not: they open a browser and play something through, minutes of a hosted
runner each, and what they check is one self-contained page. Run on every
push of every pull request, the played half of `wizard_chess_test.py` alone
was a seventh of all the runner time the repository used (measured
2026-12-13: 354 of the 523 seconds of this job's tests, on a job that was
21% of 3,457 job-minutes in two hours), for a page that has been set aside
and unpublished since 2026-11-24 and that nothing outside its own files can
change.

So the gate says what the pull request changes, and such a test asks
whether any of it is its own:

    from changed_paths import untouched

    if untouched("beta/chess.html", "beta/chess/"):
        raise unittest.SkipTest("this pull request changes none of it")

The gate writes the changed paths, one to a line, to a file and names the
file in `CIVVIS_CHANGED_PATHS` (`.github/actions/site-checks`, on pull
requests only).

`untouched` answers True only when it KNOWS. With no such variable, as on a
developer's machine, on a push to `main` and on a scheduled run, or with a
file that cannot be read, nothing is known and every test runs. A test may
be skipped because its subject is unchanged, never because the question
could not be asked; and `main` runs it in every run, so a dependency nobody
listed still shows there within minutes of landing.

The two tests that take minutes ask with `on_a_push_too=True`. A run on
`main` has a list as well, `CIVVIS_PUSHED_PATHS`, of what has changed since the
last commit whose gate passed, and they stand down on it too, but for one run
in sixteen, which has none: there a dependency nobody listed shows within
hours. It is a second name so that no other test stands down on a push by
accident. The README is edited on `main` with no pull request, and an engine
that no longer draws an older world is a warning on a pull request: both count
on `main` to fail, in every run, until it is repaired.
"""

from __future__ import annotations

import os
import pathlib

ENV = "CIVVIS_CHANGED_PATHS"
ON_A_PUSH = "CIVVIS_PUSHED_PATHS"


def changed(environ=None, name: str = ENV) -> list[str] | None:
    """The paths the pull request under test changes, or None if unknown.
    With `ON_A_PUSH`, those a push to `main` does."""
    environ = os.environ if environ is None else environ
    named = environ.get(name, "").strip()
    if not named:
        return None
    try:
        text = pathlib.Path(named).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
    return [line for line in text.splitlines() if line.strip()]


def touches(path: str, inputs: tuple[str, ...]) -> bool:
    """Whether `path` is one of `inputs` or lies under one that ends in `/`."""
    return any(
        path.startswith(one) if one.endswith("/") else path == one
        for one in inputs
    )


def untouched(*inputs: str, on_a_push_too: bool = False, environ=None) -> bool:
    """True only when it is known that the pull request changes none of them,
    or, for a test that asks `on_a_push_too`, that the push does not.

    A directory is named with its closing slash (`beta/chess/`); anything
    else is one file.
    """
    if not inputs:
        raise ValueError("name what the test runs on")
    paths = changed(environ)
    if paths is None and on_a_push_too:
        paths = changed(environ, ON_A_PUSH)
    if paths is None:
        return False
    return not any(touches(path, inputs) for path in paths)
