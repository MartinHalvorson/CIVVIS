#!/bin/zsh
# Restart a game whose agent has died, or whose current game makes no progress.
#
# ⚠⚠⚠ THE FAILURE THIS CATCHES IS SILENT. On 2026-08-19 a DiplomacyActionView
# dialogue defeated both the mod's autoclose and the harness's rescue; the agent
# stopped issuing orders at turn 49 and Civ 6 ran on to turn 93 with a dead seat
# — 44 turns played by nobody. The play log looks QUIET, not broken, and
# `popup_clear` disqualifies itself in this exact state ("no turn recorded yet;
# this is setup"), so nothing recovers it.
#
# One reliable signal is the AGENT'S OWN turn falling behind the GAME'S turn:
#   max(turn) in orders.sqlite   vs   /status turn from the mirror.
#
# A second, intentionally conservative signal catches the opposite failure:
# agent and game agree on a turn forever. It is armed only after the mirror
# agrees with this run's JSONL turn, then requires several unchanged mirror
# process/turn/frame and local-turn samples. That excludes a mirror left over
# from a previous game and gives a genuinely slow late-game turn ample time.
#
# Remedy is the tested restart order: TERM the climb (owns the gamelock and
# releases it), then SIGINT civ6_play (SIGTERM skips its atexit teardown and
# leaves a stale RunTag). The supervisor then starts the next game itself.
set -u

RUNS=${CIVVIS_RUNS:-$HOME/civvis-civ6-runs/control}
# Seconds of stack sampling kept from a wedged Civilization VI before it is
# restarted. Two is enough to name the stuck thread and cheap next to the five
# minutes of no progress that preceded it; `0` is still a valid sample.
WEDGE_SAMPLE_SECONDS=${CIVVIS_WEDGE_SAMPLE_SECONDS:-2}
PORT=${CIVVIS_MIRROR_PORT:-8610}
LOG=${CIVVIS_WEDGE_LOG:-$HOME/civvis-civ6-runs/agent_wedge_watchdog.log}
POLL_S=${CIVVIS_WEDGE_POLL_S:-60}
# A gap this large, seen on consecutive polls, is a dead agent rather than a
# slow turn. Two confirmations so a mid-turn sample never triggers a restart.
GAP=${CIVVIS_WEDGE_GAP:-12}
CONFIRM=${CIVVIS_WEDGE_CONFIRM:-2}
# Unlike a slow late-game turn, a unit blocker repeated on the *same* turn is
# positive evidence that Civ VI cannot advance. The controller has already
# tried its bounded forfeit ladder; this separate guard keeps the unattended
# lane from spending the rest of the timeout on that one board.
BLOCKER_STREAK=${CIVVIS_WEDGE_BLOCKER_STREAK:-6}
# ⭐⭐⭐ A DEEP WEDGED GAME IS HANDED TO THE CLIMB, NOT DESTROYED. Civ 6 writes
# an autosave every turn and `civ6_civvis_climb.py` can reload one into a FRESH
# Civ 6 (`resume_from_autosave` -> `civ6_play --load-save`), which is the only
# thing that recovers a parked core: the deadlocked process is replaced and the
# match is kept. Killing the climb here threw that away — 7 `-contN` runs exist,
# all from 08-17..19, none since this watchdog began signalling. So past this
# turn, signal ONLY the player and leave the climb alive to do the reload.
RESUME_FLOOR=${CIVVIS_WEDGE_RESUME_MIN_TURN:-20}
# Polls with no owned player after a handoff before the climb is presumed hung
# and terminated after all. This watchdog exists for a climb that is itself
# blocked, so the handoff must never become a way for one to sit forever.
HANDOFF_GRACE=${CIVVIS_WEDGE_HANDOFF_GRACE:-12}
# Consecutive one-minute samples with no synchronized game progress before a
# clean recovery. Five means roughly five minutes after the first trustworthy
# sample — shorter than the harness's eight-minute frozen-turn backstop, but
# still deliberately patient about legitimate late-game animations.
PROGRESS_CONFIRM=${CIVVIS_WEDGE_PROGRESS_CONFIRM:-5}
PROGRESS_TURN_SKEW=${CIVVIS_WEDGE_PROGRESS_TURN_SKEW:-1}
# ★★★★★ A PARKED GAME IS SILENT. A SLOW ONE IS NOT.
#
# The rule above asks whether the TURN NUMBER moved, and a late-game turn can
# legitimately take minutes, so it has to wait five of them. But a run that is
# merely slow keeps talking the whole time — `host_move`, `combat`, `await`,
# `ui_heartbeat` — and a run whose Game Core has parked says nothing at all.
# `events.jsonl` is flushed after every line, so its mtime is that distinction
# for free.
#
# Measured over 50,405 consecutive event gaps in seven live runs on 2026-09-02
# (095330Z, 040909Z, 075737Z, 162829Z and its three continuations):
#
#     >=  60s :  35  (0.069%)      MAX observed: 81.2s
#     >=  90s :   0  (0.000%)
#     >= 120s :   0  (0.000%)
#
# Not one healthy gap reached ninety seconds, and every gap over sixty was the
# desktop-rescue capture stall that #3089 removes — after it, the longest
# silence in these runs is 25s. So two minutes of total silence is a wedge,
# with a 40s margin over the worst thing any of these games did while alive.
#
# ★★★★ ONE MINUTE SINCE 2026-10-04. Two more causes of long live gaps are gone:
# the starved host (Civ at 7-10% CPU under load 110+, fixed by the headroom
# governor) and the order-queue stall (#3893: a follow-up held to
# `OrderQueueMaxTicks`, 31-62 s; it is what the 55-62 s gaps of
# civvis-20261003T135713Z t207-234 were). Over 66k gaps in the first games with
# both fixes (civvis-20261004T094143Z, 100903Z, 100903Z-cont1) the longest was
# 14.8 s and none reached 30 s, so 60 s keeps a 4x margin. The proof below is
# unchanged, which bounds a false alarm: the forced end turn has to fail before
# anything restarts, and on a live game it will not. Worth ~60 s of every real
# freeze; the lane was running about one a game (deal sessions left pending to
# us, civvis-20261004T100903Z t216 and t240).
#
# ⚠ IT LOWERS THE BAR; IT DOES NOT SKIP THE PROOF. A silent run still has to
# fail the same forced end turn as any other: `nudge_end_turn`, wait
# `NUDGE_SETTLE_S`, ask again, and restart only if nothing moved. This buys
# 181 s of the roughly seven minutes a handoff costs — measured on run
# civvis-20260902T162829Z-cont3, whose last event was 17:35:51Z and whose
# fifth strike did not land until 17:41:23Z.
#
# ⚠⚠ AND IT ONLY CATCHES THE PARKED-CORE KIND. Silence measured at each strike
# time, for the three wedges of 2026-09-02:
#
#     cont1 (t135)   6s  14s   0s   -> never silent, this rule does not fire
#     cont2 (t135)  18s  12s   0s   -> never silent, this rule does not fire
#     cont3 (t153)  89s 150s 331s   -> fires at strike 2, 181 s earlier
#
# cont1 and cont2 talked the whole time — `ui_heartbeat`, `await`, `host_move`,
# `order_verified` — while the turn number stood still. What they were saying
# names the cause: cont1 spent its five strikes on 26 `autoclose` and 6
# `autoclose_desktop` for DiplomacyActionView, cont2 added
# `blocked ENDTURN_BLOCKING_UNITS` to 32 more. That is the desktop-rescue
# capture stall in its escalated form, and it is #3089's to remove, not this
# rule's to detect. The five-sample turn rule below still owns that class.
SILENCE_S=${CIVVIS_WEDGE_SILENCE_S:-60}
SILENCE_CONFIRM=${CIVVIS_WEDGE_SILENCE_CONFIRM:-2}

