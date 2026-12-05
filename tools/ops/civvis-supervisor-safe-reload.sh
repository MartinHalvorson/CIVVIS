#!/bin/zsh
# Activate an updated CIVVIS supervisor only in a verified no-game gap.
#
# This one-shot helper freezes the exact supervisor before its final check, so
# it cannot launch a game between a passive check and TERM. It never signals
# Civ VI, civ6_play.py, or the climb runner; if any is present, it waits.
# Pass --terminal-owner for an explicit reload by the still-live Terminal
# owner. Do not change the operator intent or start a background replacement.
set -u

TERMINAL_OWNER=0
if [[ ${1:-} == --terminal-owner ]]; then
  TERMINAL_OWNER=1
  shift
fi
if (( $# )); then
  print -u2 'usage: civvis-supervisor-safe-reload.sh [--terminal-owner]'
  exit 64
fi
SELF_DIR=${0:A:h}
if (( TERMINAL_OWNER )); then
  SUPERVISOR=${CIVVIS_SUPERVISOR:-$SELF_DIR/civvis-game-supervisor.sh}
else
  SUPERVISOR=${CIVVIS_SUPERVISOR:-$HOME/civvis-game-supervisor.sh}
fi
INTERACTIVE_HOST=${CIVVIS_INTERACTIVE_HOST:-$SELF_DIR/civvis-interactive-host.sh}
INTERACTIVE_LOCK=${CIVVIS_INTERACTIVE_HOST_LOCK:-$HOME/.civvis-interactive-host.lock}
SUPERVISOR_LOCK=${CIVVIS_SUPERVISOR_LOCK:-$HOME/.civvis-game-supervisor.lock}
SUPERVISOR_PID_FILE=$SUPERVISOR_LOCK/pid
GAME_HOLDER=${CIVVIS_GAME_HOLDER:-$HOME/.civvis-civ6-game.lock/holder.json}
LOCK=${CIVVIS_SUPERVISOR_RELOAD_LOCK:-$HOME/.civvis-supervisor-safe-reload.lock}
PID_FILE=$LOCK/pid
LOG=${CIVVIS_SUPERVISOR_RELOAD_LOG:-$HOME/civvis-climb-logs/supervisor-safe-reload.log}
POLL_S=${CIVVIS_SUPERVISOR_RELOAD_POLL_S:-5}
INTENTFILE=${CIVVIS_OPERATOR_INTENT_FILE:-${CIVVIS_INTENTFILE:-$HOME/.civvis-operator-intent}}
frozen_supervisor=""

say() { print -r -- "[supervisor-safe-reload] $(date -u +%FT%TZ) $*" >> "$LOG"; }

verification_intent_running() {
  local wanted=running
  (( TERMINAL_OWNER )) && wanted=terminal
  [[ -r "$INTENTFILE" ]] && [[ "$(<"$INTENTFILE")" == "$wanted" ]]
}

release_lock() {
  local holder=""
  if [[ -n "$frozen_supervisor" && "$(supervisor_pid || true)" == "$frozen_supervisor" ]]; then
    kill -CONT "$frozen_supervisor" 2>/dev/null || true
  fi
  [[ -f "$PID_FILE" ]] && holder=$(<"$PID_FILE")
  [[ "$holder" == "$$" ]] && rm -rf -- "$LOCK"
}

acquire_lock() {
  if mkdir "$LOCK" 2>/dev/null; then
    print -r -- "$$" > "$PID_FILE"
    return 0
  fi
  local holder=""
  [[ -f "$PID_FILE" ]] && holder=$(<"$PID_FILE")
  if [[ -n "$holder" ]] && kill -0 "$holder" 2>/dev/null; then
    return 1
  fi
  rm -rf -- "$LOCK"
  mkdir "$LOCK" 2>/dev/null || return 2
  print -r -- "$$" > "$PID_FILE"
}

supervisor_pid() {
  local pid="" command=""
  [[ -r "$SUPERVISOR_PID_FILE" ]] || return 1
  pid=$(<"$SUPERVISOR_PID_FILE")
  case "$pid" in
    ''|*[!0-9]*) return 1 ;;
  esac
  kill -0 "$pid" 2>/dev/null || return 1
  command=$(ps -p "$pid" -o command= 2>/dev/null)
  [[ "$command" == *"$SUPERVISOR"* ]] || return 1
  print -r -- "$pid"
}

# `terminal` authorizes only the interactive host that actually owns this
# supervisor. Its live PID and direct parentage must agree, even after the
# child is frozen. The host's own watchdog restarts it under Terminal.
terminal_supervisor_owner() {
  local supervisor=$1 owner="" parent="" command=""
  [[ -r "$INTERACTIVE_LOCK/pid" ]] || return 1
  owner=$(<"$INTERACTIVE_LOCK/pid")
  case "$owner" in
    ''|*[!0-9]*) return 1 ;;
  esac
  (( owner > 1 )) || return 1
  kill -0 "$owner" 2>/dev/null || return 1
  parent=$(ps -p "$supervisor" -o ppid= 2>/dev/null) || return 1
  parent=${parent//[[:space:]]/}
  [[ "$parent" == "$owner" ]] || return 1
  command=$(ps -p "$owner" -o command= 2>/dev/null) || return 1
  [[ "$command" == "/bin/zsh $INTERACTIVE_HOST" || "$command" == "/bin/zsh $INTERACTIVE_HOST "* ]] || return 1
  print -r -- "$owner"
}

game_harness_alive() {
  local pid="" command=""
  [[ -r "$GAME_HOLDER" ]] || return 1
  pid=$(sed -nE 's/^[[:space:]]*"pid"[[:space:]]*:[[:space:]]*([0-9]+).*/\1/p' "$GAME_HOLDER" | head -n 1)
  case "$pid" in
    ''|*[!0-9]*) return 1 ;;
  esac
  kill -0 "$pid" 2>/dev/null || return 1
  command=$(ps -p "$pid" -o command= 2>/dev/null)
  [[ "$command" == *"civ6_play.py"* ]]
}

