#!/bin/zsh
# civvis-verified-head-launcher.sh — the managed entry point for a host's
# continuous CIVVIS verification games.
#
# By default, every verification game begins from a fresh origin/main build of
# the GitHub CIVVIS. An explicit absolute tree pin selects that local revision
# while it is being verified. The game plays the deployment genome (all and only
# default-on genes) under the policy the operator wrote down for THIS host —
# never under whatever a long-lived Terminal window happened to have exported.
# This file applies the policy and hands over to the tracked launcher,
# civvis-ladder-terminal-launcher.sh, which hosts the loop and keeps its log.
#
# Who opens it (always through Terminal, which holds the grants a game needs —
# see ladder_watchdog.py for why launchd cannot):
#   * the ladder keeper, when `civvis_collab.py bootstrap` found the operator
#     wrapper `~/civvis-verification-launch.command` on the host. The installer
#     (civvis-install-host-automation.sh) makes that name a SYMLINK to this
#     file, so a keeper-recovered loop is the operator's loop and not the
#     tree's stock defaults;
#   * `civvis-games on`, which records the explicit verification intent;
#   * an operator, by hand, only after `civvis-games on` has authorized the lane:
#       open -g -a Terminal ~/civvis-verification-launch.command
#
# ⚠ THE POLICY LIVES IN ONE FILE, ~/.civvis-verification-policy, NOT IN A SHELL
# PROFILE. Before this file existed, the rung, the attempts per cycle and the
# game timeouts were `export`s in one machine's ~/.zprofile — which a Terminal
# login shell happened to source and nothing else could see, share, or
# install. KEY=VALUE lines, `#` comments, and ONLY these keys are honoured:
#
#   CIVVIS_HEAD_REPO                  the tree the games fetch, detach-checkout
#                                     and build in every cycle. Default: the
#                                     tree this file lives in. ⚠ It must not be
#                                     the worktree your `main` branch lives on:
#                                     the supervisor detaches it every cycle,
#                                     and the freshness service needs a `main`.
#   CIVVIS_DIFFICULTY                 DIFFICULTY_SETTLER … DIFFICULTY_DEITY.
#                                     Absent: the read-only ladder policy picks
#                                     the rung, as the stock launcher would.
#   CIVVIS_LEADER                     Civ VI leader identifier; default LEADER_TRAJAN.
#   CIVVIS_VICTORY                    the victory lane forwarded to the supervisor.
#   CIVVIS_MAP                        the map script the Create Game panel is
#                                     driven to, e.g. Pangaea.lua. Default
#                                     Continents.lua — on which a seat can start
#                                     ALONE, which no domination lane survives.
#   CIVVIS_MAP_SIZE                   ⚠ THIS IS THE PLAYER COUNT. Civ VI derives
#                                     the majors from the size: MAPSIZE_DUEL 2,
#                                     MAPSIZE_TINY 4, MAPSIZE_SMALL 6 (default),
#                                     MAPSIZE_STANDARD 8. There is no separate
#                                     player knob to set.
#   CIVVIS_SPEED                      GAMESPEED_ONLINE (default), _QUICK,
#                                     _STANDARD, _EPIC, _MARATHON. A slower speed
#                                     buys fewer eras inside the same 250-turn
#                                     clock, so raise CIVVIS_PLAY_TIMEOUT with it.
#   CIVVIS_BUILD_MODE                 release (default) or fast. Fast keeps the
#                                     release binary paths but uses 16 codegen
#                                     units, no LTO, and incremental compilation
#                                     for this native verification process tree.
#                                     The measured cold build was 77% shorter,
#                                     with a 10% median decision-replay penalty;
#                                     see docs/eval/2026-09-20-verification-build-benchmark.md.
#                                     Production release settings are unchanged.
#                                     Changes apply when this launcher starts.
#   CIVVIS_CAPTURE_DECIDER_INPUTS    0 (default) or 1. Archive the exact bytes
#                                     read by the native decider for replay.
#                                     Applies at the next launcher start.
#   CIVVIS_PLAY_ATTEMPTS              games per cycle. Default 1, so EVERY game
#                                     fetches and builds origin/main afresh
#                                     (operator, 2026-08-21: "use the latest
#                                     version of github civvis code for each
#                                     game"). 3 pins one revision per batch.
#   CIVVIS_RESTART_BELOW_LEADER_RATIO legacy compatibility key. It is accepted
#                                     so existing host policy files keep
#                                     launching, but the supervisor ignores it:
#                                     verification games always play to their
#                                     in-game outcome and retain score gaps as
#                                     post-game evidence.
#   CIVVIS_PLAY_TIMEOUT               seconds per game. Default 10800: a
#                                     250-turn game needs the room (a Warlord
#                                     win reached t247 and hit the old 8100 s).
#   CIVVIS_PLAY_TIMEOUT_CEILING       the hard ceiling. Default 14400.
#   CIVVIS_CAPTURE_FREE               1 runs the fixed Rome / Emperor / Online /
#                                     Continents profile without screen capture.
#                                     Default 0 retains the general visual launcher.
#   CIVVIS_SCREEN_GENE                gene tags, commas between: every game is dealt an
#                                     on/off arm of each from its own run tag
#                                     and records the arm (docs/LIVE_SCREEN.md).
#                                     Absent: no screen. ~/.civvis-live-screen-gene
#                                     is the same switch read per batch.
#   CIVVIS_CONTROL                    unattended (default) or terminal. Read by
#                                     civvis-games.sh: under terminal, `on`
#                                     records the intent `terminal`, this
#                                     window's loop may play, and no keeper or
#                                     background service starts or recovers one.
#
# Anything else in the environment that would change WHAT the seat plays — a
# labelled experiment, a retired strategy, an alternate host, a former restart
# policy — is unset here, on purpose, before the launcher runs. That is why a
# stale `export CIVVIS_STRATEGY=g40-37` in a window from last week cannot leave
# the next game stuck before its first city, as it once did.
set -u
# zsh's BG_NICE starts every `&` child at nice +5 and macOS never lowers a nice
# once set, so a demoted Civ VI stays demoted for its whole run. See
# civvis-verification-relaunch.sh and tools/test_ops_background_priority.py.
unsetopt BG_NICE