# ★★★★★ STANDING DOWN IS NOT THE SAME AS LOOKING AWAY.
#
# The ownership check below refuses to signal a `civ6_play` this watchdog did
# not see the climb start, and that refusal is right: a direct player is how a
# protected autosave continuation and an operator's own session both look, and
# signalling one would be worse than any wedge. But the branch then reset its
# strikes and `continue`d, so an unowned run got NO detection either -- it went
# silent and nothing said so.
#
# Measured 2026-09-03, run `civvis-20260903T135954Z-cont2`: the watchdog logged
# `has an unowned direct civ6_play; watchdog will not signal it` once and then
# said nothing for hours while that run turned at a **485.7 s median** against
# 3.8-6.5 s in healthy runs -- and later parked outright at t72 on
# `ENDTURN_BLOCKING_UNITS`, brain answering in 0.11 s, Civ VI pinned at 98 %
# CPU, sixteen minutes without a single event. The one line that would have
# named it was never printed.
#
# So the silence rule still RUNS for an unowned run; only the signal is
# withheld. It reports at a bounded cadence rather than every poll, because the
# point is to reach a human or the supervisor once, not to fill the log.
UNOWNED_SILENCE_S=${CIVVIS_WEDGE_UNOWNED_SILENCE_S:-$SILENCE_S}
UNOWNED_REPORT_EVERY_S=${CIVVIS_WEDGE_UNOWNED_REPORT_EVERY_S:-300}
SELF_DIR=${0:A:h}

