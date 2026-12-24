#!/bin/zsh
# civvis-games — the on/off switch for the two unattended game lanes.
#
#   civvis-games on  [reason]   run both lanes indefinitely
#   civvis-games retire [reason] request the active game's native Retire action
#   civvis-games off [reason]   stop both lanes NOW and keep them stopped
#   civvis-games status         what is running, and why
#   civvis-games wins [n]       the last n live-game wins from the ladder ledger
#   civvis-games ensure         recover only an explicitly authorized lane
#
# This is the TRACKED copy. `civvis-install-host-automation.sh` makes
# ~/bin/civvis-games a symlink to it, so every host runs the same switch and a
# fix landed here reaches all of them. Its own paths are derived from where it
# lives (`OPS=${0:A:h}` resolves the symlink), never from a named checkout.
#
# The two lanes:
#   ladder     Firaxis Civ VI, driven through the GUI. com.civvis.ladder-watchdog
#              restarts it whenever it stops, so "indefinitely" is its default.
#   spectator  the headless CIVVIS exhibition league on :8766 (com.civvis.spectator,
#              KeepAlive).
#
# ★ TERMINAL CONTROL. A host whose policy file (~/.civvis-verification-policy)
# says CIVVIS_CONTROL=terminal runs the ladder loop in its Terminal window and
# nowhere else by default. A host can provide an executable
# ~/.config/civvis/terminal-ladder-start to start the loop in an existing
# authorized background context without opening a Terminal window — in either
# terminal or unattended mode. Under terminal control, `on` records the intent
# `terminal` instead of `running`, starts one explicit ladder session, and loads
# no service. The loop's own chain accepts `terminal`; the ladder keeper,
# `ensure`, the windowless relaunch and the spectator league all ask for the
# exact value `running`, so none of them can start or recover a game, and a
# stopped session stays stopped until the next `on`. Asked for on 2026-11-12
# after `ensure` reopened a loop 47 seconds after the operator had quit Terminal
# to stop it.
#
# ⚠⚠ WHY `off` IS MORE THAN `gamelock.py --halt`. The halt marker is honoured at
# every *boundary* — the watchdog won't start a loop, the interactive host exits,
# gamelock.acquire() refuses a new attempt, the spectator stands down. It cannot
# stop a batch that is already playing: civvis-game-supervisor.sh sets
# `trap 'exit 0' ... TERM`, and zsh defers a trap until the foreground command
# returns — that command being civ6_civvis_climb.py, which runs for hours.
# Measured 2026-08-20T17:23Z: the halt landed, the host exited, and the supervisor,
# the climb and a live Civ VI game all kept going as orphans. So `off` halts AND
# tears the live chain down explicitly, youngest process first.
#
# ⚠ TERM, never KILL, on the Civ VI core — a hard kill wedges it and the remedy
# becomes the fault. And every pgrep here is bracket-escaped, because
# civ6_civvis_climb.busy() greps for these same strings: an unescaped pattern in
# this script's own argv makes the next climb refuse to start.
set -u

OPS=${0:A:h}
REPO=${CIVVIS_REPO:-${OPS:h:h}}
GAMELOCK="$REPO/tools/civ6_control/gamelock.py"
LIVE_PAUSE="$REPO/tools/civ6_control/live_pause.py"
RUN_ROOT=${CIVVIS_RUNS_ROOT:-$HOME/civvis-civ6-runs/control}
STOCK_LAUNCHER="$OPS/civvis-ladder-terminal-launcher.sh"
# The operator wrapper the ladder keeper also honours (civvis_collab.py's
# LADDER_OPERATOR_WRAPPER): only its EXISTENCE is a decision here, exactly as
# it is there, so `on`/`ensure` and a keeper recovery start the same loop.
WRAPPER=${CIVVIS_LADDER_WRAPPER:-$HOME/civvis-verification-launch.command}
TERMINAL_STARTER=${CIVVIS_TERMINAL_STARTER:-$HOME/.config/civvis/terminal-ladder-start}
UID_N=$(id -u)
LADDER_JOB=com.civvis.ladder-watchdog
LEDGER_PUBLISH_JOB=com.civvis.ledger-publish
SPECTATOR_JOB=com.civvis.spectator
INTENTFILE=${CIVVIS_OPERATOR_INTENT_FILE:-${CIVVIS_INTENTFILE:-$HOME/.civvis-operator-intent}}
POLICY=${CIVVIS_VERIFICATION_POLICY:-$HOME/.civvis-verification-policy}