OPS=${0:A:h}
LOG=${CIVVIS_LADDER_LOG:-$HOME/Library/Logs/civvis-ladder.log}
# Keep an identity that survives Terminal replacing this document with a
# login shell.  The launcher below repeats this for direct launcher starts.
MANAGED_WINDOW_MARKER='CIVVIS managed ladder'
PIN=${CIVVIS_PINFILE:-$HOME/.civvis-play-pin}
POLICY=${CIVVIS_VERIFICATION_POLICY:-$HOME/.civvis-verification-policy}
INTENTFILE=${CIVVIS_OPERATOR_INTENT_FILE:-${CIVVIS_INTENTFILE:-$HOME/.civvis-operator-intent}}
# Tests point this at a stub. A host never needs to; the sibling is the launcher.
LAUNCHER=${CIVVIS_LADDER_LAUNCHER:-$OPS/civvis-ladder-terminal-launcher.sh}
mkdir -p "${LOG:h}"

say() { print -r -- "[verified-head] $(date -u +%FT%TZ) $*" >> "$LOG" }

# This wrapper can refuse before it execs the ladder launcher (notably when an
# automatic caller lacks the required verification intent). Terminal keeps
# that rejected document window unless the outermost entry point reaps it.
# Schedule a delayed, title-scoped cleanup rather than closing the current tab:
# a manually typed command returns to a busy normal shell and is left alone.
WINDOW_REAPER_SCHEDULED=0
schedule_idle_window_reap() {
  (( WINDOW_REAPER_SCHEDULED )) && return 0
  WINDOW_REAPER_SCHEDULED=1
  [[ -z ${CIVVIS_LADDER_KEEP_WINDOW:-} ]] || return 0
  local own_tty=${TTY:-}
  [[ "$own_tty" == /dev/tty* ]] || return 0
  (
    /usr/bin/nohup /usr/bin/osascript - "$MANAGED_WINDOW_MARKER" >>"$LOG" 2>&1 <<'APPLESCRIPT'
on run argv
set windowMarker to item 1 of argv
delay 1
set reaped to 0
tell application "Terminal"
  repeat with i from (count of windows) to 1 by -1
    try
      set w to item i of windows
      set marked to false
      repeat with t in tabs of w
        try
          if (custom title of t) is windowMarker then set marked to true
        end try
      end repeat
      -- The title checks are only for legacy windows that predate the marker.
      if (count of tabs of w) is 1 and (busy of w) is false and (marked or ((name of w) contains "civvis-ladder-terminal-launcher") or ((name of w) contains "civvis-verified-head-launcher")) then
        close w
        set reaped to reaped + 1
      end if
    end try
  end repeat
end tell
return "window cleanup: reaped " & reaped & " idle managed window(s)"
end run
APPLESCRIPT
  ) &
  say "window cleanup: scheduled idle managed-window reaper"
}
trap 'schedule_idle_window_reap || true' EXIT