# ⚠⚠⚠ THIS PROCESS OUTLIVES ITS OWN SOURCE, AND THAT HAS COST REAL FIXES.
#
# zsh parses a function once; a long-running loop therefore keeps whatever the
# file said when it started. The supervisor refreshes the mirror every cycle, so
# a merged repair lands on disk while THIS process goes on running the old one —
# and the ladder looks patched when it is not. It has happened three times in
# this project (the mirror, the popup clearer, and this watchdog twice), and on
# 2026-08-30 it delayed the parked-core repair across three consecutive wedges
# until it was restarted by hand.
#
# So notice, and hand over. `exec` replaces this process in place, which keeps
# the pid the interactive host adopted and the lock it already owns; the file is
# re-read from scratch, so the next loop runs the new code.
SELF_PATH=${0:A}
SELF_STAMP=$(/usr/bin/stat -f '%m %z' "$SELF_PATH" 2>/dev/null || print -r -- "unknown")
STATE_READER=${CIVVIS_WEDGE_STATE_READER:-${SELF_DIR}/civvis_watchdog_state.py}
LOCK=${CIVVIS_WEDGE_LOCK:-$HOME/.civvis-agent-wedge-watchdog.lock}
INTENTFILE=${CIVVIS_OPERATOR_INTENT_FILE:-${CIVVIS_INTENTFILE:-$HOME/.civvis-operator-intent}}
# The operator's Pause (`tools/civ6_control/live_pause.py`, the CIVVIS page's
# button). While it stands the control mod holds our turn ON PURPOSE, so every
# signal below reads exactly like a wedge: no turn, no frame, the same token
# poll after poll — and the remedy, SHIFT+RETURN then a restart, would end the
# held turn and throw the game away. Present = paused, unless the file says
# `"paused": false`; the same reading as `live_pause.requested()`.
PAUSEFILE=${CIVVIS_LIVE_PAUSE_FILE:-$HOME/.civvis-live-pause.json}

say() { print -r -- "[wedge] $(date -u +%FT%TZ) $*" >> "$LOG" }

live_pause_requested() {
  [[ -e "$PAUSEFILE" ]] || return 1
  ! /usr/bin/grep -Eq '"paused"[[:space:]]*:[[:space:]]*false' "$PAUSEFILE" 2>/dev/null
}

# ⚠⚠ `terminal` AUTHORIZES THE HOST'S OWN WATCHDOG, AND ONLY THAT ONE.
#
# `running` authorizes the unattended lane. `terminal` (civvis-games.sh,
# CIVVIS_CONTROL, #5167) authorizes only the loop a Terminal window hosts, and
# keeps out everything that would start or recover a game from the background.
# The watchdog civvis-interactive-host.sh starts is part of that loop: it is
# the window's own child and it starts nothing. It signals the one climb-owned
# pair, and the reload or the next game then comes from the climb and the
# supervisor in the same window, each of which checks the intent itself. The
# host says so with CIVVIS_WEDGE_TERMINAL_WINDOW=1, the way the play harness
# passes `terminal_window=True` to gamelock.py. A copy started by anything else
# still needs the exact value `running`.
#
# #5167 left this function asking for `running` alone while the host that
# starts it accepted `terminal` as well. Under terminal control the watchdog
# therefore exited at once, the host restarted it every five seconds (about
# 52,000 times from 2026-11-12 to 11-18), and no wedged game was rescued on
# that host in those six days. tools/test_ops_wedge_watchdog.py pins that the
# host's own watchdog accepts what the host accepts.
TERMINAL_WINDOW=${CIVVIS_WEDGE_TERMINAL_WINDOW:-0}

verification_intent_running() {
  [[ -r "$INTENTFILE" ]] || return 1
  if [[ "$TERMINAL_WINDOW" == 1 ]]; then
    [[ "$(<"$INTENTFILE")" == (running|terminal) ]]
  else
    [[ "$(<"$INTENTFILE")" == running ]]
  fi
}

intent_reason() {
  local intent=""
  if [[ ! -r "$INTENTFILE" ]]; then
    print -r -- "intent=missing"
    return 0
  fi
  intent=$(<"$INTENTFILE")
  if [[ "$intent" == terminal && "$TERMINAL_WINDOW" != 1 ]]; then
    print -r -- "intent=terminal, which authorizes only the watchdog the interactive host starts with CIVVIS_WEDGE_TERMINAL_WINDOW=1"
  else
    print -r -- "intent=$intent"
  fi
}

# The watchdog belongs to the unattended climb lane, not to every Python
# process whose argv happens to mention civ6_play.py.  A protected manual
# continuation deliberately has no climb parent: it may be loading a saved,
# viable game while the normal supervisor is held.  The old global pgrep then
# sent SIGINT after five quiet mirror polls, cutting off an actively computing
# King continuation at t172.  Prove both Python harnesses and their ancestry
# before this helper may signal anything.  On uncertainty, leave the game alone.
is_python_harness() {
  local pid="$1" marker="$2" command="" executable=""
  [[ "$pid" == <-> ]] || return 1
  command=$(ps -p "$pid" -o command= 2>/dev/null)
  [[ "$command" == *"$marker"* ]] || return 1
  executable=$(lsof -a -p "$pid" -d txt -Fn 2>/dev/null \
    | sed -n 's/^n//p' | head -n 1)
  case "$executable" in
    */Python|*/python|*/python[0-9]*) return 0 ;;
  esac
  return 1
}

