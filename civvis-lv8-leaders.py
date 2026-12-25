#!/usr/bin/env python3
"""Lv 8 (Deity) games until every leader has a win (operator, 2026-12-22).

Beside ~/civvis-scoreboard-conductor.zsh, not instead of it: this keeps one
Deity line at the head of the conductor's queue (which it deals before its own
picker) and sets CIVVIS_SEAT_LEADER in the policy, a key the conductor never
touches. The game is the standard one: Civ VI's own AI, six players,
Continents, every victory on.

A leader is done at its first Deity win in the ledger or in a local summary.
The rest take turns, fewest games since the start first. When none is left it
sets the leader back to random and stops.

    civvis-lv8-leaders.py            run
    civvis-lv8-leaders.py status     who is left, and this drive's record
"""
import collections, datetime, glob, json, os, re, subprocess, sys, time

HOME = os.path.expanduser("~")
POLICY, QUEUE = HOME + "/.civvis-verification-policy", HOME + "/civvis-scoreboard-queue.txt"
RUNS, LOG = HOME + "/civvis-civ6-runs/control", HOME + "/civvis-lv8-leaders.log"
OFF = HOME + "/.civvis-lv8-leaders-off"
START = "20261222T203800Z"  # games of this drive are stamped after this
# Every Deity win of this setup on record since 11-22 is a Diplomatic victory,
# whatever lane was dealt. The Diplomatic lane is the only one that arms
# `diplo-seat-statue-is-the-finisher` (deploy/lane-force-on/diplomatic.txt):
# with 15+ points going into a session the rivals voted us down 21 times of 21,
# with 13 or fewer once in 76, so the Statue's four points must land
# last. Read the record after 8 games; Science won 19 of 41 before this.
LANES = ("diplomatic",)
QUEUED = 4
sys.path.insert(0, HOME + "/civvis-main/tools")
from civ6_play import LEADER_PICKER_LABELS as LEADERS  # noqa: E402


def say(text):
    line = f"{datetime.datetime.now(datetime.timezone.utc):%FT%TZ} {text}"
    with open(LOG, "a") as f:
        f.write(line + "\n")


def games():
    """{root tag: (leader, won, finished, players)} for every Deity game known."""
    out = {}
    rows = subprocess.run(["git", "-C", HOME + "/CIVVIS", "show", "origin/ledger:results.jsonl"],
                          capture_output=True, text=True).stdout.splitlines()
    for line in rows:
        try:
            r = json.loads(line)
        except ValueError:
            continue
        if r.get("difficulty") != "DIFFICULTY_DEITY" or not r.get("leader"):
            continue
        tag = re.sub(r"-cont\d+$", "", r.get("game") or "")
        old = out.get(tag, (None, False, False, None))
        done = r.get("outcome") in ("win", "rival_victory", "defeat")
        out[tag] = (r["leader"], old[1] or r.get("outcome") == "win", old[2] or done, r.get("players"))
    for path in glob.glob(RUNS + "/civvis-t1[12]-*/summary.json"):
        tag = re.sub(r"-cont\d+$", "", path.split("/")[-2])
        try:
            s = json.load(open(path))
        except (OSError, ValueError):
            continue
        seat = s.get("seat") or {}
        level = seat.get("difficulty") or s.get("difficulty")
        leader = seat.get("leader") or s.get("leader")
        # A game off the record (AI bonuses for our seat, a replay) is no Lv 8 game.
        if level != "DIFFICULTY_DEITY" or not leader or s.get("diagnostic"):
            continue
        o = s.get("outcome") or {}
        old = out.get(tag, (None, False, False, None))
        out[tag] = (leader, old[1] or o.get("won") is True,
                    old[2] or o.get("kind") in ("victory", "defeat"), seat.get("players") or old[3])
    return out


def drive(G):
    return {t: g for t, g in G.items() if t.rsplit("-", 1)[-1] >= START and t.startswith("civvis-t11-")}


def left(G):
    won = {g[0] for g in G.values() if g[1]}
    return [name for name in LEADERS if name not in won]


def newest():
    roots = [d for d in glob.glob(RUNS + "/civvis-t1[12]-2026*") if "-cont" not in d]
    return max(roots, key=lambda d: d.rsplit("-", 1)[-1], default=None)


def started(run):
    """When the run began, by the UTC stamp in its name (a folder's own times
    move with every file written in it)."""
    stamp = run.rsplit("-", 1)[-1]
    return datetime.datetime.strptime(stamp, "%Y%m%dT%H%M%SZ").replace(
        tzinfo=datetime.timezone.utc).timestamp()