# Mark a standalone launcher document before a policy refusal can return it to
# a shell prompt. Leave the window visible while the launcher is running.
if [[ -z ${CIVVIS_LADDER_KEEP_WINDOW:-} && ${TTY:-} == /dev/tty* ]]; then
  window_report=$(/usr/bin/osascript - "$TTY" "$MANAGED_WINDOW_MARKER" 2>&1 <<'APPLESCRIPT'
on run argv
  set myTty to item 1 of argv
  set windowMarker to item 2 of argv
  set mineSeen to 0
  tell application "Terminal"
    repeat with w in windows
      try
        repeat with t in tabs of w
          try
            if (count of tabs of w) is 1 and (tty of t) is myTty and (busy of w) is true then
              set custom title of t to windowMarker
              set title displays custom title of t to true
              set mineSeen to mineSeen + 1
            end if
          end try
        end repeat
      end try
    end repeat
  end tell
  return (mineSeen as text) & " marked managed window(s), tty " & myTty
end run
APPLESCRIPT
) || window_report="osascript failed"
  say "window: ${window_report}; follow the run with: tail -f ${LOG}"
fi

# A refusal stays in the log even when the idle launcher document is closed.
refuse() {
  say "REFUSING launch: $*"
  print -u2 -r -- "civvis-verified-head-launcher: REFUSING launch: $*"
  exit "${REFUSE_STATUS:-64}"
}

# Clearing the low-level gamelock halt is not authorization to run this
# unattended chain. Only `civvis-games on` writes the exact `running` value,
# or `terminal` on a host whose policy says CIVVIS_CONTROL=terminal (this
# window may play; no keeper may recover it). Missing, unreadable, or any other
# value is a hard refusal.
if [[ ! -r "$INTENTFILE" || "$(<"$INTENTFILE")" != (running|terminal) ]]; then
  refuse "verification intent is not running at $INTENTFILE; run civvis-games on to authorize automatic verification"
fi

typeset -A policy
typeset -a unclaimed per_game
policy=(
  CIVVIS_CAPTURE_FREE         0
  CIVVIS_CAPTURE_DECIDER_INPUTS 0
  CIVVIS_BUILD_MODE           release
  CIVVIS_PLAY_ATTEMPTS        1
  CIVVIS_PLAY_TIMEOUT         10800
  CIVVIS_PLAY_TIMEOUT_CEILING 14400
)