# Both the climb launcher and the background prebuild can sit below a zsh
# wrapper. At the 2026-12-03 18:32 UTC handoff, a direct-child check let the
# reload cancel a prebuild already ~100s into Cargo. The replacement cold
# built twice while main advanced, taking 3m47s to launch. Do not call a
# wrapped setup or build an idle gap. An ordinary polling sleep is not work.
supervisor_is_launching() {
  local supervisor=$1 processes="" verdict=""
  # One snapshot includes the ancestry as well as the command. An
  # unavailable process table cannot prove a safe gap.
  processes=$(LC_ALL=C ps -ax -o pid=,ppid=,command= 2>/dev/null) || return 0
  verdict=$(LC_ALL=C awk -v root="$supervisor" '
    $1 ~ /^[0-9]+$/ && $2 ~ /^[0-9]+$/ {
      parent[$1] = $2
      if ($1 == root) next
      if ($0 ~ /(^|[[:space:]\/])(cargo|rustc|git|civ6_civvis_climb[.]py|civ6_play[.]py)([[:space:]]|$)/)
        busy[$1] = 1
    }
    END {
      if (!(root in parent)) { print "unavailable"; exit }
      for (worker in busy) {
        pid = worker
        for (step = 0; step < 256 && pid in parent; step++) {
          if (pid == root) { print "busy"; exit }
          if (parent[pid] == pid) break
          pid = parent[pid]
        }
      }
      print "idle"
    }
  ' <<< "$processes") || return 0
  [[ "$verdict" != idle ]]
}

# macOS caffeinate forks its assertion helper under the command shell. If the
# shell exits during this deliberate reload, clean up only that exact orphan;
# the host starts a fresh assertion together with the replacement supervisor.
supervisor_caffeinate_pid() {
  local supervisor=$1 child="" command=""
  for child in ${(f)"$(pgrep -P "$supervisor" 2>/dev/null)"}; do
    command=$(ps -p "$child" -o command= 2>/dev/null)
    if [[ "$command" == *"/usr/bin/caffeinate -dims /bin/zsh $SUPERVISOR"* ]]; then
      print -r -- "$child"
      return 0
    fi
  done
  return 1
}

mkdir -p "${LOG:h}"
if ! verification_intent_running; then
  say "verification intent is not running; no supervisor reload requested"
  exit 0
fi
acquire_lock
case $? in
  0) ;;
  1) exit 0 ;;
  *) exit 70 ;;
