#!/bin/zsh
# civvis-run-prune.sh — hourly retention for the Civ VI ladder's run directories.
#
# "Run games indefinitely" was also "fill the disk": one setup-screenshot-heavy
# run is 2 GB, and on 2026-08-26 the ladder host reached 5 GB free on a 2 TB
# volume with the recording lane dying underneath it (macOS purges recordings
# below ~15 GB free). Operator rule, 2026-08-31: past games are not needed
# after 24 hours. com.civvis.run-prune runs hourly, so a finished run stays no
# more than about one extra hour beyond that window.
#
# What it never touches: the ledgers beside the runs (civvis_ladder.jsonl,
# ladder.json — the ladder's memory), or any run a process still has open.
# Every direct child directory is a run: callers choose their own tags, so a
# name prefix is not a safe way to distinguish an old game from a legacy run.
# A file named KEEP in a run's directory keeps that run.
#
# ⚠ This removes WHOLE run directories, events.jsonl included. The harness's own
# retention (civ6_play.prune_old_run_screenshots, #2684) drops only PNGs after
# seven days and keeps every events.jsonl because the ladder and the replay
# tools read them. A host that wants both the screenshots gone AND the event
# streams kept sets CIVVIS_RUN_PRUNE_MINUTES to a long window (or does not
# install this job at all): the two rules are independent and this one is the
# operator's 24-hour disk rule, not a curation policy.
#
#   civvis-run-prune.sh [--dry-run]
#   CIVVIS_RUN_PRUNE_MINUTES   age threshold, default 1440 (24 h)
#   CIVVIS_RUN_PRUNE_UNPUBLISHED_MAX_MINUTES
#                              hold unpublished logged runs up to this age
#                              (default 10080 = 7 d; 0 disables the guard)
#   CIVVIS_RUNS_ROOT           default ~/civvis-civ6-runs/control
#   CIVVIS_DECIDER_SNAPSHOTS_ROOT  default sibling decider-snapshots directory
#   CIVVIS_RUN_PRUNE_LOG       default ~/Library/Logs/civvis-run-prune.log
set -u
OPS=${0:A:h}
REPO=${CIVVIS_REPO:-${OPS:h:h}}
LADDER=${CIVVIS_LADDER_SCRIPT:-$REPO/tools/civ6_ladder.py}
ROOT=${CIVVIS_RUNS_ROOT:-$HOME/civvis-civ6-runs/control}
SNAPSHOT_ROOT=${CIVVIS_DECIDER_SNAPSHOTS_ROOT:-${ROOT:h}/decider-snapshots}
LOG=${CIVVIS_RUN_PRUNE_LOG:-$HOME/Library/Logs/civvis-run-prune.log}
AGE_MIN=${CIVVIS_RUN_PRUNE_MINUTES:-1440}
UNPUBLISHED_MAX_MIN=${CIVVIS_RUN_PRUNE_UNPUBLISHED_MAX_MINUTES:-10080}
DRY_RUN=0
[[ "${1:-}" == --dry-run ]] && DRY_RUN=1

[[ -d "$ROOT" ]] || exit 0
[[ "$AGE_MIN" == <-> ]] || {
  print -u2 -r -- "CIVVIS_RUN_PRUNE_MINUTES must be a non-negative integer: $AGE_MIN"
  exit 64
}
[[ "$UNPUBLISHED_MAX_MIN" == <-> ]] || {
  print -u2 -r -- "CIVVIS_RUN_PRUNE_UNPUBLISHED_MAX_MINUTES must be a non-negative integer: $UNPUBLISHED_MAX_MIN"
  exit 64
}
mkdir -p "${LOG:h}"
stamp() { date -u +%FT%TZ }

free_kb() { df -k "$ROOT" | tail -n 1 | awk '{print $4}' }
before=$(free_kb)
old_dirs=()
has_logged=0
while IFS= read -r -d '' d; do
  old_dirs+=("$d")
  [[ -f "$d/summary.json" && -f "$d/ledger-publish.log" ]] && has_logged=1
