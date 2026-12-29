# Continuous batch operations

How to drive the standard-screen tournament that runs on a fleet machine under
launchd, from any shell or agent session, without touching its state by hand.
The tool is `tools/continuous_batch_scheduler.py`; every command below takes
`--state-dir <root>` (for example
`~/civvis-runs/2026-09-01-standard-10000-games-20jobs-r3`).

## What is running

- A launchd service (`com.civvis.gene-screen.standard-*`) runs
  `continuous_batch_scheduler.py run --state-dir <root> --repo <checkout>
  --goal-games N --jobs J --no-publish ...`. It pins a detached `origin/main`
  source under `<root>/sources/<commit>/`, builds one release binary, reserves a
  seed window, and appends one `kind: game` row per seat of each finished game
  to `<root>/batches/<id>/rows-continuous.jsonl`.
- Since 2026-12-29 a new batch deals 70% of its games the ten-seat CPL table
  and 30% the standard six-seat one (`--table-mix`, below; *Two tables* in
  `docs/GENE_SCREEN.md`). Either way it is CIVVIS seats against each other at
  Prince, with no Firaxis-level rival at the table. That is what every published column
  measures, and it is not the live seat's Deity table. `docs/GENE_SCREEN.md`,
  "What the screen measures", says why the batch does not play the live
  arrangement yet.
- `<root>/scheduler-state.json` is the only truth about phase, reservations,
  deadline and publication. `<root>/logs/scheduler.log` gets one line per
  lifecycle event (`segment_started`, `cut_request_adopted`, `frozen_deadline`,
  `awaiting_publication`, `published`, `rotated`).
- Never count games with `wc -l` on the rows file (six or ten rows per game
  plus headers). Use `status`.

## The four commands