parent_pid() {
  local pid="$1" parent=""
  [[ "$pid" == <-> ]] || return 1
  parent=$(ps -p "$pid" -o ppid= 2>/dev/null | tr -d '[:space:]')
  [[ "$parent" == <-> ]] || return 1
  print -r -- "$parent"
}

descends_from() {
  local child="$1" ancestor="$2" parent="" hops=0
  while (( hops < 64 )); do
    [[ "$child" == "$ancestor" ]] && return 0
    parent=$(parent_pid "$child" || true)
    [[ "$parent" == <-> && "$parent" != "$child" ]] || return 1
    child="$parent"
    (( hops += 1 ))
  done
  return 1
}

# Print "<climb-pid> <play-pid>" only for the one player the live climb owns.
# A successful PID lookup alone is deliberately insufficient: the game install
# is shared, and a manual save continuation must never become this watchdog's
# recovery target.
owned_climb_and_player() {
  local climb="" play=""
  for climb in ${(f)"$(pgrep -f '[c]iv6_civvis_climb\.py' 2>/dev/null)"}; do
    is_python_harness "$climb" "civ6_civvis_climb.py" || continue
    for play in ${(f)"$(pgrep -f '[c]iv6_play\.py' 2>/dev/null)"}; do
      is_python_harness "$play" "civ6_play.py" || continue
      descends_from "$play" "$climb" || continue
      print -r -- "$climb $play"
      return 0
    done
  done
  return 1
}

player_uses_tag() {
  local pid="$1" tag="$2" command=""
  is_python_harness "$pid" "civ6_play.py" || return 1
  command=$(ps -p "$pid" -o command= 2>/dev/null)
  [[ "$command" == *"--tag $tag"* ]]
}

# The climb owns the game lock. Preserve the documented recovery order so its
# cleanup runs before the player sees SIGINT; SIGTERM on civ6_play skips atexit
# and can strand the run tag for the successor game.  Both PIDs were proven as
# one climb-owned pair by owned_climb_and_player before this is called.
# How long to let a forced end turn act before asking again whether the game
# moved. Long enough for Civilization VI to process the keystroke and publish a
# turn, short enough that a game which is truly gone is not held open: the
# strikes that got here already cost five minutes.
NUDGE_SETTLE_S=${CIVVIS_WEDGE_NUDGE_SETTLE_S:-25}
# ⚠⚠ THE HANDOFF IS WRITTEN DOWN, NOT INFERRED FROM A CLOCK. The climb used to
# recognise a handoff only by the player exiting with its turn stale past
# 240 s — the five no-progress samples above. The unit-blocker streak below
# needs no such wait: the mod re-raises the blocker every few seconds, so six
# sightings arrive inside two minutes, and on 2026-08-31 the climb read that
# handoff (`civvis-20260831T085324Z-cont1`, t120, 19 sightings) as an ordinary
# exit and filed the game as killed with two resumes unspent. So the handoff
# branch writes this file into the run directory BEFORE it signals the player,
# and `civ6_civvis_climb.py` (`WEDGE_HANDOFF_MARKER`) treats its presence as
# "frozen" whatever the clock says. Same name on both sides, pinned by a test.
HANDOFF_MARKER=${CIVVIS_WEDGE_HANDOFF_MARKER:-wedge-handoff.json}

# ⚠⚠ ONE FORCED END TURN, TRIED BEFORE THE KILL, because most games die here.
#
# Nine of twelve recent runs ended on a parked Game Core: the agent reports one
# blocker, `GameCoreEventPublishComplete` stops firing, and the agent — driven
# only by that event — never ticks again. The mod cannot reach the game from
# inside, and there is no UI tick to borrow either, because
# `ContextPtr:SetUpdate` runs only while its context is visible (#2784).
#
# An external keystroke is the one path left: it enters through the OS into the
# application's event loop rather than through any mod tick. SHIFT+RETURN is
# Civilization VI's forced end turn, the same action the mod issues as
# `ACTION_ENDTURN` with `REASON = "UserForced"` when it can still run.
#
# ⚠ Safe ONLY here. A forced end turn on a healthy game would be a real hazard,
# so this runs after the no-progress test has already condemned the run. Its
# failure never blocks the restart.
#
# `SELF_DIR` is `${0:A:h}`, so the tool is found beside this script's own
# checkout rather than through a named path — the rule the other ops scripts
# follow, and why a symlinked copy still works.
nudge_end_turn() {
  local nudge_tool="$SELF_DIR/../civ6_nudge_end_turn.py"
  [[ -r "$nudge_tool" ]] || return 1
  if "${PYTHON:-python3}" "$nudge_tool" >/dev/null 2>&1; then
    say "  sent SHIFT+RETURN to a parked game"
    return 0
  fi
  say "  could not send SHIFT+RETURN"
  return 1
}

