#!/usr/bin/env python3
"""Put the build civvis.ai had before this one back, and have it stay.

`.github/workflows/site-back-manual-only.yml` runs this, when a person says so:

    Actions -> site-back-manual-only -> Run workflow

Before it, going back was `to-prod-manual-only` with an older commit. That
builds both lanes again (8 to 22 minutes in December 2026), and the next
six-hourly promotion undid it: an older commit is one that `/test` contains.
The dashboard's rollback is quick, and the next half-hourly deployment of
`/test` undid that.

Cloudflare still has the newest deployments whole, and can serve one of them
again within seconds. This picks the newest one whose front page is an older
commit than the one served now, and then, in this order:

1. puts the tag `site-held` on the commit that is served now. While that tag
   exists, to-prod-auto-6h promotes nothing;
2. moves `site-stable` to the older commit, so the next deployment of `/test`
   builds that one for `/`;
3. asks Cloudflare to serve the older deployment, and waits until it does.

`/test` goes back with it, until the next half-hourly deployment. To go
forward again, run to-prod-manual-only: it takes `site-held` away.

Usage:
    python3 tools/site_back.py --dry-run     # say which build it would be
    python3 tools/site_back.py --to 35bd6e5  # an older one than the last

Reads `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402
from site_deployments_prune import PROJECT, cloudflare, listed, made, served  # noqa: E402
from site_watch import AGENT, api  # noqa: E402

#: The project's own address: a fault of the domain must not look like a lane.
FRONT = f"https://{PROJECT}.pages.dev"
STABLE, HELD = "site-stable", "site-held"
#: How often, and how many times, to ask whether the older build is served.
WAIT_SECONDS, WAITS = 5, 36


def commit_at(address):
    """The commit of the front page at `address`, or "" when it does not say."""
    try:
        request = urllib.request.Request(f"{address}/build.json", headers=AGENT)
        with urllib.request.urlopen(request, timeout=20) as answer:
            return str(json.load(answer)["commit"])
    except (OSError, ValueError, KeyError, TypeError):
        return ""


def tagged(repo, tag):
    """The commit `tag` names, or "" when there is no such tag."""
    rows = api(f"repos/{repo}/git/matching-refs/tags/{tag}")
    return next((row["object"]["sha"] for row in rows if row["ref"] == f"refs/tags/{tag}"), "")


def put_tag(repo, tag, commit):
    if tagged(repo, tag):
        api(f"repos/{repo}/git/refs/tags/{tag}", method="PATCH", data={"sha": commit, "force": True})
    else:
        api(f"repos/{repo}/git/refs", method="POST", data={"ref": f"refs/tags/{tag}", "sha": commit})


def older(repo, commit, front):
    """Whether `front` was built on top of `commit`."""
    return api(f"repos/{repo}/compare/{commit}...{front}?per_page=1")["status"] == "ahead"


def choose(deployments, front, to, *, commit_of, is_older):
    """The newest deployment to go back to and its commit, or None.

    Only a commit that `front` contains is a way back. After one step back the
    list still holds the build that was left, and it is newer.
    """
    known = {front: False}
    for deployment in sorted(deployments, key=made, reverse=True):
        stage = deployment.get("latest_stage") or {}
        if deployment.get("environment") != "production" or stage.get("status") != "success":
            continue
        commit = commit_of(deployment["url"])
        if not commit or not commit.startswith(to):
            continue
        if commit not in known:
            known[commit] = is_older(commit, front)
        if known[commit]:
            return deployment, commit
    return None


def say(text):
    print(text, flush=True)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write(text + "\n\n")


def go_back(repo, call, account, to="", *, dry_run=False, sleep=time.sleep):
    """0 when the older build is served, or was only named."""
    front = commit_at(FRONT) or tagged(repo, STABLE)
    deployments = listed(call, account, PROJECT)
    if deployments is None or served(call, account, PROJECT) is None:
        say("Nothing was changed: Cloudflare did not list the site's deployments.")
        return 1
    found = choose(deployments, front, to, commit_of=commit_at, is_older=lambda *pair: older(repo, *pair))
    if not found:
        say(f"Nothing was changed: none of the {len(deployments)} deployments Cloudflare has is an older build than "
            f"`{front[:9]}`{f' and starts with `{to}`' if to else ''}. to-prod-manual-only builds any commit again.")
        return 1
    deployment, commit = found
    say(f"civvis.ai serves `{front[:9]}`. The build to go back to is `{commit[:9]}`, "
        f"as it was published at {deployment.get('created_on')}.")
    if dry_run:
        say("Nothing was changed: this run was only asked which build it would be.")
        return 0
    put_tag(repo, HELD, front)
    put_tag(repo, STABLE, commit)
    status, reply = call(
        "POST", f"/accounts/{account}/pages/projects/{PROJECT}/deployments/{deployment['id']}/rollback")
    if status != 200 or not reply.get("success"):
        say(f"Cloudflare did not go back ({status}). `{STABLE}` names `{commit[:9]}`, so the next half-hourly "
            "deployment publishes it, in up to three quarters of an hour.")
        return 1
    for _ in range(WAITS):
        if commit_at(FRONT) == commit:
            break
        sleep(WAIT_SECONDS)
    else:
        say(f"Cloudflare said yes, and civvis.ai still does not serve `{commit[:9]}`.")
        return 1
    # A promotion that had read the tags just before may have moved it since.
    if tagged(repo, STABLE) != commit:
        put_tag(repo, STABLE, commit)
    say(f"civvis.ai serves `{commit[:9]}` again, and nothing is promoted by itself from now on. "
        "When main has the repair, run to-prod-manual-only: that publishes it and starts the promotions again.")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default=_common.repository_slug())
    parser.add_argument("--to", default="", help="the commit to go back to; without it, the build before this one")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    token, account = os.environ.get("CLOUDFLARE_API_TOKEN"), os.environ.get("CLOUDFLARE_ACCOUNT_ID")
    if not token or not account:
        say("Nothing was changed: CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID are not set.")
        return 1
    try:
        return go_back(args.repo, cloudflare(token), account, args.to.strip(), dry_run=args.dry_run)
    except subprocess.CalledProcessError as error:
        say(f"GitHub refused: {(error.stderr or '').strip()}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
