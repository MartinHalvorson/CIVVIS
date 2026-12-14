# Machine registry

Every branch in this repository names the machine that made it:
`agent/<machine>/<agent>/<task>-...`. That name is only useful if one
physical computer uses one name, and the fleet has never managed it: across
2,317 pull requests the branch prefix has taken **21 distinct values** for
six physical computers. That ambiguity is exactly what made the
cross-machine overwrite investigation of 2026-08-05 harder than it needed to
be — ownership tracking cannot work when the owner has no stable name.

`civvis_collab.py check-pr` reads this file and posts a **notice** (never a
failure) on any PR whose branch names a machine not listed here. To add a
machine, add a row; the notice tells you to do exactly that. Keep the ID
lowercase, hyphenated, and descriptive enough that a human can tell which
physical box it is (`mbp-m5-max-128`, not something like computer-2 —
anything in backticks in this file is treated as a registered ID, so keep
non-examples out of them).

## An ID says what the box is, never whose it is

Until 2026-12-11 most of the IDs in this file were built from the operator's
name, or from the fleet's name, which is built from it; and the `Computer:`
line of a commit was the device's own name, which on a Mac reads as its
owner's. A branch name, a pull request body and a commit message are public
and permanent, so on that day (operator: "absolutely no personal information
in all of civvis") the rule became:

- **An ID names hardware** (`mbp-m5-max-128`, `threadripper-9985`). No
  person's name, no account's name, no host name.
- **The `Computer:` line carries the same canonical ID**
  (`git config civvis.machine`), not `scutil --get ComputerName` and not
  `hostname`.
- **The retired IDs are not written here.** `tools/civvis_collab.py` knows
  each one by a digest (`RETIRED_MACHINE_IDS`). `start` given a retired ID, or
  finding one in a clone's Git config, uses the canonical ID in its place and
  rewrites the config, so no machine has to be visited; `check-pr` stays quiet
  about an old branch that carries one, so a historical branch still parses.
  `tools/test_no_personal_information.py` keeps the names out of the tree.
- **Inside an evidence archive a retired name was overwritten in place**, by a
  stand-in of exactly the same length that starts with the word machine (a
  home directory there reads /Users/machine-mbp-m5-max-128). Captured game
  input is read back by byte offset, so a shorter name would have moved every
  byte after it. The stand-in is not a machine ID and is never given to
  `start`.

## Canonical machines

One row per physical computer. The **canonical ID is the name new work must
use**; it is what `python3 tools/civvis_collab.py start --machine <id>`
should be given, and the launcher then records it in repository-local Git
config (`git config civvis.machine`) so later tasks on that box inherit it.

| Canonical ID | Hardware | Other IDs it has used |
| --- | --- | --- |
| `win-desktop` | Windows 11 desktop (RTX Pro 6000) | one, retired |
| `threadripper-9985` | AMD Ryzen Threadripper PRO 9985WX (64 cores / 128 threads) | one, retired |
| `mbp-m4-max-128-1` | MacBook Pro M4 Max 128 GB | three, retired |
| `mbp-m5-max-128` | MacBook Pro M5 Max 128 GB | `macbook-pro`; four more, retired |
| `mbp-m5-pro-64` | MacBook Pro M5 Pro 64 GB | two, retired |
| `m4-air` | MacBook Air M4 16 GB | one, retired |
| `win-arm-4gb` | HP OmniBook 3 AI 16 (Snapdragon C, 4 GB RAM, Adreno GPU, Windows 11 ARM64) | one, retired |

Four more retired IDs were truncations that fit more than one row (two fit
both the M5 Max and the M5 Pro, two carried no evidence at all), and `mbp`
was used once, by one pull request with no `Computer:` line. `start` refuses
the four and asks for a canonical ID; nothing new should be started under
`mbp` or `macbook-pro` either.

## What actually resolves an alias

The join is already in the history and nobody had used it. A branch prefix is
chosen once and then copied forward; the `Computer:` line in a pull request's
ownership block names the machine that ran the work. One row of a PR body
therefore carries both halves, and they can simply be counted (run it inside
a clone, where `gh` knows which repository is meant):

```bash
gh pr list --state all --limit 3000 \
  --json headRefName,body --jq \
  '.[] | [(.headRefName | capture("^agent/(?<m>[^/]+)/").m),
          (.body | capture("(?m)^\\s*[-*]?\\s*Computer:?\\s*`?(?<c>[^`\n]+?)`?\\s*$").c)]
   | @tsv' | sort | uniq -c | sort -rn
```

That is how the table above was filled in on 2026-08-23, and it overturned
this document's own earlier guess: one ID was listed as "likely the same
laptop" as another, and 32 of its pull requests named a different box
entirely. Guessing from how a name *looks* is what produced that error;
counting the trailer is what corrected it.

Two cautions, both learned by trying them:

- **`Computer: MacBook Pro` decides nothing on its own.** It is the macOS
  default name. 197 of the 199 pull requests carrying it come from IDs
  otherwise resolved to `mbp-m5-max-128`, which makes it suggestive for that
  box and useless everywhere else.
- **A shared agent ID proves nothing at all.** The agent IDs codex-root and
  codex ran
  on every machine in the fleet, so "these two prefixes share an agent" votes
  for whichever box was busiest. Only a date-stamped, single-purpose agent ID
  is worth anything, and it is still weaker than the trailer.

## Finding an ID this file does not know

⚠ **The list of IDs in use is derived, not remembered.** It was hand-written
until 2026-08-23 and had gone stale in both directions. Regenerate it instead:

```bash
gh pr list --state all --limit 3000 \
  --json headRefName --jq '.[].headRefName' \
  | grep -oE '^agent/[^/]+' | sed 's|agent/||' | sort -u
```

Anything that command prints, that this file does not contain and that
`civvis_collab.retired_machine` does not recognise, is a new unregistered ID.
If it is your machine, add a row above, with the hardware, in the same PR as
your next task. An unregistered ID still passes the check — the goal is a
ratchet toward one name per box, not a wall in front of tonight's work.
