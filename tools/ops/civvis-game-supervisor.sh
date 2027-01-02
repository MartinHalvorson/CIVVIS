#!/bin/zsh
# Keep Civ 6 games playing, one per fresh build of CIVVIS head.
#
# The climb pins a revision per batch and ENDS the batch when main moves
# ("THE BUILD CHANGED MID-BATCH"). That is correct for measurement and it is
# also the operator's requirement -- each game starts from a fresh build of
# head -- but nothing restarted it, so every merged PR silently stopped the
# games. This supervises that cycle: pull, build, play ONE game, repeat.
#
# ⚠⚠⚠ NEVER `pkill -9` CIVILIZATION VI HERE. Repeated hard kills wedge the game
# core: it relaunches, renders the menu, loads a map -- and the InGame gameplay
# context never starts, so the agent emits NOTHING. The harness then reads "no
# game started", runs `return_to_main_menu`, and that walks into "are you sure
# you wish to quit". Measured 2026-08-10: runs civvis-20260810T125137Z and
# ...T153127Z both ended with exactly 22 `autoclose_armed` events and ZERO
# `agent` events, after this script's own teardown had -9'd the game.
# `civ6_launch.py --stop/--restart` is the documented clean path and it cleared
# it in ten seconds. See civvis-civ6-the-game-core-wedges-after-hard-kills.
set -u
# zsh nices every `&` job +5 by default; the next-head prebuild sets its own
# priority explicitly (tools/test_ops_background_priority.py).
unsetopt BG_NICE
export PATH="$HOME/.cargo/bin:$PATH"
# ⚠ PINNED to a known-good revision while `main`'s mod is broken. HEAD reaches
# the in-game map and the agent context NEVER loads (22 autoclose events, zero
# agent events), so no turn is ever played. 597157c3 seats the agent and plays.
# Bisected 2026-08-10; the break is in bcb75f97 (#1474) or 8c9de1bf (#1478).
# Set CIVVIS_PIN=head to go back to tracking main once that is fixed.
# Re-read EVERY cycle from a one-line file, so the tree can be switched without
# killing a game in progress. Contents: an absolute path to the tree to play
# from, or "head" to track origin/main in $HEAD_REPO below.
PINFILE=${CIVVIS_PINFILE:-$HOME/.civvis-play-pin}
INTENTFILE=${CIVVIS_OPERATOR_INTENT_FILE:-${CIVVIS_INTENTFILE:-$HOME/.civvis-operator-intent}}
# How old a fetched `origin/main` may be and still be worth playing when GitHub
# is unreachable. See the refusal this guards, below. Six hours keeps an
# unattended overnight host producing games through a network blip without ever
# letting it report a night of results for a program main has moved past; `0`
# restores the old behaviour of refusing on any fetch failure.
HEAD_FETCH_GRACE_S=${CIVVIS_HEAD_FETCH_GRACE_S:-21600}
# How long the boundary may have spent since its own fetch of `origin/main`
# before the launch fetches again. See "head recheck" below.
HEAD_RECHECK_AFTER_S=${CIVVIS_HEAD_RECHECK_AFTER_S:-15}
# A boundary that took this long between its fetch and its recheck launches the
# head it built even when origin/main has moved; 0 always rebuilds. See "head
# recheck".
HEAD_CHASE_LIMIT_S=${CIVVIS_HEAD_CHASE_LIMIT_S:-300}
# ⚠⚠ THE TREE THIS SUPERVISOR PLAYS FROM IS DERIVED, NOT TYPED. It used to read
# `REPO=/Users/civvis/CIVVIS`, which is a path that exists on exactly one
# machine in the fleet. Everywhere else the supervisor reached `cd "$REPO"`,
# logged "no tree at ...", slept 60s and did that forever — so on this host it
# was never installable and the ladder loop was hand-started from a terminal
# instead. That is how the loop came to be a process nobody supervised, and how
# 2026-08-17 lost 14.3 hours of attempts to a session that simply ended.
# `$0` is this script inside `<tree>/tools/ops/`, so the tree is three levels
# up. Resolved ONCE here, before the loop's `cd`, and overridable for a test.
HEAD_REPO=${CIVVIS_HEAD_REPO:-${0:A:h:h:h}}
LOGS=$HOME/civvis-climb-logs
# Named league genomes were retired in #2357.  The live decider now selects
# `AdvancedAi::new()` with the gene ledger applied when --strategy is ABSENT;
# that deployment genome has all and only its default-on genes.  civvis-orders
# deliberately rejects every --strategy value rather than silently running a
# different agent, so an inherited pre-retirement CIVVIS_STRATEGY must never be
# forwarded into a verification game.  Keep it only long enough to make the
# override visible in the supervisor log below.
REQUESTED_RETIRED_STRATEGY=${CIVVIS_STRATEGY:-}
# `CIVVIS_WITHOUT` is the explicit LIVE A/B gate for already registered
# treatments.  It is deliberately empty by default: a comma-separated value
# (for example `war-economy`) changes this batch's controller, and
# `civ6_play.py` writes the resolved withheld list into every summary.  Do not
# turn a native screen result into a deployment change here; name the arm,
# run its comparable control, and let the ladder read both.
WITHHELD=${CIVVIS_WITHOUT:-}
WITHOUT_ARGS=()
if [[ -n "$WITHHELD" ]]; then
  for treatment in ${(s:,:)WITHHELD}; do
    [[ -n "$treatment" ]] || continue
    WITHOUT_ARGS+=(--without "$treatment")
  done
fi
# `CIVVIS_WITH` is the matching explicit verification gate for a ledger-held
# live treatment.  Unlike `CIVVIS_WITHOUT`, it cannot change deployment: the
# decider accepts only a named treatment that the gene ledger has withheld,
# and records the forced list in every run's genome event and ladder row.
# Keep it empty in ordinary operation; a comma-separated value (for example
# `amenity-project-preemption`) is a labeled force-on arm, not a promotion.
FORCED_ENV=${CIVVIS_WITH:-}
# A GUI-capable interactive host cannot acquire a new environment variable
# after it has started, so an authorized operator otherwise has to restart the
# host merely to schedule a labeled arm.  Read this file only between batches:
# its absence (or an empty file) is exactly the ordinary deployment genome;
# its one comma-separated line is the same explicit `CIVVIS_WITH` value.  The
# per-batch read is deliberate: editing the file can never alter a game that is
# already running, and one three-attempt batch retains one recorded identity.
#
# Three files can carry that line, and exactly one is read per batch:
#   1. `CIVVIS_WITH_FILE`         an explicit path handed to this process;
#   2. `~/.civvis-live-force-on`  a LOCAL OPERATOR OVERRIDE, honoured only
#                                 while it exists AND is non-empty, and logged
#                                 as an override every batch it wins;
#   3. `deploy/live-force-on.txt` in the tree being built -- the versioned,
#                                 reviewed list, the same on every account and
#                                 machine that plays main.
# Before 2026-09-09 only the local file existed, so what the seat played was
# invisible to the repository and differed per account: one night's ladder
# rows carried a six-tag arm while another account's file named nine others.
# The repository file is the source of truth; a local file is a deliberate,
# visible departure from it.  To play the STOCK genome on a seat whose tree
# carries a repo list, point `CIVVIS_WITH_FILE` at an empty file (`/dev/null`
# does): an empty local override no longer means "none", it means "no
# override".
#
# Whichever list wins here, a seat whose ASSIGNED lane has a file in the
# played tree's `deploy/lane-force-on/` (`science.txt` for `--victory
# science`) plays that file's genes ON TOP of it: `civ6_play.py` adds them
# per game (`apply_lane_force`, `tools/lane_force.py`), never replacing this
# list, and records them apart as the summary's `lane_forced`. A tag this
# batch's `CIVVIS_WITHOUT` names is not added, and a tag the decider refuses
# is dropped with a line in the play log, never the batch. To turn lane files
# off on this host without a code change: `CIVVIS_LANE_FORCE=0` in this
# process's environment, or the line `CIVVIS_LANE_FORCE=0` in the host policy
# file (`~/.civvis-verification-policy`, re-read at every game, so no
# restart is needed).
FORCE_FILE_ENV=${CIVVIS_WITH_FILE:-}
LOCAL_FORCE_FILE=$HOME/.civvis-live-force-on
REPO_FORCE_FILE_REL=deploy/live-force-on.txt
FORCE_FILE=""
FORCED=""
FORCE_SOURCE="none"
WITH_ARGS=()

# Read one force-on file into REPLY, refusing the batch (return 1) on the
# faults that would otherwise file the wrong arm under a plausible-looking
# ladder row.  Whitespace rejects accidental multi-line files: treatment
# names are hyphenated tokens and the decider receives every comma member as
# its own quoted `--with` word below.
read_force_file() {
  local path=$1
  REPLY=""
  [[ -e "$path" ]] || return 0
  if [[ ! -r "$path" ]]; then
    say "force-on file exists but is unreadable ($path); refusing batch"
    return 1
  fi
  REPLY=$(<"$path")
  if [[ "$REPLY" == *[[:space:]]* ]]; then
    say "force-on file contains whitespace ($path); refusing batch"
    return 1
  fi
  return 0
}

# Resolve the force-on selection once at the no-game batch boundary, in the
# order above.  A bad or conflicting operator request must stop before
# build/launch rather than fall through to an unlabelled control.  `$REPO` is
# the tree this cycle builds; the repo file is read from there so a pinned
# tree plays its own list.
resolve_forced_arm() {
  local from_file="" repo_list="" local_list=""
  FORCED="$FORCED_ENV"
  FORCE_SOURCE="environment"
  [[ -n "$FORCED" ]] || FORCE_SOURCE="none"
  FORCE_FILE=""

  read_force_file "${REPO:-.}/$REPO_FORCE_FILE_REL" || return 1
  repo_list=$REPLY
  if [[ -n "$FORCE_FILE_ENV" ]]; then
    read_force_file "$FORCE_FILE_ENV" || return 1
    from_file=$REPLY
    FORCE_FILE=$FORCE_FILE_ENV
    FORCE_SOURCE="env-file:$FORCE_FILE_ENV"
  elif [[ -s "$LOCAL_FORCE_FILE" ]]; then
    read_force_file "$LOCAL_FORCE_FILE" || return 1
    local_list=$REPLY
    from_file=$local_list
    FORCE_FILE=$LOCAL_FORCE_FILE
    FORCE_SOURCE="local-override:$LOCAL_FORCE_FILE"
    # Forced tags are a set: order and duplicates do not change the arm.
    local -a local_tags repo_tags
    local_tags=("${(@s:,:)local_list}")
    repo_tags=("${(@s:,:)repo_list}")
    if [[ "${(j:,:)${(@ou)local_tags}}" == "${(j:,:)${(@ou)repo_tags}}" ]]; then
      say "force-on LOCAL OVERRIDE $LOCAL_FORCE_FILE is in effect and equals the repo list ($REPO_FORCE_FILE_REL); delete it to track the repository"
    else
      say "force-on LOCAL OVERRIDE $LOCAL_FORCE_FILE is in effect: playing ${local_list} instead of the repo list ${repo_list:-none} ($REPO_FORCE_FILE_REL)"
    fi
  elif [[ -e "${REPO:-.}/$REPO_FORCE_FILE_REL" ]]; then
    from_file=$repo_list
    FORCE_FILE="${REPO:-.}/$REPO_FORCE_FILE_REL"
    FORCE_SOURCE="repo:$REPO_FORCE_FILE_REL"
  fi

  if [[ -n "$from_file" ]]; then
    if [[ -n "$FORCED" && "$FORCED" != "$from_file" ]]; then
      if [[ "$FORCE_SOURCE" == repo:* ]]; then
        # An explicit CIVVIS_WITH is an operator act; the repo list is only
        # the default it departs from.  Say so and play the explicit value.
        say "CIVVIS_WITH=$FORCED overrides the repo list ${from_file} ($REPO_FORCE_FILE_REL)"
        FORCE_SOURCE="environment"
        FORCE_FILE=""
      else
        say "force-on file $FORCE_FILE ($from_file) conflicts with CIVVIS_WITH ($FORCED); refusing batch"
        return 1
      fi
    else
      FORCED="$from_file"
    fi
  elif [[ -z "$FORCED" ]]; then
    FORCE_SOURCE="none"
  fi

  WITH_ARGS=()
  if [[ -n "$FORCED" ]]; then
    for treatment in ${(s:,:)FORCED}; do
      [[ -n "$treatment" ]] || continue
      WITH_ARGS+=(--with "$treatment")
    done
  fi
}
# `CIVVIS_SCREEN_GENE` / local `.civvis-live-screen-gene` /
# `deploy/live-screen-slot.txt`: the gene tags, commas between them, whose
# on/off arms every game of the batch is DEALT from its own run tag
# (`civ6_civvis_climb.py --screen-gene`, docs/LIVE_SCREEN.md).  The climb
# decides which of them one game can carry (`live_screen.deal`); this only reads
# the line and shouts about a slot that compares nothing.  When neither
# `CIVVIS_SCREEN_GENE` nor a non-empty local slot file is set,
# `deploy/live-screen-slot.txt` in the tree being built supplies the versioned
# default (`repo:deploy/live-screen-slot.txt`).  Unlike the
# force-on file, a bad screen loses the SCREEN and the batch plays unarmed:
# the force file refuses a batch because a mislabelled arm would be filed as
# deployment, whereas an undealt screen is exactly deployment, and a typo in
# this file must not stop an unattended ladder.  Same strict one-line,
# no-whitespace format, read at the same no-game boundary.
SCREEN_FILE=${CIVVIS_SCREEN_GENE_FILE:-$HOME/.civvis-live-screen-gene}
REPO_SCREEN_FILE_REL=deploy/live-screen-slot.txt
SCREEN_ENV=${CIVVIS_SCREEN_GENE:-}
SCREEN_GENE=""
SCREEN_SOURCE="none"
SCREEN_ARGS=()
# Opt-in between-game live screen slot auto-replenishment driven by
# `tools/live_screen.py refill --apply`. OFF by default so this supervisor
# never mutates `~/.civvis-live-screen-gene` unless explicitly armed via either:
#   - `CIVVIS_LIVE_SCREEN_REFILL_AUTO=1` (env var; `0`/`off`/`false` forces off), OR
#   - creating `~/.civvis-live-screen-refill-auto` (overridable via
#     `CIVVIS_LIVE_SCREEN_REFILL_FILE`; contents `0`/`off`/`false` disable).
LIVE_SCREEN_REFILL_AUTO_ENV=${CIVVIS_LIVE_SCREEN_REFILL_AUTO:-}
LIVE_SCREEN_REFILL_FILE=${CIVVIS_LIVE_SCREEN_REFILL_FILE:-$HOME/.civvis-live-screen-refill-auto}
LIVE_SCREEN_REFILL_PREFER=${CIVVIS_LIVE_SCREEN_REFILL_PREFER:-menu}