if [[ -f "$POLICY" ]]; then
  lineno=0
  while IFS= read -r line || [[ -n "$line" ]]; do
    (( lineno += 1 ))
    line=${line%%'#'*}
    line=${line//[[:space:]]/}
    [[ -z "$line" ]] && continue
    [[ "$line" == *=* ]] || refuse "$POLICY:$lineno is not KEY=VALUE: '$line'"
    key=${line%%=*}
    value=${line#*=}
    case "$key" in
      CIVVIS_HEAD_REPO)
        [[ -f "$value/Cargo.toml" ]] \
          || refuse "$POLICY:$lineno CIVVIS_HEAD_REPO='$value' is not a buildable tree" ;;
      CIVVIS_DIFFICULTY)
        [[ "$value" =~ '^DIFFICULTY_(SETTLER|CHIEFTAIN|WARLORD|PRINCE|KING|EMPEROR|IMMORTAL|DEITY)$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_DIFFICULTY='$value' is not a Civ VI difficulty" ;;
      CIVVIS_LEADER)
        [[ "$value" =~ '^LEADER_[A-Z0-9_]+$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_LEADER='$value' is not a Civ VI leader identifier" ;;
      CIVVIS_VICTORY)
        [[ "$value" =~ '^[a-z][a-z,]*$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_VICTORY='$value' is not a victory lane" ;;
      # Shape only here; the tree itself is asked below whether the value is one
      # the Create Game panel can actually be driven to. A list of maps, sizes or
      # speeds written into this file would be complete the day it was written
      # and silently wrong every day after.
      CIVVIS_MAP)
        [[ "$value" =~ '^[A-Za-z][A-Za-z0-9_]*\.lua$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_MAP='$value' is not a map script name" ;;
      CIVVIS_MAP_SIZE)
        [[ "$value" =~ '^MAPSIZE_[A-Z]+$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_MAP_SIZE='$value' is not a Civ VI map size" ;;
      CIVVIS_SPEED)
        [[ "$value" =~ '^GAMESPEED_[A-Z]+$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_SPEED='$value' is not a Civ VI game speed" ;;
      CIVVIS_BUILD_MODE)
        [[ "$value" == release || "$value" == fast ]] \
          || refuse "$POLICY:$lineno CIVVIS_BUILD_MODE='$value' must be release or fast" ;;
      CIVVIS_PLAY_ATTEMPTS|CIVVIS_PLAY_TIMEOUT|CIVVIS_PLAY_TIMEOUT_CEILING)
        [[ "$value" =~ '^[1-9][0-9]*$' ]] \
          || refuse "$POLICY:$lineno $key='$value' must be a positive integer" ;;
      CIVVIS_CAPTURE_FREE)
        [[ "$value" =~ '^[01]$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_CAPTURE_FREE='$value' must be 0 or 1" ;;
      CIVVIS_CAPTURE_DECIDER_INPUTS)
        [[ "$value" =~ '^[01]$' ]] \
          || refuse "$POLICY:$lineno $key='$value' must be 0 or 1" ;;
      CIVVIS_RESTART_BELOW_LEADER_RATIO)
        [[ "$value" =~ '^(0|1|0?\.[0-9]+|1\.0+)$' ]] \
          || refuse "$POLICY:$lineno $key='$value' must be a ratio from 0 to 1" ;;
      CIVVIS_DEAL_SESSIONS)
        # Validated here, read by the climb itself at every game
        # (`deal_sessions_mode`): the live supervisor that builds the climb's
        # command line runs from a tree the per-game refresh does not update.
        [[ "$value" == all || "$value" == peace || "$value" == trade || "$value" == off ]] \
          || refuse "$POLICY:$lineno CIVVIS_DEAL_SESSIONS='$value' must be all, peace, trade or off" ;;
      CIVVIS_SCREEN_GENE)
        # Registry tags, commas between them: the genes a live screen deals
        # each game an arm of (docs/LIVE_SCREEN.md). The climb refuses a tag it
        # cannot deal and plays on, so this only has to be hyphenated tokens.
        [[ "$value" =~ '^[a-z0-9][a-z0-9-]*(,[a-z0-9][a-z0-9-]*)*$' ]] \
          || refuse "$POLICY:$lineno CIVVIS_SCREEN_GENE='$value' is not gene tags separated by commas" ;;
      CIVVIS_CONTROL)
        # Read by civvis-games.sh, which decides what `on` authorizes. Checked
        # here so a misspelt mode stops this launch instead of passing as noise.
        [[ "$value" == terminal || "$value" == unattended ]] \
          || refuse "$POLICY:$lineno CIVVIS_CONTROL='$value' must be terminal or unattended"
        continue ;;
      *)
        # Judged below, once the game tree is known: this launcher is not the
        # file's only reader.
        unclaimed+=("$lineno:$key")
        continue ;;
    esac
    policy[$key]=$value
  done < "$POLICY"