restart_attempt() {
  local reason="$1" climb="$2" play="$3" tag="$4" turn="${5:-0}"
  if ! verification_intent_running; then
    say "$tag recovery suppressed: verification intent is not running ($(intent_reason))"
    return 0
  fi
  if ! is_python_harness "$climb" "civ6_civvis_climb.py" \
      || ! player_uses_tag "$play" "$tag"; then
    say "$tag recovery target is no longer the proven owned pair; leaving it alone"
    return 0
  fi
  # ⭐⭐ LEAVE EVIDENCE. A wedge that is only restarted teaches nothing, and the
  # restart destroys the one state that could explain it.
  #
  # Two games wedged on 2026-08-28 — a Prince run at t34 and a King run at t44 —
  # and after both, all that survived was "no synchronized progress" and a dead
  # process. The events stop mid-turn, `stdout.log` ends on an unremarkable line
  # (its no-path sentinels are ordinary: a run that never wedged carried 31 of
  # them), and neither the last events nor the last stdout line were the same
  # between the two. So there was nothing left to compare, and every theory
  # about the cause was unfalsifiable.
  #
  # `sample` answers the only question that matters — WHERE is the game stuck —
  # and needs no privileges for a process this user owns. Measured on this host:
  # a 1-second sample of Civ 6 returns a 1789-line call graph naming the main
  # thread and its dispatch queue. It runs BEFORE the kill, because afterwards
  # there is nothing to sample, and its failure never blocks the restart.
  local game_pid sample_file
  game_pid=$(pgrep -x Civ6_Exe_Child 2>/dev/null | head -1)
  sample_file="$RUNS/$tag/wedge-sample.txt"
  if [[ -n "$game_pid" && -x /usr/bin/sample && -d "$RUNS/$tag" ]]; then
    if /usr/bin/sample "$game_pid" "${WEDGE_SAMPLE_SECONDS}" \
        -file "$sample_file" >/dev/null 2>&1; then
      say "  sampled wedged Civ 6 pid $game_pid to $sample_file"
    else
      say "  could not sample Civ 6 pid $game_pid; restarting without it"
    fi
  else
    say "  no Civ 6 process to sample; restarting without it"
  fi
  if [[ "$turn" =~ '^[0-9]+$' ]] && (( turn >= RESUME_FLOOR )) \
      && [[ "$tag" != "$handoff_tag" ]]; then
    say "$reason; t${turn} is worth reloading, handing to the climb (INT civ6_play only)"
    handoff_tag="$tag"
    handoff_climb="$climb"
    handoff_polls=0
    if [[ -d "$RUNS/$tag" ]]; then
      if printf '{"tag":"%s","turn":%s,"reason":"%s","utc":"%s"}\n' \
          "$tag" "$turn" "${reason//\"/}" "$(date -u +%FT%TZ)" \
          > "$RUNS/$tag/$HANDOFF_MARKER" 2>/dev/null; then
        say "  wrote $tag/$HANDOFF_MARKER so the climb reloads rather than files it"
      else
        say "  could not write $tag/$HANDOFF_MARKER; the climb has only the clock"
      fi
    fi
    player_uses_tag "$play" "$tag" \
      && kill -INT "$play" 2>/dev/null && say "  INT civ6_play $play"
    return 0
  fi
  say "$reason; restarting (TERM climb, then INT civ6_play)"
  kill -TERM "$climb" 2>/dev/null && say "  TERM climb $climb"
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    kill -0 "$climb" 2>/dev/null || break
    sleep 3
  done
  player_uses_tag "$play" "$tag" \
    && kill -INT "$play" 2>/dev/null && say "  INT civ6_play $play"
}

reset_progress() {
  progress_strikes=0
  last_progress=""
}

if ! verification_intent_running; then
  say "verification intent is not running ($(intent_reason)); exiting without touching a game"
  exit 0
fi
if ! mkdir "$LOCK" 2>/dev/null; then
  holder=$(cat "$LOCK/pid" 2>/dev/null || print -r -- "")
  if [[ -n "$holder" ]] && kill -0 "$holder" 2>/dev/null; then
    say "another watchdog is alive (pid $holder); exiting"; exit 0
  fi
  rm -rf -- "$LOCK"; mkdir "$LOCK" 2>/dev/null || exit 70
fi
print -r -- "$$" > "$LOCK/pid"
trap 'rm -rf -- "$LOCK"' EXIT
trap 'exit 0' HUP INT TERM