control_mode() {   # who may run the ladder loop on this host: unattended | terminal
  local value=""
  if [[ -r "$POLICY" ]]; then
    value=$(sed -n 's/^[[:space:]]*CIVVIS_CONTROL[[:space:]]*=[[:space:]]*\([^#[:space:]]*\).*$/\1/p' "$POLICY" | tail -1)
  fi
  print -r -- "${value:-unattended}"
}

say() { print -r -- "$*" }

launcher() {
  if [[ -x "$WRAPPER" ]]; then print -r -- "$WRAPPER"; else print -r -- "$STOCK_LAUNCHER"; fi
}

pids_for() { pgrep -f "$1" 2>/dev/null | tr '\n' ' ' }

term_wait() {   # term_wait <label> <pattern> <seconds>
  local label=$1 pattern=$2 budget=$3 found
  found=$(pids_for "$pattern")
  [[ -z ${found// } ]] && return 0
  say "  stopping ${label}: ${found}"
  kill -TERM ${=found} 2>/dev/null
  local waited=0
  while (( waited < budget )); do
    [[ -z $(pids_for "$pattern") ]] && return 0
    sleep 2; (( waited += 2 ))
  done
  found=$(pids_for "$pattern")
  [[ -z ${found// } ]] && return 0
  say "  ⚠ ${label} still alive after ${budget}s: ${found}"
  return 1
}

job_state() {   # job_state <label>
  local label=$1 loaded disabled
  launchctl print "gui/${UID_N}/${label}" >/dev/null 2>&1 && loaded=loaded || loaded="NOT loaded"
  launchctl print-disabled "gui/${UID_N}" 2>/dev/null \
    | grep -q "\"${label}\" => disabled" && disabled=" (DISABLED)" || disabled=""
  print -r -- "${loaded}${disabled}"
}

ensure_job() {  # ensure_job <label>
  local label=$1
  local plist="$HOME/Library/LaunchAgents/${label}.plist"
  [[ -f $plist ]] || { say "  ⚠ missing ${plist}"; return 1 }
  launchctl enable "gui/${UID_N}/${label}" 2>/dev/null
  launchctl print "gui/${UID_N}/${label}" >/dev/null 2>&1 \
    || launchctl bootstrap "gui/${UID_N}" "$plist" 2>/dev/null
  say "  ${label}: $(job_state $label)"
}

# Recent wins from the ladder ledger. ⚠ The live ledger beside the runs is the
# current one; docs/civ6_ladder.json only catches up on `civ6_ladder.py sync`
# and was a day and two wins stale when this was written.
wins_report() {   # wins_report <how-many>
  local limit=${1:-5}
  python3 - "$limit" "$REPO" <<'PYEOF'
import json, sys
from pathlib import Path

LADDER = ["DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD",
          "DIFFICULTY_PRINCE", "DIFFICULTY_KING", "DIFFICULTY_EMPEROR",
          "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"]
limit = int(sys.argv[1])
repo = Path(sys.argv[2])
home = Path.home()
for candidate in (home / "civvis-civ6-runs/control/ladder.json",
                  repo / "docs/civ6_ladder.json"):
    if candidate.is_file():
        ledger = candidate
        break
else:
    print("  (no ladder ledger found)"); raise SystemExit

attempts = json.loads(ledger.read_text()).get("attempts", [])
# ⚠ The ledger is NOT stored in chronological order — two 2026-08-16 Settler
# wins sit newest-first inside the same day — so sort on `utc` rather than
# trusting list order, or the oldest rows print out of sequence.
wins = sorted((a for a in attempts if a.get("won")), key=lambda a: a.get("utc") or "")
print(f"  {len(wins)} wins in {len(attempts)} recorded attempts"
      f"  ({ledger.parent.name}/{ledger.name})")
by_rung = {}
for w in wins:
    by_rung[w.get("difficulty")] = by_rung.get(w.get("difficulty"), 0) + 1
tally = "  ".join(
    f"lv{LADDER.index(d) + 1} {d.split('_')[-1].title()}: {n}"
    for d, n in sorted(by_rung.items(),
                       key=lambda kv: LADDER.index(kv[0]) if kv[0] in LADDER else 99)
    if d)
if tally:
    print(f"  by rung — {tally}")
if not wins:
    raise SystemExit
print()
for w in wins[-limit:][::-1]:
    diff = w.get("difficulty") or ""
    lvl = f"lv{LADDER.index(diff) + 1} {diff.split('_')[-1].title()}" if diff in LADDER else "lv? "
    # `victory_type` is the string; guard on None, never truthiness — the
    # sibling `victory` field is a count whose legitimate 0 is falsy.
    vt = w.get("victory_type")
    vt = vt if vt is not None else "(type unrecorded)"
    when = (w.get("utc") or "?").replace("T", " ").replace(":00Z", "Z")[:16] + "Z"
    score, rival = w.get("score"), w.get("rival_best")
    margin = f"{score} vs {rival}" if score is not None and rival is not None else str(score)
    print(f"  {when}  {lvl:<14} {vt:<18} {margin:>13}  t{w.get('turns')}")
PYEOF
}

# Which CIVVIS revision the games actually run. ⚠ `~/.civvis-play-pin` is read
# by civvis-game-supervisor.sh at the START OF EVERY CYCLE, so changing it needs
# no restart — that is the whole point of the file. Contents are either "head"
# (fetch + `checkout --detach origin/main`, and REFUSE the batch unless the
# checkout reads back as exactly origin/main) or an absolute path to a tree,
# which pins the games to that tree and stops tracking GitHub. A pin naming a
# path that does not exist makes the supervisor log "no tree at ..." every 60s
# and play nothing — that is how the lane was found stalled on 2026-08-21.
PINFILE=${CIVVIS_PINFILE:-$HOME/.civvis-play-pin}

play_tree() {   # the tree the supervisor would build, resolved as it resolves it
  local pin supcmd tree
  pin=$(cat "$PINFILE" 2>/dev/null || print -r -- head)
  if [[ -n $pin && $pin != head ]]; then
    print -r -- "$pin"; return
  fi
  # pin==head → HEAD_REPO, which the supervisor derives as three levels up from
  # its own script, so read it off the live process rather than assuming a tree.
  supcmd=$(ps -o command= -p "${${$(pids_for 'civvis-game-superviso[r]\.sh')%% *}:-0}" 2>/dev/null)
  tree=${${supcmd##* }:h:h:h}
  [[ -n $tree && -f $tree/Cargo.toml ]] && print -r -- "$tree" || print -r -- "$REPO"
}

version_report() {
  local pin tree head main behind batch
  pin=$(cat "$PINFILE" 2>/dev/null || print -r -- head)
  tree=$(play_tree)
  if [[ -z $pin || $pin == head ]]; then
    say "  pin        head — every batch fetches origin/main and refuses to run if it is not exact"
  elif [[ -f $pin/Cargo.toml ]]; then
    say "  pin        $pin"
    say "             ⚠ PINNED TO A TREE — batches do NOT track GitHub"
  else
    say "  pin        $pin"
    say "             ⚠⚠ PIN NAMES NO TREE — the supervisor refuses every cycle ('no tree at ...')"
    say "             fix: printf 'head\n' > $PINFILE   (takes effect next cycle, no restart)"
  fi
  head=$(git -C "$tree" rev-parse --short HEAD 2>/dev/null)
  main=$(git -C "$tree" rev-parse --short origin/main 2>/dev/null)
  behind=$(git -C "$tree" rev-list --count HEAD..origin/main 2>/dev/null)
  say "  tree       ${tree:t}"
  if [[ -n $head && -n $main ]]; then
    if [[ $head == $main ]]; then
      say "  revision   $head == origin/main — current"
    else
      say "  revision   $head, origin/main $main — ${behind:-?} commit(s) behind"
    fi
  fi
  # ⚠ /dev/null is a file argument, not decoration. A seat that has played no
  # game has no climb log, the substitution is then empty, and a grep with no
  # file reads the terminal: `civvis-games status` sat there until Ctrl-C on
  # the M4 Max's first day back (2026-12-11).
  batch=$(grep -h "batch pinned to" /dev/null $(ls -t "$HOME"/civvis-climb-logs/climb-*.log 2>/dev/null | head -1) 2>/dev/null | tail -1)
  [[ -n $batch ]] && say "  live batch ${batch##*to }"
  # ⚠ Forced genome arms change WHAT THE SEAT IS PLAYING and therefore what a
  # ladder row means, but they live in a file no other report mentions — a
  # sibling session set barbarian-hunt on 2026-08-21 and two batches ran with it
  # before anyone looked. Surface it beside the revision, where it belongs.
  # Since 2026-09-09 the versioned list is `deploy/live-force-on.txt` in the
  # tree that builds, and the home file is a LOCAL OVERRIDE the supervisor
  # honours only while it is non-empty — say both, and shout when they differ,
  # because then this seat's rows are not comparable with the fleet's.
  local forced="$HOME/.civvis-live-force-on" repo_forced="$tree/deploy/live-force-on.txt"
  local repo_list="" local_list=""
  [[ -r $repo_forced ]] && repo_list=$(tr -d '\n' < "$repo_forced")
  if [[ -n ${CIVVIS_WITH_FILE:-} ]]; then
    say "  ⚠ forced    CIVVIS_WITH_FILE=$CIVVIS_WITH_FILE is set in THIS shell; the supervisor reads its own environment, see supervisor.log 'source='"
  fi
  if [[ -e $repo_forced ]]; then
    say "  forced     ${repo_list:-none}  (repo deploy/live-force-on.txt in ${tree:t})"
  else
    say "  forced     no deploy/live-force-on.txt in ${tree:t} — stock deployment genome unless a local file overrides"
  fi
  if [[ -s $forced ]]; then
    local_list=$(tr -d '\n' < "$forced")
    # Forced tags are a set: order and duplicates do not change the arm.
    local -a local_tags repo_tags
    local_tags=("${(@s:,:)local_list}")
    repo_tags=("${(@s:,:)repo_list}")
    if [[ "${(j:,:)${(@ou)local_tags}}" == "${(j:,:)${(@ou)repo_tags}}" ]]; then
      say "  ⚠ forced    ${forced/#$HOME/~} equals the repo list (set $(stat -f %Sm "$forced")); delete it to track the repository"
    else
      say "  ⚠⚠ OVERRIDE  ${forced/#$HOME/~} = $local_list  (set $(stat -f %Sm "$forced"))"
      say "             DIFFERS from the repo list — the seat plays the LOCAL list and its ladder rows are not the fleet's arm"
    fi
  fi
  local withheld="${CIVVIS_WITHOUT:-}"
  [[ -n $withheld ]] && say "  ⚠ withheld  $withheld"
}

set_intent() { print -r -- "$1" > "$INTENTFILE" }

victory_report() {
  # These are saved inputs, not a claim about an already-running supervisor.
  # The standing file wins over its --victory argument at each game boundary.
  python3 - "$(play_tree)/tools/civ6_play.py" \
    "${CIVVIS_VERIFICATION_POLICY:-$HOME/.civvis-verification-policy}" \
    "${CIVVIS_VICTORY_LANE_FILE:-$HOME/.civvis-victory-lane}" <<'PYTHON'
import ast
from pathlib import Path
import sys

source, policy_path, lane_path = map(Path, sys.argv[1:])
print("saved victory settings (policy at host launch; override at each game):")
try:
    # Read the same source constants as the climber without importing the GUI
    # controller, which is unnecessary and may not be available to status.
    constants = {}
    for node in ast.parse(source.read_text()).body:
        if isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and target.id in (
                    "DEFAULT_CIVVIS_VICTORY", "VICTORY_LANES"
                ):
                    constants[target.id] = ast.literal_eval(node.value)
    requested = constants["DEFAULT_CIVVIS_VICTORY"]
    lanes = constants["VICTORY_LANES"]
except (OSError, SyntaxError, ValueError, KeyError) as error:
    print(f"  cannot read victory definitions from {source}: {error}")
    sys.exit(0)
origin = "tree default"
try:
    policy_text = policy_path.read_text()
except FileNotFoundError:
    policy_text = ""
except OSError as error:
    print(f"  cannot read policy {policy_path}: {error}")
    sys.exit(0)
for line in policy_text.splitlines():
    # Match the launcher's whitespace/comment handling; never source shell.
    line = "".join(line.split("#", 1)[0].split())
    if line.startswith("CIVVIS_VICTORY="):
        requested = line.split("=", 1)[1]
        origin = str(policy_path)
print(f"  requested  {requested} ({origin})")
try:
    lane = lane_path.read_text(encoding="utf-8", errors="replace").strip()
except FileNotFoundError:
    lane = ""
except OSError as error:
    print(f"  override   unreadable; climber ignores it: {lane_path}: {error}")
    sys.exit(0)
if not lane:
    print(f"  override   none ({lane_path})")
elif lane not in lanes:
    print(f"  override   {lane!r} is invalid; climber ignores it ({lane_path})")
elif lane != requested:
    print(f"  OVERRIDE   {lane} replaces {requested} ({lane_path})")
else:
    print(f"  override   {lane}, same as requested ({lane_path})")
PYTHON
}

intent_is_running() {
  [[ -r "$INTENTFILE" ]] && [[ "$(<"$INTENTFILE")" == running ]]
}

intent_is_terminal() {   # only an explicit operator start may launch the loop
  [[ -r "$INTENTFILE" ]] && [[ "$(<"$INTENTFILE")" == terminal ]]
}

intent_report() {
  if [[ -r "$INTENTFILE" ]]; then
    print -r -- "$(<"$INTENTFILE")"
  else
    print -r -- "missing"
  fi
}

relaunch_ladder() {
  if [[ -n $(pids_for 'civvis-interactive-hos[t]\.sh') ]]; then
    say "  ladder: an interactive host is already up"
  elif terminal_starter_configured; then
    if [[ ! -f "$TERMINAL_STARTER" || ! -x "$TERMINAL_STARTER" ]]; then
      say "  ladder: configured terminal starter is not executable: $TERMINAL_STARTER"
      return 1
    fi
    CIVVIS_LADDER_KEEP_WINDOW=1 "$TERMINAL_STARTER" "$(launcher)"
  else
    # The ladder must start THROUGH Terminal: installing the control mod writes
    # inside Civ6.app and macOS grants that to Terminal, not to launchd. `-g`
    # opens the document without activating Terminal.
    open -g -a Terminal "$(launcher)" && say "  ladder: asked Terminal to start the loop via ${$(launcher):t}"
  fi
}

# Every game waits at a locked screen and only a person can open it. The games
# were turned on at 2026-12-17 19:22Z with the screen locked and played nothing
# for 42 hours, because nothing here said so.
locked_report() {
  ioreg -n Root -d1 2>/dev/null | grep -q 'CGSSessionScreenIsLocked"=Yes' || return 0
  say "  ⛔ SCREEN LOCKED: no game starts until somebody unlocks this Mac"
}

# What the games compare (docs/LIVE_SCREEN.md), or loudly that they do not.
screen_report() {
  python3 "$REPO/tools/live_screen.py" check 2>/dev/null | sed 's/^/  live screen: /'
  return 0
}

terminal_starter_configured() {
  [[ -n ${CIVVIS_TERMINAL_STARTER:-} || -e "$TERMINAL_STARTER" || -L "$TERMINAL_STARTER" ]]
}

case ${1:-status} in

on)
  mode=$(control_mode)
  if [[ $mode == unattended ]]; then
    want=running
    reason=${2:-"operator: run both lanes indefinitely"}
  elif [[ $mode == terminal ]]; then
    want=terminal
    reason=${2:-"operator: start a Terminal-controlled ladder session"}
  else
    say "== refusing to turn the game lanes on =="
    say "  CIVVIS_CONTROL='$mode' in $POLICY must be terminal or unattended"
    exit 2
  fi
  say "== turning the game lanes ON =="
  victory_report
  # Pin the version before granting authorization. A watchdog tick that lands
  # between these steps can therefore only start the exact head the operator
  # just requested, never an old tree-pinned batch.
  pin_now=$(cat "$PINFILE" 2>/dev/null || true)
  if [[ $pin_now == head ]]; then
    say "  version:   pin already tracks origin/main"
  else
    printf 'head\n' > "$PINFILE"
    if [[ -n $pin_now ]]; then
      say "  version:   pin was '$pin_now' — reset to head so batches track origin/main"
    else
      say "  version:   pin was absent — wrote head so batches track origin/main"
    fi
  fi
  if ! python3 "$LIVE_PAUSE" resume >/dev/null 2>&1; then
    set_intent stopped
    say "  refusing: could not clear the live pause; intent remains stopped"
    exit 1
  fi
  say "  live pause request cleared; the game reports its resume acknowledgement separately"
  if ! python3 "$GAMELOCK" --resume >/dev/null 2>&1; then
    set_intent stopped
    say "  refusing: could not clear the operator halt; intent remains stopped"
    exit 1
  fi
  set_intent "$want"
  if [[ "$(intent_report)" != "$want" ]]; then
    python3 "$GAMELOCK" --halt --reason "civvis-games on could not record verification intent" >/dev/null 2>&1 || true
    say "  refusing: could not record $want intent at $INTENTFILE"
    exit 1
  fi
  say "  operator halt cleared (${reason}); explicit verification intent recorded: $want"
  if [[ $want == terminal ]]; then
    # No service is loaded here, and none that is already loaded can act: each
    # asks for the exact intent `running`.
    if terminal_starter_configured; then
      say "  control:   terminal — using this host's explicit ladder starter"
    else
      say "  control:   terminal — the loop plays in its 'CIVVIS managed ladder' window"
    fi
    say "             no keeper, watchdog or background league starts or recovers a game"
    relaunch_ladder || exit $?
  else
    say "  services:"
    ensure_job "$LADDER_JOB"
    ensure_job "$SPECTATOR_JOB"
    if terminal_starter_configured; then
      relaunch_ladder || exit $?
    else
      relaunch_ladder
    fi
    say "  spectator: KeepAlive brings it back within ~60s"
  fi
  screen_report
  locked_report
  say ""
  say "watch it:  tail -f ~/Library/Logs/civvis-ladder.log"
  say "retire one game: civvis-games retire"
  say "turn off:  civvis-games off"
  ;;

retire)
  reason=${2:-"operator: retire current verification game"}
  if ! intent_is_running && ! intent_is_terminal; then
    say "== refusing retirement =="
    say "  verification intent is $(intent_report); use civvis-games on before requesting a replacement"
    exit 2
  fi
  # A retirement replaces one live game; it is not an alternate spelling of
  # `off`.  Refuse an explicitly halted lane so the command cannot claim that a
  # successor will arrive when the operator has told all supervisors to stop.
  if python3 "$GAMELOCK" --halt-status >/dev/null 2>&1; then
    say "== retiring the active game =="
    say "  refused: the game lanes are OFF; use civvis-games on before requesting a replacement"
    exit 2
  fi
  say "== retiring the active game =="
  # CIVVIS_RETIRE_RESTART=1 (the page's New game): the next run restarts the
  # game inside the running Civ VI instead of relaunching it.
  restart_flag=()
  [[ "${CIVVIS_RETIRE_RESTART:-0}" == 1 ]] && restart_flag=(--restart)
  python3 "$REPO/tools/civ6_control/operator_retire.py" request \
    --runs-root "$RUN_ROOT" --reason "$reason" "${restart_flag[@]}"
  retire_status=$?
  if (( retire_status != 0 )); then
    exit "$retire_status"
  fi
  say "  requested Civilization VI's native Retire action; no process was stopped"
  say "  lane remains ON; after operator_retired is recorded, the supervisor starts the next game"
  ;;

off)
  reason=${2:-"operator: stop the game lanes"}
  say "== turning the game lanes OFF =="
  # Close the authorization first. Even if writing the halt marker or the
  # process teardown takes time, no keeper may interpret the gap as permission
  # to start a replacement.
  set_intent stopped
  python3 "$GAMELOCK" --halt --reason "$reason" >/dev/null 2>&1
  say "  operator halt set — no boundary will start new work; verification intent: stopped"
  # Youngest first: the climb TERMs what it can, then anything it orphaned.
  term_wait "climb"           'civ6_civvis_clim[b]\.py'        30
  term_wait "play harness"    'civ6_pla[y]\.py'                80
  term_wait "brain"           'civ6_brai[n]\.py'               20
  term_wait "mirror follower" 'tools/follo[w]\.py'             15
  term_wait "popup clearer"   'popup_clea[r]\.py'              15
  term_wait "supervisor"      'civvis-game-superviso[r]\.sh'   20
  term_wait "interactive host" 'civvis-interactive-hos[t]\.sh' 15
  term_wait "keepers"         'civvis-(mirror|popup)-keepe[r]\.sh' 15
  term_wait "mirror server"   'civvis pla[y] --mirror'         15
  # The spectator stands itself down on the halt; give it a moment to notice.
  sleep 3
  term_wait "spectator game"  'civvis pla[y] .*--leagu[e]'     20
  if [[ -n $(pids_for 'Civ6_Ex[e]') ]]; then
    say "  ⚠ Civilization VI is still up: $(pids_for 'Civ6_Ex[e]')"
    say "    quit it from the app — never hard-kill the core, it wedges."
  else
    say "  Civilization VI is closed"
  fi
  say ""
  say "the launchd services stay loaded and honour the halt, so nothing restarts."
  say "to end one active game but keep playing: civvis-games retire"
  say "turn on:  civvis-games on"
  ;;

ensure)
  # Idempotent recovery, never an authorization mechanism. Missing intent is
  # stopped, and a halt is never aged out: only `civvis-games on` may clear it.
  if ! intent_is_running; then
    say "verification intent=$(intent_report) — leaving the lanes down"
    exit 0
  fi
  if halt=$(python3 "$GAMELOCK" --halt-status 2>&1); then
    say "verification intent=running but explicit halt is active — leaving the lanes down: $halt"
    exit 0
  fi
  if [[ -z $(pids_for 'civ6_pla[y]\.py') && -z $(pids_for 'civvis-interactive-hos[t]\.sh') ]]; then
    say "verification intent=running and no ladder chain is up — recovering it"
    relaunch_ladder
  fi
  ;;

status)
  say "== civvis game lanes =="
  say "intent:    $(intent_report) at ${INTENTFILE/#$HOME/~} (only exact 'running' authorizes recovery)"
  say "control:   $(control_mode) (CIVVIS_CONTROL in ${POLICY/#$HOME/~}; terminal = explicit starts only, nothing recovers it)"
  # ⚠ The mirror publishes every turn whether or not anything shows it. On
  # 2026-12-11 it served a whole game to no viewer because this host had never
  # opted in, and nothing here said so.
  mirror_intent=${CIVVIS_MIRROR_BROWSER_INTENT_FILE:-$HOME/.civvis-mirror-browser-intent}
  if [[ "$(tr -d '[:space:]' < "$mirror_intent" 2>/dev/null)" == managed ]]; then
    say "mirror:    managed — the follower opens and restores the CIVVIS mirror in Chrome, beside the game"
  else
    say "mirror:    manual — no Chrome window is opened or restored; opt in with: printf 'managed\\n' > ${mirror_intent/#$HOME/~}"
  fi
  # Which wins are recorded and saved to the Desktop, and whether anything is
  # doing it (win_clips.py). A host nobody asked says so, and how to ask.
  say "win clips: $(python3 "$OPS/win_clips.py" status 2>&1 | head -1)"
  say "live pause: $(python3 "$LIVE_PAUSE" status 2>&1)"
  if halt=$(python3 "$GAMELOCK" --halt-status 2>&1); then
    say "switch:    OFF — ${halt}"
  else
    say "switch:    ON — no operator halt"
  fi
  screen_report
  locked_report
  # A host fault holds the ladder whatever the switch says (civ6_control/host_health.py).
  if host_fault=$(python3 "$REPO/tools/civ6_control/host_health.py" --show 2>/dev/null); then
    say "host:      NEEDS AN OPERATOR — ${host_fault}"
  fi
  say "services:  ${LADDER_JOB}: $(job_state $LADDER_JOB)"
  say "           ${LEDGER_PUBLISH_JOB}: $(job_state $LEDGER_PUBLISH_JOB)"
  say "           ${SPECTATOR_JOB}: $(job_state $SPECTATOR_JOB)"
  pending_tags=$(python3 "$REPO/tools/civ6_ladder.py" pending --all-lanes 2>/dev/null || true)
  if [[ -n "$pending_tags" ]]; then
    pending_count=$(print -r -- "$pending_tags" | wc -l | tr -d ' ')
    say "ledger:    ${pending_count} unpublished run(s) pending catch-up"
  else
    say "ledger:    all logged runs published"
  fi
  if [[ -x "$WRAPPER" ]]; then
    say "entry:     ${WRAPPER/#$HOME/~} -> $(readlink "$WRAPPER" 2>/dev/null || print -r -- '(a file of its own)')"
  else
    say "entry:     stock launcher ${STOCK_LAUNCHER:t} (no ${WRAPPER/#$HOME/~}; run civvis-install-host-automation.sh)"
  fi
  say ""
  say "version (what the next batch will build):"
  version_report
  say ""
  victory_report
  say ""
  say "ladder lane (Firaxis Civ VI):"
  for label pattern in \
      "watchdog-started host" 'civvis-interactive-hos[t]\.sh' \
      "supervisor"            'civvis-game-superviso[r]\.sh' \
      "climb"                 'civ6_civvis_clim[b]\.py' \
      "play harness"          'civ6_pla[y]\.py' \
      "Civ VI"                'Civ6_Ex[e]' \
      "mirror follower"       'tools/follo[w]\.py'; do
    found=$(pids_for "$pattern")
    printf '  %-22s %s\n' "$label" "${found:-—}"
  done
  run=$(ls -td "$RUN_ROOT"/*/ 2>/dev/null | head -1)
  if [[ -n $run && -f "$run/events.jsonl" ]]; then
    turn=$(grep -o '"turn": [0-9]*' "$run/events.jsonl" 2>/dev/null | tail -1 | tr -dc 0-9)
    say "  newest run           $(basename $run) (turn ${turn:-?}, $(stat -f %Sm "$run/events.jsonl"))"
    if [[ -f "$run/operator-retire-request.json" && ! -f "$run/operator-retire.json" ]]; then
      say "  retirement           requested — awaiting native in-game retirement acknowledgement"
    elif [[ -f "$run/operator-retire.json" ]]; then
      say "  retirement           recorded — operator_retired"
    fi
  fi
  say ""
  say "recent live-game wins (Firaxis Civ VI):"
  wins_report 5
  say ""
  say "spectator lane (headless CIVVIS league):"
  printf '  %-22s %s\n' "supervisor" "${$(pids_for 'spectator_superviso[r]\.py'):-—}"
  printf '  %-22s %s\n' "game" "${$(pids_for 'civvis pla[y] .*--leagu[e]'):-—}"
  ;;

wins)
  say "== live-game wins =="
  wins_report "${2:-20}"
  ;;

*)
  say "usage: civvis-games {on|retire|off|status|wins [n]|ensure} [reason]"
  exit 64
  ;;
esac