| Need | Command | Notes |
| --- | --- | --- |
| Progress | `status` (add `--json` for one machine-readable object) | Read-only. Works while the service holds the lock. Shows games, remaining, games/hour and boundary ETA (once a segment started under this tool version; while the daemon runs, at its pace over the last 30 minutes, with the segment's average beside it, so an hour the games spent held back no longer pushes the ETA out by hours), whether the daemon is running, and any pending cut request. |
| Refresh the table before the boundary | `cut` (`--in MINUTES` or `--at 2026-09-01T18:00:00Z`, default now, `--note` optional) | Writes `<root>/cut-request.json` with the current batch ID. The running daemon adopts it within a second, stops the games at the requested time, snapshots the validated prefix into `rows-deadline-cutoff.jsonl`, runs the analyzer, and exits `awaiting_publication` (with `--no-publish`). If the batch rotates or seals its cutoff before adoption, the daemon files the request and reason in `cut-request.rejected-*.json`. The successor keeps running. |
| Publish a frozen batch | `publish --repo <checkout> --goal-games N --machine <id> --publisher-agent <agent>` | One publication pass: claims a fleet task, regenerates the table, counts the seats' plans for the site's Civ AI Interpretability page (a failure there leaves the page's file as it is and stops nothing), validates, commits, opens the PR, arms auto-merge and waits. Beside running games the Rust suite is left to the gate, which runs it on the merged tree before the merge; a serial daemon, whose games are stopped, runs it here first. Only valid in phase `frozen`. Re-run it if it stops early; every stage is idempotent. |
| Start the next batch | restart the service: `launchctl kickstart -k gui/$(id -u)/<label>` | The service loads the same arguments, sees `published`, rotates onto the merge commit and starts the next batch at the original goal. |

Pass the same `--goal-games` the service uses. A cut deadline is persisted by
the daemon itself, so the unchanged service arguments keep loading the frozen
state; no `--deadline-at` is ever needed for a cut.

## Timeline of one refresh (observed 2026-09-01)

1. `cut` → adopted within 1 s → games stopped, prefix frozen, analysis written
   in about a minute.
2. `publish` → PR open in about a minute; CI plus auto-merge took 35–40 minutes.
3. `kickstart` → new batch running on the merge commit within two minutes
   (release build is cached per commit).

## Keeping the cores busy through a publication (`run --overlap-publication`)

Without the flag the boundary is serial: analysis, then the publication PR's
CI and merge, then the next pinned build, and only then the next game. On
mbp-m4-max-128-1 (2026-12-10) a 10,000-game batch played for 5.5 h and its
boundary left every core idle for over an hour; a failed CI run makes that
gap unbounded (#6809 was blocked from 2026-12-07).

With `--overlap-publication`, once the batch reaches its boundary, the daemon:

1. moves `batches/<batch>/` (rows and logs) into
   `publishing/<batch>/batches/<batch>/` and writes `publishing/<batch>/scheduler-state.json`
   with that batch as its current batch, counted and with its completion time
   captured. History records the batch, with its counts, at publication stage
   `handed_off`. A batch with a deadline (`cut`, `--deadline-at`) is analysed
   in place first, as before, and handed off frozen;
2. starts the next batch at once, on `origin/main` as it stands. Its games
   play the deployment genome of one update earlier than a serial run's would;
3. finishes the handed-off batch in the background (its own session, log in
   `publishing/<batch>/logs/publication.log`) with the scheduler's own
   commands: `run --stop-after-publish --jobs 1 --state-dir publishing/<batch>`
   analyses it (about 9 minutes at 10,000 games, on one core, beside the
   new games) and publishes it. A frozen batch or a publication retry gets
   `publish --no-speculative-build --state-dir publishing/<batch>`.
   Neither child plays games or builds a successor. The parent prepares
   the binary for the next batch in its own state directory.
   Only the head of the queue publishes; the next handed-off batch waits
   for that merge, so two publications never regenerate the table at once.

   Two machines still can. Whichever publication lands second meets a conflict
   in every generated file, so the publisher takes main's copies, rotates its
   own report into them, checks the ledger, pushes and ships again (up to five
   times in a row, then the usual 30-minute retry). A conflict in any other
   file is left open in the publication worktree for a person.
   One that stops short of its merge is started again every 30 minutes (each
   stage is idempotent). One whose phase is `blocked` waits for you.
4. When the child state says `published`, the merge (PR number and all) is
   copied into the parent's history and the queue moves on.

The next batch's binary is built before the boundary, too, because an
overlapped batch is pinned before the previous merge anyway. When the live
segment's own pace puts the boundary within the lead, the daemon starts one
`prebuild --state-dir <root>` for it, in the background at `nice 10` (log in
`<root>/logs/prebuild.log`). The lead is an hour until a boundary says
otherwise: one that had to wait for its prebuild lengthens the next lead by
three times the wait, up to three hours, and one that found it ready long
before shortens it (`<root>/prebuild-lead.json`). One that ends with nothing
ready, because `main` did not compile for example, is started again ten
minutes after its start. A prebuild still running 25
minutes before the boundary is lifted out of the background while the games
play on (macOS), because it costs them about one core then and all of them at
the boundary. The prebuild fetches `origin/main`, builds and trains the
profile-guided binary under `sources/<commit>/` exactly as the boundary would,
and records it in `<root>/next-source.json`. At the boundary the new batch
adopts that record once, after checking it: under six hours old, binary
hash unchanged, worktree still clean at its commit. Anything else, and the
boundary builds its own as before, saying why. A prebuild still running at
the boundary is waited for (up to an hour) rather than built twice. A run
without the flag never adopts one: a serial batch pins `origin/main` as the
boundary finds it, the previous table included.

`status` prints one `handed off:` line per queued batch: its stage
(`awaiting analysis` before the analysis), PR and whether its publisher is
running. A hand-off interrupted by a crash is finished on the next tick from
the counts in `publishing/<batch>/scheduler-state.json`, before anything
counts the (possibly already moved) rows again. `--no-publish` hands off without starting
anything; publish each one yourself with the command in step 3. A daemon
restarted without the flag still drains a queue it left behind.

## Starting a brand-new run

Only when a new state directory is wanted (new goal, new jobs count, new naming).
Copy the newest `com.civvis.gene-screen.standard-*.plist` in
`~/Library/LaunchAgents`, change the label, state dir, log paths and
`--seed-floor` (any value at or above the previous run's `next_seed` shown by
`status`), then `launchctl bootstrap gui/$(id -u) <plist>`. Otherwise reuse the
running state directory: rotation is what it is for.

## Sharing the machine

A host that also runs a live Civilization VI seat, builds or interactive work
should not give the tournament 85% of its cores. Three `run` options bound it:

| Option | Effect |
| --- | --- |
| `--victory-mask MASK` | The victories each game of a new batch closes, as `gene_screen` reads them. The default is the cycle in `GENE_SCREEN.md`, `cycle:none,diplomatic,diplomatic+religious`; `none` leaves every lane open. Settled when the batch's first segment starts and kept for the batch, since one batch is one header; `status` prints it. Until 2026-12-22 the launching host had to pass it, and three batches were launched without. |
| `--table-mix MIX` | The tables a new batch's games are dealt between, as `gene_screen` reads them. The default is `cpl:70,standard:30`; `none` plays the standard table alone, `cpl:100` the CPL one alone. Settled and kept like the mask, and `status` prints it. A batch already begun, or one whose pinned source is older than the flag, plays standard games to its end. A mixed batch of the same size is about @X@ times the work, so its boundary comes that much later. |
| `--cpu-share PERCENT` | Game workers = floor(PERCENT% of logical cores), never above the 85% cap; an alternative to `--jobs`. The pinned release build uses the same worker count as its `cargo --jobs`. |
| `--machine-cpu-ceiling PERCENT` | A governor thread measures the WHOLE host's CPU (`host_statistics` on macOS, `/proc/stat` on Linux) every two seconds and gives the owned games what is left under PERCENT. **Whole workers:** a segment played by several one-thread `gene_screen` processes runs that many of them and stops the others outright (SIGSTOP to the process, never to the group), so a running worker keeps its core, its cache and its clock speed. A cut is the whole overshoot in one window; room is retaken one worker a window, and only when a whole core is free. (`GOVERNOR_PEAK_SECONDS` can measure that room against the busiest the rest of the host has been over a longer stretch; it is 0, the window just ended, because thirty seconds left the games 0-1 workers beside a live game on a host that averaged 40% busy: the game bursts on every turn. The reading's `rest_peak_cores` is that figure.) And only while the running workers are fed: if they received fewer cores than there are of them, none is added, and workers queued more than one deep are stopped (table below). A governor that takes over a running segment starts from no workers and adds one a window. Stopped and running workers trade places every two minutes by CPU time, so every worker's seed window ends at about the same time. A worker another controller parked in darwin-background is stopped, and lifted out of that band when it resumes. **Slices:** a segment that is one process (the stock `--jobs N` segment) is paused with SIGSTOP/SIGCONT, in half-second slices, for as much of the next window as keeps the host at or under PERCENT; headroom is retaken half the way per window. There the games' demand is never taken below their worker count: a low-priority worker resumed on a saturated host is barely scheduled, and a duty sized from that starved reading would let every worker in as soon as the other work paused. Nor is it taken above the worker count plus one core, and a window counts the run the games really got (this thread wakes late on a saturated host): an uncapped mis-timed reading once latched seven workers at a 0.02-0.08 duty for six days (`mbp-m5-max-128`, 2026-10-09..15, demand 144.6 cores on 18). Either way it governs a re-adopted segment after a daemon restart too, resumes the group on release, on segment exit and on SIGTERM, and never pauses when it cannot measure. |
| `--machine-load-ceiling LOAD` | With one-thread workers: no worker is added within 1 of this one-minute load average, and one is stopped a window at or over it. The average answers over a minute, so the governor steers on where it is heading: the load now, plus the workers running now, less the workers it ran on average over the last minute (the reading's `load_projected`). A load average counts every runnable thread, running or queued, and it is the number other work on a shared host is steered by; CPU does not show it (measured below). `--beside NAME=PERCENT/LOAD` and `--beside-script PATH=PERCENT/LOAD` give a tighter load ceiling while that work is up; the lowest that applies wins. The progress line reads `load=NOW/CEILING`. A sliced one-process segment is not governed by it. |
| `--beside NAME=PERCENT` | While a process with exactly that executable name runs (as `pgrep -x`), the ceiling is PERCENT instead. Repeatable; the lowest that applies wins, and none can raise the ceiling. For work that needs free cores rather than a share: a live Civilization VI game (`Civ6_Exe_Child`), a compiler (`rustc`). The progress line then reads `ceiling=…%(NAME)`. |
| `--beside-script PATH=PERCENT` | The same for a script: the ceiling is PERCENT while PATH is a whole word of any process's command line (one more `ps` a window). That holds while the script runs and also while it only waits its turn, which is the point: a job queued behind a load gate burns no CPU, so no reading of the host's load would ever make room for it. On `mbp-m5-max-128` every other session's build, test run and simulation goes through `~/civvis-score-tools/heavy.sh`, which admits a job only while the one-minute load is under 14; a tournament holding the host at 80% keeps that load above 14 by itself. |
| `--beside-linger SECONDS` | How long a `--beside` or `--beside-script` ceiling holds after the work was last seen (default 300). Work that needs free cores stops and starts again: Civilization VI quits and relaunches between two games, a build pauses between two crates. Without it the games took the room back inside the gap, a worker every two seconds, and the next game booted into a saturated host (measured below). |
| `--pause-on-battery` | Pause the games (duty 0) while the host draws from its battery, or is plugged in but still discharging because the adapter cannot keep up (`pmset -g ps`, re-read every 10 s; unknown elsewhere, which never pauses). Logs each transition and marks the progress line `PAUSED_ON_BATTERY`. Turns the governor on at a 100% ceiling when no ceiling is given. Measured why on 2026-09-30: `mbp-m5-max-128` ran on battery from 82% to 1% in one hour under the host's whole load, hibernated for two hours, and took a live Civilization VI game down with it. |
| `--progress-minutes N` | One `progress` line every N minutes (default 5) in the service log: this batch's games and seats against the boundary, the totals over every batch the state directory has served, the rate and ETA, and the governor's last reading. |

`status` prints the governor's last reading (`cpu governor: host …% of ceiling
…%`) while the daemon runs, and `status --json` carries it as `governor` beside
`all_batches_games` / `all_batches_seats`.

Pausing cannot favour one genome over another: what is stopped is chosen by
the host's load and a worker's CPU time, never by what it is playing. It does
not change a game's result either: games are seeded and have no wall-clock
rule. It does stretch wall-clock time, and under whole workers it stretches
one game a great deal and its neighbour not at all, so a wall-clock time-cost
column gets noisier.

Why whole workers: a running worker keeps its core and its cache for
minutes instead of half a second, the launcher is never paused with the
games, and the host's load follows a count that changes slowly.

⚠ **Whole workers did not make a CPU second on that host worth more, and the
first reading of why was wrong.** Nine sliced workers spent 350 ms of CPU a
game turn (429 games, build `a57ffc68c6`, 2026-11-22) where the same binary
spends 243 ms with eighteen workers flat out from a terminal. Slicing was
blamed. The first games under whole workers read the same 350-390 ms. What
it is: **the launchd job's `ProcessType`.** One full game (seed
20261009638634, the same build, Nice 15, the same minute) as a LaunchAgent:

| `ProcessType` | CPU a turn | Clock | IPC | Wall |
| --- | ---: | ---: | ---: | ---: |
| `Standard` (what the tournament service runs as) | 377 ms | 2.58 GHz | 2.64 | 82 s |
| `Interactive` | 243 ms | 3.21 GHz | 3.28 | 45 s |

From a terminal, plain or Nice 15, the game reads 237 ms. A `Standard`
agent's threads are kept on the lower cluster at a low clock: the tournament
is already "efficiency core work", and pays 1.55 times the CPU seconds for
it. `Interactive` would return that, with the workers then on the Super
cores at full clock beside whatever else wants them (Nice 15 still puts any
ordinary thread ahead). Which to use depends on whether the host plays live
games; see the launch rule below. A class is fixed when a thread
is created, so changing it takes a new segment.

**What that class is given, and why the governor reads it.** The same host,
the same day, cores received by the running workers (the service's progress
lines, `games_cores` against `workers=`):

| Running workers | 1 | 2 | 4 | 5 | 6 | 14 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Cores they received | 1.2 | 2.1 | 4.1 | 5.0 | 5.4 | 4.7 |

About five cores, however many workers ask. The host read 55% busy at the
time, with cores idle, so by CPU alone there was room under any ceiling above
60%; the workers the governor added did not run, they queued, and a queued
thread is what a load average counts. That is the whole of the 26-40 load
measured below at a 70% ceiling. The governor now adds a worker only while
the running ones are each getting a core. On this host a ceiling above about
60% therefore changes little while the service is a `Standard` job: what
would use the room is `ProcessType Interactive`.

**Why a load ceiling as well, on that host.** With the workers fed and the
live-game ceiling at its old 60%, the governor ran six or seven workers where
the sliced one had averaged two or three, and for twelve minutes on
2026-11-23 (02:00Z) the one-minute load read a median of 18.1 and a maximum
of 23.4 on a host 45-58% busy. The heavy-job queue admits a job only under
14: one queued at 02:02 waited about five minutes. And the games were no
further on for it: 151 games an hour at 448 ms of CPU a turn on 3.7 cores,
where the half hour before at three workers had read 159 an hour at 364 ms on
3.1. Past what the class feeds well, a worker adds load and nothing else.
The service now runs `--machine-load-ceiling 15` and
`--beside-script …/heavy.sh=55/13`.

⚠ Probing this on that host: `~/bin/civvis-cpu-headroom` parks any process
whose path holds `/target/` or `gene_screen` when under 20% of the host is
idle beside a live game. Three probes parked together read an identical 406
ms a turn at 2.32 GHz. Probe with a copy of the binary under another name.

**On a host that plays no live games, launch it as `Interactive` with `Nice`
15.** Measured 2026-12-17 on an 18-core host with live games halted, same
batch and source, beside a second screen of ten workers: 775 games an hour as
`Standard` with 14 workers, 6,800 as `Interactive` with 14 and 6,100 with
eight. A plain spin loop, eight threads at Nice 10, got 34% of a core each as
`Standard` and 98% as `Interactive` or from a shell. The starved threads stay
runnable, so they also push the load average over `--machine-load-ceiling`
and the governor pauses the games on top. `host_cpu` near 50% with
`games_cores` under 3 in the progress lines is the sign of it. An
`Interactive` tournament takes cores from any `Standard` one beside it (that
second screen lost a third of its rate or more), so give both the same class.

To change a running service: edit the plist, `launchctl bootout` it, SIGTERM
the game process, `launchctl bootstrap` it. The batch continues on fresh
seeds and loses only the games in progress.

Beside live games, launch it as `ProcessType` `Standard` with a positive `Nice`
(15 on `mbp-m5-max-128`), **not** `Background`. Measured 2026-09-30 on that
host (18 logical cores: 6 Super + 12 Performance): under `Background` every
game worker ran at scheduler priority 4 on the lower cluster only, and nine
workers got at most 2.5 cores while the host was 70% busy with five cores idle.
The same nine workers at `Standard` + Nice 15 (priority 20) burn 9.4–9.7 cores
whenever the governor lets them run; Nice keeps them behind other work, and the
ceiling keeps the host's total down. A thread's QoS is fixed when it is
created, so `taskpolicy -B -p <pid>` does not rescue a running segment:
changing the class takes a new segment (stop the game group, restart the
service; its unplayed seeds are retired, never replayed).

**Beside a live Civilization VI seat, choose `Background` anyway.** The live
game is the one workload on the host that fails rather than slows under load
(it froze in "PLEASE WAIT" three times at load 23–30 on 2026-09-30, and its
screenshot/OCR path is already documented to fail silently under load), so the
live lane asked for the lowest class and got it: `ProcessType` `Background` +
`Nice` 19 in the plist. Here the trade goes the other way: a slower tournament
beats a lost live game. The opposite direction does work in place:
`taskpolicy -b -p <pid>` moves a RUNNING game process to darwin background
(its workers went from priority 20 to 4 at once), and `renice -n 19 -g <pgid>`
lowers it too (on macOS `-n` is an increment, capped at 20). Do not pause the
tournament with `kill -STOP`: the governor resumes what it does not hold.

Do not pin the workers to the lower cluster with a QoS clamp to make them
"efficiency core work". Measured 2026-11-22 on that host, one 90-turn game,
three runs each: plain or Nice 15, 4.3-5.8 s at 3.8-4.3 GHz; `taskpolicy -c
utility`, 9.7-11.7 s at 2.8-3.1 GHz; `taskpolicy -c background` or `-b`,
19-36 s. The lower cluster under a clamp runs this workload at under half
speed. At the default class the same cores cost far less: eighteen workers
flat out, twelve of them necessarily on the lower cluster, spent 243 ms of CPU
a turn against about 200 ms for one worker alone. Nice already puts any
ordinary thread ahead of a worker.

Example (same host): `--cpu-share 80 --machine-cpu-ceiling 80
--machine-load-ceiling 15 --beside Civ6_Exe_Child=70 --beside-script
/Users/…/civvis-score-tools/heavy.sh=55/13` gives fourteen one-thread workers,
runs as many as keep the host at 80%, stands back to 70% while a live game is
up (and for five minutes after it was last seen) and to 55% while any heavy
job runs or waits. That host itself runs `Civ6_Exe_Child=60`; see the
warning below. The 55 is not arbitrary on
that host. The heavy gate opens under a load of 14, about 60% of eighteen
cores with what else is runnable. And `~/bin/civvis-cpu-headroom` parks batch
work and compilers when under 20% of the host is idle beside a live game and
lifts them only above 40%, so a tournament that refilled the host past 60%
would hold a parked compiler down.

⚠ **Beside a live game, 60% on that host, and the reason is measured.** On
2026-11-23 the live-game ceiling was raised to 70% for ten minutes. At
01:00Z Civilization VI quit and relaunched between two games; in the twenty
seconds no `Civ6_Exe_Child` existed the governor went for the 80% base
ceiling, and the next game booted into a one-minute load of 40 (eighteen
cores; rival turns on this host have hung at 16). With the game back the
load stayed at 26-35 under the 70% ceiling for three minutes and fell to
13.6 within a hundred seconds of putting 60% back. Two things changed after
that, `--beside-linger` and the thirty-second peak. A second try at 70% with
both (the peak has since been switched off), at 01:43Z, met another game start and a daemon restart that let all
fourteen workers run for a window: the load passed 23 inside a minute and a
watchdog put 60% back. The cause was the queue described above, not the
ceiling. Raise it only while watching the game's turn times.

⚠ Do not name the compiler itself (`--beside rustc=55`) on a host where other
sessions compile most of the day. Tried on that host on 2026-11-22: the rest
of the host alone was 57-99% busy, so under a 55% ceiling no worker ran at
all, where the old sliced governor had been giving the games two to three
cores. The heavy script is the better name: it marks the work that is queued
as well as the work that is running, and nothing else.

## Do not

- Do not SIGINT or kill the daemon to stop a batch. Use `cut`; the kill path
  burns the reserved seed window and leaves no deadline record.
- Do not edit `scheduler-state.json` by hand.
- Do not delete `cut-request*.json` files; they are the audit trail.
- Do not start a second `run` against a live state directory; the lock refuses it.
- Do not move or delete `publishing/<batch>/` while it is in the parent's
  queue; it is the only copy of that batch's rows.
- Do not edit `next-source.json`; delete it to make the next boundary build
  its own source.

## Upgrading the tool under a live run

`launchctl kickstart -k gui/$(id -u)/<label>` restarts only the daemon. The
game process runs in its own session, so it survives; the new daemon reads the
live reservation, sees its PID alive and re-adopts it (`active_segment`). Pull
the checkout named by the service's `--repo` first, then kickstart. `cut` and
the rate/ETA in `status` need the daemon (and, for the ETA, the segment) to
have started under the new code.