live_screen_refill_enabled() {
  case "${LIVE_SCREEN_REFILL_AUTO_ENV:l}" in
    1|true|yes|on|auto) return 0 ;;
    0|false|no|off) return 1 ;;
  esac
  [[ -e "$LIVE_SCREEN_REFILL_FILE" && -r "$LIVE_SCREEN_REFILL_FILE" ]] || return 1
  local val=""
  val=$(<"$LIVE_SCREEN_REFILL_FILE")
  val=${val//[[:space:]]/}
  case "${val:l}" in
    0|false|no|off) return 1 ;;
    *) return 0 ;;
  esac
}

apply_live_screen_refill() {
  live_screen_refill_enabled || return 0
  if [[ -n "$SCREEN_ENV" ]]; then
    say "live screen refill: CIVVIS_SCREEN_GENE is set in environment; keeping environment screen"
    return 0
  fi
  if [[ "$LIVE_SCREEN_REFILL_PREFER" != (menu|ranking) ]]; then
    say "live screen refill: invalid CIVVIS_LIVE_SCREEN_REFILL_PREFER='$LIVE_SCREEN_REFILL_PREFER' (expected menu or ranking); keeping existing slot $SCREEN_FILE"
    return 0
  fi
  local screen_tool="${REPO:-$HEAD_REPO}/tools/live_screen.py"
  local menu_file="${REPO:-$HEAD_REPO}/deploy/live-screen-rules.txt"
  if [[ ! -f "$screen_tool" || ! -f "$menu_file" ]]; then
    say "live screen refill: tool or menu missing at ${REPO:-$HEAD_REPO}; keeping existing slot $SCREEN_FILE"
    return 0
  fi
  local out="" before="" after="" rc=0
  out=$(CIVVIS_WITH="$FORCED" CIVVIS_WITHOUT="$WITHHELD" CIVVIS_SCREEN_GENE="" \
      python3 "$screen_tool" refill --apply \
      --slot "$SCREEN_FILE" \
      --menu "$menu_file" \
      --prefer "$LIVE_SCREEN_REFILL_PREFER" \
      --allow-ranking-fallback 2>>"$SUP")
  rc=$?
  if (( rc != 0 )); then
    say "live screen refill: refill failed or found no eligible rules (exit $rc); keeping existing slot $SCREEN_FILE"
    return 0
  fi
  before=$(print -r -- "$out" | sed -n 's/^  before: //p' | head -n 1)
  after=$(print -r -- "$out" | sed -n 's/^  after:  //p' | head -n 1)
  if [[ -n "$after" && "$before" != "$after" ]]; then
    say "live screen refill: replenished $SCREEN_FILE (${before:-<empty>} -> $after)"
  fi
  return 0
}

resolve_screen_gene() {
  local from_file="" repo_screen_file="${REPO:-.}/$REPO_SCREEN_FILE_REL"
  SCREEN_GENE="$SCREEN_ENV"
  SCREEN_SOURCE="environment"
  [[ -n "$SCREEN_GENE" ]] || SCREEN_SOURCE="none"
  SCREEN_ARGS=()

  if [[ -e "$SCREEN_FILE" ]]; then
    if [[ ! -r "$SCREEN_FILE" ]]; then
      say "⛔ LIVE SCREEN SLOT IDLE: screen-gene file exists but is unreadable ($SCREEN_FILE); no screen this batch"
      SCREEN_GENE=""; SCREEN_SOURCE="none"
      return 0
    fi
    from_file=$(<"$SCREEN_FILE")
    if [[ "$from_file" == *[[:space:]]* ]]; then
      say "⛔ LIVE SCREEN SLOT IDLE: screen-gene file contains whitespace ($SCREEN_FILE); no screen this batch"
      SCREEN_GENE=""; SCREEN_SOURCE="none"
      return 0
    fi
    if [[ -n "$from_file" ]]; then
      if [[ -n "$SCREEN_GENE" && "$SCREEN_GENE" != "$from_file" ]]; then
        say "⛔ LIVE SCREEN SLOT IDLE: screen-gene file conflicts with CIVVIS_SCREEN_GENE; no screen this batch"
        SCREEN_GENE=""; SCREEN_SOURCE="none"
        return 0
      fi
      SCREEN_GENE="$from_file"
      SCREEN_SOURCE="file:$SCREEN_FILE"
    fi
  fi
  if [[ -z "$SCREEN_GENE" && -z "${CIVVIS_SCREEN_GENE_FILE:-}" && -e "$repo_screen_file" ]]; then
    if [[ ! -r "$repo_screen_file" ]]; then
      say "⛔ LIVE SCREEN SLOT IDLE: screen-gene file exists but is unreadable ($repo_screen_file); no screen this batch"
      SCREEN_GENE=""; SCREEN_SOURCE="none"
      return 0
    fi
    from_file=$(<"$repo_screen_file")
    if [[ "$from_file" == *[[:space:]]* ]]; then
      say "⛔ LIVE SCREEN SLOT IDLE: screen-gene file contains whitespace ($repo_screen_file); no screen this batch"
      SCREEN_GENE=""; SCREEN_SOURCE="none"
      return 0
    fi
    if [[ -n "$from_file" ]]; then
      SCREEN_GENE="$from_file"
      SCREEN_SOURCE="repo:$REPO_SCREEN_FILE_REL"
    fi
  fi
  # The batch's own arm wins: a gene both forced (or withheld) and screened
  # would have its coin overruled on every game.  Such a gene is still handed
  # to the climb, which deals the others and writes the reason into the game's
  # summary, so the ledger shows it too.  On 2026-12-22 a one-gene slot was
  # idle all day behind a single quiet line here.
  if [[ -n "$SCREEN_GENE" ]]; then
    local gene
    local -a batch_arms
    batch_arms=(${(s:,:)FORCED} ${(s:,:)WITHHELD})
    for gene in ${(s:,:)SCREEN_GENE}; do
      if (( ${batch_arms[(Ie)$gene]} )); then
        say "⛔ LIVE SCREEN SLOT IDLE: $gene is also this batch's forced/withheld arm, so every game plays it one way; take it off that list or out of $SCREEN_SOURCE"
      fi
    done
    SCREEN_ARGS=(--screen-gene "$SCREEN_GENE")
  else
    say "⛔ LIVE SCREEN SLOT IDLE: no gene is named, so this batch compares nothing"
  fi
  return 0
}
# Attempts per cycle. One game per source revision cannot establish
# repeatability; the policy below advances only after a comparable trailing
# batch. Three is the smallest useful default and can be raised or lowered for
# an operator's host with CIVVIS_PLAY_ATTEMPTS.
ATTEMPTS=${CIVVIS_PLAY_ATTEMPTS:-3}
# A recorded desktop cannot tolerate the ordinary launcher's screenshots.  This
# opt-in profile is deliberately fixed rather than pretending every visual
# configuration has a capture-free equivalent: it is Rome / Emperor / Online /
# Continents / Small, and the in-game seat record remains the proof. The
# profile uses Online's stock 250-turn clock; a prior 650-turn workaround was
# an extended score horizon that also postponed the AI's half-clock lane
# handoff, so long caps belong only to explicitly named experiments.
# Input archives are independent of desktop screenshots. Both owners can
# request the existing decider capture protocol, off unless explicitly armed.
CAPTURE_DECIDER_INPUTS=${CIVVIS_CAPTURE_DECIDER_INPUTS:-0}
if [[ "$CAPTURE_DECIDER_INPUTS" != 0 && "$CAPTURE_DECIDER_INPUTS" != 1 ]]; then
  say "invalid CIVVIS_CAPTURE_DECIDER_INPUTS='$CAPTURE_DECIDER_INPUTS'; expected 0 or 1"
  exit 64
fi
typeset -a DECIDER_CAPTURE_ARGS
DECIDER_CAPTURE_ARGS=()
[[ "$CAPTURE_DECIDER_INPUTS" == 1 ]] && DECIDER_CAPTURE_ARGS=(--capture-decider-inputs)
CAPTURE_FREE=${CIVVIS_CAPTURE_FREE:-0}
if [[ "$CAPTURE_FREE" != 0 && "$CAPTURE_FREE" != 1 ]]; then
  say "invalid CIVVIS_CAPTURE_FREE='${CAPTURE_FREE}'; refusing to choose a launcher"
  exit 64