fi

# The game tree is a policy choice, not an environment one: a stale
# `CIVVIS_HEAD_REPO` export naming a reaped worktree is exactly the kind of
# inheritance this file exists to refuse.
HEAD_REPO=${policy[CIVVIS_HEAD_REPO]:-${OPS:h:h}}
unset 'policy[CIVVIS_HEAD_REPO]'

[[ -x "$LAUNCHER" ]] || REFUSE_STATUS=66 refuse "missing tracked launcher $LAUNCHER"
[[ -f "$HEAD_REPO/Cargo.toml" ]] \
  || refuse "no buildable tree at '$HEAD_REPO'; set CIVVIS_HEAD_REPO in $POLICY"
# ⚠ With the pin at `head` the supervisor runs `git checkout --detach
# origin/main` IN the game tree every cycle. Done to the worktree that holds
# the `main` branch, that breaks civvis_collab's freshness service, whose
# main_worktree() finds no `refs/heads/main` and refuses to sync anything.
branch=$(git -C "$HEAD_REPO" symbolic-ref --quiet --short HEAD 2>/dev/null || true)
[[ "$branch" != main ]] \
  || refuse "'$HEAD_REPO' is attached to branch main; the supervisor detach-checkouts origin/main there every cycle and the freshness service needs a main worktree — set CIVVIS_HEAD_REPO in $POLICY to a tree that may sit detached"
