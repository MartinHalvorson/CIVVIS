#!/usr/bin/env python3
"""Look at civvis.ai as a visitor's browser would, and tell the owner when something is down.

`.github/workflows/site-watch-auto-15.yml` runs this every 15 minutes. Before
it, the live site was looked at only when it was published and every six hours,
so a site that stopped between two of those told nobody.

What is looked at, each with plain requests:

* the front page, and the engine its script asks for;
* the home page with its report form;
* the download page, its three links, and that the release holds the three
  files. No file is downloaded: that would count as somebody's download.

What fails is asked again twice, over a minute and a half. What fails all three
times opens one issue that names the owner, which is what makes GitHub write to
them. The same issue is used the next time, and it is closed with a word when
everything answers again.

Usage:
    python3 tools/site_watch.py --dry-run    # look, and only print
"""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402

SITE = "https://civvis.ai/"
# The old link works on both sides of a site promotion. Check its destination too.
DOWNLOADS = "battle-civvis-ai-in-civ-6/"
STEAM_MOD = "steam-mod-civvis-ai-fix/"
RELEASE = "hotseat"
FILES = ("civvis-hotseat-windows-x86_64.zip", "civvis-hotseat-windows-arm64.zip", "civvis-hotseat-macos-arm64.zip")
#: A release file under this is no app.
SMALLEST_APP = 5_000_000
TITLE = "civvis.ai is not working"
MARKER = "<!-- civvis-site-watch -->"
AGENT = {"User-Agent": "civvis-site-watch"}
#: Seconds to wait before each further look at what failed.
AGAIN_AFTER = (30, 60)
_SCRIPT = re.compile(r"shim\.js\?v=[0-9a-f]+")
_ENGINE = re.compile(r"(?:assets/engine-halves/[\w-]+\.(?:bin|wasm)|civvis\.wasm)\?v=[0-9a-f]+")


class _Stay(urllib.request.HTTPRedirectHandler):
    """Hand a redirect back as the answer it is."""

    def redirect_request(self, *_args, **_kwargs):
        return None


def get(path, limit=None):
    """The answer's status, its first `limit` bytes and where it points to."""
    request = urllib.request.Request(SITE + path, headers=AGENT)
    try:
        with urllib.request.build_opener(_Stay).open(request, timeout=20) as answer:
            return answer.status, answer.read(limit) if limit else answer.read(), ""
    except urllib.error.HTTPError as answer:
        return answer.code, b"", answer.headers.get("Location", "")


def api(path, *, method="GET", data=None):
    command = ["gh", "api", "--method", method] + (["--input", "-"] if data is not None else [])
    return json.loads(subprocess.run(command + [path], input=json.dumps(data) if data is not None else None,
                                     capture_output=True, text=True, check=True).stdout)


def page(path, *wanted, moved_to=None):
    status, body, location = get(path)
    if moved_to and status == 301 and location in ("/" + moved_to, SITE + moved_to):
        status, body, _ = get(moved_to)
    if status != 200:
        raise ValueError(f"answers {status}")
    text = body.decode("utf-8", errors="replace")
    for piece in wanted:
        if piece not in text:
            raise ValueError(f"answers, but without `{piece}`")
    return text


def first_match(pattern, text, what):
    found = pattern.search(text)
    if found is None:
        raise ValueError(f"names no {what}")
    return found.group(0)


def front_page(_repo):
    first_match(_SCRIPT, page(""), "script")


def engine(_repo):
    script = first_match(_SCRIPT, page(""), "script")
    status, body, _ = get(first_match(_ENGINE, page(script), "engine"), 4)
    if status != 200 or body != b"\0asm":
        raise ValueError(f"answers {status}, and what comes is no engine")


def home_page(_repo):
    page("home/", 'id="report-form"')


def download_page(_repo):
    page(DOWNLOADS, *FILES, moved_to=STEAM_MOD)


def app_files(repo):
    for name in FILES:
        status, _, target = get(f"github/releases/download/{RELEASE}/{name}")
        if status not in (301, 302, 307, 308) or not target.startswith("https://github.com/"):
            raise ValueError(f"the link to {name} answers {status}")
    held = {asset["name"]: asset for asset in api(f"repos/{repo}/releases/tags/{RELEASE}")["assets"]}
    for name in FILES:
        asset = held.get(name)
        if asset is None or asset["state"] != "uploaded" or asset["size"] < SMALLEST_APP:
            raise ValueError(f"the release does not hold a whole {name}")


CHECKS = {
    "The front page": front_page,
    "The game's engine": engine,
    "The home page": home_page,
    "The download page": download_page,
    "The app's files": app_files,
}


def look(repo, names=tuple(CHECKS)):
    """What is wrong with each of `names`; those in order are left out."""
    wrong = {}
    for name in names:
        try:
            CHECKS[name](repo)
        except Exception as error:  # noqa: BLE001 - whatever stops a check is what is wrong
            wrong[name] = str(error) or type(error).__name__
    return wrong


def look_again(repo, sleep=time.sleep):
    """What is still wrong after every further look."""
    wrong = look(repo)
    for seconds in AGAIN_AFTER:
        if not wrong:
            break
        sleep(seconds)
        wrong = look(repo, tuple(wrong))
    return wrong


def compose(repo, wrong):
    # The app's files are the release's: an older site has the same links.
    back = [] if set(wrong) <= {"The app's files"} else [
        "If this began with an update of the site, the build before it can be back in about a minute: "
        f"[site-back-manual-only](https://github.com/{repo}/actions/workflows/site-back-manual-only.yml), "
        "then **Run workflow**, and again **Run workflow** in the box that opens.", ""]
    return "\n".join([MARKER, "Three looks in a row, over a minute and a half, found this:", "",
                      *(f"- **{name}** {what}" for name, what in wrong.items()), "", *back,
                      "`tools/site_watch.py` looks every 15 minutes and closes this when everything answers again."])


def update(repo, wrong):
    """Open, reopen or close the one issue, and name the owner when it opens."""
    base = f"repos/{repo}/issues"
    ours = [row for row in api(f"{base}?state=all&creator=github-actions%5Bbot%5D&per_page=100")
            if row["title"] == TITLE and MARKER in (row.get("body") or "")]
    issue = ours[0] if ours else None
    if not wrong:
        if issue and issue["state"] == "open":
            api(f"{base}/{issue['number']}/comments", method="POST", data={"body": "Everything answers again."})
            api(f"{base}/{issue['number']}", method="PATCH", data={"state": "closed"})
        return
    body = compose(repo, wrong)
    if issue and issue["state"] == "open":
        if issue["body"] != body:
            api(f"{base}/{issue['number']}", method="PATCH", data={"body": body})
        return
    if issue:
        api(f"{base}/{issue['number']}", method="PATCH", data={"state": "open", "body": body})
    else:
        issue = api(base, method="POST", data={"title": TITLE, "body": body})
    named = f"@{repo.split('/')[0]}: {', '.join(wrong)}. The list above says what is wrong."
    api(f"{base}/{issue['number']}/comments", method="POST", data={"body": named})


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default=_common.repository_slug())
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    wrong = look(args.repo) if args.dry_run else look_again(args.repo)
    for name in CHECKS:
        print(f"{name}: {wrong.get(name, 'in order')}")
    if not args.dry_run:
        update(args.repo, wrong)


if __name__ == "__main__":
    main()