fi
# The live ladder policy is read-only and chooses the lowest rung that still
# needs a first win or a repeatable trailing batch. CIVVIS_DIFFICULTY remains an
# explicit emergency/operator override; absent that override, the selected rung
# is always passed to civ6_civvis_climb rather than inherited from its default.
RUNS_DIR=$HOME/civvis-civ6-runs/control
EXPLICIT_DIFFICULTY=${CIVVIS_DIFFICULTY:-}
# The operator's promotion watcher updates this file after a verified win.
# Reading only the inherited environment kept the old rung for every later
# game in this long-lived shell. Refresh only at a batch boundary; a healthy
# game keeps the difficulty with which it was launched.
read_difficulty_policy() {
  local selected=$1 policy_file=${CIVVIS_VERIFICATION_POLICY:-$HOME/.civvis-verification-policy}
  local line="" key="" value=""
  if [[ ! -e "$policy_file" ]]; then
    print -r -- "$selected"
    return 0
  fi
  if [[ ! -f "$policy_file" || ! -r "$policy_file" ]]; then
    print -ru2 -- "unreadable difficulty policy: $policy_file"
    return 1
  fi
  while IFS= read -r line || [[ -n "$line" ]]; do
    # Match the verified-head launcher's plain KEY=VALUE policy syntax.
    # Never source the file: values are data, not shell commands.
    line=${line%%'#'*}
    line=${line//[[:space:]]/}
    key=${line%%=*}
    [[ "$key" == CIVVIS_DIFFICULTY ]] || continue
    value=${line#*=}
    if [[ "$line" != *=* || ! "$value" =~ '^DIFFICULTY_(SETTLER|CHIEFTAIN|WARLORD|PRINCE|KING|EMPEROR|IMMORTAL|DEITY)$' ]]; then
      print -ru2 -- "invalid CIVVIS_DIFFICULTY in $policy_file"
      return 1
    fi
    selected=$value
  done < "$policy_file"
  print -r -- "$selected"
}
# The victory objective. This service passed NOTHING here, and inheriting a
# launcher default silently is how it spent 307 attempts aiming at Science —
# the one lane `victory_eval` completes 0/16 at this exact profile, while the
# hand-run batch loop was inheriting nothing and hard-coding `civvis`. The two
# production loops were running two different experiments into one ledger.
#
# Empty still means "the default the tree declares", which is now stated once in
# `civ6_play.DEFAULT_CIVVIS_VICTORY` with its evidence; the flag is passed only
# when this knob is set, so the default has exactly one home and this file does
# not become another copy of it. Set `CIVVIS_VICTORY` to pin a different lane.
VICTORY=${CIVVIS_VICTORY:-}
LEADER=${CIVVIS_LEADER:-LEADER_TRAJAN}
# The lobby: which world the seat plays, how many majors are in it, and how fast
# the clock runs. This service passed NONE of the three, so every visual
# verification game silently took `civ6_civvis_climb`'s own defaults — Continents
# at Small (six players) on Online — whatever a host's policy said. The defaults
# below ARE those inherited values, so a host that sets nothing keeps playing
# exactly the game it played before this line existed.
#
# ⚠ THE MAP SIZE IS THE PLAYER COUNT (Duel 2, Tiny 4, Small 6, Standard 8); see
# `civ6_play.py`. There is no separate player knob to set, and asking for one
# here would be inventing a setting the game does not have.
MAP=${CIVVIS_MAP:-Continents.lua}
MAPSIZE=${CIVVIS_MAP_SIZE:-MAPSIZE_SMALL}
SPEED=${CIVVIS_SPEED:-GAMESPEED_ONLINE}
# ⚠⚠ ONE EXPANSION PER WORD IN THE INVOCATION BELOW. zsh does not word-split an
# unquoted `${VAR:+--flag "$VAR"}`: with the knob set it reaches the climb as
# ONE argument, `--victory science`, which argparse rejects as "unrecognized
# arguments" and the cycle plays no turns. The victory form had never been
# exercised (no host had set the knob); the abandon floor was, on 2026-08-19
# at 17:00Z, and four starts in a row played nothing. So the flag and its
# value are two expansions, `${VAR:+--flag} ${VAR:+"$VAR"}`, each one word or
# none; `tools/test_ops_ladder_objective.py` runs these lines under zsh.
# ★★★ Score is telemetry, not an automatic loss call.  This supervisor pins
# the legacy argument to zero even if an old host policy still exports a former
# threshold.  `civ6_play.py` independently enforces the same rule, so a direct
# or stale launcher cannot cut a verification game off early either.  Native
# operator `retire` remains the way to deliberately end a game.
REQUESTED_LEGACY_SCORE_RATIO=${CIVVIS_RESTART_BELOW_LEADER_RATIO:-}
RESTART_BELOW_LEADER_RATIO=0
# Optional live-host wall-clock budget. The climb's defaults remain the source
# of truth when these are absent; the operator can raise them for a GUI host
# whose healthy 250-turn games take longer. Run civvis-20260822T020434Z was
# still advancing and leading at turn 246 when the default 8,100-second ceiling
# stopped it, four turns before its autosave continuation won 1458-990. Keep
# each flag/value as argv words so a decimal setting reaches argparse intact.
PLAY_TIMEOUT=${CIVVIS_PLAY_TIMEOUT:-}
PLAY_TIMEOUT_CEILING=${CIVVIS_PLAY_TIMEOUT_CEILING:-}
TIMEOUT_ARGS=()
[[ -n "$PLAY_TIMEOUT" ]] && TIMEOUT_ARGS+=(--timeout "$PLAY_TIMEOUT")
[[ -n "$PLAY_TIMEOUT_CEILING" ]] \
    && TIMEOUT_ARGS+=(--timeout-ceiling "$PLAY_TIMEOUT_CEILING")
SUP=$LOGS/supervisor.log
MIRROR_HOME=$HOME/civvis-civ6-mirror
FOLLOW_LOG=$MIRROR_HOME/follow-nohup.log
# `tools/civ6_civvis_climb.py` MIRROR_FOLLOW_LOG: the per-batch follower's log.
BATCH_FOLLOW_LOG=$MIRROR_HOME/follow.log
MIRROR_PORT=${CIVVIS_MIRROR_PORT:-8610}
FOLLOW_REVISION_FILE=$MIRROR_HOME/follower-runtime-revision

say() { print -r -- "[$(date -u +%FT%TZ)] $*" >> "$SUP" }

if [[ -n "$REQUESTED_LEGACY_SCORE_RATIO" && "$REQUESTED_LEGACY_SCORE_RATIO" != 0 ]]; then
  say "ignoring legacy CIVVIS_RESTART_BELOW_LEADER_RATIO=$REQUESTED_LEGACY_SCORE_RATIO; verification games play to their in-game outcome"
fi

verification_intent_running() {
  # `terminal` authorizes this Terminal-hosted chain and nothing that would
  # recover it from the background (civvis-games.sh, CIVVIS_CONTROL).
  [[ -r "$INTENTFILE" ]] && [[ "$(<"$INTENTFILE")" == (running|terminal) ]]
}

intent_reason() {
  if [[ -r "$INTENTFILE" ]]; then
    print -r -- "intent=$(<"$INTENTFILE")"
  else
    print -r -- "intent=missing"
  fi
}

mkdir -p "$LOGS"
if ! verification_intent_running; then
  say "verification intent is not running; exiting before startup ($(intent_reason))"
  exit 0
fi
if [[ -n "$REQUESTED_RETIRED_STRATEGY" ]]; then
  say "ignoring retired CIVVIS_STRATEGY=$REQUESTED_RETIRED_STRATEGY; live seat uses deployment genome (no --strategy)"
fi
say "supervisor up (genome=deployment, withheld=${WITHHELD:-none}, force_files=${FORCE_FILE_ENV:-<CIVVIS_WITH_FILE unset>} > $LOCAL_FORCE_FILE > <tree>/$REPO_FORCE_FILE_REL, pinfile=$PINFILE)"
# The game inherits this shell's priority and macOS will not lower a nice once
# set, so a supervisor that starts demoted plays every game demoted. Say the
# number on every start; a non-zero one names the launch site to fix.
OWN_NICE=$(ps -o ni= -p $$ 2>/dev/null | tr -d " ")
if [[ "${OWN_NICE:-0}" != 0 ]]; then
  say "WARN supervisor is at nice ${OWN_NICE}: every game it starts will run below ordinary work. The launcher backgrounded it from a zsh with BG_NICE set; put 'unsetopt BG_NICE' before the '&' (see civvis-interactive-host.sh)"
else
  say "supervisor priority nice 0"
fi

# This runner can be started manually or by an interactive host wrapper. Two copies
# are not harmless: each believes it owns the one Civ VI installation and may
# tear down the other's attempt between turns.  Keep the ownership boundary
# outside the game lock (which belongs to the active harness), so a supervisor
# crash cannot leave the next launch unable to recover a stale game lock.
SUPERVISOR_LOCK=${CIVVIS_SUPERVISOR_LOCK:-$HOME/.civvis-game-supervisor.lock}
SUPERVISOR_PID_FILE=$SUPERVISOR_LOCK/pid

release_supervisor_lock() {
  local holder=""
  [[ -f "$SUPERVISOR_PID_FILE" ]] && holder=$(<"$SUPERVISOR_PID_FILE")
  if [[ "$holder" == "$$" ]]; then
    rm -rf -- "$SUPERVISOR_LOCK"
  fi
}

acquire_supervisor_lock() {
  if mkdir "$SUPERVISOR_LOCK" 2>/dev/null; then
    print -r -- "$$" > "$SUPERVISOR_PID_FILE"
    return 0
  fi

  local holder=""
  [[ -f "$SUPERVISOR_PID_FILE" ]] && holder=$(<"$SUPERVISOR_PID_FILE")
  if [[ -n "$holder" ]] && kill -0 "$holder" 2>/dev/null; then
    say "another game supervisor is already alive (pid $holder); exiting"
    return 1
  fi

  # A killed shell cannot run its EXIT trap.  The stale directory is ours alone
  # and its PID no longer exists, so reclaiming this exact path is safe.
  say "reclaiming stale supervisor lock (holder=${holder:-unknown})"
  rm -rf -- "$SUPERVISOR_LOCK"
  if ! mkdir "$SUPERVISOR_LOCK" 2>/dev/null; then
    say "could not acquire supervisor lock; retry through launchd"
    return 2
  fi
  print -r -- "$$" > "$SUPERVISOR_PID_FILE"
}

# Hold a kernel lock before inspecting the legacy PID directory. An empty
# directory can belong to a live process that has not published its PID yet.
# Keep this file permanently: unlinking it would let contenders lock different
# inodes. The kernel releases ownership when this shell exits, even on a crash.
acquire_kernel_owner_lock() {
  local owner_file=$1 owner_rc=0
  zmodload zsh/system || return 70
  ( : >> "$owner_file" ) || return 70
  zsystem flock -t 0.01 -f CIVVIS_OWNER_FD "$owner_file" 2>/dev/null
  owner_rc=$?
  case $owner_rc in
    0) return 0 ;;
    2) say "another live owner holds $owner_file; exiting"; return 2 ;;
    *) say "could not acquire kernel ownership lock $owner_file"; return 70 ;;
  esac
}

acquire_kernel_owner_lock "${SUPERVISOR_LOCK}.owner"
case $? in
  0) ;;
  2) exit 0 ;;
  *) exit 70 ;;
esac

acquire_supervisor_lock
lock_status=$?
if (( lock_status != 0 )); then
  case $lock_status in
    1) exit 0 ;; # an intentional second invocation should not churn launchd
    *) exit 70 ;;
  esac
fi
trap '(( $+functions[prebuild_stop] )) && prebuild_stop; release_supervisor_lock' EXIT
# >>> stop request
# ⚠⚠ A STOP REQUEST AT THE END OF A BUILD THREW THE BUILD AWAY. zsh delivers a
# signal that arrives while it waits on cargo when cargo returns. On
# 2026-12-12 the ladder watchdog's SIGTERM, sent 3 h 6 m into a 193m53s
# boundary build, was taken at 13:04:46Z, the second that build finished and
# before its stamp was written. The replacement supervisor found binaries it
# could not vouch for and began the same build again.
#
# Two things follow, and both hang on the same span: from the moment the
# boundary starts to make binaries until they are stamped.
#
# * The supervisor says so. `boundary-build` in its lock directory names this
#   process for exactly that span, and `tools/ops/ladder_watchdog.py` leaves a
#   supervisor alone while the marker stands and a compiler is working under
#   it. The marker is what tells that build from the next-head prebuild, which
#   compiles beside a game and must not shelter a game that has wedged. It
#   lives in the lock directory so that it cannot outlast the supervisor.
# * A stop that arrives in that span is honoured once the build is stamped
#   (or has failed): the next supervisor adopts or replays those binaries
#   instead of making them again. Any other moment exits at once, as before.
BOUNDARY_BUILD_FILE=$SUPERVISOR_LOCK/boundary-build
HEAD_BUILD_RUNNING=0
STOP_AFTER_HEAD_BUILD=0
stop_requested() {
  if (( HEAD_BUILD_RUNNING )); then
    STOP_AFTER_HEAD_BUILD=1
  else
    exit 0
  fi
}
boundary_build_begins() {
  HEAD_BUILD_RUNNING=1
  { print -r -- "$$" > "$BOUNDARY_BUILD_FILE" } 2>/dev/null || true
}
# $1 says how the build ended, for the line a stop request leaves behind.
boundary_build_ends() {
  HEAD_BUILD_RUNNING=0
  rm -f -- "$BOUNDARY_BUILD_FILE"
  (( STOP_AFTER_HEAD_BUILD )) || return 0
  say "a stop was requested during the boundary build; $1, exiting before the launch"
  exit 0
}
trap stop_requested HUP INT TERM
# <<< stop request

consecutive_failures=0

# The installation lock establishes exclusive access to Civilization VI, but it
# does not identify which supervisor owns that access. A newly started
# supervisor can find a healthy harness inherited from an older supervisor (or
# an operator's recovery run) in the lock and mistake it for its own stale
# child. Its play log belongs to the older owner, so the orphan check would
# otherwise terminate a game that is still advancing.
#
# Treat a harness as ours only when it is actually below this supervisor in the
# process tree. Anything else is handled by `unowned_harness_pid` and left
# alone until its own harness exits.
supervisor_owns_process() {
  local cursor="$1" parent="" hops=0
  while [[ "$cursor" =~ '^[0-9]+$' ]] && (( hops < 64 )); do
    [[ "$cursor" == "$$" ]] && return 0
    parent=$(ps -p "$cursor" -o ppid= 2>/dev/null | tr -d '[:space:]')
    case "$parent" in
      ''|*[!0-9]*|0|1) return 1 ;;
    esac
    [[ "$parent" == "$cursor" ]] && return 1
    cursor="$parent"
    hops=$(( hops + 1 ))
  done
  return 1
}

# The harness publishes its exact PID before it starts interacting with Civ VI.
# Never accept an untyped global `pgrep` result as ownership: other CIVVIS
# worktrees (or an operator's separate run) can legitimately contain a
# civ6_play.py process.  An invalid or stale holder is deliberately *not* a
# reason to signal another process; the outer loop waits for an unowned run to
# finish instead.
owned_harness_pid() {
  local holder="$HOME/.civvis-civ6-game.lock/holder.json"
  local pid="" command=""
  [[ -r "$holder" ]] || return 1

  pid=$(sed -nE 's/^[[:space:]]*"pid"[[:space:]]*:[[:space:]]*([0-9]+).*/\1/p' "$holder" | head -n 1)
  case "$pid" in
    ''|*[!0-9]*) return 1 ;;
  esac
  kill -0 "$pid" 2>/dev/null || return 1
  command=$(ps -p "$pid" -o command= 2>/dev/null)
  [[ "$command" == *"civ6_play.py"* ]] || return 1
  supervisor_owns_process "$pid" || return 1
  print -r -- "$pid"
}

# A `pgrep` candidate alone is not a harness.  In particular, a diagnostic
# shell whose command text happens to mention civ6_play.py used to make the
# supervisor wait an extra minute at a clean batch boundary.  `ps -o comm` is
# truncated on macOS, so inspect lsof's first txt mapping instead: it is the
# actual executable path and lets us distinguish a Python harness from a shell
# that merely carries the filename as an argument.  We still leave a verified
# unowned harness completely alone.
unowned_harness_pid() {
  local pid="" command="" executable=""
  for pid in ${(f)"$(pgrep -f '[c]iv6_play.py' 2>/dev/null)"}; do
    kill -0 "$pid" 2>/dev/null || continue
    command=$(ps -p "$pid" -o command= 2>/dev/null)
    [[ "$command" == *"civ6_play.py"* ]] || continue
    executable=$(lsof -a -p "$pid" -d txt -Fn 2>/dev/null | sed -n 's/^n//p' | head -n 1)
    case "$executable" in
      */Python|*/python|*/python[0-9]*) ;;
      *) continue ;;
    esac
    print -r -- "$pid"
    return 0
  done
  return 1
}

# Unlike the process-name check above, this also sees an installation lock
# owned by the Hot Seat launcher before its Civ VI process is visible.
verification_seat_owner() {
  python3 "$HEAD_REPO/tools/civ6_control/gamelock.py" --verification-owner 2>>"$SUP"
}

# >>> self-play reserved hold
# Between-game hold handshake with `tools/self_play_hour.py run --reserved`.
# Checked only between games (never interrupting a game in play). The fast
# `[[ -e ... ]]` check costs zero subprocesses when no reserved hour is active;
# `hold-status` verifies both PID liveness and TTL expiry so a crashed holder
# can never wedge verification.
SELF_PLAY_RESERVED_FILE=${CIVVIS_SELF_PLAY_RESERVED_FILE:-$HOME/.civvis-self-play-reserved.json}
SELF_PLAY_HOLD_POLL_S=${CIVVIS_SELF_PLAY_HOLD_POLL_S:-30}
reserved_self_play_hold() {
  [[ -e "$SELF_PLAY_RESERVED_FILE" ]] || return 1
  python3 "$HEAD_REPO/tools/self_play_hour.py" hold-status \
    --hold-file "$SELF_PLAY_RESERVED_FILE" 2>/dev/null
}
# <<< self-play reserved hold

# >>> scoreboard conductor
# Opt-in between-game live policy conductor driven by
# `tools/scoreboard_scheduler.py --next-policy --single-player-only`.
# OFF by default so this supervisor NEVER mutates `~/.civvis-verification-policy`
# unless an operator explicitly opts in via either:
#   - `CIVVIS_SCOREBOARD_CONDUCTOR_AUTO=1` (env var; `0`/`off`/`false` forces off), OR
#   - creating `~/.civvis-scoreboard-conductor-auto` (overridable via
#     `CIVVIS_SCOREBOARD_CONDUCTOR_FILE`; contents `0`/`off`/`false` disable).
# Runs strictly between games, enforces a fail-closed snapshot freshness guard
# (`CIVVIS_SCOREBOARD_MAX_AGE_S`, default 86400s; `0` disables; optional
# `CIVVIS_SCOREBOARD_REFRESH_CMD` hook, e.g.
# `python3 tools/refresh_scoreboard_snapshot.py --output {scoreboard}`),
# validates every returned directive before atomically merging into the policy
# file (preserving unrelated host keys), and leaves the existing policy
# untouched on any failure or staleness.
SCOREBOARD_CONDUCTOR_AUTO_ENV=${CIVVIS_SCOREBOARD_CONDUCTOR_AUTO:-}
SCOREBOARD_CONDUCTOR_FILE=${CIVVIS_SCOREBOARD_CONDUCTOR_FILE:-$HOME/.civvis-scoreboard-conductor-auto}
SCOREBOARD_LIVE_FILE=${CIVVIS_SCOREBOARD_LIVE_FILE:-$HOME/.civvis-scoreboard-live.json}
SCOREBOARD_MAX_AGE_S=${CIVVIS_SCOREBOARD_MAX_AGE_S:-86400}
SCOREBOARD_REFRESH_CMD=${CIVVIS_SCOREBOARD_REFRESH_CMD:-}