esac
trap release_lock EXIT
trap 'exit 0' HUP INT TERM

say "watching for a no-game gap"
while true; do
  if ! verification_intent_running; then
    say "verification intent is not running; abandoning reload without touching the supervisor"
    exit 0
  fi
  supervisor=$(supervisor_pid) || { say "supervisor is already absent; no activation needed"; exit 0; }
  owner=""
  if (( TERMINAL_OWNER )); then
    owner=$(terminal_supervisor_owner "$supervisor") || {
      say "no verified Terminal owner for supervisor $supervisor; leaving it untouched"
      exit 0
    }
  fi
  if game_harness_alive || supervisor_is_launching "$supervisor"; then
    sleep "$POLL_S"
    continue
  fi

  # Stop first, then repeat every predicate with the parent unable to launch.
  old_caffeinate=$(supervisor_caffeinate_pid "$supervisor" || true)
  if ! verification_intent_running; then
    say "verification intent changed before reload; leaving supervisor untouched"
    exit 0
  fi
  frozen_supervisor=$supervisor
  kill -STOP "$supervisor" 2>/dev/null || { frozen_supervisor=""; sleep "$POLL_S"; continue; }
  sleep 1
  current=$(supervisor_pid || true)
  if ! verification_intent_running || { (( TERMINAL_OWNER )) && [[ "$(terminal_supervisor_owner "$supervisor" || true)" != "$owner" ]]; }; then
    [[ "$current" == "$supervisor" ]] && kill -CONT "$supervisor" 2>/dev/null || true
    say "operator intent or Terminal ownership changed after freeze; no reload sent"
    exit 0
  fi
  if [[ "$current" != "$supervisor" ]] || game_harness_alive || supervisor_is_launching "$supervisor"; then
    [[ "$current" == "$supervisor" ]] && kill -CONT "$supervisor" 2>/dev/null || true
    frozen_supervisor=""
    sleep "$POLL_S"
    continue
  fi

  say "verified idle gap; requesting supervisor reload (pid $supervisor)"
  kill -TERM "$supervisor" 2>/dev/null || true
  kill -CONT "$supervisor" 2>/dev/null || true
  frozen_supervisor=""
  for _ in {1..30}; do
    replacement=$(supervisor_pid || true)
    if [[ -n "$replacement" && "$replacement" != "$supervisor" ]]; then
      if (( TERMINAL_OWNER )) && [[ "$(terminal_supervisor_owner "$replacement" || true)" != "$owner" ]]; then
        say "replacement supervisor $replacement has a different owner; no verified Terminal handoff"
        exit 1
      fi
      if [[ -n "$old_caffeinate" ]] && kill -0 "$old_caffeinate" 2>/dev/null; then
        command=$(ps -p "$old_caffeinate" -o command= 2>/dev/null)
        if [[ "$command" == *"/usr/bin/caffeinate -dims /bin/zsh $SUPERVISOR"* ]]; then
          kill -TERM "$old_caffeinate" 2>/dev/null || true
        fi
      fi
      say "replacement supervisor $replacement confirmed"
      exit 0
    fi
    sleep 1
  done

  # Do not escalate a failed graceful stop. Resume it and try another verified
  # gap later rather than risking a healthy game or a wedged Civ VI core.
  kill -CONT "$supervisor" 2>/dev/null || true
  say "supervisor did not reload cleanly; leaving it running and retrying later"
  sleep "$POLL_S"
done