done < <(find "$ROOT" -mindepth 1 -maxdepth 1 -type d -mmin +"$AGE_MIN" -print0)

typeset -A unpublished
if (( has_logged && UNPUBLISHED_MAX_MIN > 0 )) && [[ -f "$LADDER" ]]; then
  if pending_out=$(python3 "$LADDER" --runs "$ROOT" pending 2>/dev/null); then
    for tag in ${(f)pending_out}; do
      [[ -n "$tag" ]] && unpublished[$tag]=1
    done
  else
    # Conservative fallback: if the pending query failed, hold logged runs
    # until the cap rather than silently destroying unpublished games.
    for d in "${old_dirs[@]}"; do
      [[ -f "$d/summary.json" && -f "$d/ledger-publish.log" ]] && unpublished[${d:t}]=1
    done
  fi
fi

n=0
for d in "${old_dirs[@]}"; do
  [[ -e "$d/KEEP" ]] && continue
  if [[ -n "$(lsof +D "$d" -Fn 2>/dev/null | head -n 1)" ]]; then
    print -r -- "$(stamp) skip in-use $d" >> "$LOG"
    continue
  fi
  tag=${d:t}
  if (( ${+unpublished[$tag]} )); then
    if [[ -z "$(find "$d" -maxdepth 0 -mmin +"$UNPUBLISHED_MAX_MIN" -print)" ]]; then
      if (( DRY_RUN )); then
        print -r -- "would keep unpublished $d"
        continue
      fi
      if ! python3 "$LADDER" --runs "$ROOT" publish-run "$tag" --catch-up 0 >/dev/null 2>&1; then
        print -r -- "$(stamp) skip unpublished $d" >> "$LOG"
        continue
      fi
      print -r -- "$(stamp) published before prune $d" >> "$LOG"
    elif (( ! DRY_RUN )); then
      print -r -- "$(stamp) pruning expired unpublished $d (>${UNPUBLISHED_MAX_MIN}m)" >> "$LOG"
    fi
  fi
  if (( DRY_RUN )); then
    print -r -- "would prune $d"
    (( n += 1 ))
    continue
  fi
  rm -rf -- "$d" && (( n += 1 ))
done
snapshots=0
if [[ -d "$SNAPSHOT_ROOT" ]]; then
  while IFS= read -r -d '' d; do
    tag=${d:t}
    # A continuation can still need its first attempt's image. Keep the copy
    # until the root and all continuation run directories have been pruned.
    [[ -d "$ROOT/$tag" ]] && continue
    [[ -n "$(find "$ROOT" -mindepth 1 -maxdepth 1 -type d -name "$tag-cont*" -print | head -n 1)" ]] && continue
    if [[ -n "$(lsof +D "$d" -Fn 2>/dev/null | head -n 1)" ]]; then
      print -r -- "$(stamp) skip in-use snapshot $d" >> "$LOG"
      continue
    fi
    if (( DRY_RUN )); then
      print -r -- "would prune snapshot $d"
      (( snapshots += 1 ))
      continue
    fi
    rm -rf -- "$d" && (( snapshots += 1 ))
  done < <(find "$SNAPSHOT_ROOT" -mindepth 1 -maxdepth 1 -type d -mmin +"$AGE_MIN" -print0)
fi
after=$(free_kb)
left=$(find "$ROOT" -mindepth 1 -maxdepth 1 -type d | wc -l | tr -d ' ')
line="$(stamp) $([[ $DRY_RUN == 1 ]] && print -n 'DRY RUN: would prune' || print -n 'pruned') $n run dir(s) and $snapshots snapshot dir(s) older than ${AGE_MIN} min; freed $(( (after - before) / 1048576 )) GB; free now $(( after / 1048576 )) GB; runs left $left"
if (( DRY_RUN )); then
  print -r -- "$line"
else
  print -r -- "$line" >> "$LOG"
fi
