#!/usr/bin/env python3
"""The Home Elo scoreboard, rebuilt here from the ledger branch with the
site's own code (`beta/elo_page.py`), so the picker reads games minutes old
instead of the site's 6-hourly build (operator goal 2026-12-13).

Reads refs/lean/ledger of ~/CIVVIS (the lean publisher's ref), fetches the few
summary blobs a rating needs in one pack, writes ~/.civvis-scoreboard-live.json
(the `scoreboard` record) and ~/.civvis-scoreboard-games.json (the games the
fit read). `--no-fetch` uses the ledger as last fetched."""
import datetime, json, os, re, subprocess, sys
from pathlib import Path

MAIN = Path.home() / "civvis-main"
REPO = str(Path.home() / "CIVVIS")
REF = "refs/lean/ledger"
sys.path.insert(0, str(MAIN / "beta"))
import elo_page as E, home_rankings as ranks, research_page as R  # noqa: E402

ranks.RESULTS_REF = f"{REF}:results.jsonl"
R.SUMMARY_REF = REF + ":runs/{tag}/summary.json"
# #7683 (12-15) lists `runs` once from RUNS_REF, computed at import from the
# default SUMMARY_REF (a stale remote-tracking ref here): point it at ours too.
R.RUNS_REF = REF + ":runs"


def git(*a, inp=None, env=None):
    return subprocess.run(["git", "-C", REPO, *a], input=inp, capture_output=True,
                          env={**os.environ, **(env or {})})


def prefetch(tags):
    """Fetch in one pack the summaries not held yet."""
    want = set(f"runs/{t}/summary.json" for t in tags)
    oids = []
    for line in git("ls-tree", "-r", REF, "runs/").stdout.decode().splitlines():
        meta, path = line.split("\t", 1)
        if path in want:
            oids.append(meta.split()[2])
    have = git("cat-file", "--batch-check", inp="\n".join(oids).encode() + b"\n",
               env={"GIT_NO_LAZY_FETCH": "1"}).stdout.decode().splitlines()
    missing = [l.split()[0] for l in have if l.endswith("missing")]
    if missing:
        r = git("-c", "fetch.negotiationAlgorithm=noop", "fetch", "origin", "--no-tags", "--no-write-fetch-head",
                "--recurse-submodules=no", "--filter=blob:none", "--stdin", inp="\n".join(missing).encode() + b"\n")
        print(f"fetched {len(missing)} summaries (rc {r.returncode})", file=sys.stderr)


def recent_tags(tags, first_day):
    # Compare the complete UTC date across New Year, including continuation runs.
    return [tag for tag in tags
            if (match := re.search(r"-(\d{8})T\d{6}Z(?:-|$)", tag)) and match[1] >= first_day]


def main():
    if "--no-fetch" not in sys.argv:
        git("fetch", "-q", "--filter=blob:none", "--no-write-fetch-head", "origin", f"+refs/heads/ledger:{REF}")
    rows = ranks.results(MAIN)
    cut = (datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=31)).strftime("%Y%m%d")
    real, seen = R.summaries, []

    def summaries(source, tags, said):
        recent = recent_tags(tags, cut)
        prefetch(recent)
        seen.extend(recent)
        return real(source, recent, said)

    R.summaries = summaries
    names = ranks.roster(MAIN)
    games = E.benchmark_games(MAIN)
    specs = json.loads((MAIN / R.TOURNAMENTS).read_text()).get("tournaments") or []
    hotseat = E.hotseat_games(MAIN, rows) if hasattr(E, "hotseat_games") else []
    games = [*games, *E.mod_games(MAIN, rows, specs), *E.table_games(MAIN, rows, specs, names), *E.official_games(MAIN), *hotseat]
    games.sort(key=lambda g: g["at"])
    # Fail loudly, writing nothing, when the read lags the ledger: on 12-15 a
    # change to research_page (#7683) made it read a stale ref, the table lost
    # every game after 12-13 and the picker dealt 8 games from that view.
    tags = git("ls-tree", "--name-only", REF, "runs/").stdout.decode().split()
    stamps = [m.group(1) for t in tags if (m := re.search(r"civvis-t1[12]-(\d{8}T\d{6}Z)$", t))]
    if stamps:
        tip = datetime.datetime.strptime(max(stamps), "%Y%m%dT%H%M%SZ")
        if not games or games[-1]["at"] < tip - datetime.timedelta(hours=3):
            newest = f"{games[-1]['at']:%FT%TZ}" if games else "none"
            print(f"STALE: newest game read {newest}, ledger lists {tip:%FT%TZ}; not written", file=sys.stderr)
            sys.exit(3)
    fits = E.verified(games, names)
    board = E.scoreboard(fits, names, None)
    out = Path.home() / ".civvis-scoreboard-live.json"
    out.with_suffix(".new").write_text(json.dumps(board))
    os.replace(out.with_suffix(".new"), out)
    slim = [{**g, "at": g["at"].strftime("%Y-%m-%dT%H:%M:%SZ")} for g in games if g.get("table")]
    (Path.home() / ".civvis-scoreboard-games.json").write_text(json.dumps(slim, default=list))
    print(f"{len(games)} games, newest {games[-1]['at']:%FT%TZ}")


if __name__ == "__main__":
    main()