def refused():
    """Launches of this drive that never started because the setup screen could
    not confirm the leader, by leader (each counts as a turn taken)."""
    out = collections.Counter()
    for path in glob.glob(RUNS + "/civvis-t11-2026122*/summary.json"):
        if path.split("/")[-2].rsplit("-", 1)[-1] < START:
            continue
        try:
            s = json.load(open(path))
        except (OSError, ValueError):
            continue
        if s.get("reason") == "leader_unverified" and s.get("leader_asked"):
            out[s["leader_asked"]] += 1
    return out


def policy_leader():
    m = re.search(r"(?m)^CIVVIS_SEAT_LEADER=(.*)$", open(POLICY).read())
    return m[1].strip() if m else None


def seat_leader(run):
    """The leader the running game seated, from its first seat event."""
    try:
        with open(run + "/events.jsonl", errors="replace") as f:
            for line in f:
                if '"kind": "seat"' in line:
                    return json.loads(line).get("leader")
    except (OSError, ValueError):
        pass
    return None


def set_leader(value):
    text = open(POLICY).read()
    new, n = re.subn(r"(?m)^CIVVIS_SEAT_LEADER=.*$", f"CIVVIS_SEAT_LEADER={value}", text)
    if not n:
        new = text.rstrip("\n") + f"\nCIVVIS_SEAT_LEADER={value}\n"
    if new == text:
        return False
    tmp = POLICY + ".lv8-tmp"
    with open(tmp, "w") as f:
        f.write(new)
    os.replace(tmp, POLICY)
    return True


def fill_queue(lane):
    """Keep QUEUED Deity lines waiting. One was not enough: a launch that plays
    no turn is retried under a new tag, the conductor deals again, and with an
    empty queue it dealt its own picker's Immortal duel (2026-12-22 21:10Z)."""
    text = open(QUEUE).read()
    have = sum(1 for l in text.split("\n") if l.strip() and not l.strip().startswith("#"))
    if have >= QUEUED:
        return
    with open(QUEUE, "a") as f:
        f.write(("" if text.endswith("\n") else "\n") + f"{lane} c6 DIFFICULTY_DEITY\n" * (QUEUED - have))


def status(G):
    D, todo = drive(G), left(G)
    done = [g for g in D.values() if g[2]]
    print(f"{len(LEADERS) - len(todo)} of {len(LEADERS)} leaders have a Deity win; {len(todo)} left")
    print(f"this drive: {sum(g[1] for g in done)} won of {len(done)} finished")
    tried = collections.Counter(g[0] for g in done)
    print("left:", " ".join(f"{n[7:]}:{tried[n]}" for n in todo))


def main():
    if sys.argv[1:] == ["status"]:
        return status(games())
    say(f"up (pid {os.getpid()})")
    planned_for = None
    seen = collections.Counter()
    while not os.path.exists(OFF):
        fill_queue(LANES[0])
        run = newest()
        # A leader the setup just refused is asked for again in under two
        # minutes: move on at once, and come back to it in its turn.
        no = refused()
        asked = policy_leader()
        if no[asked] > seen[asked]:
            G = games()
            tried = collections.Counter(g[0] for g in drive(G).values()) + no
            order = sorted(left(G), key=lambda n: (tried[n], n == asked, list(LEADERS).index(n)))
            if order:
                set_leader(order[0])
                say(f"{asked} was refused at setup {no[asked]} time(s): next {order[0]}")
        seen = no
        age = time.time() - started(run) if run else 0
        # The conductor writes its deal within a minute or two of a launch and
        # rewrites the same file: plan after it, once a game.
        if run and run != planned_for and age > 150 and time.time() - os.path.getmtime(POLICY) > 10:
            G = games()
            todo = left(G)
            if not todo:
                set_leader("random")
                say("every leader has a Deity win: leader set back to random, stopping")
                return
            tried = collections.Counter(g[0] for g in drive(G).values()) + refused()
            now = seat_leader(run)
            tried[now] += 1
            order = sorted(todo, key=lambda n: (tried[n], n == now, list(LEADERS).index(n)))
            set_leader(order[0])
            say(f"after {run.rsplit('/', 1)[-1]} ({now}): next {order[0]}, {len(todo)} left")
            planned_for = run
        time.sleep(20)
    say("off file present: stopping")


if __name__ == "__main__":
    main()