scoreboard_conductor_enabled() {
  (( ${CAPTURE_FREE:-0} )) && return 1
  case "${SCOREBOARD_CONDUCTOR_AUTO_ENV:l}" in
    1|true|yes|on|auto) return 0 ;;
    0|false|no|off) return 1 ;;
  esac
  [[ -e "$SCOREBOARD_CONDUCTOR_FILE" && -r "$SCOREBOARD_CONDUCTOR_FILE" ]] || return 1
  local val=""
  val=$(<"$SCOREBOARD_CONDUCTOR_FILE")
  val=${val//[[:space:]]/}
  case "${val:l}" in
    0|false|no|off) return 1 ;;
    *) return 0 ;;
  esac
}

apply_scoreboard_conductor() {
  scoreboard_conductor_enabled || return 0
  local policy_file=${CIVVIS_VERIFICATION_POLICY:-$HOME/.civvis-verification-policy}
  local scheduler="${REPO:-$HEAD_REPO}/tools/scoreboard_scheduler.py"
  if [[ ! -f "$scheduler" ]]; then
    say "scoreboard conductor: scheduler missing at $scheduler; keeping existing policy $policy_file"
    return 0
  fi
  if [[ ! "$SCOREBOARD_MAX_AGE_S" =~ '^[0-9]+$' ]]; then
    say "scoreboard conductor: invalid CIVVIS_SCOREBOARD_MAX_AGE_S='$SCOREBOARD_MAX_AGE_S' (expected non-negative integer); keeping existing policy $policy_file"
    return 0
  fi
  if [[ ! -r "$SCOREBOARD_LIVE_FILE" && -z "$SCOREBOARD_REFRESH_CMD" ]]; then
    say "scoreboard conductor: scoreboard snapshot missing or unreadable ($SCOREBOARD_LIVE_FILE); keeping existing policy $policy_file"
    return 0
  fi
  local -a extra_args=()
  if [[ -n "$SCOREBOARD_REFRESH_CMD" ]]; then
    extra_args+=(--refresh-cmd "$SCOREBOARD_REFRESH_CMD")
  fi
  local out="" pick="" details="" rc=0
  out=$(python3 "$scheduler" \
      --scoreboard "$SCOREBOARD_LIVE_FILE" \
      --max-scoreboard-age-s "$SCOREBOARD_MAX_AGE_S" \
      "${extra_args[@]}" \
      --next-policy \
      --single-player-only \
      --apply-policy "$policy_file" 2>>"$SUP")
  rc=$?
  if (( rc == 3 )); then
    say "scoreboard conductor: scoreboard snapshot stale (max_age=${SCOREBOARD_MAX_AGE_S}s, file=$SCOREBOARD_LIVE_FILE); keeping existing policy $policy_file"
    return 0
  elif (( rc != 0 )); then
    say "scoreboard conductor: scheduler failed or rejected policy (exit $rc); keeping existing policy $policy_file"
    return 0
  fi
  pick=$(print -r -- "$out" | sed -n 's/^# Scoreboard scheduler pick: //p' | head -n 1)
  details=$(print -r -- "$out" | sed -n 's/^# Status: //p' | head -n 1)
  say "scoreboard conductor: selected ${pick:-cell} (${details:-validated}) -> $policy_file"
  return 0
}
# <<< scoreboard conductor

# The live display is a shared machine-level resource, so its owner must be
# identified by the log it has open rather than by every `tools/follow.py` on
# the machine.  This keeps one supervisor from tearing down an unrelated
# worktree's follower during a batch handoff.
display_follower_pid() {
  local pid="" stderr_path=""
  for pid in ${(f)"$(pgrep -f '[t]ools/follow.py' 2>/dev/null)"}; do
    stderr_path=$(lsof -a -p "$pid" -d 1 -Fn 2>/dev/null | sed -n 's/^n//p' | head -n 1)
    # ★ The follower that is normally up at a boundary is the one the LAST
    # climb started (`ensure_mirror`), and it writes BATCH_FOLLOW_LOG, not
    # this loop's own follow-nohup.log. Matching only the latter found no
    # follower at every boundary, so the refresh below read cwd='absent'
    # and spent ~9 s of fixed sleeps on all 180 cycles of 2026-11-02/03
    # restarting a mirror the climb then retires and restarts again.
    # The mirror keeper made the same distinction (`follower_log_path`).
    if [[ "$stderr_path" == "$FOLLOW_LOG" || "$stderr_path" == "$BATCH_FOLLOW_LOG" ]]; then
      print -r -- "$pid"
      return 0
    fi
  done
  return 1
}

# A server can outlive its follower because follow.py deliberately gives the
# mirror a new session.  Port 8610 and the command shape together identify the
# visible CIVVIS server without sweeping up other civvis processes.
display_mirror_server_pid() {
  local pid="" command=""
  for pid in ${(f)"$(lsof -tiTCP:"$MIRROR_PORT" -sTCP:LISTEN 2>/dev/null)"}; do
    command=$(ps -p "$pid" -o command= 2>/dev/null)
    if [[ "$command" == *"civvis play --mirror"* ]]; then
      print -r -- "$pid"
      return 0
    fi
  done
  return 1
}

# >>> mirror refresh waits
# ★ THE DISPLAY REFRESH SLEPT A FLAT 9 s WHEREVER MAIN HAD MOVED. Its three
# waits were `sleep 2` after TERMing the follower, `sleep 2` after TERMing the
# server and `sleep 5` after starting the replacement -- paid in full at every
# boundary whose built revision changed, which on a busy merge day is most of
# them, although the climb then retires that replacement and starts its own
# (`ensure_mirror`). Traced 2026-11-04 06:47Z (civvis-20261104T063240Z ->
# 064755Z): cycle 06:47:41, refresh 06:47:44, replacement up 06:47:48, climb
# 06:47:53.5. Each wait now ends when its condition holds -- the process gone,
# the replacement server listening on the mirror port -- and never runs past
# the flat sleep it replaced, so the climb still finds a listening server to
# retire by port.
wait_for_pid_exit() {
  local pid=$1 limit=$2
  local -F deadline
  zmodload zsh/datetime 2>/dev/null || { sleep "$limit"; return 0 }
  deadline=$(( EPOCHREALTIME + limit ))
  while kill -0 "$pid" 2>/dev/null && (( EPOCHREALTIME < deadline )); do
    sleep 0.1
  done
  return 0
}

wait_for_mirror_listener() {
  local limit=$1
  local -F deadline
  zmodload zsh/datetime 2>/dev/null || { sleep "$limit"; return 0 }
  deadline=$(( EPOCHREALTIME + limit ))
  until display_mirror_server_pid >/dev/null; do
    (( EPOCHREALTIME < deadline )) || return 1
    sleep 0.1
  done
  return 0
}
# <<< mirror refresh waits

# >>> next-head prebuild
# ★ A MERGE TO MAIN COST THE NEXT GAME A MINUTE OF BLACK SCREEN. Every cycle
# checks out origin/main and runs `cargo build --release` here before Civ VI
# is even launched. When main had moved -- 24 of the 93 boundaries on
# 2026-11-04, every one 46-83 s (median ~57 s) even with
# CIVVIS_BUILD_MODE=fast -- the lane sat idle for that build, ~4% of all lane
# time on a busy merge day while games were ~6.5 minutes long. Nothing about
# that build needs the game to be over: it only needs the source.
#
# So while a game plays, a background loop builds any newer origin/main tip
# in a sibling worktree ($PREBUILD_TREE) with the supervisor's own command
# and environment, and stamps the result with the revision and the SHA-256 of
# both binaries. At the boundary the supervisor adopts that build for the
# exact head it just checked out (stamp revision == HEAD, bytes re-hashed),
# copying both binaries into $REPO/target/release and stamping them there; a
# prebuild of that head still compiling is waited on (bounded) rather than
# raced. If the wait interrupted exactly the selected prebuild, try finishing
# in its existing Cargo cache first. A missing or different build, or a stamp
# that cannot vouch for the bytes, falls through to the ordinary build in
# $REPO. The game itself never plays a binary the stamp cannot vouch for, and
# a stamp that already vouches for $REPO's binaries skips the no-op cargo run.
#
# The prebuild fetches with an empty refmap, so it never moves the shared
# `origin/main` ref the boundary's freshness check reads; it only reads the
# tip into its own worktree's FETCH_HEAD. The decider binary does not depend
# on the tree it was built in: its revision stamp comes from the launch
# environment (`CIVVIS_COMMIT`) and every CARGO_MANIFEST_DIR read is a test.
PREBUILD_TREE=${CIVVIS_PREBUILD_TREE:-$HOME/civvis-verification-prebuild}
PREBUILD_POLL_S=${CIVVIS_PREBUILD_POLL_S:-20}
# A starved compiler is not worth waiting out. But at the 04:30Z T9
# boundary (2026-12-03), the 90s cap discarded 143s of background work
# on 085a792, then the foreground repeated that revision in 94s. Give a
# still-working exact prebuild one short chance to hand off; a stalled
# process or a different revision still reaches the normal fallback.
# An explicit operator wait cap is absolute, as before.
PREBUILD_WAIT_S=${CIVVIS_PREBUILD_WAIT_S:-90}
PREBUILD_PROGRESS_SAMPLE_S=8
PREBUILD_PROGRESS_GRACE_S=30
[[ -n "${CIVVIS_PREBUILD_WAIT_S:-}" ]] && PREBUILD_PROGRESS_GRACE_S=0
PREBUILD_NICE=${CIVVIS_PREBUILD_NICE:-10}
PREBUILD_LOG=${CIVVIS_PREBUILD_LOG:-$LOGS/prebuild.log}
BUILD_STAMP_NAME=.civvis-built-revision
PREBUILD_PID=""
PREBUILD_INTERRUPTED_REVISION=""

