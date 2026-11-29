#!/bin/zsh
# Clean up completed standalone Terminal documents from named CIVVIS recovery
# helpers. Older/manual recovery callers may still use Terminal do script.
# Mark those documents while the command is running so the shell prompt it
# leaves behind can be identified later. A running helper stays visible and
# this guard leaves the active application alone.
#
# It runs from the verified Terminal-descended chain.  That ancestry is needed
# to automate Terminal and System Events on this host; a LaunchAgent cannot
# inherit the required Automation grant.  One instance lives while a game lane
# is present and exits after the grace period:
#
#   civvis-terminal-window-guard.sh          loop (one instance)
#   civvis-terminal-window-guard.sh --once   one pass and print its result
#   touch ~/.civvis-terminal-window-guard-off stand it down
set -u
unsetopt BG_NICE

LOG=${CIVVIS_TERMINAL_WINDOW_GUARD_LOG:-$HOME/Library/Logs/civvis-terminal-window-guard.log}
LOCK=${CIVVIS_TERMINAL_WINDOW_GUARD_LOCK:-$HOME/.civvis-terminal-window-guard.lock}
OFF=${CIVVIS_TERMINAL_WINDOW_GUARD_OFF:-$HOME/.civvis-terminal-window-guard-off}
INTERVAL=${CIVVIS_TERMINAL_WINDOW_GUARD_INTERVAL:-1}
GRACE=${CIVVIS_TERMINAL_WINDOW_GUARD_GRACE:-180}
PASS_TIMEOUT=${CIVVIS_TERMINAL_WINDOW_GUARD_PASS_TIMEOUT:-5}
OSASCRIPT=${CIVVIS_TERMINAL_WINDOW_GUARD_OSASCRIPT:-/usr/bin/osascript}
LANE_OVERRIDE=${CIVVIS_TERMINAL_WINDOW_GUARD_LANE:-}
MARKER='CIVVIS managed helper'
ONCE=0
[[ "${1:-}" == --once ]] && ONCE=1
mkdir -p "${LOG:h}"

say() { print -r -- "[terminal-window-guard] $(date -u +%FT%TZ) $*" >> "$LOG" }

lane_active() {
  if [[ -n "$LANE_OVERRIDE" ]]; then
    [[ "$LANE_OVERRIDE" == 1 ]]
    return
  fi
  pgrep -f 'civvis-interactive-hos[t]\.sh' >/dev/null 2>&1 && return 0
  pgrep -f 'civ6_pla[y]\.py' >/dev/null 2>&1 && return 0
  pgrep -f 'MacOS/Civ6_Ex[e]' >/dev/null 2>&1 && return 0
  return 1
}

# A pass is deliberately bounded: a busy Terminal Apple Event must not leave a
# growing procession of stuck helpers behind it.
pass() {
  local out waited=0 child
  out=$(mktemp "${TMPDIR:-/tmp}/civvis-terminal-window-guard.XXXXXX") || return 1
  applescript > "$out" 2>&1 &
  child=$!
  while kill -0 "$child" 2>/dev/null; do
    if (( waited >= PASS_TIMEOUT )); then
      pkill -TERM -P "$child" 2>/dev/null
      kill -TERM "$child" 2>/dev/null
      sleep 1
      pkill -KILL -P "$child" 2>/dev/null
      kill -KILL "$child" 2>/dev/null
      rm -f -- "$out"
      print -r -- "timeout"
      return 0
    fi
    sleep 1
    (( waited += 1 ))
  done
  wait "$child" 2>/dev/null
  cat -- "$out"
  rm -f -- "$out"
}

applescript() {
  exec "$OSASCRIPT" - "$MARKER" <<'APPLESCRIPT' 2>&1
on run argv
  set windowMarker to item 1 of argv
  set markedCount to 0
  set reaped to 0
  if application "Terminal" is not running then return "marked=0 reaped=0"
  tell application "Terminal"
    repeat with i from (count of windows) to 1 by -1
      try
        set w to item i of windows
        if (count of tabs of w) is 1 then
          set t to tab 1 of w
          if (custom title of t) is windowMarker then
            if (busy of t) is false then
              set procs to processes of t
              if (count of procs) is 0 or procs is {"login", "-zsh"} or procs is {"-zsh", "login"} then
                close w
                set reaped to reaped + 1
              end if
            end if
          else if (busy of t) is true then
            set n to name of w
            if n contains "civvis-rehost-bootstrap.py" or n contains "civvis-capture-free-setup.py" or n contains "civvis-attach-cont2-" or n contains "civvis-resume-cont2-" then
              set custom title of t to windowMarker
              set title displays custom title of t to true
              set markedCount to markedCount + 1
            end if
          end if
        end if
      end try
    end repeat
  end tell
  return "marked=" & markedCount & " reaped=" & reaped
end run
APPLESCRIPT
}

if (( ONCE )); then
  result=$(pass)
  say "once: $result"
  print -r -- "$result"
  exit 0
fi

if ! mkdir "$LOCK" 2>/dev/null; then
  holder=$(cat "$LOCK/pid" 2>/dev/null || true)
  if [[ "$holder" == <-> ]] && kill -0 "$holder" 2>/dev/null; then
    say "already running as pid $holder; exiting"
    exit 0
  fi
  rm -rf -- "$LOCK"
  mkdir "$LOCK" || exit 1
fi
print -r -- $$ > "$LOCK/pid"
trap 'rm -rf -- "$LOCK"; exit 0' HUP INT TERM EXIT

say "up (pid $$, every ${INTERVAL}s, grace ${GRACE}s, off marker $OFF)"
gone_for=0
while true; do
  if [[ -e "$OFF" ]]; then
    say "off marker $OFF present; standing down"
    break
  fi
  if [[ ! -d "$LOCK" || "$(cat "$LOCK/pid" 2>/dev/null || true)" != "$$" ]]; then
    say "lost the lock $LOCK; exiting"
    trap - HUP INT TERM EXIT
    break
  fi
  if lane_active; then
    gone_for=0
    result=$(pass)
  else
    (( gone_for += INTERVAL ))
    if (( gone_for >= GRACE )); then
      say "no game lane for ${gone_for}s; exiting"
      break
    fi
    result=$(pass)
  fi
  if [[ "$result" == timeout ]]; then
    say "pass timed out after ${PASS_TIMEOUT}s; next pass in ${INTERVAL}s"
  elif [[ "$result" != 'marked=0 reaped=0' ]]; then
    say "$result"
  fi
  sleep "$INTERVAL"
done
