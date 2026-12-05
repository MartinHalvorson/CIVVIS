#!/bin/zsh
# civvis-worktree-prune.sh — bounded retention for finished CIVVIS task trees.
#
# A finished agent worktree carries an untracked `target/` cache that often
# dwarfs its source.  The safe question is not whether its branch merged, but
# whether GitHub already has its content.  civvis_worktree_audit.py answers
# that after fetching pull refs and refuses dirty, active, local-only, main,
# detached deployment, and non-agent worktrees.  This wrapper adds the host
# policy: a clean, inactive task tree is eligible only after 24 hours.
#
# The launchd job runs hourly, so eligible build artifacts stay no more than
# roughly an hour beyond that window.  `--no-scan` is intentional: the regular
# 15-minute audit owns loose-file rescue; this job only reaps registered task
# worktrees through `git worktree remove`, never by deleting a guessed path.
#
#   CIVVIS_WORKTREE_PRUNE_MINUTES  inactivity threshold, default 1440 (24 h)
#   CIVVIS_WORKTREE_PRUNE_PRESSURE_GB       free space under which the window
#                                           shortens, default 30
#   CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES  the window under that pressure,
#                                           default 720 (12 h)
#
# Disk pressure (2026-12-04): agents open 25-30 task trees a day and each
# carries about 1 GB of tracked docs before any build, so the 24-hour window
# alone held about 130 clean trees whose content GitHub already had while the
# volume fell to 3 GB free and the live game's mirror and brain were dying of
# "disk is full". Under the pressure line the same audit runs with the
# shorter window; every refusal (dirty, active, local-only, not on GitHub)
# is the audit's and is unchanged.
set -u

OPS=${0:A:h}
REPO=${OPS:h:h}
AUDIT=$REPO/tools/civvis_worktree_audit.py
AGE_MIN=${CIVVIS_WORKTREE_PRUNE_MINUTES:-1440}
PRESSURE_GB=${CIVVIS_WORKTREE_PRUNE_PRESSURE_GB:-30}
PRESSURE_MIN=${CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES:-720}

[[ "$AGE_MIN" == <-> ]] && (( AGE_MIN > 0 )) || {
  print -u2 -r -- "CIVVIS_WORKTREE_PRUNE_MINUTES must be a positive integer: $AGE_MIN"
  exit 64
}
[[ "$PRESSURE_GB" == <-> ]] || {
  print -u2 -r -- "CIVVIS_WORKTREE_PRUNE_PRESSURE_GB must be a whole number: $PRESSURE_GB"
  exit 64
}
[[ "$PRESSURE_MIN" == <-> ]] && (( PRESSURE_MIN > 0 )) || {
  print -u2 -r -- "CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES must be a positive integer: $PRESSURE_MIN"
  exit 64
}
# Free space on the volume that holds the trees, in KiB (POSIX df).
FREE_KB=$(df -Pk "$REPO" 2>/dev/null | awk 'NR == 2 { print $4 }')
if [[ "$FREE_KB" == <-> ]] && (( FREE_KB < PRESSURE_GB * 1048576 && PRESSURE_MIN < AGE_MIN )); then
  print -r -- "disk pressure: $(( FREE_KB / 1048576 )) GB free, under ${PRESSURE_GB} GB;" \
    "idle window ${PRESSURE_MIN} min instead of ${AGE_MIN}"
  AGE_MIN=$PRESSURE_MIN
fi
[[ -f "$AUDIT" ]] || {
  print -u2 -r -- "missing CIVVIS worktree audit: $AUDIT"
  exit 66
}

exec python3 "$AUDIT" --repo "$REPO" --reap --apply --idle-minutes "$AGE_MIN" --no-scan
