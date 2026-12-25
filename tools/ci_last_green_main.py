#!/usr/bin/env python3
"""Name the newest commit of `main` whose own run of the gate passed.

`main` runs its gate once at a time, on the newest commit (`concurrency` in
`tests.yml`), so the merge before this one may have had no run: it was
replaced while it waited. What a run on `main` may leave out, because "that
has been tested", is therefore judged against the last commit that *was*, and
never against the commit the branch was at before the push.

    base="$(python3 tools/ci_last_green_main.py)"

prints that commit, or nothing when there is none to be had: no green run
listed, GitHub not answering, not inside a workflow run. A caller that gets
nothing tests everything, so every way this can fail costs a runner some
minutes and never a test. It always exits 0 for that reason.

★ GREEN, NOT MERELY FINISHED. A passed run either tested a thing or found it
the same as in the last passed run, which had. So a green run vouches for its
whole tree, however little it ran itself. Compared with a red run, a merge of
documentation would skip the suite and turn `main` green with the fault still
in it.

What is compared is two trees, so the order of the two commits does not
matter: an old run started again by hand is judged as rightly as a new one.
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.error
import urllib.request
from collections.abc import Callable, Mapping

#: The gate, by its file in `.github/workflows/`.
WORKFLOW = "tests.yml"


def api_json(url: str, token: str) -> dict:
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {token}",
        "User-Agent": "civvis-ci-gate",
        "X-GitHub-Api-Version": "2022-11-28",
    })
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def last_green(env: Mapping[str, str], fetch: Callable[[str, str], dict] = api_json) -> tuple[str, str]:
    """The commit, and one line on how it was found or why it was not."""
    repository, token = env.get("GITHUB_REPOSITORY") or "", env.get("GH_TOKEN") or ""
    if not repository or not token:
        return "", "not inside a workflow run"
    api = env.get("GITHUB_API_URL") or "https://api.github.com"
    try:
        # Newest first, by when each was pushed. A list that lags names an
        # older commit, which is only more to compare.
        runs = fetch(f"{api}/repos/{repository}/actions/workflows/{WORKFLOW}/runs"
                     "?branch=main&event=push&status=success&per_page=1", token)["workflow_runs"]
        sha = str(runs[0]["head_sha"]) if runs else ""
    except (urllib.error.URLError, TimeoutError, OSError, ValueError, LookupError, TypeError) as error:
        return "", f"could not ask GitHub: {error!r}"
    if not re.fullmatch(r"[0-9a-f]{40}", sha):
        return "", "no run of the gate on main has passed, as far as GitHub lists them"
    here = env.get("GITHUB_SHA") or "HEAD"
    return sha, (f"compared with {sha[:9]}, the last commit of main whose gate passed: "
                 f"{env.get('GITHUB_SERVER_URL') or 'https://github.com'}/{repository}/compare/{sha[:9]}...{here[:9]}")


def main() -> int:
    sha, said = last_green(os.environ)
    print(said, file=sys.stderr)
    if sha:
        print(sha)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