pin=$(cat "$PIN" 2>/dev/null || true)
GAME_REPO=$HEAD_REPO
if [[ "$pin" != head ]]; then
  [[ "$pin" == /* && -f "$pin/Cargo.toml" ]] \
    || refuse "$PIN must contain 'head' or an absolute buildable tree (found '${pin:-<absent>}')"
  pin_revision=$(git -C "$pin" rev-parse --verify HEAD 2>/dev/null || true)
  [[ "$pin_revision" =~ '^[0-9a-f]{40}$' ]] \
    || refuse "pinned tree '$pin' has no resolvable Git HEAD"
  GAME_REPO=$pin
fi
# The owner is not spelled: an owner is an account, an account's name is a
# person's, and this file is public (tools/test_no_personal_information.py).
# What the check is for is a tree pointed at something that is not CIVVIS at
# all, and the host and the repository's name say that.
origin=$(git -C "$HEAD_REPO" remote get-url origin 2>/dev/null || true)
[[ "$origin" =~ '^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)[A-Za-z0-9-]+/CIVVIS(\.git)?/?$' ]] \
  || refuse "origin of configured head tree '$HEAD_REPO' is '${origin:-<none>}', not the GitHub CIVVIS"
if [[ "$pin" != head ]]; then
  pinned_origin=$(git -C "$pin" remote get-url origin 2>/dev/null || true)
  [[ "$pinned_origin" =~ '^(https://github\.com/|git@github\.com:|ssh://git@github\.com/)[A-Za-z0-9-]+/CIVVIS(\.git)?/?$' ]] \
    || refuse "origin of pinned tree '$pin' is '${pinned_origin:-<none>}', not the GitHub CIVVIS"
fi

# ★ ASK THE TREE WHO READS A KEY, DO NOT KEEP A LIST. The game tree reads this
# same file itself at every game (`civ6_play.read_policy_value`, the climb's
# `SEAT_KEYS`, `policy_value`), and for every one of those keys this launcher
# used to log "ignoring unknown policy key": nine such lines a launch on
# 2026-12-11 for keys that were dealing every game. A key is unknown only when
# no tool in the tree names it either.
per_game=()
for entry in $unclaimed; do
  lineno=${entry%%:*} key=${entry#*:}
  if grep -rqF --include='*.py' --exclude='test_*' -- "\"$key\"" "$GAME_REPO/tools/" 2>/dev/null; then
    per_game+=("$key")
  else
    say "ignoring unknown policy key '$key' at $POLICY:$lineno; nothing in $GAME_REPO/tools reads it either (honoured: CIVVIS_HEAD_REPO CIVVIS_DIFFICULTY CIVVIS_LEADER CIVVIS_VICTORY CIVVIS_MAP CIVVIS_MAP_SIZE CIVVIS_SPEED CIVVIS_CAPTURE_FREE CIVVIS_PLAY_ATTEMPTS CIVVIS_RESTART_BELOW_LEADER_RATIO CIVVIS_SCREEN_GENE CIVVIS_DEAL_SESSIONS CIVVIS_PLAY_TIMEOUT CIVVIS_PLAY_TIMEOUT_CEILING CIVVIS_BUILD_MODE CIVVIS_CAPTURE_DECIDER_INPUTS)"
  fi
done
(( ${#per_game} )) \
  && say "policy keys this launcher leaves to the game tree, which reads them at every game: ${per_game[*]}"

# ★ ASK THE TREE, DO NOT KEEP A LIST. A map, size or speed the Create Game panel
# cannot be driven to has no rendered label to click and no legal read-back, so it
# fails inside `set_dropdown` — after Civilization VI has launched, minutes in, as
# "refusing to start an unverified game". The values live in `civ6_play.OPTIONS`;
# read them out of the source with `ast` rather than importing that module, which
# pulls in the vision and window stack a launcher has no business loading.
if [[ -n "${policy[CIVVIS_MAP]:-}${policy[CIVVIS_MAP_SIZE]:-}${policy[CIVVIS_SPEED]:-}" ]]; then
  lobby_error=$(CIVVIS_LOBBY_MAP=${policy[CIVVIS_MAP]:-} \
                CIVVIS_LOBBY_MAP_SIZE=${policy[CIVVIS_MAP_SIZE]:-} \
                CIVVIS_LOBBY_SPEED=${policy[CIVVIS_SPEED]:-} \
                /usr/bin/python3 - "$GAME_REPO/tools/civ6_play.py" <<'PYTHON' 2>&1
import ast, os, sys

try:
    tree = ast.parse(open(sys.argv[1], encoding="utf-8").read())
except OSError as error:
    sys.exit(f"cannot read the tree's setup options: {error}")
options = None
for node in ast.walk(tree):
    if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "OPTIONS"
            for target in node.targets):
        options = ast.literal_eval(node.value)
if options is None:
    sys.exit("civ6_play.OPTIONS was not found; cannot check the lobby policy")
for key, row in (("CIVVIS_LOBBY_MAP", "map_type"),
                 ("CIVVIS_LOBBY_MAP_SIZE", "map_size"),
                 ("CIVVIS_LOBBY_SPEED", "speed")):
    value = os.environ.get(key, "")
    if value and value not in options.get(row, ()):
        sys.exit(f"{key.replace('CIVVIS_LOBBY', 'CIVVIS')}='{value}' is not one the "
                 f"Create Game panel offers: {' '.join(options.get(row, ()))}")
PYTHON
  ) || refuse "$POLICY: $lobby_error"
fi

# Never inherit a labelled experiment, a retired strategy, an alternate host,
# or a former restart policy from the window that opened this.
unset CIVVIS_WITH CIVVIS_WITHOUT CIVVIS_WITH_FILE CIVVIS_SCREEN_GENE CIVVIS_STRATEGY CIVVIS_VICTORY \
      CIVVIS_MAP CIVVIS_MAP_SIZE CIVVIS_SPEED CIVVIS_BUILD_MODE CIVVIS_CAPTURE_DECIDER_INPUTS \
      CIVVIS_DIFFICULTY CIVVIS_LEADER CIVVIS_CAPTURE_FREE CIVVIS_PLAY_ATTEMPTS CIVVIS_RESTART_BELOW_LEADER_RATIO \
      CIVVIS_ABANDON_BELOW_WIN_RATE CIVVIS_PLAY_TIMEOUT CIVVIS_PLAY_TIMEOUT_CEILING \
      CIVVIS_HEAD_REPO CIVVIS_LADDER_HOST CIVVIS_LADDER_SUPERVISOR CIVVIS_SUPERVISOR \
      CIVVIS_INTERACTIVE_HOST_LOG CIVVIS_INTERACTIVE_HOST_LOCK

# Export once for both the supervisor's build and the climb's worker refresh.
# Command-local overrides would let that refresh rebuild the standard binary
# immediately after a fast build. Clear stale fast settings when returning to
# release; do not edit Cargo.toml or the separate production spectator service.
configure_native_build() {
  unset CARGO_PROFILE_RELEASE_CODEGEN_UNITS CARGO_PROFILE_RELEASE_LTO CARGO_INCREMENTAL
  case "$1" in
    release) ;;
    fast)
      export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
      export CARGO_PROFILE_RELEASE_LTO=false
      export CARGO_INCREMENTAL=1 ;;
    *) return 64 ;;
  esac
}

export CIVVIS_HEAD_REPO="$HEAD_REPO"
export CIVVIS_PINFILE="$PIN"
summary=''
for key in ${(ok)policy}; do
  export "$key=${policy[$key]}"
  summary+="$key=${policy[$key]} "
done
configure_native_build "${policy[CIVVIS_BUILD_MODE]:-release}" \
  || refuse "invalid native verification build mode"
if [[ -f "$POLICY" ]]; then
  policy_note="policy $POLICY"
else
  policy_note="no $POLICY — defaults; the rung comes from the ladder policy"
fi
say "launching from $GAME_REPO (pin=$pin) with ${summary}(${policy_note})"
say "native release build: codegen_units=${CARGO_PROFILE_RELEASE_CODEGEN_UNITS:-Cargo.toml}, lto=${CARGO_PROFILE_RELEASE_LTO:-Cargo.toml}, incremental=${CARGO_INCREMENTAL:-Cargo default}"

# The terminal-window guard catches only named one-shot helper documents that
# older/manual recovery callers started through Terminal `do script`. It shares
# the Terminal-descended tree to mark those documents for cleanup on exit.
TERMINAL_GUARD=${CIVVIS_TERMINAL_WINDOW_GUARD_SCRIPT:-$OPS/civvis-terminal-window-guard.sh}
if [[ "${CIVVIS_TERMINAL_WINDOW_GUARD:-1}" != 0 && -x "$TERMINAL_GUARD" ]]; then
  ( /bin/zsh "$TERMINAL_GUARD" >/dev/null 2>&1 & )
  say "terminal window guard started (${TERMINAL_GUARD:t})"
fi

# The foreground guard rides the same Terminal-descended tree, which is the
# only place it can drive Notification Center and System Settings (see its
# header). Detached, one instance, exits on its own when the lane is gone.
# CIVVIS_FOREGROUND_GUARD=0 skips it; ~/.civvis-foreground-guard-off stops it.
GUARD=${CIVVIS_FOREGROUND_GUARD_SCRIPT:-$OPS/civvis-foreground-guard.sh}
if [[ "${CIVVIS_FOREGROUND_GUARD:-1}" != 0 && -x "$GUARD" ]]; then
  ( /bin/zsh "$GUARD" >/dev/null 2>&1 & )
  say "foreground guard started (${GUARD:t})"
fi

exec /bin/zsh "$LAUNCHER"