# "<sha256 civvis_orders> <sha256 civvis>" for a release directory.
# Hash both binaries in one `shasum` invocation to avoid a redundant fork on
# every boundary verification.
release_digests() {
  local dir=$1 out="" line="" orders="" mirror=""
  [[ -f "$dir/civvis_orders" && -f "$dir/civvis" ]] || return 1
  out=$(shasum -a 256 "$dir/civvis_orders" "$dir/civvis" 2>/dev/null) || return 1
  local -a lines
  lines=("${(@f)out}")
  (( ${#lines} >= 2 )) || return 1
  orders=${lines[1]%% *}
  mirror=${lines[2]%% *}
  [[ -n "$orders" && -n "$mirror" ]] || return 1
  print -r -- "$orders $mirror"
}

write_build_stamp() {
  local dir=$1 revision=$2 digests=""
  digests=$(release_digests "$dir") || return 1
  print -r -- "$revision $digests" > "$dir/$BUILD_STAMP_NAME.$$.tmp" || return 1
  mv -f "$dir/$BUILD_STAMP_NAME.$$.tmp" "$dir/$BUILD_STAMP_NAME"
}

# True only when the stamp names this revision AND both binaries are still
# the bytes it hashed. Compare the revision prefix before hashing ~74 MB of
# release binaries so a mismatched stamp returns in <1 ms instead of ~290 ms.
build_stamp_matches() {
  local dir=$1 revision=$2 stamp="" digests=""
  [[ -f "$dir/$BUILD_STAMP_NAME" ]] || return 1
  stamp=$(<"$dir/$BUILD_STAMP_NAME")
  [[ "${stamp%% *}" == "$revision" ]] || return 1
  digests=$(release_digests "$dir") || return 1
  [[ "$stamp" == "$revision $digests" ]]
}

# ★ A HOST THAT TAKES HOURS TO BUILD PLAYED NOTHING BETWEEN GAMES. On
# 2026-12-12 this Mac shared its cores with some forty other compiles of the
# crate (load average 150-200). Its boundary builds took 10m31s, 34m14s,
# 1h49m and then more than two hours, each with the lane idle, for games that
# last about a quarter of an hour: from 06:36Z to past 12:00Z it played none.
# The prebuild above could not help. It is adopted only for the exact head,
# main took a merge every six minutes, and each launch restarted it.
#
# So a host whose last build ran past HEAD_CHASE_LIMIT_S does not build at
# the boundary. It plays the newest head it already holds a vouched build of
# (what $REPO built last, or a finished prebuild ahead of that) and leaves
# the next head compiling beside the game, at the supervisor's own priority.
# The stamp still vouches for every byte played and the game is filed under
# the revision it ran (`CIVVIS_COMMIT`). A build is replayed for at most
# BUILT_HEAD_REPLAY_S after it was made, the staleness a dropped network is
# already allowed (HEAD_FETCH_GRACE_S); past that the boundary builds the
# exact head as before. A host that builds in a minute never enters this:
# its last build is under the limit. `0` never replays.
BUILT_HEAD_REPLAY_S=${CIVVIS_BUILT_HEAD_REPLAY_S:-21600}
PREBUILD_SLOW_NICE=${CIVVIS_PREBUILD_SLOW_NICE:-0}
BUILD_SECONDS_FILE=${CIVVIS_BUILD_SECONDS_FILE:-$LOGS/last-head-build-seconds}
# A cargo run that found nothing to compile says nothing about the host.
BUILD_SECONDS_FLOOR=30
# Where a finished prebuild is kept. The loop unstamps target/release the
# moment it starts on the next tip, hours before that build replaces it.
PREBUILT_KEEP=$PREBUILD_TREE/target/built

# Record how long a build that compiled something took.
note_build_seconds() {
  local seconds=$1
  [[ "$seconds" == <-> ]] && (( seconds >= BUILD_SECONDS_FLOOR )) || return 0
  print -r -- "$seconds" > "$BUILD_SECONDS_FILE.$$.tmp" 2>/dev/null || return 0
  mv -f "$BUILD_SECONDS_FILE.$$.tmp" "$BUILD_SECONDS_FILE" 2>/dev/null || true
}

# True when the last recorded build ran past HEAD_CHASE_LIMIT_S.
host_builds_slowly() {
  local seconds=""
  (( ${HEAD_CHASE_LIMIT_S:-0} > 0 )) || return 1
  [[ -r "$BUILD_SECONDS_FILE" ]] || return 1
  seconds=$(<"$BUILD_SECONDS_FILE")
  [[ "$seconds" == <-> ]] && (( seconds >= HEAD_CHASE_LIMIT_S ))
}

# The revision a release directory's stamp vouches for, bytes re-hashed.
stamped_revision() {
  local dir=$1 revision=""
  [[ -f "$dir/$BUILD_STAMP_NAME" ]] || return 1
  revision=$(cut -d' ' -f1 "$dir/$BUILD_STAMP_NAME" 2>/dev/null)
  [[ "$revision" =~ ^[0-9a-f]{40}$ ]] || return 1
  build_stamp_matches "$dir" "$revision" || return 1
  print -r -- "$revision"
}

# True when `$1`'s stamp was written within BUILT_HEAD_REPLAY_S.
build_stamp_is_young() {
  local dir=$1 written=""
  zmodload zsh/datetime 2>/dev/null
  zmodload -F zsh/stat b:zstat 2>/dev/null
  written=$(zstat +mtime -- "$dir/$BUILD_STAMP_NAME" 2>/dev/null) || return 1
  [[ "$written" == <-> ]] || return 1
  (( EPOCHSECONDS - written <= BUILT_HEAD_REPLAY_S ))
}

# Copy the pair the prebuild just stamped to $PREBUILT_KEEP, stamp last.
keep_prebuilt() {
  local revision=$1 src=$PREBUILD_TREE/target/release bin=""
  build_stamp_matches "$src" "$revision" || return 1
  mkdir -p "$PREBUILT_KEEP" || return 1
  rm -f -- "$PREBUILT_KEEP/$BUILD_STAMP_NAME"
  for bin in civvis_orders civvis; do
    cp -c "$src/$bin" "$PREBUILT_KEEP/.$bin.$$.tmp" 2>/dev/null \
      || cp "$src/$bin" "$PREBUILT_KEEP/.$bin.$$.tmp" || return 1
    mv -f "$PREBUILT_KEEP/.$bin.$$.tmp" "$PREBUILT_KEEP/$bin" || return 1
  done
  write_build_stamp "$PREBUILT_KEEP" "$revision"
}

# The newest head this host holds a vouched build of, when it is too slow to
# build `$1` (the origin/main just checked out) at this boundary. Prints the
# revision; its binaries are then in `$2`. A kept prebuild ahead of what `$2`
# holds is installed there first. Fails, touching nothing, on a host that
# builds quickly, when `$1` itself is built, or when nothing young enough
# that main once was is held.
built_head_to_replay() {
  local head=$1 dest=$2 held="" kept=""
  (( BUILT_HEAD_REPLAY_S > 0 )) || return 1
  host_builds_slowly || return 1
  held=$(stamped_revision "$dest") || held=""
  kept=$(stamped_revision "$PREBUILT_KEEP") || kept=""
  [[ "$held" == "$head" || "$kept" == "$head" ]] && return 1
  build_stamp_matches "$PREBUILD_TREE/target/release" "$head" && return 1
  if [[ -n "$kept" && "$kept" != "$held" ]] \
      && git -C "$REPO" merge-base --is-ancestor "$kept" "$head" 2>/dev/null \
      && { [[ -z "$held" ]] \
           || git -C "$REPO" merge-base --is-ancestor "$held" "$kept" 2>/dev/null; } \
      && build_stamp_is_young "$PREBUILT_KEEP"; then
    if install_prebuilt "$kept" "$dest" "$PREBUILT_KEEP"; then
      print -r -- "$kept"
      return 0
    fi
    # A copy that did not verify may have replaced what `$dest` held.
    held=$(stamped_revision "$dest") || held=""
  fi
  [[ -n "$held" ]] || return 1
  git -C "$REPO" merge-base --is-ancestor "$held" "$head" 2>/dev/null || return 1
  build_stamp_is_young "$dest" || return 1
  print -r -- "$held"
}

# The revision an in-flight prebuild is compiling, when its loop is alive.
prebuild_building() {
  [[ -n "$PREBUILD_PID" ]] && kill -0 "$PREBUILD_PID" 2>/dev/null || return 1
  [[ -f "$PREBUILD_TREE/target/.civvis-prebuilding" ]] || return 1
  print -r -- "$(<"$PREBUILD_TREE/target/.civvis-prebuilding")"
}

prebuild_stop() {
  [[ -n "$PREBUILD_PID" ]] || return 0
  if kill -0 "$PREBUILD_PID" 2>/dev/null; then
    kill -TERM "$PREBUILD_PID" 2>/dev/null || true
    wait_for_pid_exit "$PREBUILD_PID" 5
  fi
  PREBUILD_PID=""
}

# One pass: fetch the tip into this worktree's FETCH_HEAD and, when it is
# neither the revision being played nor already built, build it.
prebuild_once() {
  local playing=$1 tip="" rc=0 started=$SECONDS priority=$PREBUILD_NICE
  git -C "$PREBUILD_TREE" -c gc.auto=0 fetch --quiet --no-tags --refmap= \
      origin main >>"$PREBUILD_LOG" 2>&1 || return 1
  tip=$(git -C "$PREBUILD_TREE" rev-parse FETCH_HEAD 2>/dev/null) || return 1
  [[ "$tip" =~ ^[0-9a-f]{40}$ ]] || return 1
  [[ "$tip" == "$playing" ]] && return 0
  build_stamp_matches "$PREBUILD_TREE/target/release" "$tip" && return 0
  if [[ -n "$(git -C "$PREBUILD_TREE" status --porcelain 2>/dev/null)" ]]; then
    print -r -- "[$(date -u +%FT%TZ)] $PREBUILD_TREE is dirty; not building ${tip:0:7}" >>"$PREBUILD_LOG"
    return 1
  fi
  git -C "$PREBUILD_TREE" checkout --quiet --detach "$tip" >>"$PREBUILD_LOG" 2>&1 || return 1
  [[ "$(git -C "$PREBUILD_TREE" rev-parse HEAD 2>/dev/null)" == "$tip" ]] || return 1
  mkdir -p "$PREBUILD_TREE/target/release"
  rm -f -- "$PREBUILD_TREE/target/release/$BUILD_STAMP_NAME"
  print -r -- "$tip" > "$PREBUILD_TREE/target/.civvis-prebuilding"
  print -r -- "[$(date -u +%FT%TZ)] building ${tip:0:7} (playing ${playing:0:7})" >>"$PREBUILD_LOG"
  # On a slow host this is the only build that will finish; see "A HOST THAT
  # TAKES HOURS TO BUILD" above.
  host_builds_slowly && priority=$PREBUILD_SLOW_NICE
  ( cd "$PREBUILD_TREE" && exec nice -n "$priority" \
      cargo build --release --bin civvis_orders --bin civvis ) >>"$PREBUILD_LOG" 2>&1 &
  PREBUILD_CHILD=$!
  wait "$PREBUILD_CHILD"; rc=$?
  PREBUILD_CHILD=""
  if (( rc == 0 )) && [[ "$(git -C "$PREBUILD_TREE" rev-parse HEAD 2>/dev/null)" == "$tip" ]] \
      && write_build_stamp "$PREBUILD_TREE/target/release" "$tip"; then
    print -r -- "[$(date -u +%FT%TZ)] built ${tip:0:7} in $(( SECONDS - started ))s" >>"$PREBUILD_LOG"
    note_build_seconds $(( SECONDS - started ))
    keep_prebuilt "$tip" \
      || print -r -- "[$(date -u +%FT%TZ)] could not keep the ${tip:0:7} pair for a replay" >>"$PREBUILD_LOG"
    PREBUILD_BUILT=1
  else
    print -r -- "[$(date -u +%FT%TZ)] build of ${tip:0:7} FAILED (rc=$rc)" >>"$PREBUILD_LOG"
  fi
  rm -f -- "$PREBUILD_TREE/target/.civvis-prebuilding"
  (( rc == 0 ))
}

prebuild_loop() {
  local playing=$1
  PREBUILD_CHILD=""
  PREBUILD_BUILT=0
  trap - EXIT
  trap '[[ -n "$PREBUILD_CHILD" ]] && { pkill -TERM -P "$PREBUILD_CHILD" 2>/dev/null; kill -TERM "$PREBUILD_CHILD" 2>/dev/null }; rm -f -- "$PREBUILD_TREE/target/.civvis-prebuilding"; exit 0' HUP INT TERM
  # Created detached on first use; a tree that cannot be made is a skipped
  # optimisation, never a refused cycle.
  if [[ ! -e "$PREBUILD_TREE/.git" ]] \
      && ! git -C "$REPO" worktree add --detach "$PREBUILD_TREE" "$playing" >>"$PREBUILD_LOG" 2>&1; then
    print -r -- "[$(date -u +%FT%TZ)] could not create $PREBUILD_TREE; no prebuild this game" >>"$PREBUILD_LOG"
    return 0
  fi
  while true; do
    PREBUILD_BUILT=0
    prebuild_once "$playing" || true
    # ★ A MERGE THAT LANDS DURING A BUILD WAITED OUT A WHOLE POLL. Live
    # 2026-11-05: 8eb9e7b merged at 02:00:00 while 166ec18 compiled; that
    # build ended 02:01:08, the loop slept, saw 8eb9e7b at 02:01:53, and the
    # boundary at 02:02:03 waited 47 s for it. After a successful build, look
    # again at once; a failed one still waits, so it cannot spin.
    (( PREBUILD_BUILT )) && continue
    # `wait` on a background sleep lets TERM end the loop at once.
    sleep "$PREBUILD_POLL_S" &
    PREBUILD_CHILD=$!
    wait "$PREBUILD_CHILD"
    PREBUILD_CHILD=""
  done
}

# Start the background loop for the game about to play `$1`.
prebuild_start() {
  local playing=$1
  prebuild_stop
  prebuild_loop "$playing" &!
  PREBUILD_PID=$!
}

# CPU seconds consumed by the actual prebuild process tree, not elapsed
# time, a live PID, or an mtime touched by a waiting Cargo process. ps prints
# MM:SS.xx on Darwin and may include hours and days on Linux. A child that
# exits between samples can only make this test more conservative.
prebuild_cpu_seconds() {
  [[ -n "$PREBUILD_PID" ]] || return 1
  LC_ALL=C ps -axo pid=,ppid=,time= 2>/dev/null | LC_ALL=C awk -v root="$PREBUILD_PID" '
    function seconds(clock, days, n, part, value, i) {
      days = 0
      if (split(clock, part, "-") == 2) {
        days = part[1] * 86400
        clock = part[2]
      }
      n = split(clock, part, ":")
      value = 0
      for (i = 1; i <= n; ++i) value = 60 * value + part[i]
      return days + value
    }
    NF == 3 { parent[$1] = $2; used[$1] = seconds($3) }
    END {
      if (!(root in parent)) exit 1
      for (pid in parent) {
        p = pid
        for (depth = 0; depth < 256 && p in parent; ++depth) {
          if (p == root) { total += used[pid]; break }
          if (parent[p] == p) break
          p = parent[p]
        }
      }
      printf "%.3f\n", total
    }'
}

# Copy a proven pair from the prebuild worktree (or from `$3`) into the
# runtime worktree.
install_prebuilt() {
  local revision=$1 dest=$2 src=${3:-$PREBUILD_TREE/target/release} bin=""
  build_stamp_matches "$src" "$revision" || return 1
  mkdir -p "$dest" || return 1
  for bin in civvis_orders civvis; do
    cp -c "$src/$bin" "$dest/.$bin.$$.tmp" 2>/dev/null \
      || cp "$src/$bin" "$dest/.$bin.$$.tmp" || return 1
    mv -f "$dest/.$bin.$$.tmp" "$dest/$bin" || return 1
  done
  # -p: the stamp keeps the moment the build was made, which is what
  # BUILT_HEAD_REPLAY_S is counted from.
  cp -p "$src/$BUILD_STAMP_NAME" "$dest/$BUILD_STAMP_NAME.$$.tmp" || return 1
  mv -f "$dest/$BUILD_STAMP_NAME.$$.tmp" "$dest/$BUILD_STAMP_NAME" || return 1
  build_stamp_matches "$dest" "$revision"
}

# Put the prebuilt binaries for `$1` into `$2`, or fail the checked handoff.
adopt_prebuilt() {
  local revision=$1 dest=$2 building="" interrupted_pid=""
  local cpu_before="" cpu_after="" sampled=0
  local -F deadline sampled_at elapsed
  PREBUILD_INTERRUPTED_REVISION=""
  building=$(prebuild_building || true)
  if [[ "$building" == "$revision" ]]; then
    say "waiting up to ${PREBUILD_WAIT_S}s for the prebuild of ${revision:0:7} already compiling"
    zmodload zsh/datetime 2>/dev/null
    deadline=$(( EPOCHREALTIME + PREBUILD_WAIT_S ))
    while [[ "$(prebuild_building || true)" == "$revision" ]] && (( EPOCHREALTIME < deadline )); do
      if (( PREBUILD_PROGRESS_GRACE_S > 0 && ! sampled &&
            EPOCHREALTIME >= deadline - PREBUILD_PROGRESS_SAMPLE_S )); then
        cpu_before=$(prebuild_cpu_seconds || true)
        sampled_at=$EPOCHREALTIME
        sampled=1
      fi
      sleep 0.5
    done
    if [[ "$cpu_before" == <->.<-> && "$(prebuild_building || true)" == "$revision" ]]; then
      cpu_after=$(prebuild_cpu_seconds || true)
      elapsed=$(( EPOCHREALTIME - sampled_at ))
      # Require sustained work (at least half a core over the sample).
      # Even a constantly active process gets this extension only once.
      if [[ "$cpu_after" == <->.<-> ]] &&
         (( elapsed >= PREBUILD_PROGRESS_SAMPLE_S / 2.0 &&
            cpu_after - cpu_before >= elapsed / 2.0 )); then
        deadline=$(( deadline + PREBUILD_PROGRESS_GRACE_S ))
        say "prebuild of ${revision:0:7} is still using CPU; allowing one ${PREBUILD_PROGRESS_GRACE_S}s handoff window"
        while [[ "$(prebuild_building || true)" == "$revision" ]] && (( EPOCHREALTIME < deadline )); do
          sleep 0.5
        done
      fi
    fi
  fi
  if [[ "$(prebuild_building || true)" == "$revision" ]]; then
    interrupted_pid=$PREBUILD_PID
  fi
  prebuild_stop
  if [[ -n "$interrupted_pid" ]] && ! kill -0 "$interrupted_pid" 2>/dev/null; then
    PREBUILD_INTERRUPTED_REVISION=$revision
  fi
  install_prebuilt "$revision" "$dest"
}

# On timeout the same compiler may already have finished the expensive library.
# Native T9 2026-12-03 06:30Z stopped the 1f76b22 binary compile after the
# library was complete, then rebuilt the library in a second worktree. Run
# the foreground Cargo in the same exact tree so its own fingerprints can
# reuse what completed. No background wait cap is extended by this retry.
finish_interrupted_prebuild() {
  local revision=$1 dest=$2 dirty="" started=$SECONDS
  [[ "$PREBUILD_INTERRUPTED_REVISION" == "$revision" && -z "$PREBUILD_PID" ]] || return 1
  PREBUILD_INTERRUPTED_REVISION=""
  [[ "$(git -C "$PREBUILD_TREE" rev-parse HEAD 2>/dev/null)" == "$revision" ]] || return 1
  dirty=$(git -C "$PREBUILD_TREE" status --porcelain 2>/dev/null) || return 1
  [[ -z "$dirty" ]] || return 1
  say "finishing the interrupted ${revision:0:7} prebuild in its existing cache"
  ( cd "$PREBUILD_TREE" && cargo build --release --bin civvis_orders --bin civvis ) >>"$SUP" 2>&1 || return 1
  [[ "$(git -C "$PREBUILD_TREE" rev-parse HEAD 2>/dev/null)" == "$revision" ]] || return 1
  dirty=$(git -C "$PREBUILD_TREE" status --porcelain 2>/dev/null) || return 1
  [[ -z "$dirty" ]] || return 1
  write_build_stamp "$PREBUILD_TREE/target/release" "$revision" || return 1
  # Record slow foreground completion time and preserve the kept pair so the
  # very next boundary knows whether `host_builds_slowly` holds (avoids
  # paying a second 10-12m idle boundary build immediately after).
  note_build_seconds $(( SECONDS - started ))
  keep_prebuilt "$revision" || true
  install_prebuilt "$revision" "$dest"
}
# <<< next-head prebuild

# >>> native capture headroom
# T9 Bolívar on 2026-12-03 missed the first 107 turns of capture with
# 30 GB free. An idle incremental prebuild cache alone released 20 GB
# without changing the verified binaries. Do this before opening the
# next seat, never by lowering the recorder's threshold or deleting media.
# If the prebuild is already empty, the installed detached runtime may still
# have compiler intermediates. The helper checks the live volume and locks
# both caches independently, and checks the installed keeper's own threshold
# before reclaiming runtime or retired Cargo intermediates. Neither native
# nor archived executables are removed.
reserve_native_capture_headroom() {
  local report=""
  if (( ! CAPTURE_FREE )) && [[ "$PIN" == "head" &&
        ! -e "${CIVVIS_CLIPS_OFF_SWITCH:-$HOME/.civvis-clips-off}" &&
        -f "$REPO/tools/ops/civvis-prebuild-capture-headroom.py" ]]; then
    report=$(python3 "$REPO/tools/ops/civvis-prebuild-capture-headroom.py" \
      "$REPO" "$PREBUILD_TREE" "${CIVVIS_CLIPS_DIR:-${RUNS_DIR:h}/clips}" \
      --runtime-keeper "$HOME/.local/share/civvis-clip-recorder/civvis_clip_keeper.py" \
      --archive-root "${CIVVIS_CAPTURE_CARGO_ARCHIVES:-$HOME/civvis-tactics-results}" 2>&1) || true
    [[ -z "$report" ]] || say "$report"
  fi
}
# <<< native capture headroom

# >>> prebuild while waiting
# ★ THE SEAT WAS SOMEONE ELSE'S FOR A FIFTH OF THE NIGHT, AND THE LANE CAME BACK
# TO A COLD BUILD. Between 00:00 and 06:04Z on 2026-11-05 this loop waited 72
# minutes (20%) on another harness's Civ VI (the tactics save-bank
# calibrations), and the loop above runs only while a lane game plays -- so
# every merge during a wait was compiled at the boundary after it. While the
# seat is held, keep the loop going against what $HEAD_REPO has already built
# (its stamp), started once, never restarted per poll so a build in flight is
# not killed. The cycle that follows adopts it exactly as after a lane game.
prebuild_while_waiting() {
  local pin="" built=""
  pin=$(cat "$PINFILE" 2>/dev/null || print -r -- head)
  [[ "$pin" == head ]] || return 0
  if [[ -n "$PREBUILD_PID" ]] && kill -0 "$PREBUILD_PID" 2>/dev/null; then
    return 0
  fi
  [[ -f "$HEAD_REPO/target/release/$BUILD_STAMP_NAME" ]] || return 0
  built=$(cut -d' ' -f1 "$HEAD_REPO/target/release/$BUILD_STAMP_NAME" 2>/dev/null)
  [[ "$built" =~ ^[0-9a-f]{40}$ ]] || return 0
  REPO=${REPO:-$HEAD_REPO}
  prebuild_start "$built"
}
# <<< prebuild while waiting

# ★★★★★ A REFUSAL REPEATED FOR AN HOUR IS AN OUTAGE, AND IT READ AS ROUTINE.
#
# Every reason this loop declines to start a batch -- a dirty head tree, a fetch
# it cannot prove, an unresolvable HEAD -- logs one line and sleeps 120 s. Each
# line is correct and names its remedy. What none of them says is that the lane
# has now produced NOTHING for an hour: the log is just the same sentence again,
# and the count is left for whoever scrolls.
#
# Measured 2026-09-03: another agent left three uncommitted files in the head
# tree at 22:38Z. The supervisor refused, correctly, every 120 s. At 23:00Z it
# was still refusing -- ~45 identical lines, ZERO games, and nothing anywhere
# said "the lane is down". The same blind spot the wedge watchdog had for an
# unowned run (#3145): the condition was detected and never escalated.
#
# So count the consecutive refusals and, every ESCALATE_EVERY of them, say how
# long the lane has actually been dead. Elapsed seconds are measured from a
# clock, not inferred from the count, because not every refusal path sleeps.
BLOCKED_ESCALATE_EVERY=${CIVVIS_SUPERVISOR_ESCALATE_EVERY:-5}
BLOCKED_STREAK=0
BLOCKED_SINCE=0
# Starts "reached" so the first pass through the loop is not counted as a
# refusal before anything has had a chance to launch.
LAUNCH_REACHED=1

while true; do
  if (( LAUNCH_REACHED )); then
    BLOCKED_STREAK=0
    BLOCKED_SINCE=0
  else
    BLOCKED_STREAK=$(( BLOCKED_STREAK + 1 ))
    (( BLOCKED_SINCE == 0 )) && BLOCKED_SINCE=$(date -u +%s)
    if (( BLOCKED_STREAK % BLOCKED_ESCALATE_EVERY == 0 )); then
      say "LANE STALLED: no batch has started in $(( ( $(date -u +%s) - BLOCKED_SINCE ) / 60 ))m across ${BLOCKED_STREAK} consecutive refusals; the reason is the line above and it needs an operator"
    fi
  fi
  LAUNCH_REACHED=0
  if ! verification_intent_running; then
    say "verification intent is not running; exiting before the next game ($(intent_reason))"
    exit 0
  fi
  # >>> self-play reserved boundary
  if RESERVED_HOLD=$(reserved_self_play_hold); then
    prebuild_stop
    say "self-play benchmark hour holds the lane ($RESERVED_HOLD); waiting ${SELF_PLAY_HOLD_POLL_S}s"
    LAUNCH_REACHED=1
    sleep "$SELF_PLAY_HOLD_POLL_S"
    continue
  fi
  # <<< self-play reserved boundary
  # ⚠ NEVER kill a HEALTHY game here. A global `pkill -f civ6_play.py` used to
  # terminate unrelated live runs. Wait for this supervisor's lock holder to
  # go quiet for two minutes, then ask only that exact harness to stop cleanly.
  while true; do
    OWNED_PID=$(owned_harness_pid || true)
    if [[ -z "$OWNED_PID" ]]; then
      UNOWNED_PID=$(unowned_harness_pid || true)
      if [[ -n "$UNOWNED_PID" ]]; then
        say "an unowned Civ VI harness is present (pid $UNOWNED_PID); leaving it alone and retrying in 60s"
        prebuild_while_waiting
        sleep 60
        continue
      fi
      break
    fi
    NEWEST=$(ls -t "$LOGS"/civvis-*-play.log 2>/dev/null | head -1)
    if [[ -n "$NEWEST" ]]; then
      AGE=$(( $(date +%s) - $(stat -f %m "$NEWEST") ))
    else
      AGE=999
    fi
    if (( AGE < 120 )); then
      say "a live game is still playing (log touched ${AGE}s ago); waiting for it"
      sleep 60
    else
      say "owned harness pid $OWNED_PID is orphaned (log silent ${AGE}s); requesting clean stop"
      kill -TERM "$OWNED_PID" 2>/dev/null || true
      for _ in {1..15}; do
        kill -0 "$OWNED_PID" 2>/dev/null || break
        sleep 1
      done
      if kill -0 "$OWNED_PID" 2>/dev/null; then
        say "owned harness pid $OWNED_PID is still alive after TERM; leaving it alone and retrying in 60s"
        sleep 60
        continue
      fi
      break
    fi
  done
  # Leave the installation lock to the process that owns or acquires it. The
  # old loop erased this lock at every boundary. On 2026-12-04 at 00:40 it
  # started verification while a Hot Seat smoke was still setting up.
  if VERIFICATION_OWNER=$(verification_seat_owner); then
    say "Civ VI is already reserved ($VERIFICATION_OWNER); leaving it alone and retrying in 60s"
    prebuild_while_waiting
    sleep 60
    continue
  fi

  # >>> steam ready wait
  if ! pgrep -x steam_osx >/dev/null; then
    say "steam is down; starting it"
    open -a Steam
    # Poll for `steam_osx` up to 40s then settle 5s (preserving the 45s worst-case
    # bound while cutting ~30-35s of dead wait when Steam boots in a few seconds).
    STEAM_WAIT_MAX=${CIVVIS_STEAM_START_WAIT_S:-40}
    STEAM_SETTLE=${CIVVIS_STEAM_SETTLE_S:-5}
    STEAM_WAITED=0
    while (( STEAM_WAITED < STEAM_WAIT_MAX )); do
      pgrep -x steam_osx >/dev/null && break
      sleep 1
      STEAM_WAITED=$(( STEAM_WAITED + 1 ))
    done
    sleep "$STEAM_SETTLE"
  fi
  # <<< steam ready wait

  # >>> host fault hold
  # ★ A HOST THAT CANNOT SHOW THE HARNESS ITS GAME IS NOT A REASON TO LAUNCH
  # AGAIN. When LaunchServices stops registering new apps, Civ VI draws its
  # menu but System Events cannot see it, so every launch failed setup and left
  # a game up that would not quit. That cost 6-20 h on 09-27, 10-16, 10-27 and
  # 11-04, and only a restart of the Mac cured it. Setup now records the fault
  # (`civ6_control/host_health.py`) and stops its own child. Hold here until a
  # restart (a new boot), a configured game, or the hourly retry clears it.
  #
  # ★ NOR IS A HOST TOO SLOW TO PLAY. On 2026-12-12 this Mac sat on a 30 W
  # adapter with an empty battery, macOS stopped using its fast cores, and an
  # ordinary thread got a tenth of a core: setup took 26 minutes and the game's
  # first rival turn outlasted the 30 s stall limit. `--hold` measures that
  # share before every launch and names the power beside it; nothing is
  # recorded, so the lane plays again at the first cycle that measures enough.
  if HOST_HOLD=$(python3 "$HEAD_REPO/tools/civ6_control/host_health.py" --hold 2>/dev/null); then
    say "HOST NEEDS AN OPERATOR: $HOST_HOLD"
    sleep 300
    continue
  fi
  # <<< host fault hold

  # A no-turn attempt proves nothing about who owns the process now. Only
  # play/climb can quit their failed launch, using that attempt's ownership.

  PIN=$(cat "$PINFILE" 2>/dev/null || print -r -- head)
  if [[ "$PIN" == "head" ]]; then
    REPO=$HEAD_REPO
  else
    REPO=$PIN
  fi
  cd "$REPO" || { say "no tree at $REPO"; sleep 60; continue }
  # `cd /` SUCCEEDS, so a bad HEAD_REPO derivation passes the guard above and
  # surfaces downstream as `could not find Cargo.toml in '/'` plus
  # "build FAILED at <empty sha>" every 120s with no game. Measured
  # 2026-08-17 22:33Z: these exact bytes, synced to the legacy home copy
  # (~/civvis-game-supervisor.sh) and run from there, derive three dirnames
  # up as `/`. Refuse the cycle with the derivation spelled out instead of
  # looping a cryptic build failure.
  if [[ ! -f "$REPO/Cargo.toml" ]]; then
    say "REFUSING cycle: no Cargo.toml at '$REPO' (pin='$PIN', HEAD_REPO='$HEAD_REPO', script ${0:A}); set CIVVIS_HEAD_REPO or run the tracked copy under tools/ops/; retrying in 300s"
    sleep 300
    continue
  fi
  rm -f status.json                     # tools/follow.py dirties the tree
  if [[ "$PIN" == "head" ]]; then
    # This tree normally has a detached HEAD.  `git pull` can leave that HEAD
    # unchanged while its failure is hidden, so a batch appears healthy but
    # keeps replaying an old decider.  Fetch and detach-checkout explicitly,
    # then refuse the cycle unless the checkout reads back as exact main.
    if ! git -c gc.auto=0 fetch --quiet origin main >>"$SUP" 2>&1; then
      # ⚠⚠ A REFUSAL HERE USED TO BE UNCONDITIONAL, AND ON 2026-08-28 THAT COST
      # THREE HOURS OF ZERO GAMES. github.com became unreachable from this host
      # (ping and DNS fine, example.com 200, github.com:443 timing out after
      # 75 s) and every 120 s cycle logged "could not fetch origin/main" and
      # played nothing -- while a checkout of origin/main fetched minutes
      # earlier sat right there, buildable.
      #
      # "Stale" is about the AGE of what we hold, not about whether the network
      # answered. A fetch we made within the grace window below is still the
      # program the operator is verifying; refusing to play it trades a small,
      # bounded staleness for a total outage, which is the worse of the two.
      # Past the window, refuse exactly as before: an unattended host must not
      # spend a night reporting results for a program main has moved past.
      ORIGIN_MAIN_REF=$(git rev-parse --git-path refs/remotes/origin/main 2>/dev/null || true)
      FETCH_AGE_S=""
      if [[ -n "$ORIGIN_MAIN_REF" && -f "$ORIGIN_MAIN_REF" ]]; then
        FETCH_AGE_S=$(( $(date +%s) - $(stat -f %m "$ORIGIN_MAIN_REF") ))
      fi
      if [[ -n "$FETCH_AGE_S" ]] && (( FETCH_AGE_S <= HEAD_FETCH_GRACE_S )); then
        say "could not fetch origin/main; playing the origin/main this tree fetched ${FETCH_AGE_S}s ago (grace ${HEAD_FETCH_GRACE_S}s)"
      else
        say "could not fetch origin/main and the last fetch is ${FETCH_AGE_S:-unknown}s old (grace ${HEAD_FETCH_GRACE_S}s); refusing to run a stale head batch; retrying in 120s"
        sleep 120
        continue
      fi
    fi
    # The moment this cycle's `origin/main` was read; see "head recheck".
    HEAD_FETCHED_AT=$SECONDS
    if ! git checkout --quiet --detach origin/main >>"$SUP" 2>&1; then
      # ⚠⚠ NAME THE CAUSE. A dirty head tree is the ordinary way this fails and
      # the generic message hid it completely: on 2026-08-28 another agent was
      # testing an uncommitted harness fix inside the head tree, git refused
      # ("Please commit your changes or stash them before you switch branches"),
      # and the ladder logged "could not checkout fetched origin/main" every
      # 120s with no hint of which file or what to do about it. The raw git
      # output does go to this log, but it lands ABOVE the timestamped line an
      # operator reads, so the diagnosis was several minutes of `git status`
      # that the loop could have printed itself.
      #
      # Still a refusal: a head batch that cannot be proved exact origin/main
      # must not be filed as one. What changes is that the message says why and
      # names the remedy — including the pin, which is the whole point of
      # `~/.civvis-play-pin` and lets a tree be played AS-IS, dirt included,
      # while somebody is deliberately testing in it.
      DIRTY_FILES=$(git status --porcelain 2>/dev/null | awk '{print $NF}' | head -3 | tr '\n' ' ')
      if [[ -n "$DIRTY_FILES" ]]; then
        DIRTY_COUNT=$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')
        say "could not checkout fetched origin/main: THE HEAD TREE $REPO IS DIRTY (${DIRTY_COUNT} uncommitted path(s): ${DIRTY_FILES}), so a head batch cannot be proved exact. Commit or stash them, or put an absolute tree path in $PINFILE to play that tree as-is. Retrying in 120s"
      else
        say "could not checkout fetched origin/main; refusing to run a stale head batch; retrying in 120s"
      fi
      sleep 120
      continue
    fi
  fi
  # >>> built head replay
  # See "A HOST THAT TAKES HOURS TO BUILD" under "next-head prebuild". The
  # tree moves to the head being played before anything is read from it: the
  # force files, the control mod and the harness are that revision's.
  PLAYING_BUILT_HEAD=""
  if [[ "$PIN" == "head" ]]; then
    EXACT_HEAD=$(git rev-parse HEAD 2>/dev/null || true)
    if [[ "$EXACT_HEAD" =~ ^[0-9a-f]{40}$ ]] \
        && BUILT_HEAD=$(built_head_to_replay "$EXACT_HEAD" "$REPO/target/release"); then
      if git checkout --quiet --detach "$BUILT_HEAD" >>"$SUP" 2>&1 \
          && [[ "$(git rev-parse HEAD 2>/dev/null)" == "$BUILT_HEAD" ]]; then
        PLAYING_BUILT_HEAD=$BUILT_HEAD
        say "origin/main is ${EXACT_HEAD:0:7}, which is not built here, and the last build took $(<"$BUILD_SECONDS_FILE")s (a boundary build is only made under ${HEAD_CHASE_LIMIT_S}s); playing ${BUILT_HEAD:0:7}, the newest head this host has built, while the next compiles beside the game"
      else
        # Back to the exact head; the check below refuses the cycle if even
        # that fails.
        git checkout --quiet --detach "$EXACT_HEAD" >>"$SUP" 2>&1 || true
      fi
    fi
  fi
  # <<< built head replay
  HEAD_SHA=$(git rev-parse HEAD 2>/dev/null || true)
  if [[ ! "$HEAD_SHA" =~ ^[0-9a-f]{40}$ ]]; then
    say "could not resolve the batch checkout HEAD; refusing to run an unverified batch; retrying in 120s"
    sleep 120
    continue
  fi
  # Logs and the follower-runtime marker use the readable short revision, but
  # the native mirror's /status reports its launch stamp. Keep the exact
  # fetched SHA before shortening it so `ship` can prove the visible mirror is
  # the same build that the supervisor just selected.
  HEAD_REVISION=$HEAD_SHA
  HEAD_COMMIT_TIME=$(git show -s --format=%cI HEAD 2>/dev/null || true)
  if [[ "$PIN" == "head" ]]; then
    ORIGIN_MAIN_SHA=$(git rev-parse origin/main 2>/dev/null || true)
    if [[ "$HEAD_SHA" != "$ORIGIN_MAIN_SHA" && "$HEAD_SHA" != "$PLAYING_BUILT_HEAD" ]]; then
      say "checkout $HEAD_SHA does not equal fetched origin/main ${ORIGIN_MAIN_SHA:-<unresolved>}; refusing to run a stale head batch; retrying in 120s"
      sleep 120
      continue
    fi
  fi
  if ! resolve_forced_arm; then
    sleep 60
    continue
  fi
  # After the arm: a screen defers to a forced/withheld gene of the same name.
  apply_live_screen_refill
  resolve_screen_gene
  HEAD_SHA=${HEAD_REVISION:0:7}
  # >>> head build
  # A head cycle's binaries are vouched for by the build stamp (see "next-head
  # prebuild"): already here, adopted from the prebuild, or built right now.
  CLIMB_BUILD_ARGS=()
  if [[ "$PIN" == "head" ]] && build_stamp_matches "$REPO/target/release" "$HEAD_REVISION"; then
    CLIMB_BUILD_ARGS=(--no-build)
  elif [[ "$PIN" == "head" ]] && adopt_prebuilt "$HEAD_REVISION" "$REPO/target/release"; then
    say "adopted the $HEAD_SHA build made while the last game played (no boundary build)"
    CLIMB_BUILD_ARGS=(--no-build)
  else
    # From here until the binaries are stamped the supervisor says it is
    # building and a stop request waits; see "stop request".
    boundary_build_begins
    if [[ "$PIN" == "head" ]] && finish_interrupted_prebuild "$HEAD_REVISION" "$REPO/target/release"; then
      boundary_build_ends "the $HEAD_SHA prebuild is finished and adopted"
      say "finished and adopted the $HEAD_SHA prebuild at the boundary"
      CLIMB_BUILD_ARGS=(--no-build)
    else
      (( STOP_AFTER_HEAD_BUILD )) && boundary_build_ends "the $HEAD_SHA prebuild could not be finished"
      prebuild_stop
      HEAD_BUILD_STARTED=$SECONDS
      if ! cargo build --release --bin civvis_orders --bin civvis >>"$SUP" 2>&1; then
        boundary_build_ends "the $HEAD_SHA build failed"
        say "build FAILED at $HEAD_SHA; retrying in 120s"
        sleep 120
        continue
      fi
      # What the next boundary reads to tell a slow host; see "built head replay".
      note_build_seconds $(( SECONDS - HEAD_BUILD_STARTED ))
      HEAD_BUILD_SAID="the $HEAD_SHA build is finished"
      if [[ "$PIN" == "head" ]] && write_build_stamp "$REPO/target/release" "$HEAD_REVISION"; then
        CLIMB_BUILD_ARGS=(--no-build)
        HEAD_BUILD_SAID+=" and stamped"
      fi
      boundary_build_ends "$HEAD_BUILD_SAID"
    fi
  fi
  # <<< head build
  # >>> head recheck
  # A clean release build can take minutes.  Main may advance while it runs,
  # so the checkout that was fresh before the build is not necessarily fresh
  # when the UI begins a new game.  Re-fetch at this boundary: when it moved,
  # leave this built-but-stale binary unused and rebuild the new exact head,
  # unless the boundary has already run past HEAD_CHASE_LIMIT_S (below).
  #
  # ★ ONLY WHEN TIME HAS PASSED SINCE THE FETCH ABOVE. Since the next-head
  # prebuild, most boundaries build nothing: the stamp already vouches for the
  # binaries, or the prebuild is adopted, and the fetch above was a second
  # ago. The recheck then asked GitHub the same question twice per game -- a
  # round trip of 3.9-6.0 s on a slow night (`git fetch origin main` timed from
  # a fleet Mac, 2026-11-27), and up to 75 s each while github.com:443 times
  # out (2026-08-28), when the first fetch has already failed into its grace
  # window and the second can only fail the same way. A cargo build (46-87 s),
  # or a wait on a prebuild still compiling that runs past
  # HEAD_RECHECK_AFTER_S, is rechecked exactly as before, and so is a cycle
  # that somehow holds no fetch moment.
  # A replayed built head is not origin/main by design, and nothing was built
  # here to recheck: see "built head replay".
  if [[ "$PIN" == "head" && -z "${PLAYING_BUILT_HEAD:-}" ]] && { [[ -z "${HEAD_FETCHED_AT:-}" ]] \
      || (( SECONDS - HEAD_FETCHED_AT >= HEAD_RECHECK_AFTER_S )); }; then
    if ! git -c gc.auto=0 fetch --quiet origin main >>"$SUP" 2>&1; then
      # The build we are about to launch was cut from a checkout this cycle
      # already accepted above, so a network that dropped DURING the build is
      # not a reason to throw that build away and try again into the same dead
      # network. Launch it and say the recheck did not happen.
      say "could not recheck origin/main after fresh build; launching the head this cycle already verified (${HEAD_REVISION:0:7})"
      ORIGIN_MAIN_AFTER_BUILD=$HEAD_REVISION
    else
      ORIGIN_MAIN_AFTER_BUILD=$(git rev-parse origin/main 2>/dev/null || true)
    fi
    if [[ ! "$ORIGIN_MAIN_AFTER_BUILD" =~ ^[0-9a-f]{40}$ ]]; then
      say "could not resolve origin/main after fresh build; refusing to launch an unverified batch; retrying in 120s"
      sleep 120
      continue
    fi
    if [[ "$HEAD_REVISION" != "$ORIGIN_MAIN_AFTER_BUILD" ]]; then
      # ⚠⚠ A HOST THAT BUILDS SLOWER THAN MAIN MOVES NEVER LAUNCHED. The
      # rebuild below was written for a 46-87 s build. On 2026-12-12 this Mac
      # shared its cores with dozens of other compiles: the boundary builds
      # took 10m31s, then 34m14s, then 1h49m10s, while main took 30 merges in
      # three hours, one every six minutes. Each finished build was thrown
      # away for the next: with the intent `running`, the lane's last turn was
      # at 06:36Z and at 09:32Z it began a fourth build instead of a game.
      #
      # The head this cycle built WAS origin/main when the cycle fetched it,
      # and the game is filed under that revision (`CIVVIS_COMMIT`). Its age is
      # the length of one build, where a dropped network is already allowed
      # HEAD_FETCH_GRACE_S. So a boundary that has run past HEAD_CHASE_LIMIT_S
      # launches what it built; a quick one still rebuilds, because there a
      # rebuild costs a minute and does catch main. An unknown fetch moment
      # counts as quick.
      BOUNDARY_S=$(( SECONDS - ${HEAD_FETCHED_AT:-$SECONDS} ))
      if (( HEAD_CHASE_LIMIT_S > 0 && BOUNDARY_S >= HEAD_CHASE_LIMIT_S )); then
        say "origin/main advanced from ${HEAD_REVISION:0:7} to ${ORIGIN_MAIN_AFTER_BUILD:0:7} during a ${BOUNDARY_S}s boundary; launching ${HEAD_REVISION:0:7}, the origin/main this cycle fetched and built (a rebuild is only chased under ${HEAD_CHASE_LIMIT_S}s)"
      else
        say "origin/main advanced from ${HEAD_REVISION:0:7} to ${ORIGIN_MAIN_AFTER_BUILD:0:7} during fresh build; rebuilding exact head before launch"
        continue
      fi
    fi
  fi
  # <<< head recheck

  # >>> scoreboard conductor boundary
  apply_scoreboard_conductor
  # <<< scoreboard conductor boundary

  DIFFICULTY=$EXPLICIT_DIFFICULTY
  if ! DIFFICULTY=$(read_difficulty_policy "$DIFFICULTY"); then
    say "invalid or unreadable difficulty policy; refusing a stale rung and retrying in 60s"
    sleep 60
    continue
  fi
  if [[ -z "$DIFFICULTY" ]]; then
    if (( CAPTURE_FREE )); then
      # The non-visual owner is deliberately a fixed profile. Its direct
      # Create Game helper rejects every rung except Emperor, so asking the
      # evidence ladder here can select King (as it did on 2026-09-04) and
      # spend every retry on a command that is guaranteed to play no turns.
      # Keep the general visual loop on the ladder; capture-free verification
      # has its own fixed, comparable difficulty contract.
      DIFFICULTY=DIFFICULTY_EMPEROR
      say "capture-free profile selects fixed difficulty $DIFFICULTY (ladder rungs are not valid for this owner)"
    elif [[ ! -f "$REPO/tools/civ6_ladder_policy.py" ]]; then
      say "ladder policy missing at $REPO/tools/civ6_ladder_policy.py; refusing an un-gated run"
      sleep 300
      continue
    fi
    if [[ -z "$DIFFICULTY" ]]; then
      DIFFICULTY=$(python3 "$REPO/tools/civ6_ladder_policy.py" \
        --runs "$RUNS_DIR" target 2>>"$SUP") || DIFFICULTY=""
    fi
  fi
  if [[ ! "$DIFFICULTY" =~ ^DIFFICULTY_(SETTLER|CHIEFTAIN|WARLORD|PRINCE|KING|EMPEROR|IMMORTAL|DEITY)$ ]]; then
    say "ladder policy returned invalid difficulty '${DIFFICULTY:-<empty>}'; refusing an ungated run"
    sleep 300
    continue
  fi
  if (( CAPTURE_FREE )) && [[ "$DIFFICULTY" != DIFFICULTY_EMPEROR ]]; then
    # An explicit operator override must not be silently rewritten into a
    # different experiment. Refuse it at the supervisor boundary with a
    # durable explanation instead of invoking a launcher that can only return
    # the same no-turn profile error on every retry.
    say "capture-free profile requires difficulty DIFFICULTY_EMPEROR; explicit CIVVIS_DIFFICULTY=$DIFFICULTY is incompatible, refusing this cycle"
    sleep 300
    continue
  fi

  # ⚠⚠⚠ THE MIRROR SERVER SERVES `/assets/app.js` FROM ITS CWD, while the page's
  # `index.html` is EMBEDDED IN THE BINARY. Run it from a tree whose app.js does
  # not match that binary and one bad top-level lookup blanks the whole map --
  # the sidebar, buttons and title still paint, so it reads as "CIVVIS is up but
  # the game is not showing". Cost most of an afternoon on 2026-08-10.
  # So: whenever the tree *or its built revision* changes, restart the follower
  # FROM $REPO so binary and assets are the same revision by construction.  A
  # cwd check alone is insufficient: `git pull` changes the same checkout path
  # in place, while a long-lived mirror server still has the previous binary.
  #
  # ★ ONLY THE CAPTURE-FREE LANE NEEDS THIS REFRESH FROM HERE. The visual climb
  # retires the follower AND its server before its first attempt and starts its
  # own follower from this same tree, stamped with this same revision
  # (`civ6_civvis_climb.ensure_mirror`, `mirror_follower_environment`), so a
  # refresh here was paid twice wherever the built revision had changed -- on
  # a busy merge day, most boundaries. Traced 2026-11-04 06:47Z: refresh
  # 06:47:44, replacement listening 06:47:48, and the climb then retired that
  # replacement. `civ6_capture_free_loop.py` starts no follower, so that lane
  # keeps the refresh.
  FOLLOW_PID=$(display_follower_pid || true)
  FOLLOW_CWD=""
  if [[ -n "$FOLLOW_PID" ]]; then
    FOLLOW_CWD=$(lsof -a -d cwd -p "$FOLLOW_PID" -Fn 2>/dev/null \
        | sed -n 's/^n//p' | head -1)
  fi
  FOLLOW_REVISION=""
  [[ -f "$FOLLOW_REVISION_FILE" ]] && FOLLOW_REVISION=$(<"$FOLLOW_REVISION_FILE")
  if (( CAPTURE_FREE )) \
      && [[ "$FOLLOW_CWD" != "$REPO" || "$FOLLOW_REVISION" != "$HEAD_SHA" ]]; then
    say "display mirror is cwd='${FOLLOW_CWD:-absent}' revision='${FOLLOW_REVISION:-unknown}', want cwd='$REPO' revision='$HEAD_SHA'; refreshing exact mirror owners"
    if [[ -n "$FOLLOW_PID" ]] && kill -0 "$FOLLOW_PID" 2>/dev/null; then
      kill -TERM "$FOLLOW_PID" 2>/dev/null || true
      wait_for_pid_exit "$FOLLOW_PID" 2
    fi
    MIRROR_PID=$(display_mirror_server_pid || true)
    if [[ -n "$MIRROR_PID" ]] && kill -0 "$MIRROR_PID" 2>/dev/null; then
      kill -TERM "$MIRROR_PID" 2>/dev/null || true
      wait_for_pid_exit "$MIRROR_PID" 2
    fi
    mkdir -p "$MIRROR_HOME"
    # `civvis play --mirror` inherits these launch stamps through follow.py.
    # It cannot infer the selected revision from a shared checkout, because
    # that checkout advances in place while the mirror keeps serving.
    ( cd "$REPO" && CIVVIS_COMMIT="$HEAD_REVISION" \
        CIVVIS_COMMIT_TIME="$HEAD_COMMIT_TIME" \
        nohup python3 -u tools/follow.py \
        > "$FOLLOW_LOG" 2>&1 & )
    print -r -- "$HEAD_SHA" > "$FOLLOW_REVISION_FILE.$$.tmp"
    mv -f "$FOLLOW_REVISION_FILE.$$.tmp" "$FOLLOW_REVISION_FILE"
    wait_for_mirror_listener 5 || true
  fi

  # The ownership scan above runs before the fetch/build/mirror-preflight
  # work.  That work is long enough for an independent harness to start and
  # claim Civ VI after the scan; launching into it produces an instant
  # "something already holds the game" failure and falsely burns a ladder
  # cycle.  Recheck at the launch boundary and leave the other owner alone.
  if ! verification_intent_running; then
    say "verification intent is not running; exiting before launch ($(intent_reason))"
    exit 0
  fi
  reserve_native_capture_headroom
  if RESERVED_HOLD=$(reserved_self_play_hold); then
    prebuild_stop
    say "self-play benchmark hour claimed the lane during preflight ($RESERVED_HOLD); waiting ${SELF_PLAY_HOLD_POLL_S}s"
    LAUNCH_REACHED=1
    sleep "$SELF_PLAY_HOLD_POLL_S"
    continue
  fi
  LAUNCH_UNOWNED_PID=$(unowned_harness_pid || true)
  if [[ -n "$LAUNCH_UNOWNED_PID" ]]; then
    say "an unowned Civ VI harness appeared during preflight (pid $LAUNCH_UNOWNED_PID); leaving it alone and retrying in 60s"
    prebuild_while_waiting
    sleep 60
    continue
  fi
  if VERIFICATION_OWNER=$(verification_seat_owner); then
    say "Civ VI was reserved during preflight ($VERIFICATION_OWNER); retrying in 60s"
    prebuild_while_waiting
    sleep 60
    continue
  fi

  TAG=$(date -u +%Y%m%dT%H%M%SZ)
  # Reached a launch: the next pass clears the stall counter.
  LAUNCH_REACHED=1
  say "starting $ATTEMPTS attempt(s) on $HEAD_SHA at $DIFFICULTY (capture_free=$CAPTURE_FREE, forced=${FORCED:-none}, source=$FORCE_SOURCE, screen=${SCREEN_GENE:-none}, screen_source=$SCREEN_SOURCE, log climb-$TAG.log)"
  # The success check below must not read a PREVIOUS cycle's play log. A climb
  # that exits before creating one — 2026-08-15T11:07:31Z: "something already
  # holds the game; refusing to stop an unowned run", gone in under a second —
  # left `ls -t` pointing at the finished game's log, which scored the failed
  # cycle as "played turns: 293" and reset consecutive_failures. Under a
  # persistent instant failure that misread would spin fast forever and the
  # recovery/backoff arms below would never fire. Mark the cycle start; only a
  # play log written after the mark can vouch for this cycle.
  CYCLE_MARK=$LOGS/.cycle-start
  : > "$CYCLE_MARK"
  # >>> prebuild beside the game
  # The next head compiles beside this game (see "next-head prebuild"). A
  # replayed head keeps a build already in flight: restarted at every
  # boundary, a slow host's build would never finish.
  if [[ "$PIN" == "head" ]]; then
    if [[ -n "${PLAYING_BUILT_HEAD:-}" && -n "$PREBUILD_PID" ]] \
        && kill -0 "$PREBUILD_PID" 2>/dev/null; then
      :
    else
      prebuild_start "$HEAD_REVISION"
    fi
  fi
  # <<< prebuild beside the game
  # The climb retires the follower above and starts its own fresh one before
  # the attempt.  Carry the exact selected revision under mirror-only names;
  # the climb promotes them only into that replacement follower, so the game
  # controller never inherits the display server's provenance stamp.
  # The preflight above selected and built this exact head.  A decision worker
  # that re-execs onto a newer GitHub revision mid-game turns one fresh-build
  # game into an unrepeatable mixture of programs; fetch and build again only
  # at the next game boundary.
  # Every production ladder row is Rome.  Do not inherit the climb's default:
  # an upstream default change must not silently change the civilization that
  # the live ledger compares.
  if (( CAPTURE_FREE )); then
    # `civ6_capture_free_loop.py` never captures the desktop.  It owns the
    # direct Create Game/attach lifecycle and writes the same per-game play-log
    # marker the success check below already understands.  A live screen gene
    # is visual instrumentation, so this fixed no-capture profile cannot deal
    # it; log that fact rather than silently claiming an armed screen.
    if [[ -n "$SCREEN_GENE" ]]; then
      say "capture-free batch skips screen gene '$SCREEN_GENE' (no desktop capture)"
    fi
    # The profile below is fixed on purpose. Say so when a host's lobby policy
    # asks for something else, rather than letting the ledger carry rows that
    # quietly played a different world from the one the policy names.
    if [[ "$MAP" != Continents.lua || "$MAPSIZE" != MAPSIZE_SMALL || "$SPEED" != GAMESPEED_ONLINE ]]; then
      say "capture-free batch ignores lobby policy ${MAP}/${MAPSIZE}/${SPEED}; its profile is fixed at Continents.lua/MAPSIZE_SMALL/GAMESPEED_ONLINE"
    fi
    CIVVIS_MIRROR_COMMIT="$HEAD_REVISION" \
    CIVVIS_MIRROR_COMMIT_TIME="$HEAD_COMMIT_TIME" \
    python3 -u tools/civ6_capture_free_loop.py --attempts "$ATTEMPTS" \
        --refresh-seconds 0 \
        --difficulty "$DIFFICULTY" \
        --leader "$LEADER" \
        --ruleset RULESET_EXPANSION_2 \
        --map Continents.lua \
        --map-size MAPSIZE_SMALL \
        --speed GAMESPEED_ONLINE \
        --max-turns 250 \
        "${WITHOUT_ARGS[@]}" \
        "${WITH_ARGS[@]}" \
        "${TIMEOUT_ARGS[@]}" \
        "${DECIDER_CAPTURE_ARGS[@]}" \
        ${VICTORY:+--victory} ${VICTORY:+"$VICTORY"} \
        --logs "$LOGS" > "$LOGS/climb-$TAG.log" 2>&1
  else
    CIVVIS_MIRROR_COMMIT="$HEAD_REVISION" \
    CIVVIS_MIRROR_COMMIT_TIME="$HEAD_COMMIT_TIME" \
    python3 -u tools/civ6_civvis_climb.py --attempts "$ATTEMPTS" \
        --refresh-seconds 0 \
        --difficulty "$DIFFICULTY" \
        --leader "$LEADER" \
        --map "$MAP" \
        --map-size "$MAPSIZE" \
        --speed "$SPEED" \
        "${WITHOUT_ARGS[@]}" \
        "${WITH_ARGS[@]}" \
        "${SCREEN_ARGS[@]}" \
        "${CLIMB_BUILD_ARGS[@]}" \
        "${TIMEOUT_ARGS[@]}" \
        "${DECIDER_CAPTURE_ARGS[@]}" \
        ${VICTORY:+--victory} ${VICTORY:+"$VICTORY"} \
        ${RESTART_BELOW_LEADER_RATIO:+--restart-below-leader-ratio} ${RESTART_BELOW_LEADER_RATIO:+"$RESTART_BELOW_LEADER_RATIO"} \
        --logs "$LOGS" > "$LOGS/climb-$TAG.log" 2>&1
  fi

  # "Played a turn" is the only honest success test: a run can reach the map,
  # emit autoclose events and still never seat the agent. Count every play log
  # this cycle wrote, not the newest one: in a batch the last attempt can fail
  # while earlier ones played, and the newest-only read would score the whole
  # batch as a failure.
  played_games=0
  for PLAY in "$LOGS"/civvis-*-play.log(N); do
    [[ "$PLAY" -nt "$CYCLE_MARK" ]] || continue
    # Progress pads its turn to four columns; blocked-turn messages are unpadded.
    grep -qE "^\[turn[[:space:]]+[0-9]+\]" "$PLAY" 2>/dev/null && played_games=$((played_games + 1))
  done
  if (( played_games > 0 )); then
    consecutive_failures=0
    say "cycle on $HEAD_SHA played $played_games game(s) with turns"
  else
    consecutive_failures=$((consecutive_failures + 1))
    say "game on $HEAD_SHA PLAYED NO TURNS (failure $consecutive_failures)"
  fi

  if (( consecutive_failures >= 4 )); then
    say "four starts in a row played nothing; sleeping 10m before trying again"
    sleep 600
    consecutive_failures=1
  fi

  # >>> boundary pause
  # ★ A GAME THAT PLAYED NEEDS NO FLAT 10 s BEFORE THE NEXT ONE. This sleep
  # was ~all of the "cycle played -> starting" step (10-11 s per boundary,
  # 2026-10-04): the pin's git checks and no-op release build take 0.16 s.
  # After turns were played, wait only for Civ VI to leave the process table
  # (the `Civ6_Exe(_Child)?` match the lane uses), bounded at 10 s, then 2 s
  # for Steam to register the exit before the next launch. A Civ still up at
  # the bound is not waited on here: an operator-opened game falls through to
  # the next cycle's outside-Civ handling. A start that played nothing keeps
  # the flat 10 s so a failing start cannot spin.
  if (( played_games > 0 )); then
    for _ in {1..10}; do
      pgrep -x "Civ6_Exe(_Child)?" >/dev/null 2>&1 || break
      sleep 1
    done
    sleep 2
  else
    sleep 10
  fi
  # <<< boundary pause
done
