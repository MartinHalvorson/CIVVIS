# A verification host, from the tracked tree

The live Civ VI verification lane — a Mac that plays the deployment genome
against Firaxis's game, indefinitely, on every fresh `origin/main` — is mostly
tracked here already: `tools/ops/civvis-game-supervisor.sh` runs the cycle,
`civvis-interactive-host.sh` owns it, `civvis-ladder-terminal-launcher.sh`
hosts it in Terminal, `ladder_watchdog.py` restarts it, and
`civvis_collab.py bootstrap` installs those as launchd services.

What was **not** tracked until 2026-08-28 was the layer the operator actually
touches: the switch that turns the lanes on and off, the wrapper that pins
every game to the operator's policy, the retention jobs that keep the disk
alive, and the launchd agents that run them. They lived in one machine's
home directory (`~/bin/civvis-games`, `~/civvis-verified-head-launcher.zsh`,
`~/.local/bin/civvis_run_prune.sh`, two hand-written plists and a block of
`export`s in `~/.zprofile`), named that machine's home directory outright, and
had never been seen by a CI run. This page is how any Mac gets the same loop.

## The pieces

| tracked file | installed as | job |
| --- | --- | --- |
| `tools/ops/civvis-games.sh` | `~/bin/civvis-games` (symlink) | `on` / `retire` / `off` / `status` / `wins` / `ensure` — the lane switch and explicit verification authorization |
| `tools/ops/civvis-verified-head-launcher.sh` | `~/civvis-verification-launch.command` (symlink) | the entry point every start goes through: fresh `origin/main`, deployment genome, this host's policy, nothing inherited from the window |
| `tools/ops/civvis-run-prune.sh` | — | removes every run directory older than 24 h; never the ledgers or an open run |
| `tools/ops/civvis-worktree-prune.sh` | — | removes only clean, inactive task worktrees after 24 h, and only when GitHub already has their content |
| `deploy/com.civvis.keepplaying.plist` | `~/Library/LaunchAgents/…` | `civvis-games ensure` every 5 min |
| `deploy/com.civvis.run-prune.plist` | `~/Library/LaunchAgents/…` | `civvis-run-prune.sh` hourly |
| `deploy/com.civvis.worktree-prune.plist` | `~/Library/LaunchAgents/…` | `civvis-worktree-prune.sh` hourly |
| `tools/ops/civvis_cache_prune.py` | `com.civvis.cache-prune`, by `civvis_collab.py bootstrap` | deletes build folders idle for 48 h, every 2 h |
| `tools/ops/civvis_video_prune.py` | `com.civvis.video-prune`, by its own `--install` | deletes recordings 3 days after their video passed its checks, and idle working copies, every 6 h |
| `tools/ops/civvis_trash_prune.py` | `com.civvis.trash-prune`, by its own `--install` | deletes what has been in the Trash for two days, every hour; macOS asks once whether it may control Finder |
| `tools/ops/win_clips.py` | — (started by the ladder's Terminal host) | records the games `~/.civvis-win-clips` asks for and saves the wins to the Desktop as 4K YouTube masters (`win_clip_master.py`); see [Keeping the wins](#keeping-the-wins) |
| `tools/ops/civvis-install-host-automation.sh` | — | wires all of the above, idempotently |

Symlinks, never copies: a home copy of a tracked script is exactly what
`tools/test_ops_portability.py` exists to stop, because a fix landed in
`tools/ops/` then reaches a file nothing runs.

A file named `KEEP` protects its folder from the run, cache and video jobs, and
`git worktree lock` protects a task checkout.

On a Mac that plays no ladder, `civvis-install-host-automation.sh --clean-up-only`
installs the run and worktree jobs alone. All five run from the checkout that holds
`main`, so they are as current as that checkout: `civvis_collab.py refresh` says when
it stands still and why.

## Install on a new Mac

1. **The game.** Steam, Civilization VI with the expansions the ladder plays,
   and the Terminal grants the harness needs (Screen Recording, Accessibility,
   App Management — `docs/CIV6_COMPUTER_CONTROL.md`). The loop must start
   *through Terminal*; launchd cannot install the control mod
   (`tools/ops/ladder_watchdog.py` explains why).
2. **Two trees.** One clone whose `main` branch the freshness service keeps
   current (the tree you run the installer from), and one tree the games run
   in — the supervisor `git checkout --detach origin/main`s it every cycle, so
   it cannot be the worktree holding `main`. A second clone or a detached
   worktree of the first is fine. The filter leaves the run logs (41 GB on
   2026-12-25) on GitHub until something asks for one.

   ```bash
   git clone --filter=blob:none https://civvis.ai/github.git ~/civvis-main
   git -C ~/civvis-main worktree add --detach ~/CIVVIS origin/main
   ```
3. **The managed services.** `python3 ~/civvis-main/tools/civvis_collab.py
   bootstrap` installs the ladder keeper, the memory guard and, where the host
   serves it, the exhibition — see `docs/SPECTATOR_DEPLOY.md`.
4. **This layer.**

   ```bash
   ~/civvis-main/tools/ops/civvis-install-host-automation.sh --head-repo ~/CIVVIS
   ```

   It links `~/bin/civvis-games` and `~/civvis-verification-launch.command`
   to the tracked scripts, renders and loads the three launchd agents, writes
   `~/.civvis-verification-policy` once (seeded from any `CIVVIS_*` exports in
   the shell you ran it from, so a `.zprofile`-style setup migrates itself),
   and re-renders the keeper so a recovery starts the wrapper rather than the
   stock launcher. `--dry-run` shows the plan; rerun it after every pull that
   touches these files (the symlinks make that a no-op for the scripts).
5. **Policy, pin, on.**

   ```bash
   $EDITOR ~/.civvis-verification-policy     # the rung, at least
   printf 'head\n' > ~/.civvis-play-pin       # games track origin/main
   civvis-games on
   tail -f ~/Library/Logs/civvis-ladder.log
   ```

## The policy file

`~/.civvis-verification-policy` is the only place a host's verification policy
lives. `KEY=VALUE` lines, `#` comments, and only these keys are honoured —
anything else is logged and ignored, an invalid value refuses the launch (and
says so in `civvis-ladder.log`, because the Terminal window is not a log):

```
CIVVIS_HEAD_REPO=/Users/you/CIVVIS      # the game tree; default: the wrapper's own tree
CIVVIS_DIFFICULTY=DIFFICULTY_KING       # absent: the read-only ladder policy picks the rung
#CIVVIS_VICTORY=                        # a victory lane, if the operator wants one
#CIVVIS_PLAY_ATTEMPTS=1                 # games per cycle; 1 = every game builds a fresh origin/main
#CIVVIS_RESTART_BELOW_LEADER_RATIO=     # absent: the harness default (0.60 after t150); 0 plays every game out
#CIVVIS_CHEAT_LEVEL=                    # AI bonuses for the CIVVIS seat, 1-6 or match; such games are off the record
#CIVVIS_PLAY_TIMEOUT=10800              # seconds per game
#CIVVIS_PLAY_TIMEOUT_CEILING=14400
```

The wrapper unsets every other `CIVVIS_*` variable that would change what the
seat plays — a labelled experiment, a retired strategy, an alternate host, an
old restart policy — before it hands over. Change the file, then restart the
chain at a boundary (`civvis-games off` … `civvis-games on`); the environment is
fixed at process start, so an edit alone reaches nothing.

Forced genome arms are a different file, read per batch in this order: the
path in `CIVVIS_WITH_FILE`; else `~/.civvis-live-force-on` when it exists and
is non-empty (a LOCAL OVERRIDE, logged as one in `supervisor.log` every batch
it wins); else `deploy/live-force-on.txt` in the tree being built -- the
versioned list every seat on `main` plays. Empty the local file, or delete
it, to track the repository again; to play the stock genome on a seat whose
tree carries a repo list, set `CIVVIS_WITH_FILE=/dev/null`. The revision pin
is another file (`~/.civvis-play-pin`, read per cycle); `civvis-games status`
reports the repo list, flags a local override that differs from it, and shows
the pin beside the revision the next batch will build.

The ladder's deal and vote switches travel with the tree the same way. The
climb reads `CIVVIS_DEAL_SESSIONS` and its on/off switches
(`CIVVIS_DEAL_ASK_ON_TICK`, `CIVVIS_DV_JOIN_CAST`, `CIVVIS_WC_JOIN_CAST`, …;
`policy_switch` in `tools/civ6_civvis_climb.py`) at every game from its
environment, then `~/.civvis-verification-policy`, then
`deploy/live-policy.txt` in the tree being played. So a host whose policy file
names none of them plays the fleet's; to turn one off on a host, name it there
(`CIVVIS_WC_JOIN_CAST=0`, `CIVVIS_DEAL_SESSIONS=off`). Before 2026-12-11 they
were in each host's policy file only, and a host set up from this page opened
no deal session and cast no Diplomatic-victory vote (0 wins in 28 Lv 8
six-player games, 10 eliminations). What a game played is in its run: the
`loaded` event's `dv_*` / `wc_*` fields, the summary's `mod_arms` and
`deals.sessions_opened`.

## Day to day

```
civvis-games status     the switch, the services, the entry point, what will build, what is playing, recent wins
civvis-games on         clear any live pause and halt, record intent=running, start the chain through Terminal, reset the pin to head
civvis-games retire     request Civ VI's native Retire action for exactly one active, already-playing harness; record operator_retired and keep the lane on for its replacement
civvis-games off        halt AND tear the live chain down, youngest first (TERM only on the Civ VI core)
civvis-games wins 20    the last twenty live-game wins from the ladder ledger
```

`ensure` is what `com.civvis.keepplaying` runs: it recovers a missing chain only
while the intent file says `running` and no explicit halt is present. It never
clears a halt or turns a missing intent into permission; only `civvis-games on`
records `running` and clears the halt. `off` writes `stopped`, so nothing
restarts until the operator says `on`. A raw `gamelock.py --resume` clears only
the low-level halt and does not authorize or start verification. To end just the
current game while continuing the indefinite lane, use `retire`, not `off`: it refuses setup/no-turn and
ambiguous harnesses, asks the installed control mod to invoke Civilization
VI's native Retire action, waits for its `retired` acknowledgement, and leaves
a durable request/status/result sidecar in that run.

An explicit `on` also lifts the page's saved live-pause request, including when
a harness is already running. It does not restart that harness or pretend the
game has acknowledged the resume: `status` displays both `requested` and `held`
from the live-pause protocol, along with the reported turn. A request that cannot
be cleared makes `on` fail before clearing a halt or authorizing recovery.
Automatic `ensure` never lifts an operator's pause. If the request is clear but
no new turns arrive, inspect the actual game window and harness log before
calling the lane healthy; a stale harness can remain after Civ VI returns to
the main menu.

Game-mode verification locates each visible gold checkbox outline near its
calibrated setup position before reading or clicking the interior. A small
window-scale drift must not turn an empty box's bright border into a checkmark.
An unreadable outline still refuses setup; the in-game mode readback remains
mandatory. `tools/fixtures/game_modes_scaled.png` preserves the checkbox-only
crop from the 2026-10-24 recovery: all eight boxes are empty, while the old fixed
coordinates read all eight as selected.

## Keeping the wins

A verification host keeps no film of its games unless it is asked to. Ask with
a rule file, `~/.civvis-win-clips`:

```
LEVELS=8
SKIP_VICTORIES=diplomatic
```

That is the operator's rule of 2026-12-11, "save lv 8 non-diplo wins to
desktop": every level-8 (Deity) game is recorded, and a win by any victory but
a Diplomatic one is saved as `~/Desktop/lv 8 Spain Science 2026-12-12.mp4`,
with a `.txt` beside it holding a YouTube title and description. A loss, a
skipped victory and a game that ended with no result are deleted as soon as
the game is over.

What is saved is a YouTube master, not the recording (operator, 2026-12-12:
"are you saving youtube quality win videos to desktop?"). The recording is of
the screen: it holds the Civ VI window's title bar and the browser's tabs and
address bar, it is 3456x1084 H.264, and it runs on after the game is closed.
`tools/ops/win_clip_master.py` makes the master from it with the renderer every
CIVVIS film uses (`tools/recording/youtube_master.swift`):

- 3840x2160, 60 fps, HEVC, `.mp4` with its index first.
- Only the two pictures: the game without its title bar, and the mirror's page
  without the browser. Where they are is measured when the recording starts
  (the game's window from System Events, the page from Chrome's own view
  tree) and written beside the recording.
- The title band above them and, below, the turn-by-turn scoreboard and
  call-outs of `tools/recording/civvis_video_story.py`.
- Real time and every turn. It opens during turn 1, where the mirror's page
  turns from the game before to this one (about a second after the `seat`
  record; until then the screen shows Civ VI's loading screen and the last
  game's result), and ends where the harness journals
  `victory_presentation_complete`, the end of the victory film. The
  scoreboard opens on the turn under way and closes on the victory, also
  when the game is won in the change of turn.
- A game reloaded as `<tag>-contN` is one master: its recordings are joined
  and what lies between the runs is cut.
- The master is checked for its size, frame rate, codec and length before it
  is called one.

A master takes about as long to make as the game took to play. It is made
below the live game's priority, one win at a time, while the next games are
played and recorded. The two programs are built from their source with
`swiftc` (Command Line Tools) the first time they are needed.

If no master can be made in two attempts, the recording itself is saved to the
Desktop as `.mov`, and its `.txt` says it is not a master and why. A win is
never lost to a renderer.

- `LEVELS` is a list of levels from 1 (Settler) to 8 (Deity), or `all`.
  `SKIP_VICTORIES` is a list from `science`, `culture`, `domination`,
  `religious`, `diplomatic` and `score`, or `none`. Both must be there. A file
  that cannot be read as written records nothing, and `civvis-games status`
  says why on its `win clips:` line: a typo must not become every game
  recorded, or the skipped victory kept.
- `AREA` is optional: `row` (the default) films the game's window and what is
  beside it at the same height, which is where the mirror's Chrome window is
  put; `game` films the game's window alone; `screen` the whole display.
- The recording runs until the harness lets go of the game after the victory
  film. It starts when the game's journal does, two to three seconds before
  turn 1, on the level the harness was asked to play (`--difficulty` on its
  command line); the game's own `seat` record then confirms the level, and a
  recording of a game that turns out to be at another level is dropped. A
  game whose asked level cannot be read is recorded from its seat record, a
  turn or two in.
- It costs disk while a game is in play: about 5 MB a second for the game's
  row of a 3456-pixel display, so 4.5 GB for a 15-minute game, gone again
  when a game that is not kept ends. Nothing is recorded with under 40 GB
  free, and a recording stops at 10 GB. The recordings of the six newest
  mastered wins stay under `~/civvis-civ6-runs/win-clips/mastered/`, each
  with what its master was made from; `win_clip_master.py <that folder>`
  makes the master again.
- `~/.civvis-clips-off` turns it off without touching the rule. A host with
  the installed clip recorder (`~/.local/share/civvis-clip-recorder`) is left
  to that recorder.

The keeper is `tools/ops/win_clips.py watch`, a child of the Terminal shell
that hosts the ladder (`civvis-interactive-host.sh`): Screen Recording and
Desktop access are the Terminal's, and a launchd job has neither. The host
starts it when the rule file exists, including one written while the lane is
running, and adopts one already running. Its log is
`~/Library/Logs/civvis-win-clips.log`; what it kept and discarded is in
`~/civvis-civ6-runs/win-clips/win-clips.jsonl`. A master being made writes
`master.log` in its game's folder under `win-clips/staging/`, and
`civvis-games status` names the game on its `win clips:` line. Stopping the
keeper ends a recording so that its film is written, and leaves a master at
its work: the next keeper waits for it.

## A seat that sleeps plays nothing

The chain runs under `caffeinate -dims` (`civvis-interactive-host.sh`) and every
harness holds its own `caffeinate -dims -w`. Those assertions stop idle sleep;
they do not stop a laptop sleeping when its lid closes without an external
display, nor hibernating on a flat battery, and `-s` holds only on mains power.
Outages, not the lane's own boundaries, are the largest cost in the record:
from 2026-11-24 to 11-27 a harness was running for 23.0 of the 24 hours of the
one undisturbed day, and three outages of 2.1, 10.8 and 2.7 hours took 15.6
hours on the others. The first was a Mac asleep; in the other two no chain ran
at all (each stopped game's record reached the ledger only when the next chain
started).

A run the Mac slept through says so in its own summary: `timing.seconds` is a
monotonic clock, which macOS stops during sleep, while `started_utc` and
`finished_utc` are wall time. `civvis-t7-20261125T154517Z` reads 251.7 s
between 15:45:18Z and 17:53:34Z, and its events arrive in bursts about sixteen
minutes apart, the maintenance wakes of a sleeping Mac. To see it on the seat
and to keep it awake:

```bash
pmset -g log | grep -E ' (Sleep|Wake|DarkWake) ' | tail -40   # local time
pmset -g assertions | grep -E 'PreventSystemSleep|PreventUserIdleSystemSleep'
sudo pmset -c sleep 0 standby 0 powernap 0    # never sleep on mains power
sudo pmset -a disablesleep 1                  # nor with the lid closed (0 undoes it)
```

A game the lane was told to stop is the other kind of outage: its row ends
`killed` with the game still talking seconds before, and nothing starts until
`civvis-games on` (or, on a `CIVVIS_CONTROL=terminal` seat, until the operator
reopens the loop). A tournament switch does not need it: the supervisor reads
`CIVVIS_DIFFICULTY` and the climb `CIVVIS_TAG_PREFIX` from the policy file at
every boundary, so edit the file and, to end the game in progress early,
`civvis-games retire`.

## Using the Mac while a game plays

The harness drives Civilization VI through the GUI, so left to itself it raises
the game window on a timer and clicks whatever needs clicking. Since #3426 it
first asks whether a person is here. `tools/civ6_control/operator_presence.py`
reads macOS's own idle clock (`HIDIdleTime`) and, for 15 s after your last
keystroke or pointer move, the desktop counts as **shared**: no focus upkeep,
no desktop-rescue clicks, and the foreground guard stands off too. Walk away and
upkeep resumes on its own. Decisions still flow through the control mod the
whole time, so the game keeps playing — only slower, because Civ VI throttles
itself when it is not frontmost (`ThrottleWhileInactive`, the engine's own
setting, which nothing here changes).

⚠ The harness's own clicks reset that clock. `macos_input` records the time of
every synthetic event in `~/.civvis-last-synthetic-input`, and an idle clock
that reset at or after that moment is attributed to the harness, not to you.
Without that the gate would defer to its own footsteps forever.

`~/.civvis-shared-desktop` remains the standing manual override — with it
present the game is never refocused, attended or not. `CIVVIS_PRESENCE_IDLE_S`
changes the guard's threshold; the Python side's is `DEFAULT_THRESHOLD_SECONDS`,
and `tools/test_ops_foreground_guard.py` keeps the two equal.

## The "App Background Activity" alert

Every new LaunchAgent label a Mac registers makes Background Task Management
post a persistent Notification Center alert — on macOS 26: *"'zsh' can run in
the background. You can manage background activity in Login Items &
Extensions."* It sits top-right over the game being recorded, and a click on
it opens System Settings on that pane in front of everything. It cannot be
pre-approved without MDM, and a verification host keeps registering labels
(each new clone that runs `bootstrap` installs its own
`com.civvis.freshness.<hash>` agent).

`tools/ops/civvis-foreground-guard.sh` dismisses exactly that alert and closes
exactly that Settings pane, the latter only while a game lane is up. The
wrapper starts it, because it has to be Terminal-descended — driving
Notification Center is an Apple Event to System Events, and macOS grants
Automation to the responsible process, which for the whole chain is Terminal;
a launchd job holds nothing. `--once` runs a single pass by hand;
`touch ~/.civvis-foreground-guard-off` stands it down; `CIVVIS_FOREGROUND_GUARD=0`
in the wrapper's environment skips it. Log: `~/Library/Logs/civvis-foreground-guard.log`.

## What stayed out of the repository, and why

- **`~/.zprofile` exports** (`CIVVIS_DIFFICULTY`, `CIVVIS_PLAY_ATTEMPTS`,
  `CIVVIS_RESTART_BELOW_LEADER_RATIO`, the timeouts). Superseded by the policy
  file: the wrapper unsets them. A host may keep them for interactive use;
  they no longer reach a game.
- **The `screencapture` shim** (`~/bin/screencapture`,
  `~/civvis-safe-screencapture.py`) that routed the harness's screenshots
  through CoreGraphics to avoid the Screen Recording consent sheet. #2678
  moved that into `civ6_play.screenshot()` itself, so the shim is dead code.
- **The promising-game handoff scripts** (`~/civvis-promising-game-*.zsh`,
  `~/civvis-post-promising-handoff.zsh`, `~/civvis-promising-popup-guard.py`).
  One-off recoveries for a single run tag, written against one host's process
  table; what they were for is in the harness now (#2676, #2681).
