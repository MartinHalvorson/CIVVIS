# Version control for the CIVVIS agent fleet

CIVVIS uses protected, PR-based trunk development. The workflow is designed
for any number of computers and concurrent agents. GitHub is the coordination
boundary: local disks hold isolated worktrees, remote task branches hold
checkpoints, draft PRs advertise ownership, and `main` contains only integrated
work.

## The invariants

1. `origin/main` is the only integration trunk and is always expected to build.
2. One task has one new branch, one worktree, one draft PR, and one active
   writer.
3. No computer automatically commits or integrates a development checkout.
4. Every merge reaches `main` through a current, green PR and is squash-merged.
5. Ownership is visible before substantial editing, not discovered at merge
   time.

These rules solve different problems. Worktrees prevent agents on one computer
from sharing uncommitted state. Unique branches prevent computers from pushing
over each other. Draft PRs reveal likely file overlap. Required CI and a single
trunk serialize integration.

## Bootstrap every clone

Immediately after cloning CIVVIS on any current or future computer, bootstrap
the clone:

```bash
python3 tools/civvis_collab.py bootstrap
```

Bootstrap installs two clone-wide safeguards:

1. The repository-managed pre-push guard is installed in Git's common hooks
   directory, so it covers every linked worktree in that clone. Besides where
   a push may go, it checks who every commit it sends credits, on any ref:
   authors, committers and `Co-authored-by:` must be martbot-1,
   the repository owner's account, claude or the clone's own configured identity.
2. A per-user background service runs `civvis_collab.py refresh --scheduled`
   every five minutes through launchd, a systemd user timer, or Windows Task
   Scheduler. It fetches and prunes GitHub refs, force-updates the dedicated
   `main` management worktree to exact `origin/main`, reinstalls the pre-push
   guard from `origin/main` (so a checkout that predates the current guard
   cannot leave an older one installed), and writes an atomic heartbeat under
   Git's common directory. Every installer takes the guard from `origin/main`,
   never from the checkout it happens to run in.

The task launcher refreshes both safeguards automatically before its first
push, and `audit` reports a missing service, a stale heartbeat, or a heartbeat
that has not observed GitHub's current `main` as an error. Never use
`git push --no-verify`.

The background service automatically keeps the stable `main` management
worktree synchronized with GitHub. It updates a clean, behind `main` by
fast-forward. If clean `main` has local-only or divergent commits, it first
preserves the old commit under `refs/civvis/recovery/main/`, then resets the
management worktree to the exact fetched `origin/main`. It refuses to overwrite
a dirty `main` and records that refusal as a synchronization error.

The service never changes an isolated task worktree, stages or commits work, or
pushes any ref. Its heartbeat records the update receipt plus every registered
worktree's exact head, dirty state, and ahead/behind count relative to
`origin/main`. After each fetch the installed worker also replaces itself
atomically from `origin/main`, so already-bootstrapped machines adopt changes to
the synchronization policy without a manual reinstall. Inspect it at any time
with:

```bash
python3 tools/civvis_collab.py refresh
python3 tools/civvis_collab.py refresh --json
```

An offline computer cannot fetch, so its heartbeat becomes stale and the next
`start` fails closed until GitHub is reachable. An online, idle computer keeps
its canonical checkout at GitHub HEAD automatically. A computer actively
starting work has the same guarantee synchronously: `start` fetches, updates
the management worktree, and creates the new task worktree from that exact
`origin/main` SHA.

A dirty `main` checkout does not stop `start`. The new worktree is made from
the fetched `origin/main`, never from that checkout, so `start` says which
checkout holds the uncommitted files and how many, leaves them alone, and goes
on. It repairs no background service that time, because services run out of the
`main` checkout and it is stale. Any other failure to update `main` still stops
it. A service switched off with `launchctl disable` is never rewritten or
reloaded, by `start`, `bootstrap` or the timer.

The guard rejects all pushes or deletions of `main`, new development branches
that do not use the fleet naming convention, and non-fast-forward updates to a
task branch. It permits tags and non-`main` branch deletion so completed and
legacy branches can be cleaned up. This is a local safety boundary, not a
replacement for GitHub branch protection: a user can bypass a hook, and a new
clone has no hook until it is installed. The repository-owner ruleset remains
the authoritative enforcement boundary.

### Recovering a clone that keeps downloading game logs

The `ledger` branch holds game logs that can exceed 30 GiB. A network
failure used to leave an incomplete pack in Git's object directory. A
five-minute timer could start another full download at the next attempt.

The refresh worker fetches the ledger separately with `--filter=blob:none`.
It fetches the results table and small batches of missing summaries. Logs
stay available on demand. The ordinary branch fetch excludes the ledger
even if the first request timed out. After the first successful ledger
fetch, the worker adds `^refs/heads/ledger` to the standard wildcard
`remote.origin.fetch` mapping in this clone. That protects older jobs too.
Single-branch and custom mappings retain their settings.

On each refresh, before taking the lock or contacting GitHub, the worker
checks the clone's shared object directory for interrupted Git downloads.
It removes only closed, single-link temporary packs with a Git pack header
and at least one hour without a write. It skips uncertain files, including
on Unix hosts where `lsof` is unavailable. Windows checks for exclusive
access. A scheduled refresh defers downloads below 2 GiB free. The JSON
report gives the number of bytes removed in `reclaimed_pack_bytes`.

A working scheduled service updates its own copy from `origin/main`.
An older worker that cannot finish its fetch cannot receive the update.
From a current CIVVIS checkout on that computer, run the following once
for each affected clone, using the path to any of its worktrees.

```bash
python3 tools/civvis_collab.py refresh --repo /path/to/affected/clone --json
```

If the machine has only old checkouts, copy the current
`tools/civvis_collab.py` from a trusted checkout to a temporary location
and run that file with the same arguments. The worker runs standalone.
This also works before there is room to fetch a new checkout. Leave
ongoing transfers alone. A dirty management tree blocks updating its
files, while the worker can still refresh its own copy. Check the next
scheduled report and free space. Never remove the object directory,
ordinary packs, indexes, branches or uncommitted work to make room.

## Identities and names

Give each computer a stable, short machine ID such as `mbp-m5-max-128` or
`render-win-02`: what the box is, never whose it is (`docs/MACHINES.md`). It must remain unique as the fleet grows. Give each active
agent/session a short ID such as `codex-47` or `claude-ui-3`.

Branches use:

```text
agent/<machine-id>/<agent-id>/<task>-<YYYYMMDDTHHMMSSZ>-<nonce>
```

Example:

```text
agent/mbp-m5-max-128/codex-47/mobile-cinema-20260723T210500Z-a31f
```

The nonce can be four or more random hexadecimal characters. A branch name is
never reused, including after its PR is merged. Avoid persistent branches named
only `fix/foo`, `session-x`, or `agent/name`; their ownership and lifetime are
ambiguous.

Every commit also names the computer that produced it, in a `Computer:` trailer
on the last line:

```text
Computer: mbp-m5-max-128
```

That value is the machine's canonical ID from `docs/MACHINES.md`, the same one
the branch name carries (`git config civvis.machine`). Until 2026-12-11 it was
the device's own name (`scutil --get ComputerName`, `hostname`), and a device is
named after its owner: those names went onto `main` with every squash merge. A
commit message is public and permanent, so the trailer says what the box is and
nothing about whose it is.

`start` swaps a retired ID for the canonical one, so a branch that still carries
a retired ID was started from a checkout older than 2026-12-11. `check-pr`
refuses such a branch when it is stamped 2026-12-13 or later: update the
checkout tasks are started from, start the task again, bring the commits over
and close the old pull request.

The trailer does **not** reach `main` on its own. This repository squash-merges
with `squash_merge_commit_message = PR_BODY`, so the commit that lands on `main`
is titled by the PR title and bodied by the PR description; the branch's own
messages and its `<machine-id>` are discarded with the branch. Repeat the same
line in the PR ownership block so it survives the squash:

```text
- Computer: `mbp-m5-max-128`
```

`Machine ID` in that block stays as it is — `check-pr` compares it to the branch
name literally and fails on anything else. `Computer` is an extra line, and its
value is the machine ID again, never the device's own name.

`check-pr` refuses a title or a description that names somebody: a person, a
computer called after one, a personal mailbox, an address that carries the
owner's name, a home directory (the things `tools/test_no_personal_information.py`
refuses in a tracked file). A description is as public as a file, and what it
said stays readable in its edit history. The answer says which line, by its
number and its label, never the words. It asks branches stamped 2026-12-13 or
later; edit the description and the check runs again by itself.

## Start a task

Start from a stable base checkout used only to manage worktrees. Do not edit in
that checkout. The supported cross-platform launcher verifies the local
freshness service, performs a synchronous fetch, then handles identity
validation, worktree/branch creation, empty claim commit, push, and draft PR
creation:

```bash
python3 tools/civvis_collab.py start mobile-cinema \
  --machine mbp-m5-max-128 --agent codex-47 \
  --path web/index.html --title "Improve the mobile cinema layout"
```

The launcher records the stable machine ID in repository-local Git config. On
later tasks from that computer, `--machine` may be omitted. If a claim overlaps
an open PR, the launcher refuses to start until coordination is recorded; after
coordinating in the older PR, rerun with `--coordinate <PR-number>`.

The new worktree shares its big unchanged files with the base checkout as
copy-on-write clones: about 1.2 GB that is not written again. Git checks each
one and writes the rest, so the result is its own checkout; `--plain` asks
for exactly that.

### Reviewing the open AI experiments

Two sessions on `mbp-m4-max-128-1` are working through the backlog in
[#11665](https://civvis.ai/github/pull/11665). For `antigravity-mastery`
and `antigravity-dominate`, `start` pauses a new claim on
`src/ai/advanced/genes.rs` while that session still has drafts from its
December 26–28 batch. The managed push guard also checks manual first
pushes that register a new opt-in rule. An evaluation branch with `eval`
as a word in its task name can combine rules already on the session's
drafts for hosted games. The pause lifts separately for
each session once its original drafts are reviewed and closed or ready.

Work on the existing branches. Check the rule against the same game or
board with the rule off, commit its evidence, and run
`python3 tools/gene_fires.py --max 0`. See [the screening guide](GENE_SCREEN.md).
Keep an inconclusive experiment off. Explain duplicates before closing
them and link the retained work.

### Manual recovery

The manual equivalent is documented below for recovery and inspection.

```bash
git fetch --prune origin
git worktree add -b \
  agent/mbp-m5-max-128/codex-47/mobile-cinema-20260723T210500Z-a31f \
  ../civvis-mobile-cinema-a31f origin/main
cd ../civvis-mobile-cinema-a31f
git status --short --branch
```

Use equivalent PowerShell commands on Windows; the branch and worktree model is
the same on every operating system. Before editing, inspect active ownership:

```bash
gh pr list --state open \
  --json number,isDraft,headRefName,title,url
```

Create a visible claim immediately. An empty claim commit is acceptable because
the PR will eventually be squash-merged:

```bash
git commit --allow-empty -m "claim: mobile cinema layout"
git push -u origin HEAD
gh pr create --draft --base main \
  --title "Improve the mobile cinema layout" \
  --body-file .github/pull_request_template.md
```

Edit the PR body immediately. Fill in machine ID, agent ID, task, exact claimed
paths/globs, dependencies, and any overlap with another PR. The template
is a starting form, not a completed claim.

If another open PR owns an overlapping file or subsystem, use one of these
explicit outcomes before working:

- split the tasks so their paths and responsibilities no longer overlap;
- record which agent owns each hunk or interface in both PRs;
- make the later task wait for the earlier PR, then create a fresh branch from
  the new `origin/main`;
- explicitly hand the entire task to one writer.

Silence is not coordination. Starting anyway merely postpones the collision.

## Work and checkpoint

At the beginning and end of each work period:

```bash
git status --short --branch
git diff --check
git add -- path/to/file another/path
git commit -m "Describe one coherent change" \
  -m "Computer: $(git config civvis.machine)"
git push
```

Rules during development:

- Stage only the files belonging to the task. Never sweep the worktree with
  `git add -A` or `git add .`.
- Push useful checkpoints before a context switch, shutdown, or handoff. WIP
  commits are fine on a task branch; squash merge keeps `main` concise.
- Do not use a periodic autosync service as a backup. It cannot tell which
  agent owns a change, whether the change is complete, or what commit message
  describes it.
- The managed synchronization timer is not an autosync backup: it updates only
  the canonical `main` management worktree and records task drift. A task
  branch that is behind `main` stays untouched until its owner performs the
  normal reviewed merge from `origin/main`.
- Do not rebase or force-push a published branch. Stable history lets another
  computer resume it safely and makes review comments durable.
- Keep the PR narrow. Unrelated changes get their own branch and claim.
- Avoid whole-repository formatting. Run formatters in check mode unless the
  task explicitly owns the resulting files.

Recommended repository-local Git settings are:

```bash
git config fetch.prune true
git config pull.ff only
git config push.default simple
git config merge.conflictStyle zdiff3
git config rerere.enabled true
git config rerere.autoupdate false
```

`rerere` may offer a previous resolution, but `autoupdate=false` keeps it from
staging that resolution without review.

## Move work between computers or agents

A branch still has one writer even when it moves. The current writer must:

1. commit and push every intended change;
2. post a PR comment containing the last commit SHA and the new machine/agent;
3. stop editing and state that the handoff is complete.

Only then may the new writer create its own worktree:

```bash
git fetch origin
git worktree add --track \
  -b agent/mbp-m5-max-128/codex-47/mobile-cinema-20260723T210500Z-a31f \
  ../civvis-mobile-cinema-handoff \
  origin/agent/mbp-m5-max-128/codex-47/mobile-cinema-20260723T210500Z-a31f
```

On another clone, retaining the exact remote branch name keeps ordinary pushes
safe. For a handoff inside the same clone, remove the old worktree first, then
attach that existing local branch to the new worktree. Do not leave both writers
active.

## Update and integrate

Do not continually merge `main` into every task. Update when upstream is
needed or conflicts with the task:

```bash
git fetch origin main
git merge --no-edit origin/main
```

Do not merge as a last step before `ship`. Bringing the branch up to `main`
when the PR becomes ready is `ship`'s step, and a merge pushed just before it
starts the whole gate again on a head that may already have passed it: of 60
pull requests shipped up to 2026-12-13, 35 arrived with a green gate and then
waited for a second one, about twelve minutes on the Rust lane as the gate
stands now.

`ship` merges `origin/main` and pushes, as it always did, unless the head you
pushed already has a gate run worth keeping. It has one when all of these
hold:

- everything local is pushed and GitHub reports no conflict;
- the head's newest `cargo-test` run is green or still running, and no other
  required check has failed on that head or is missing from it;
- that run tested a `main` at most 50 commits behind the current one. The
  run says which: its `scope` job pins a notice titled `tested-main` to
  itself, naming the commit the run's checkouts are merged with. While that
  job still waits for a runner, `main` as it stood two minutes before the run
  began is taken in its place;
- none of those commits touches a file the task changes.

`ship` then marks the pull request ready as it stands, and waits for the two
checks that the transition starts again (`collaboration-policy` and
`overwrite-guard`, each well under a minute) instead of for the gate. Anything else,
including a run that does not say what it tested, is the old path.
`ship --merge-main` takes the old path regardless. A pull request already
marked ready is resumed on the head it has, unless a required check failed on
that head and `main` has moved since: then `ship` merges `main` and starts a
new run, because the old one can only fail again. Why 50, and what was
measured, is written on `keepable_gate` in `tools/civvis_collab.py`; in short,
of 95 gate runs in nine days that re-tested such a merge, none failed for what
the merge joined, and the squash still runs the whole gate on `main`.

Resolve conflicts by intent. Review all three sides with the `zdiff3` context,
run focused tests, and inspect the final diff. Never accept an entire large file
as `ours` or `theirs` merely to clear the index.

### Generated documents resolve themselves

`docs/eval_manifest.json` and `docs/EVAL_STATUS.md` are written by
`tools/eval_manifest.py`, and every agent registering an evaluator arm appends
to both. On 2026-08-19 they were the **fourth and fifth most-edited paths in
the repository** — 35 and 32 of the 138 commits main took that day — behind
only `advanced.rs`, its tests and `elo.rs`. One pull request hit the same
conflict on four consecutive ship attempts.

Those conflicts have exactly one correct resolution, so `civvis_collab.py ship`
now performs it: when **every** conflicted path is a generated artifact, it
reruns the generator over the merged sources, re-checks it, commits, and
carries on. You do not need to resolve them, and you should not resolve them by
hand — regenerating is what produces the union of both branches' registrations,
where picking a side silently drops one.

The automation is deliberately all-or-nothing. If anything else is conflicted —
including the generator itself — `ship` stops exactly as before and the whole
merge is yours, because regenerating on top of a conflicted source would
publish one side's arms and call it a merge.

The gene ledger's two documents, `GENE_HEURISTIC_RANKING.md` and
`docs/GENE_RANKING_EVIDENCE.md`, are settled the same way since 2026-12-13,
by `python3 tools/genes.py write` and then `check`. Every gene and every
published batch rewrites both, and of the 42 merges of `main` that recorded a
conflict in the 300 pull requests merged before that day, 31 named the
evidence and 5 the ranking. `write` also rebuilds the ledger, the verdict
block in the registry and the compute bill, which merge cleanly and are stale
afterwards, so `ship` commits all five. The ledger (`docs/gene_ledger.json`)
and the registry are what `write` reads: a conflict in either is a source
conflict and the merge is yours. If `write` or `check` fails on the merged
tree (a gene the batch rule now removes, a screen file that is missing),
`ship` stops with the generator's last line and leaves the merge open.

One file is merged as a set instead. `deploy/live-force-on.txt` is a single
line of sorted, comma-separated gene names, so two pull requests that each arm
a gene conflict on the whole file (10 of the same 42 merges). `ship` takes the
three versions as sets: a name either side added is kept, a name either side
removed is gone, and the line is written back sorted. If any of the three is
not one sorted line of unique names, or one side deleted the file, the merge
is yours. Replayed on the 36 recorded merges that conflicted only in these
three files, this gave on 35 the tree that was committed by hand (for the
batch publisher, which settles a conflict by publishing again, the commit
after its merge), and on the other a ledger note one sentence shorter than
the publisher's, written after `main` reworded the rule that writes it.

⚠ `docs/closed/TACTICS_BASELINE.md` looks like it belongs here and does not.
`tools/tactics_bench.py --write-baseline` runs a benchmark, so its content
depends on the machine that measured it; it must never be regenerated to settle
somebody else's merge. The rule for adding a path to `REGENERATED_ON_MERGE` is
all three of: deterministic in tracked source, cheap to rebuild, and nothing
about it measured. The rule for `MERGED_AS_NAME_SETS` is that every reader
treats the file as a set and its whole content is one sorted line of names.

Before marking the PR ready:

```bash
git diff --check origin/main...
python3 tools/harness_share.py --changed
```

The second line builds and runs the tests of what your branch changed, and
the gate runs every test. The checklist asked for the whole suite on your own
machine until 2026-12-25. Of 218 pull requests with Rust in them, merged
after 12-23 12:00Z with that line ticked, 104 said they had run it whole and
114 that they had left it to the gate or run a part. The gate went red on a
Rust test for 2 of the first and 3 of the second, so the whole run saved next
to nothing, and the gate says the same about six minutes after a push. The
library's tests alone took 14 minutes of processor time to build and run from
nothing (856 s, #9599), on computers that also play games and self-play.

To run the whole suite yourself all the same (GitHub is down, or the change
is to the build itself):

```bash
python3 tools/harness_share.py --only src
```

That is every test of the library, built with the light settings `--changed`
uses. From nothing the build took 674 s of processor time on
`mbp-m5-pro-64`, where a plain `cargo test --profile ci --lib` took 1,853
(2026-12-27, the same tree). All 11,673 tests passed with either, and running
them took 291 s. Builds are the largest load on a shared fleet Mac: games and
self-play wait while they run.

To test the binaries as well, or a build at the optimisation the release has:

```bash
CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 cargo test --profile ci --locked
```

`CARGO_PROFILE_CI_LTO=off` is how the gate's test jobs build. Without it the
`ci` profile runs thin-local LTO over every test binary, which the simulator's
speed needs and the tests do not: on a gate runner the test binaries took
16.9 minutes to build with it and 11.4 without, and the whole run is about a
quarter shorter although the unit tests then run an eighth slower (#7327,
#7409). Leave it out when building a simulator to measure.

`CARGO_PROFILE_CI_CODEGEN_UNITS=256` is for the build after the first, and the
gate does not set it. A local build keeps the compiler's incremental cache,
which reuses a codegen unit whole or not at all, and the profile's 16 units
are each a sixteenth of the crate. Measured on one gate runner with the cache
on, the two settings one after the other (#7410): after each of four edits,
two of a gene's module and two of its tests, building and running that gene's
tests took 118 to 201 s with 256 units and 212 to 518 s with 16. The first
build was the same (705 and 710 s), and the whole suite runs in the same
time. The gate builds from nothing, where more units do not help (#7327),
and the profile also builds the simulators that are measured and played, so
the setting is on this command and nowhere else. Keep to the one command if
you use it, with a test filter after it while iterating: a build with a
different setting is a second build from nothing.

While you work you do not need every test built to run the ones your change
is nearest to:

```bash
python3 tools/harness_share.py --changed
python3 tools/harness_share.py --only src/game/city.rs src/game/city
python3 tools/harness_share.py --only src/ai/advanced/tests/settling_tests.rs -- cargo test --profile ci --locked --lib settle
```

`--changed` is the one to run before a push: the tests in every file of the
library your branch changed (committed or not), and the small test modules
beside those files. From 12-09 to 12-15 the gate failed on a unit test 70
times; in 39 of them a failing test was in a file the pull request itself
had changed, a test nobody had run. `--changed` would have built it, and a
median of 68 tests with it. `--only` is for the files you name.

It is the one to run before a push of the site's files too. The library
takes `web/assets/app*.js`, `web/index.html` and a dozen files of `beta/` in
whole (`include_str!`) and has tests that hold their text to things, so a
change to the site's script can fail a Rust test with no Rust in it: three
pull requests did on 12-15, each learning it from the gate ten minutes after
the push. `--changed` builds every file of the library that reads a file
your branch changed outside `src/`, with the tests beside it (for the site's
script, the 385 beside `src/server.rs`: about three minutes from nothing).

For a change to a Python script (`tools/`, `beta/`), a passing test says the
code does what the test asks, and not that the test asks much:

```bash
python3 tools/mutate.py --changed
python3 tools/mutate.py beta/live_check.py:300-360
```

It makes one small edit at a time to the lines your branch changed (a `<`
for a `<=`, an `and` for an `or`, a condition turned round, a statement left
out), runs the file's tests after each, and prints the edits no test
noticed. Each is a check the tests are missing, or an edit no caller could
tell from the code as it is; read them as that, and expect some of each. On
12-15 two reviews that did this by hand tried 385 edits to two changes
whose tests all passed, and 47 showed a place the tests held the code to
nothing; the first run of this tool, on the script that decides whether a
pull request may merge, found that a `break` for a `continue` in it passed
every job later in the alphabet unread (#7968). It works in a copy of the
tree in the temporary folder, never in
your worktree, and the tests it runs there are signed out of everything: an
edit can turn round the condition that keeps a script from merging or
deploying. It is not part of the gate and fails nothing.

`cargo test` builds all eleven thousand unit tests into one binary before it
runs the one you asked for, and a test harness is compiled like a program:
what its tests do not reach is not built. `--only` switches every other test
off for the length of the build (`tools/harness_share.py` says how, and it is
how the gate builds its two shares), so the build holds the tests of the
files and directories you name and no other. Each from nothing on one gate
runner (#7734): the tests of `crates/civvis-rules/src/rules/tests.rs` built in 44 s and 3.6 GB,
of `src/game/victory_conditions.rs` in 78 s and 4.3 GB, of
`src/ai/advanced/tests/settling_tests.rs` in 141 s and 5.5 GB, of
`src/server/tests.rs` in 160 s and 5.9 GB, where every test is 442 s and one
compiler process of 10.6 GB. A machine that cannot hold the whole build
beside its other work can hold these, so what a test says need not wait for
a push and a gate.

A file is that file and a directory is every file under it; with no command
it runs the gate's. After the first build the next is short, because the
`ci` profile builds incrementally on your own machine: on a 16 GB laptop the
tests of `settling_tests.rs` took 96 s from nothing, 26 s after a changed
line in the test file and 52 s after one in a source file it reaches. That
was at opt-level 3; it now builds at 1 with the gate's short list of LLVM's
passes, a quarter to a half sooner (#9588; `CARGO_PROFILE_CI_OPT_LEVEL=3`
for the release's level). It builds into `target/harness-share` and nowhere else,
and the tool's own account says why that matters. It rewrites the working
tree while it builds and puts it back: a file you change in that time keeps
your change, and if the process is killed outright,
`python3 tools/harness_share.py --undo` switches the tests back on and
touches nothing else. The gate runs every test whatever you ran.

Also run a soak (`civvis soak`) for engine changes.
Record exact commands and results in the PR. CI is a required independent gate,
not a substitute for focused local tests.

### Ship completed work immediately

After the feature works and the PR body accurately records its summary and
completed validation, do not leave it in draft for a person or another agent to
notice later. Run this from the task worktree:

```bash
python3 tools/civvis_collab.py ship
```

`ship` is the completion boundary. It merges the latest `main` when needed,
pushes the finished commit, marks the PR ready and waits for the required
checks before arming squash auto-merge. While the gate runs it **leaves the head
alone**. `main` advancing in the meantime is the normal state of this trunk,
not something to chase: protection runs with `strict: false`, so a green run
merges even when the head trails `main` by a few commits, and the gate on
`main` tests the actual squash result. Chasing the trunk is
what used to prevent convergence entirely — every refreshed head cancels the
in-flight CI run and restarts the gate from zero, and on 2026-08-06 that
killed 58 of 133 cargo-test runs (44%). It looks every ten seconds at first and
less often the longer it has waited, up to once a minute, because every
computer's requests come out of one hourly allowance; when GitHub says that is
used up, `ship` asks again every five minutes instead of stopping. `ship`
refreshes a running head only for a Git conflict or a branch that has
fallen `STALE_BASE_LIMIT` (150) commits behind.

Once the checks pass, `ship` looks for a Rust change that Git can merge
cleanly even though the combination can break the build. In #10740 one
branch listed every field of `Tile` in a pattern. In #10743 another added a
field to `Tile`. Both passed independently. When both sides changed the
same Rust file, `ship` reads which revision of `main` the gate actually
tested. If one side edited a struct or enum and the other changed an
explicit use of that type, `ship` takes in the untested change and runs
the gate on both together. It recognizes type names in Git hunk headers
and uses such as `Tile {` and `Kind::` on changed lines. It uses the
branch point when the gate did not record its base. This catches some
combinations within one file. The build on `main` still checks the full
result. `ship` never invents a summary, checks validation boxes, resolves
conflicts, or accepts a failed gate.

Before any of that, `ship` asks of the PR what `collaboration-policy` will ask
of it once it is ready, with the same function, and refuses in a few seconds what
the check would refuse a minute and a half later: an unticked box or an
unwritten summary, a changed path that `Claimed paths:` does not cover, an
ownership field left unfilled or not the branch's, and a title or description
that names a person, a personal computer, a mailbox, a home directory or the
repository's address (write `#123`, a run's number, or a `civvis.ai/github/…`
link), and lines that another open PR rewrites too (agree on it in the older
PR, then name it under `Coordinated with:`). It asks `main`'s copy of the overwrite guard too, which answers in a
tenth of a second: a branch that deletes 25 lines another PR merged in the last
week is refused until the body says `Supersedes: #N`. Fix the body with
`gh pr edit` and run `ship` again. Who GitHub would credit for the commits is
left to the check.

**Never fetch with `--depth` in a clone you work in.** One
`git fetch --depth=1 origin <commit>` of a commit that is already on `main`
cuts the history of the whole clone at that commit, for every worktree that
shares it and without a word: `git log`, `blame` and `merge-base` stop there,
and every older line reads as that commit's. The gate's workflows fetch source
revisions that way in a clone made for one run; copy the command without the
`--depth`. `start` and `ship` mend a clone it has happened to when the history
is still on disk (`mend_cut_history`), and say so. They look at the commits
alone first, a fifth of a second, and read every file of the history only in a
clone whose `main` is cut.

The same rule binds every agent and person: **while a PR's checks are in
flight, do not push to it, merge `main` into it, or edit its body.** Each of
those restarts the gate and, at fleet velocity, everyone else's merges too.

On a host running the production spectator, `ship` then watches `/status` until
the merged revision is actually serving. Other hosts stop after confirming the
merge. The normal target is therefore roughly one CI run (currently about five
minutes) from the final push to `main`, followed by the spectator's background
build and checkpointed live cutover.

Registry writers also take bounded integration turns. Before merging a change
to `src/ai/advanced/genes.rs`, `ship` defers to an older ready registry PR whose
required checks are pending or successful and whose GitHub activity is within
45 minutes. Failed/cancelled checks, drafts, closed PRs and inactive PRs yield
their turn. Other files do not join this queue. This includes registry metadata
edits because they share the same contended file.

Older means both things: the lower number, and marked ready first. A pull
request gets its number when its task starts and may be marked ready hours
later, so the number alone made a pull request that was ready and green wait
for every older draft that became ready after it, and for the gate each of
them then ran: 83 minutes for #7378 on 2026-12-13, behind five. `ship` asks
GitHub when each was marked ready and does not wait for one that came later,
and says so once. When a time cannot be read, the number decides as before.
The number is still part of the rule so that this `ship` and an earlier one
can never each be waiting for the other (`ready_first` in
`tools/civvis_collab.py`).

Waiting preserves the task head and CI, and suspends an already armed
auto-merge request until its turn arrives. Registry membership is cached by
head; older PR status is refreshed once a minute. This courtesy applies to
workers running this version of `ship`; direct GitHub merges and already
running older helpers still need explicit coordination. It does not replace
overlap agreements or any required validation.

Use squash merge only. The squash commit is the atomic unit integrated into
`main`; intermediate checkpoints and merge-from-main commits remain out of the
trunk history. Delete the remote branch after merge. Then remove the worktree
from the base checkout:

```bash
git worktree remove ../civvis-mobile-cinema-a31f
git fetch --prune origin
```

Because squash merge does not make the task commit an ancestor of `main`, Git
may refuse safe local deletion with `git branch -d`. After verifying that the
PR is merged and the remote branch was deleted, remove the remaining local ref
with `git branch -D <exact-task-branch>`.

### The run ledger comes without its run logs

The `ledger` branch holds every published run, and its run logs are 34 GB. A
plain `git fetch origin` takes every branch, the ledger with them. The tools
that fetch everything (`civvis_collab.py` when it refreshes a clone,
`tools/civvis_sync.sh`, the worktree audit, `tools/live_status.py`) therefore
fetch the ledger first, through a remote of its own (`origin-ledger`: the same
URL, no refspec, `skipFetchAll`) and with `--filter=blob:none`, so the branch
arrives as commits and listings and the fetch of everything finds it already
there. A log the clone lacks is read on demand through that remote. What is
not a log (the results table, each run's summary) still comes with the branch
for a clone that held those files before.

On 2026-12-13 the logs from before 2026-12-12 were written again (each carried
one line naming a home directory) and the branch was replaced by the same runs
on a new history. A clone that holds the old logs and runs a plain fetch of
everything before any of the tools above have run is sent all 34 GB. If a
`git fetch origin` or a `git pull` with no branch named hangs on a computer
that was off that day, stop it and run this once from the main checkout, then
fetch again:

```sh
git config remote.origin-ledger.url "$(git config --get remote.origin.url)"
git config remote.origin-ledger.skipFetchAll true
git fetch --filter=blob:none origin-ledger '+refs/heads/ledger:refs/remotes/origin/ledger'
```

`git pull --ff-only origin main` names its branch and is never affected.

## GitHub repository settings

The repository owner should enforce the workflow on `main` with a branch
ruleset:

- require a pull request before merging;
- require the `cargo-test` status check — but do **not** require branches to
  be current (`strict` stays `false`): at hundreds of merges a day, strict
  currency re-queues every open PR after every merge and the fleet starves
  its own CI. Staleness is bounded instead by `STALE_BASE_LIMIT` in
  `tools/civvis_collab.py` and audited after merge;
- require conversation resolution;
- block force-pushes and branch deletion;
- allow squash merge only;
- automatically delete merged branches;
- enable auto-merge after the required gates pass (the `ship` command also
  waits and merges explicitly, so it works before that owner setting is fixed).

### Where CI runs

Both required checks run on **GitHub-hosted `ubuntu-latest` runners**. CIVVIS is
a public repository, so those are free and unmetered — there is no minute budget
to manage and no reason for the gate to depend on any particular machine being
awake.

`cargo-test` caches the cargo **registry only** with `actions/cache`, keyed on
the **lockfile**, with `restore-keys` for a near-miss. `target/` is deliberately
not cached: the workspace is a single crate with `CARGO_INCREMENTAL: 0`, so any
source change re-derives every `civvis` artifact from scratch, and a lockfile
key hits exactly and is never re-saved — the cached `target/` was a frozen
multi-GB payload downloaded on every run to contribute nothing. The key must
never contain the commit SHA: that writes a fresh entry on every push, nothing
ever hits, and the 10 GB quota evicts itself. If a run looks slow, check the
cache actually hit before blaming anything else; the `Cache restored from key:`
line is in the job log.

The Rust gate is several jobs of `tests.yml` that compile side by side, and
`cargo-test` is still the only name `main` requires for them. `cargo-test`
and `rust-unit-tests-second` run the library's unit tests, half each and built
at opt-level 1, which is a minute and a half sooner (below; on `main`,
`cargo-test` runs them all, at the level the program ships at);
`rust-target-tests` runs the binaries' own
tests, the integration tests, the doc-tests and the developer tools' tests,
all from one build with the `developer-tools` feature on and without
optimisation (`CARGO_PROFILE_CI_OPT_LEVEL: "0"`: 123 s against 318 on one
runner, though the tests themselves take 32 s and not 5). It also runs the
tests of the crates under `crates/`, and those it does optimise, as the
library's unit tests are (level 1; the shipping level on `main`): the map tests
take six times as long without. `rust-warnings`
compiles every target without that feature and holds the crate at zero
compiler warnings. The last step of `cargo-test` (`tools/ci_gate.py`) reads the other
jobs of the same run and fails unless each passed, so a red sibling is a red
`cargo-test`. When a pull request's `cargo-test` fails on its last step, the
failure to read is the sibling job it names. A red run of the Rust tests
names every failing test, not the first one (`--no-fail-fast`): read the
whole list and fix all of it before pushing again, and pass the same flag to
`cargo test` locally for the same reason. The unit tests run there as they do
locally, in one process (a process to each took half as long
again); one `main` commit in sixteen also runs them a process each, which is
where each test's time is printed.

On a pull request the compile jobs also have the compiler read the crate on
every core and not on one (`tools/rustc_threads.sh`, which has the figures):
45 s off each half of the unit tests, 27 off `rust-warnings` and 30 off
`rust-quality`. `paired-cost` does not (10 s in 141, and it measures speed). The
option is unstable, so it is tried on an empty crate first, and a compiler that
refuses it builds the old way and says so in a notice. Unstable language
features stay refused. The same file gives the unit tests a short list of
LLVM's passes in place of all of opt-level 1 (a half builds in 183 s, not 261,
and runs in 67, not 62), tried and given up in the same way.

The gate builds a pull request's unit tests in two shares, and nothing else
does. One
harness with every test in it was the gate's longest build and its largest
(442 s and 10.6 GB of a runner's 15.6 GB on 2026-12-15, the memory growing
about 0.2 GB a day), and what a harness's tests do not reach is not
compiled: with every second test the same runner built it in 352 to 371 s
and 8.3 GB. So `cargo-test` builds the odd tests and `rust-unit-tests-second`
the even ones, counted in the order of their files and lines:
`tools/harness_share.py` switches the other share's tests off for the length
of the build (`#[test]` becomes `#[cfg(any())]` on the same line), puts the
sources back, and runs what it built. `main` builds them all in one job:
nobody waits for that run and its jobs do wait for runners, and one build
costs a third less runner time than two (717 s against 1,034, #9388; 10.2 GB
on 2026-12-24). Every test is in exactly one share;
`tools/test_harness_share.py` checks that on the tree, and fails on a
`#[cfg(any())]` line anywhere in `src`, so a share cannot be committed. What
this asks of a change:

- Write `#[test]` on a line of its own, as every test already is.
- Do not call a `#[test]` function from another function: the two can land
  in different shares, and then one share does not compile though the whole
  crate does. Give the shared part a function of its own.
- A share is built with its lints capped, because a helper that only the
  other share's tests call is unused in it. `rust-warnings` still compiles
  everything and fails on any warning.
- A test that fails in either job is run locally as before
  (`cargo test --profile ci --locked --lib NAME`); nothing local changes.

**`main` runs its gate once at a time, on the newest commit.** Merges that
land while a run is at work share the next one: GitHub cancels the run that
waited when a newer one arrives, so most of `main`'s runs read `cancelled`,
and that is no fault. The newest commit has every merge before it in it. (Until
2026-12-24 each merge had a run of its own. At 300 merges a day those runs
were a fifth of all runner time, and their answers came later for the queue
they made: the figures are at the head of `tests.yml`.) Three things follow:

- **A red run is about every merge since the last green one.**
  `civvis_collab.py start` says so when `main` is red, with the `git log`
  that lists them.
- **A run on `main` compares itself with the last commit whose gate passed**
  (`tools/ci_last_green_main.py`), never with the push before it, which may
  have had no run. The Rust jobs stop after their checkout when nothing under
  a Rust folder has changed since then *and* no line of Rust names a file that
  has (`tools/ci_scope.py --named-in-rust`). So a green run vouches for all of
  `main`, Rust included, whether it ran the suite or not.
- **Read the newest run that says `success` or `failure`,** and pass over the
  cancelled ones. A pull request that fails on something `main` fails too is
  excused by the run that tested its commit of `main`, which may be a later
  commit's (`job_on_main` in `tools/ci_gate.py`).

A new workflow that runs on pushes to `main` either has a run for each commit
(`github.sha` in its group) or keeps to these; `tools/test_workflow_concurrency.py`
checks which.

That list is not something to go and find in the log, which for a failed
`cargo-test` is about a megabyte with colour codes that defeat a plain
search. `python3 tools/civvis_collab.py why` prints, for each failed job of
this task's pull request, the step that failed and what it said: each failing
test with the place it panicked and its message, each compiler error with its
place, the policy check's refusals. `ship` prints the same above "required
checks failed". `why --pr N` answers for another pull request and
`why --run ID` for a run on `main`.

The repository's ratchets (the
gene ledger, the fires gate, the rules and trajectory fidelity checks and the
rest) are one of those jobs, `repository-ratchets`: it compiles nothing, runs
on every change, runs the tooling's own tests last, and answers in about two
minutes. A new job added to `tests.yml`
is held to a pass by that step unless the step names it advisory, and
`tools/test_ci_gate.py` fails until `FOLDED_CHECKS`, `ADVISORY_CHECKS` or
`HELD_UNLESS_RED_ON_MAIN` in `tools/civvis_collab.py` says which it is.

On a pull request without Rust, `cargo-test` runs the site's tests itself and
`published-build` ends as soon as it knows that. (`cargo-test` had nothing to
do there but wait for it: a mean 310 s of a second runner on each of 49 such
pull requests on 2026-12-24.) Both jobs run them through
`.github/actions/site-checks`, and what follows holds wherever they ran; a
failure is read in `cargo-test`'s log then.

A pull request that changes what publishes civvis.ai (a script in `beta/`, or
the publish workflow) also gets `site-rehearsal`: the publish itself, both
lanes with their real engines, checked in a browser, with nothing sent. `ship`
waits for it where it was started. It takes about eleven minutes, and it fails
while `main` cannot be published either; `.github/workflows/site-rehearsal.yml`
says what it caught and what to do then.

`published-build`, the site's own check (a compile of the browser engine
and every test in `beta/`), holds a pull request in its own way. That last
step waits for it and holds it to a pass, with one way out: a failure that
the `main` the pull request was tested with has too is not the change's, and
is not held against it. Every commit of `main` has a run of its own, so the
step reads the same job there (and waits for it, if it has not finished) and
says which it found:

```text
not held against this change: published-build: failed here and on the main this was tested with, …
the gate does not pass: published-build: failure, and it did not fail on the main this was tested with: …
```

The way out is as wide as what `main` fails and no wider. The job is some
thirty test scripts and the steps around them: a step that failed here and
not on that `main`, or a test script that failed here and not there, is the
pull request's, and is held against it.

```text
the gate does not pass: published-build: it failed on the main this was tested with too, but not only as it failed there: idle_frames_test.py failed here and did not fail there. …
```

(`beta/run_tests.py` leaves the names of the scripts that failed on the job
as an annotation, and the step reads them back from both runs.) Until
2026-12-15 one failure on `main` excused the whole job: `main` failed one
script for 36 minutes that day, a README edited by hand, and a pull request
that broke a different script merged in them, which left `main` red again.

So a red site on `main` stops nobody, and a pull request that breaks a page
or a page's test does not merge. It was advisory until 2026-12-14, and in
three days four pull requests merged with it red for what they had changed
(a deploy list, the README, the Home page); `main` stayed red for hours each
time and eleven later pull requests merged through it. Every pull request
is held, a change to tooling too: the site's tests import from `tools/` and
read files there. For a change to documents or tooling that is three minutes
where the gate took one.

`control-mod`, the Lua checks and tests of the Steam mod, is held the same way
and takes a minute. It runs every `tools/civ6_control/mod/*_test.lua`, whatever
the ones before said, and names those that failed. It was advisory until
2026-12-27, when a pull request merged with it red for its own change (#11468):
the job ended at that failure, so for 14 minutes the mod tests after it in the
alphabet ran for nobody.

When the second line is yours, `why` prints the tests that failed.
`beta/run_tests.py` has already run each failed test a second time by
itself, so a failure that reaches the gate happened twice. If it is still
nothing the change did (the runner, the date), `main` would fail it now as
well: re-run the failed job of `main`'s newest run of `cargo-test`
(`gh run rerun ID --failed`), and when it is red there, re-run yours; it
passes on the comparison. The comparison is of the job and not of each
test, so while `main` is red for one test a pull request that breaks
another is let through; fix a red `main` first. `ship` waits this job out
and does not stop early at its failure, since the gate may yet excuse it
(`HELD_UNLESS_RED_ON_MAIN` in `tools/civvis_collab.py`).

`ship` does not wait for that last step to announce what one of those jobs
has already settled. From the moment a job that `cargo-test` or `paired-cost`
reads has failed, the check is certain to fail, and `ship` stops there and
names the job, instead of printing `waiting on: cargo-test` until the unit
tests are done (4 of the 11 red runs after the gate was split had such a job
fail first, 3.9 to 11.6 minutes before `cargo-test` said so). A job that was
cancelled or timed out is not a verdict and is waited through as before.

One rule of the crate is answered before the build: shipping code may not
call std's comparator sorts (`.sort_by(` and its three siblings; use the
`_shared` methods of `crate::shared_sort::SharedSort`). The rule is a unit
test and that test is the authority, but it was also the test the gate failed
on most, 11 branches in ten days, each learning of it at the end of the
build. `python3 tools/shared_sort_lint.py` reads the same source by the same
steps in a second, and `tools/test_shared_sort_lint.py` holds the tree to it,
so `repository-ratchets` and `python3 tools/run_tool_tests.py` say so first.

`paired-cost` is built the same way. `paired-cost-baseline` compiles the
baseline while `paired-cost` compiles the candidate (each as one crate with
only the two commands that are played, `tools/speed_program.py`, and without
LTO, which reads the same difference from a shorter build), and `paired-cost` reads
that job, downloads its binary and measures both on its own runner. A red
`paired-cost-baseline` is a red `paired-cost`. A draft is not measured: the
check begins when the pull request is marked ready, which `ship` does, and runs
again on every push after that. Until then a draft shows no `paired-cost`, and
`ship` waits for it. (In busy hours up to a sixth of the runners' time went to
measuring drafts that a later push replaced.) To read a change's cost before it
is finished, begin the pull request's title with `Experiment`. A change is
measured once: a push that leaves the pull request's engine change as it was
(a merge of `main`, a mended test, a document) stands on the reading that
passed, and one that cannot reach the `civvis` program (tests, `src/bin/`) is
not measured. `tools/engine_change.py` decides both, and says how to have a
change measured again.

`wasm-qualify`, which only a change near the engine's boundary gets (the
workflow lists the files), lets drafts off in the same way: marking the pull
request ready starts it and `ship` waits for it. To have a draft built, run
`gh workflow run wasm-qualify.yml --ref <its branch>`, or begin its title with
`Experiment`.

Both gates compare a pull request with the `main` it is merged with: the
first parent of the merge commit GitHub checks out, which
`tools/ci_merged_base.py` reads. That is the baseline `paired-cost` races
against and the commit the Rust-scope decision takes its changed paths from.
It is not always the base commit the event names. That one lags when `main`
has just moved (28 of 150 runs on 2026-12-13), and comparing with it counted
what other pull requests had merged as this one's: a cost or a saving that
was somebody else's, and the whole Rust suite for a change to documentation.

A pull request that changes only `docs/`, `tools/` and top-level Markdown
does not start the Rust suite (`tools/ci_scope.py`), with one exception: a
file there that Rust reads. Sixteen are. The engine is built with
`tools/civ6_control/vocab.json` and `docs/gene_ledger.json` (`include_str!`),
and Rust tests hold `tools/civ6_control/mod/CivvisControlAgent.lua` and some
documents to things. A change to one of those runs the whole suite, as a
change to `src/` does. The list is `READ_BY_RUST` in that script, and
`tools/test_ci_scope.py` fails unless it is exactly what the Rust sources
name, less what they only cite (`CITED` in `tools/test_ci_checkouts.py`), so an
`include_str!` of a new document adds its line in the same pull request: the
test prints the line.

The same rule applies to the seven release and queue workflows listed in
`RELEASE_AND_QUEUE_WORKFLOWS`. Editing a checkout or an upload there still
runs the repository, site and mod checks, plus the companion build or site
rehearsal when their paths match. Rust sources, build inputs, the merge
gate workflows and unknown paths still trigger the full Rust suite, even
in the same change. The audit above covers those seven workflow files too.

`published-build` hands the tests in `beta/` the list of paths a pull request
changes (`CIVVIS_CHANGED_PATHS`). A test that plays one self-contained page
through in a browser may ask `beta/changed_paths.py` whether the pull request
touches anything the page is made of, and skip when it is known not to. A
push to `main` has no such list and runs everything. Today that is the played
half of `beta/wizard_chess_test.py`, which was six of the job's ten minutes
on every push for a page that is set aside. Give a test this only where a
static test holds the page to the inputs it names, as
`beta/changed_paths_test.py` does for that one: a skip is sound only while
nothing outside the list can change the answer.

On a pull request that changes nothing in `beta/`, `web/` or `.github/`, a
script also stands down when the change touches no file it opens.
`beta/test_reads.json` says what each opens outside the site, recorded on a
runner under `strace` with its browser included (#9493 has the workflow); a
script that is not in it always runs, and the ones that count the engine's
source run for every change to Rust. When `main` fails a script that stood
down on the pull request, add the path it now opens to that file.

The job runs the test scripts in `beta/` with `python3 beta/run_tests.py`:
each as `python3 <script>` in a process of its own, four at a time, and a red
run names every script that failed. It was a loop that ran them one after
another and stopped at the first failure; side by side the suite takes about
230 s of the runner where it took 370 to 390 (#7497). Several scripts drive a
browser, and one that is short of processor can miss a wait it meets alone,
so a script that fails beside the others is run again by itself and that
verdict counts: red then green is a warning that names the script. Run it the
same way before pushing a change to the site, or with names
(`python3 beta/run_tests.py debugger_test 'elo_*'`); `--jobs 1` is the old
order.

For about an hour on 2026-07-25 this ran on two self-hosted runners instead.
That was a workaround for the repository being *private* with unpaid metered
minutes, when every hosted job died in three seconds on *"recent account
payments have failed"* — a red required check that blocked every merge in the
fleet, and which let a non-compiling `main` through. Going public removed the
reason for it. **Do not put a self-hosted runner back on this repository
casually**: on a public repo it would execute pull-request code from strangers
on somebody's own machine. Workflow runs from outside contributors already
require approval (`Settings → Actions → Fork pull request workflows`), and that
setting should stay on.

### An experiment on a runner

To measure something that needs a hosted runner (a build's time, a setting,
what GitHub does with a workflow), use a pull request made for it and never
merged:

- `start` a task whose one claimed path is a new workflow,
  `.github/workflows/exp-<name>.yml`, triggered `on: pull_request` with a
  `paths:` filter that names that file. Title the pull request
  `Experiment (not for merge): <the question>` and leave it a draft.
- A pull request that changes nothing else does not start the Rust suite
  (`tools/ci_scope.py`), and it cannot merge: `tools/test_ci_scope.py` fails on
  a tree that holds such a file, so its `repository-ratchets` is red, and
  `cargo-test` with it. That is expected. If the experiment also needs a change outside `docs/` and `tools/`,
  the Rust suite starts as for any pull request; cancel that run by hand when
  it tells you nothing.
- Use **one runner**, with the arms one after the other on it. Runners differ
  by a third on the same build, so arms on separate runners need many repeats
  to say what one machine says once, and the account runs forty jobs at a
  time for the whole fleet: four runners held for forty-five minutes is a
  tenth of it. Check that a figure measures what it claims before repeating
  it (a build with the cache off is not a rebuild: cargo from 1.100 on ignores
  a profile's `incremental = true` when `CI` is set).
- Close it with the figures in a comment written from the runs' logs, run by
  run, including the runs that measured nothing and why, and delete the
  branch. The comment is the record: link it from the pull request that acts
  on it.

### A strategy test's games on idle runners

A test of a gene plays hundreds of games, and a runner plays the same games as a
Mac but for about one in a hundred (docs/FLOAT_DETERMINISM.md), so both arms of a
test go to one kind of machine. Play them on the runners when this machine has
other work:

```
python3 tools/deity_gene_screen.py run --hosted --work-dir ~/my_test \
    --profile rhai-5-live --genes <tag> --games 200
python3 tools/hosted_games.py play -- <gene_screen's arguments> --out rows.jsonl
python3 tools/hosted_games.py play --program clock_export --runs shapes.txt
python3 tools/hosted_games.py play --program odds_export --runs tables.txt
```

The last two play the games a study of the victory clocks reads and the ones
the win odds and Game Elo are fitted on (`--controller roster`). They take a
list of runs: one run's arguments on each line of the file, each with its own
`--out`, all in one batch (`--runs` works for `gene_screen` too).

All of them build the program at this checkout's commit, which has to be pushed
(no pull request is needed; `--commit` names another), and leave the files a
run here would have left. When
the wait is cut off, `tools/hosted_games.py fetch` with the
`hosted-run-*.json` beside the rows brings them later, for three days.

- The runners are the forty that pull requests are checked on. The tool asks
  for as few as the games need, ten at most, and lets three batches go at a
  time, or eight while ten runners are free beyond the gate's ten. When its
  build is done a batch gets what is free beyond ten runners
  for the gate. In a busy hour that is nothing, and it gets the fewest that
  finish within 100 minutes: one, for up to that much play. The batches under
  way may need five between them; one that needs more waits, two hours at most.
  The workflow asks the same again before it hands out runners, so a batch
  started by an older copy of the tool waits there, forty minutes at most.
  Do not start the workflow (`games-manual-only.yml`) around it.
- Only the games are the same: the times on the rows are the runner's, and
  runners differ by a third. A question about speed goes to one machine.
- Play a test there, not self-play for the ledger, which has its own hosts
  and publisher. An Elo run may go there too (`tools/elo_run.py play --hosted`,
  docs/ELO.md): it sends one batch at a time, each of what one runner plays.

### Quality and queue hygiene

The rust-quality workflow runs beside cargo-test on pull requests, and not
again on main. It checks only Rust files changed by that revision: rustfmt must pass,
and compiler or clippy warnings whose spans land in a changed file fail the
job. This is intentional incremental enforcement. The repository's older lint
debt is still measurable with cargo clippy --all-targets --all-features
--locked -- -D warnings, but it does not make unrelated work unmergeable;
every new Rust change must leave its own files clean. The first half is asked
on your machine too, in a second or two: the pre-push hook notes a line whose
layout the job will refuse, and lets the push go on, and `ship` refuses it.
Both give the `rustfmt` command that puts it right.

2026-08-27 (#2659): the tree is rustfmt-clean. `cargo fmt --check` and
per-file `rustfmt --check --edition 2021` are both silent over src, tests and
experiments, so a bare `cargo fmt` on a task branch is now safe and produces
no diff outside the lines you actually edited — the "avoid whole-repository
formatting" rule above is about not *bundling* a sweep into a feature PR, not
about the command. The incremental changed-lines gate stays: it is what keeps
this true, and it is the same job that enforces clippy.

The scheduled stranded-work-report workflow remains the queue's source of
truth. It updates one issue in place, reopens it only when a commentless close
or idle branch needs action, and links each row directly to the PR or branch
that needs triage. Rescue snapshots are preserved history and do not reopen
the issue by themselves. Operators should either open a PR, hand the branch
off, or close it with a reason after reviewing the linked work; do not delete a
worktree before checking that its commits exist on GitHub.

The `pr-triage-timer` workflow covers work that is still open. Every 30 minutes
it updates one **Pull request triage timer** issue: review starts two hours
after creation and becomes overdue at six hours. Further pushes do not reset
the clock. Ship useful work through `ship` and review obsolete work for
closure. The timer never merges, closes or edits a PR. It closes its own issue
when the queue clears and reopens it when the next PR needs review.

The same issue lists the open reports from people, by number: those from the
site's form (`from-site`) and those written with somebody's own account. The
form files through the owner's account, and GitHub tells nobody of what they
did themselves, so the workflow answers each new one once; that comment is how
the owner hears of it.

Both `cargo-test` and `collaboration-policy` are required checks. The latter
rejects ambiguous branch names, missing or mismatched machine/agent identity,
changes outside claimed paths, undeclared file overlap with another open PR,
autosync commits, ready PRs with incomplete validation checkboxes, and ready PR
heads that do not contain the current `main` tip. Run the same fleet audit
locally at any time:

```bash
python3 tools/civvis_collab.py audit
```

It reads the description, so it starts again at every edit of one, and it does
nothing else. Every test file under `tools/` runs in `repository-ratchets`, once
for each commit (until 2026-12-24 at every edit too). Run the same suite
locally before you push a tooling change; it runs six files at a time
(every core on a hosted runner), and takes file names or globs when you want
only part of it:

```bash
python3 tools/run_tool_tests.py
python3 tools/run_tool_tests.py test_civvis_collab 'test_ci_*'
```

It runs each file through `unittest discover`, as CI always has, one process
to a file. A file that fails is run once more by itself: red both times is a
failure, and red then green is a warning that the file shares a path, a port
or a clock with another one.

After authenticating the repository-owner account, the desired GitHub settings
can be applied and verified without clicking through the UI:

```bash
python3 tools/civvis_collab.py enforce-github
```

For a migration or incident window, run recurring audits into a durable JSONL
log. The monitor audits every five minutes and prints a heartbeat at least once
per minute. It also verifies that every new `main` commit came from a merged PR
and that both required checks had completed successfully before that merge,
and that the PR head contained the exact prior `main` tip. This catches both a
merge that races a still-pending check and one that becomes stale while another
integration finishes. It rejects new legacy branch names and records a direct
push or force-push as an error:

```bash
python3 tools/civvis_collab.py monitor --duration-minutes 180 \
  --log ~/.local/state/civvis-collab/monitor.jsonl
```

Zero mandatory human approvals is reasonable while autonomous agents are the
primary contributors; CI and current-branch requirements still prevent a
stale concurrent merge. Add an approval requirement later when there are
independent reviewers available. Admin bypass should be reserved for emergency
recovery, not routine integration.

### Standing authorization for task completion

The repository owner grants agents standing approval to operate using their
best judgment after a task has been authorized. Within that task's intended
outcome, agents should take routine, safe, and reversible actions without
asking again, including updating coordination metadata, resolving
straightforward CI or policy failures, rerunning checks, and shipping a green
PR. A generic tool or workflow preference for approval does not require a new
pause when this standing authorization and the user's intent already cover the
action.

Optimize for a short path from a verified change to `main`: investigate,
implement, test, synchronize, and ship. Do not leave sound work in draft or
ask for ceremonial confirmation when the required evidence is already green.
This authorization does not extend to destructive or difficult-to-recover
actions, acquiring new permissions or credentials, materially expanding the
requested outcome, choosing between unresolved product directions, or guessing
through a semantic conflict. Those remain explicit coordination boundaries.

## Automated services

Build, test, spectator, deployment, and Git synchronization processes are
consumers of Git, not authors. The synchronization process may fetch
remote-tracking refs and update only the clean, dedicated `main` management
worktree, preserving divergent commits under `refs/civvis/recovery/main/`
before a forced alignment. Build consumers may fetch `origin/main` and build it
in a private detached worktree. None may stage, commit, rebase, reset, or push a
development checkout or task branch.

The spectator supervisor already follows the right shape: it builds canonical
`origin/main` in a private worktree and preserves active developer checkouts.
Keep runtime files and generated outputs ignored and local.

### The checkouts that follow `main`

`tools/civvis_sync.sh` moves `~/CIVVIS` and `~/civvis-spectator-src` to
`origin/main`, then checks whether this disk holds work GitHub lacks. The checks
take 20 to 50 minutes on a busy computer and launchd starts no second sweep
beside a running one, so the job goes on following `main` every fifteen minutes
until its checks are done. A checkout with uncommitted files, or one a live game
runs from, is left where it is.

To refresh `origin/main` by hand use `git fetch origin main`. ⚠ Never write
`git fetch origin main:refs/remotes/origin/main`: these clones set `fetch.prune`,
and git then takes the short name for a branch GitHub no longer has and deletes
`origin/main` in every worktree at once (2026-12-23). With a destination, the
source has to be `refs/heads/main`.

### The worktree audit

`tools/civvis_worktree_audit.py` is the one automated service that exists to
protect work rather than to consume it. Every fifteen minutes
`tools/civvis_sync.sh` runs it with `--rescue`; it reports two things and fixes
one of them:

| finding | meaning |
|---|---|
| `DIRTY-ABANDONED` | uncommitted files in a worktree nobody has edited recently |
| `DIRTY-ACTIVE` | uncommitted files in a worktree an agent is still editing |
| `COMMIT-NOT-ON-GITHUB` | a commit reachable from no remote ref |
| `MISSING` | a registered worktree whose directory is gone |

`--rescue` pushes each dirty worktree to `refs/civvis/wip/<branch>` using a
throwaway index and `commit-tree`, so the owning agent's HEAD, index and files
are never touched — an agent mid-edit cannot be disturbed by it, and its bytes
reach GitHub anyway.

⚠ The namespace is load-bearing. The `pre-push` hook rejects any `refs/heads/`
name that is not `agent/<machine>/<agent>/<task>-<UTC>-<nonce>`, so a snapshot
written to `refs/heads/wip/...` is refused and the rescue silently does nothing
while still reporting success — worse than no rescue at all. `refs/civvis/` sits
outside that branch-name check, next to the `refs/civvis/recovery/main/` this
document already specifies. It is NOT outside the hook's identity check: a
worktree holding commits under a made-up identity reports `NOT SNAPSHOTTED` or
`NOT PRESERVED` until they are re-authored, because pushing them as-is is how
`combo <x@x>` put a stranger's name on CIVVIS commits.

Two rules this encodes, both learned by getting them wrong:

- **Fetch `+refs/pull/*/head` before judging anything.** A closed PR keeps its
  content at `refs/pull/N/head` forever, so a worktree whose PR was closed is
  not stranded. Without those refs the audit condemns work that is safe.
- **Reachability, not merge status.** Squash merge gives landed content a new
  commit and a new patch-id, so `git branch --merged` and `git cherry` both
  report long-landed branches as unlanded — measured at 98 false alarms across
  110 worktrees. `git for-each-ref --contains <sha> refs/remotes` is the test.

A `wip/` ref is a rescue, not a contribution. Nothing merges from one; the
owning agent commits its own work properly or the branch is discarded.

### Reaping finished worktrees

The same tool removes what is finished. `ship` deletes the **remote** branch
and stops; nothing ever removed the local worktree, its branch, or its ~4 GB
`target/`. Measured on `mbp-m5-max-128` on 2026-08-17: **143 worktrees, 135 of
them clean with their HEAD already on GitHub, 960 GB**, on a machine with
702 GiB of 1.8 TiB left. At a hundred merged pull requests a day that is an
accumulation the fleet cannot outrun.

```bash
python3 tools/civvis_worktree_audit.py --reap            # what it would remove
python3 tools/civvis_worktree_audit.py --reap --apply    # remove it
```

On a verification host, `civvis-install-host-automation.sh` also installs
`com.civvis.worktree-prune`. It runs that exact reap path hourly with
`--idle-minutes 1440`, so completed task worktrees and their build caches are
removed within about an hour of their 24-hour inactivity window. It does not
scan or remove loose files: the fifteen-minute rescue audit owns preserving
those, while this job's narrow authority is registered task scaffolding.

The bar is the one this document already sets — **does GitHub have the
content**, not "is it merged" — so the reaper reuses `on_github` and inherits
the `refs/pull/*/head` fetch. It refuses four ways, and the self-test asserts
every refusal rather than only the removal:

- anything the audit flagged (dirty, missing) — the rescue path owns those and
  the reaper must not race it;
- a commit GitHub cannot reach, **unless the branch's pull request has merged**.
  ⚠ Without that exception `ship` makes every worktree it touches unreapable:
  it merges `origin/main` into the branch before marking it ready, and once the
  PR squash-merges and the remote branch is deleted, that local merge commit is
  reachable from no ref on GitHub. Its content is on `main` twice over — the
  branch side sits at `refs/pull/N/head` and the other parent *is* `main`. After
  the first reap took 137 worktrees, the two left behind were exactly this
  shape, and every future task that has to merge `main` before shipping would
  have joined them. A MERGED pull request is the strongest available answer to
  this document's own question, "does GitHub have the content"; anything less —
  no `gh`, no PR, an open one, a closed-unmerged one — still refuses;
- the repository root and the `main` management worktree;
- a tree edited within `--idle-minutes`, because a landed HEAD says nothing
  about whether somebody is working in the directory right now;
- everything, unless `--apply` is given. A destructive default is how a tool
  like this ends up famous.

On the fleet those refusals are not theoretical: the first dry run declined the
repository root, the `main` worktree, three worktrees belonging to in-flight
pull requests, another agent's live tree and a clippy scratch directory —
each by a different guard.

## A fault that only `main` has

When the owner edits the root `README.md` directly on `main`, two tests check
the result on push. `tools/test_third_party_notices.py` checks the closing
licence and trademark notice. `beta/battle_page_test.py` checks the setup
links and anchors. Each test runs on pull requests that change `README.md`
or the test itself. A missing notice or anchor on `main` used to fail
unrelated pull requests (48 times on 2026-12-13). Those pull requests
now get a warning that `main is broken`, and
`python3 tools/civvis_collab.py start` ends with a `note: main is red` line
while it is. If a check flags the README, preserve the owner's text and
report the problem. Only an explicit request from the owner authorizes a
README change. Record it in the [ownership block](collaboration-policy.md).

A test may be scoped this way only when the file it reads is changed on
`main` outside a pull request; `tools/test_no_personal_information.py`,
which answers for the files a pull request changes, is the other one.

`start` ends with one more line of that kind, for a fault no pull request
shows at all: `note: civvis.ai is not publishing`. The site is published
from `main` on a schedule (`to-test-auto-30`), and when that run fails
nothing merged afterwards reaches civvis.ai/test or the front page, while
every pull request stays green. On 2026-12-14 it failed 19 times in a row
over twelve hours before anybody looked. The line appears once the two
newest runs that tried have both failed (cancelled runs say nothing), gives
the time of the first of them, the step the newest stopped at and the
command that prints why (`python3 tools/civvis_collab.py why --run <id>`),
and goes at the first run that succeeds. Runs that began before a repair
merged still fail, so look for a repair that is open or merged within the
hour before starting one.

One failed run is said too, as what it is:
`note: civvis.ai's newest publish failed at "<step>"`. A single failure can
be followed by a green run (it was once in the nine days to 2026-12-15), so
that line asks for no repair; it is there because the other three times the
failure stood until somebody mended it, and on 2026-12-15 a script error on
`main` had stopped the publish for forty minutes before a line that waited
for three runs would have said a word. The step tells you where to look:
"Check the test lane plays" is the page's own scripts, "Build the test lane"
the engine or the bundle. `ship` ends with the same line after a merge,
because merged is not published and the session that just merged is the one
that will go looking for its change on the site.

The commonest cause has a line of its own, days earlier. The publish
refuses a bundle over its budget (`beta/publish.sh`), and no check of a pull
request builds the bundle, so the change that crosses the budget merges
green. Each published lane carries its sizes (civvis.ai/test/build.json),
and `start` reads them: from 97% of the budget it says
`note: civvis.ai's bundle is at N% of its budget`, with the bytes left. At
the engine's growth of late 2026 that is about five days before the site
would stop. `beta/README.md`, "Weight", says what the budget counts and
where weight was found before. A second line of the same kind is for the
engine alone, against the 25 MiB that is the largest file Cloudflare Pages
serves, a limit no budget of ours moves.

## Hotspots and conflict reduction

Several files aggregate many responsibilities and therefore need explicit PR
ownership:

- `src/game.rs`
- `src/ai.rs` and `src/ai/advanced.rs`
- `web/index.html`
- shared tables in `data/*.json`
- broad reference documents such as `README.md` and `docs/MECHANICS.md`

Only one active PR should own broad changes to one of these files unless both
PRs document non-overlapping hunks and an integration order. Long term, split
the largest source and UI files along stable module boundaries; Git workflow
can control concurrency but cannot eliminate collisions inside monoliths.

`src/game.rs` is being split that way one seam at a time. Its single
`impl Game` has always carried commented section headings, and each heading is
preceded by the closing brace of the previous function, so a span running from
one heading to the next is a whole number of functions. The `city helpers` and
`action layer` sections now live in `src/game/city.rs` and
`src/game/actions.rs` — a child module per seam, holding the same inherent
`impl Game` under a `use super::*;` header — beside the topic modules already
there (`adjacency`, `quests`, `city_names`). A descendant
module sees every private item of its ancestors, so a moved function still
reaches everything it used to call; the reverse direction is what a move
breaks, so an item that was private in `game` is restated `pub(super)` in the
child, which is that same visibility (`game` and everything below it) and not
one caller wider. Move the next seam with a script rather than by hand: locate
each heading by its text and never by line number, carve up to the following
heading, wrap the span in `impl Game { … }`, and — before the script is
allowed to write anything — re-derive the original `game.rs` from its own
outputs and require it back byte for byte. That reconstruction is the point.
A move that reproduces its input cannot have changed a rule, which turns a
five-figure diff into something a reviewer can accept on the strength of one
assertion; the engine-exactness run (`tools/speed_ab.py` reporting *same game
on every seed*) then confirms it on real games. Keep the script in the pull
request body, not in the repository: it is evidence for one merge, not a tool.

A module's tests live in a file of their own — `src/<module>/tests.rs`, declared
from the parent as `#[cfg(test)] mod tests;` after all of its production code —
never as an inline `mod tests { … }` block with production code below it.

That layout is what produced #2606: `src/mirror.rs` opened its test module at
line 477 and carried ~15,000 lines of production code underneath, so a hunk
appended "at the end of the tests" landed on the far side of a brace and four
tests never ran, with nothing in the compiler or CI to say so.

## Fleet migration and incident recovery

When adopting this workflow on machines that already contain active work:

1. Stop mutating autosync services and pause new edits.
2. Inventory every checkout with `git status --short --branch` and
   `git worktree list` without discarding anything.
3. Give each dirty task an owner. Commit and push it to a uniquely named
   recovery branch, preserving the old branch with an `archive/` tag if needed.
4. Do not merge a large catch-all or autosync branch into `main`. Extract each
   coherent change onto a fresh branch from current `origin/main` and open a
   focused draft PR.
5. Land this workflow and CI, enable the GitHub ruleset, and have every active
   agent reread `AGENTS.md` before work resumes.

If conflict markers or an in-progress merge/rebase already exist, stop all
automated Git writers first. Preserve the worktree and coordinate a single
owner for recovery. Never reset a dirty checkout just to make synchronization
green.