say "watchdog up (pid $$, gap>${GAP} confirmed ${CONFIRM}x, no progress ${PROGRESS_CONFIRM}x, silent>${SILENCE_S}s ${SILENCE_CONFIRM}x, poll ${POLL_S}s)"
strikes=0
progress_strikes=0
last_progress=""
last_tag=""
handoff_tag=""
handoff_climb=""
handoff_polls=0
last_unowned_tag=""
unowned_reported_at=0
paused_said=0
while true; do
  sleep "$POLL_S"
  if ! verification_intent_running; then
    say "verification intent is not running ($(intent_reason)); exiting without touching a game"
    exit 0
  fi
  # Cheap: two numbers from one stat, once a minute. Deliberately mtime+size
  # rather than a hash — a rewritten script always changes one of them, and a
  # hash of a file being written mid-refresh could be read torn.
  now_stamp=$(/usr/bin/stat -f '%m %z' "$SELF_PATH" 2>/dev/null || print -r -- "unknown")
  if [[ "$now_stamp" != "unknown" && "$now_stamp" != "$SELF_STAMP" ]]; then
    say "own script changed on disk; re-executing so the next loop runs it"
    # ⚠⚠ RELEASE THE LOCK FIRST. `exec` keeps this pid, and the EXIT trap does
    # not run when the image is replaced — so the new one would find the lock
    # held by a pid that is very much alive (its own), log "another watchdog is
    # alive" and exit 0. It would only come back because the interactive host
    # restarts it seconds later, which is a long way round for something this
    # loop can simply hand over.
    rm -rf -- "$LOCK"
    exec /bin/zsh "$SELF_PATH"
  fi
  if live_pause_requested; then
    (( paused_said )) || say "operator pause requested ($PAUSEFILE); standing down until it is lifted"
    paused_said=1
    strikes=0
    reset_progress
    continue
  fi
  if (( paused_said )); then
    say "operator pause lifted; watching the game again"
    paused_said=0
  fi
  # ⚠⚠ PICK THE RUN BY ITS events.jsonl, NOT BY ITS DIRECTORY. A directory's
  # mtime changes whenever an entry is created or removed in it — and opening a
  # run's `orders.sqlite`, even read-only, creates `-shm`/`-wal` beside it. So
  # ANY analysis tool run against a finished game promotes that game to
  # "newest", and the watchdog then reports "does not match the proven
  # climb-owned player; leaving it alone" every poll while the LIVE game goes
  # unguarded. Observed 2026-08-30: two runs from hours earlier were touched by
  # a read-only query and the watchdog followed them instead of the live t57
  # game. `events.jsonl` is appended by the mod itself, so its mtime is the
  # game that is actually being played.
  #
  # ⚠ THE GLOB ITSELF PICKS THE NEWEST, AND MATCHES NOTHING QUIETLY. `(N)` lets
  # it come back empty, `om` orders by mtime newest first, `[1]` keeps one. The
  # earlier `tag=$(ls -t "$RUNS"/civvis-*/events.jsonl 2>/dev/null | head -1)`
  # failed twice over when no run directory existed: zsh refused the unmatched
  # pattern before `ls` ran, so `2>/dev/null` never saw the message and every
  # poll wrote "no matches found" to the launch log (784 lines); and
  # `${tag:h:t}` of the empty result is `.`, not empty, so the `-z` test below
  # never fired and the loop went on to judge a run called `.`.
  newest_events=("$RUNS"/civvis-*/events.jsonl(Nom[1]))
  (( ${#newest_events} )) || { strikes=0; reset_progress; continue }
  tag=${newest_events[1]:h:t}
  ownership=$(owned_climb_and_player || true)
  if [[ -z "$ownership" ]]; then
    # A direct player is expected during a protected autosave continuation.
    # Logging once per run retains diagnosis without turning an unowned game
    # into a six-minute stream of harmless noise.
    if [[ "$tag" != "$last_unowned_tag" ]] \
        && pgrep -f '[c]iv6_play\.py' >/dev/null 2>&1; then
      say "$tag has an unowned direct civ6_play; watchdog will not signal it"
      last_unowned_tag="$tag"
    fi
    # Withhold the signal, not the diagnosis. Same `events.jsonl` mtime the
    # owned path uses: the mod flushes after every line, so it is the run's own
    # liveness whoever started it.
    unowned_silence=-1
    unowned_events="$RUNS/$tag/events.jsonl"
    if [[ -r "$unowned_events" ]]; then
      unowned_mtime=$(/usr/bin/stat -f '%m' "$unowned_events" 2>/dev/null || print -r -- "")
      if [[ "$unowned_mtime" =~ '^[0-9]+$' ]]; then
        unowned_silence=$(( $(date -u +%s) - unowned_mtime ))
        (( unowned_silence < 0 )) && unowned_silence=0
      fi
    fi
    # A completed match is expected to go silent while the next build starts.
    # Suppress only a matching, explicit stop receipt newer than the journal;
    # an unreadable receipt or events after it must retain the diagnosis.
    if (( unowned_silence >= UNOWNED_SILENCE_S )) \
        && [[ -r "$RUNS/$tag/summary.json" ]] \
        && python3 - "$RUNS/$tag" "$tag" <<'PY_STOPPED'
import json
import sys
from pathlib import Path

run_dir = Path(sys.argv[1])
try:
    receipt = run_dir / "summary.json"
    summary = json.loads(receipt.read_text())
    stopped = (isinstance(summary, dict)
               and summary.get("tag") == sys.argv[2]
               and summary.get("game_stopped") is True
               and receipt.stat().st_mtime_ns >= (run_dir / "events.jsonl").stat().st_mtime_ns)
except (OSError, ValueError):
    stopped = False
sys.exit(0 if stopped else 1)
PY_STOPPED
    then
      unowned_silence=-1
    fi
    if (( unowned_silence >= UNOWNED_SILENCE_S )); then
      unowned_now=$(date -u +%s)
      if (( unowned_now - unowned_reported_at >= UNOWNED_REPORT_EVERY_S )); then
        say "WEDGE UNATTENDED: $tag is unowned and has written nothing for ${unowned_silence}s; this watchdog will not signal it, so an operator or the supervisor has to act"
        unowned_reported_at=$unowned_now
      fi
    else
      unowned_reported_at=0
    fi
    if [[ -n "$handoff_tag" ]]; then
      handoff_polls=$(( handoff_polls + 1 ))
      if (( handoff_polls >= HANDOFF_GRACE )); then
        say "no player ${handoff_polls} poll(s) after handing $handoff_tag to the climb; TERM climb $handoff_climb"
        kill -TERM "$handoff_climb" 2>/dev/null
        handoff_tag=""; handoff_climb=""; handoff_polls=0
      fi
    fi
    strikes=0
    reset_progress
    continue
  fi
  read -r climb_pid play_pid <<< "$ownership"
  if [[ -n "$handoff_tag" && "$tag" != "$handoff_tag" ]]; then
    say "$tag is playing after the handoff of $handoff_tag; the reload recovered the match"
    handoff_tag=""; handoff_climb=""; handoff_polls=0
  fi
  if ! player_uses_tag "$play_pid" "$tag"; then
    say "$tag does not match the proven climb-owned player; leaving it alone"
    strikes=0
    reset_progress
    continue
  fi
  # A new game resets the count; never carry strikes across runs.
  [[ "$tag" != "$last_tag" ]] && {
    strikes=0
    reset_progress
    last_tag=$tag
    last_unowned_tag=""
  }

  # The agent and the game can agree on the same turn forever: a selected unit
  # remains ready, the mod repeatedly emits ENDTURN_BLOCKING_UNITS, and neither
  # side has a turn gap for the old watchdog to see. Count only the explicit,
  # latest same-turn unit blocker — the helper ignores normal production and
  # policy notifications and clears the signal as soon as a later turn lands.
  blocker_signal=""
  if [[ -f "$STATE_READER" ]]; then
    blocker_signal=$(python3 "$STATE_READER" "$RUNS/$tag/events.jsonl" 2>/dev/null || true)
  fi
  blocker_turn=""; blocker_name=""; blocker_count=""
  [[ -n "$blocker_signal" ]] && read -r blocker_turn blocker_name blocker_count <<< "$blocker_signal"
  if [[ "$blocker_turn" =~ '^[0-9]+$' ]] \
      && [[ "$blocker_count" =~ '^[0-9]+$' ]] \
      && (( blocker_count >= BLOCKER_STREAK )); then
    restart_attempt "$tag repeating unit blocker ${blocker_name} at t${blocker_turn} (${blocker_count} sightings)" \
      "$climb_pid" "$play_pid" "$tag" "$blocker_turn"
    strikes=0
    reset_progress
    continue
  fi

  # The mod names an AI phase that never handed the turn back (`ai_phase_stall`,
  # 30 s after our turn ended): G84 t117 sat two minutes with the game core
  # idle before the unit-blocker rule above happened to fire. The reader
  # gives a busy core or a handoff the harness's minute to advance. An
  # idle rival still gets a restart before the silence clocks below.
  stall_signal=""
  if [[ -f "$STATE_READER" ]]; then
    stall_signal=$(python3 "$STATE_READER" --ai-stall "$RUNS/$tag/events.jsonl" 2>/dev/null || true)
  fi
  stall_turn=""; stall_waited=""
  [[ -n "$stall_signal" ]] && read -r stall_turn stall_waited <<< "$stall_signal"
  if [[ "$stall_turn" =~ '^[0-9]+$' ]]; then
    restart_attempt "$tag AI PHASE STALL at t${stall_turn} (no turn ${stall_waited}s after ours ended)" \
      "$climb_pid" "$play_pid" "$tag" "$stall_turn"
    strikes=0
    reset_progress
    continue
  fi

  mirror_status=$(curl -s --max-time 5 "http://127.0.0.1:${PORT}/status" 2>/dev/null)
  mirror_turn=$(print -r -- "$mirror_status" | python3 -c 'import sys,json;print(json.load(sys.stdin).get("turn") or 0)' 2>/dev/null)
  [[ "$mirror_turn" =~ '^[0-9]+$' ]] || { strikes=0; reset_progress; continue }
  db="$RUNS/$tag/orders.sqlite"
  [[ -r "$db" ]] || { strikes=0; reset_progress; continue }
  agent_turn=$(python3 - "$db" <<'PY' 2>/dev/null
import sqlite3, sys
try:
    c = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
    print(c.execute("select coalesce(max(turn),0) from orders").fetchone()[0])
except Exception:
    print(-1)
PY
)
  [[ "$agent_turn" =~ '^[0-9]+$' ]] || { strikes=0; reset_progress; continue }

  # Do not infer a stuck game from an old mirror. The helper emits nothing
  # until this run has a turn event that matches the current /status document.
  progress_signal=""
  if [[ -f "$STATE_READER" ]]; then
    progress_signal=$(print -r -- "$mirror_status" \
      | python3 "$STATE_READER" --progress "$RUNS/$tag/events.jsonl" \
          --max-turn-skew "$PROGRESS_TURN_SKEW" 2>/dev/null || true)
  fi
  # How long since this run last wrote ANY event. `civ6_play.record` flushes
  # after every line, so the mtime is the run's own liveness, independent of
  # the mirror and of whether a turn happened to end.
  silence=-1
  events_path="$RUNS/$tag/events.jsonl"
  if [[ -r "$events_path" ]]; then
    events_mtime=$(/usr/bin/stat -f '%m' "$events_path" 2>/dev/null || print -r -- "")
    if [[ "$events_mtime" =~ '^[0-9]+$' ]]; then
      silence=$(( $(date -u +%s) - events_mtime ))
      (( silence < 0 )) && silence=0
    fi
  fi
  progress_needed=$PROGRESS_CONFIRM
  progress_rule="no synchronized progress"
  if (( silence >= SILENCE_S )) && (( SILENCE_CONFIRM < PROGRESS_CONFIRM )); then
    progress_needed=$SILENCE_CONFIRM
    progress_rule="silent for ${silence}s"
  fi

  if [[ "$progress_signal" =~ '^[0-9]+ [0-9]+ [0-9]+ [0-9]+$' ]]; then
    if [[ "$progress_signal" == "$last_progress" ]]; then
      progress_strikes=$(( progress_strikes + 1 ))
      say "$tag ${progress_rule} (${progress_signal}) strike ${progress_strikes}/${progress_needed}"
      if (( progress_strikes >= progress_needed )); then
        # ⚠⚠ THE NUDGE NEEDS TIME, OR IT IS A GESTURE.
        #
        # `restart_attempt` sends SHIFT+RETURN and then kills, and the first
        # live firing showed both landing in the SAME SECOND
        # (02:10:34 "sent SHIFT+RETURN", 02:10:34 "restarting"). A forced end
        # turn cannot be observed to work if the game is destroyed before it
        # can act on it, so the keystroke could never have demonstrated
        # anything either way.
        #
        # So nudge FIRST, wait, then ask the progress question again. A turn
        # that moved is a game recovered — the strikes reset and it plays on.
        # One that did not is killed exactly as before, one wait later.
        if nudge_end_turn; then
          sleep "$NUDGE_SETTLE_S"
          local after=""
          if [[ -f "$STATE_READER" ]]; then
            after=$(curl -fsS --max-time 5 "http://127.0.0.1:${PORT}/status" 2>/dev/null \
              | python3 "$STATE_READER" --progress "$RUNS/$tag/events.jsonl" \
                  --max-turn-skew "$PROGRESS_TURN_SKEW" 2>/dev/null || true)
          fi
          if [[ -n "$after" && "$after" != "$progress_signal" ]]; then
            say "$tag the forced end turn moved it (${progress_signal} -> ${after}); not restarting"
            last_progress="$after"
            progress_strikes=0
            strikes=0
            continue
          fi
          say "$tag the forced end turn changed nothing; restarting"
        fi
        restart_attempt "$tag NO GAME PROGRESS confirmed at t${mirror_turn} (${progress_rule})" \
          "$climb_pid" "$play_pid" "$tag" "$mirror_turn"
        strikes=0
        reset_progress
        continue
      fi
    else
      (( progress_strikes )) && say "$tag synchronized progress recovered; clearing ${progress_strikes} strike(s)"
      last_progress="$progress_signal"
      progress_strikes=0
    fi
  else
    reset_progress
  fi

  gap=$(( mirror_turn - agent_turn ))
  if (( gap >= GAP )); then
    strikes=$(( strikes + 1 ))
    say "$tag agent t${agent_turn} vs game t${mirror_turn} (gap ${gap}) strike ${strikes}/${CONFIRM}"
    if (( strikes >= CONFIRM )); then
      restart_attempt "$tag DEAD AGENT confirmed" "$climb_pid" "$play_pid" "$tag" "$mirror_turn"
      strikes=0
      reset_progress
    fi
  else
    (( strikes )) && say "$tag recovered (gap ${gap}); clearing strikes"
    strikes=0
  fi
done
