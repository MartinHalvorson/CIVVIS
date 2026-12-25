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
#   CIVVIS_SETTLED_PR_IDLE_MINUTES  the window for a tree whose pull request
#                                   merged or closed, default 720 (12 h), and
#                                   60 under disk pressure
#
# Disk pressure (2026-12-04): agents open 25-30 task trees a day and each
# carries about 1 GB of tracked docs before any build, so the 24-hour window
# alone held about 130 clean trees whose content GitHub already had while the
# volume fell to 3 GB free and the live game's mirror and brain were dying of
# "disk is full". Under the pressure line the same audit runs with the
# shorter window; every refusal (dirty, active, local-only, not on GitHub)
# is the audit's and is unchanged.
#
# A settled pull request (2026-12-25): the audit asks `gh` whether a tree's
# pull request merged or closed. launchd starts this job with the system's
# folders alone on its PATH, `gh` is in none of them on a Mac, and the audit
# reads "no gh" as "not known". So from the day it was written that question
# was never asked here: trees whose last commit was the merge `ship` makes
# stayed for good (four of them for twenty days on one computer, reported each
# hour as work that is on no remote), and the rest waited the full 24 hours.
# The window is longer than the audit's own 60 minutes because a program built
# in a merged tree may still be playing somebody's experiment from it.
set -u
# Behind the system's folders, so `git` and `python3` are the ones they were.
export PATH=$PATH:$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin

OPS=${0:A:h}
REPO=${OPS:h:h}
AUDIT=$REPO/tools/civvis_worktree_audit.py
AGE_MIN=${CIVVIS_WORKTREE_PRUNE_MINUTES:-1440}
PRESSURE_GB=${CIVVIS_WORKTREE_PRUNE_PRESSURE_GB:-30}
PRESSURE_MIN=${CIVVIS_WORKTREE_PRUNE_PRESSURE_MINUTES:-720}
SETTLED_MIN=${CIVVIS_SETTLED_PR_IDLE_MINUTES:-720}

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
[[ "$SETTLED_MIN" == <-> ]] && (( SETTLED_MIN > 0 )) || {
  print -u2 -r -- "CIVVIS_SETTLED_PR_IDLE_MINUTES must be a positive integer: $SETTLED_MIN"
  exit 64
}
# Free space on the volume that holds the trees, in KiB (POSIX df).
FREE_KB=$(df -Pk "$REPO" 2>/dev/null | awk 'NR == 2 { print $4 }')
if [[ "$FREE_KB" == <-> ]] && (( FREE_KB < PRESSURE_GB * 1048576 && PRESSURE_MIN < AGE_MIN )); then
  print -r -- "disk pressure: $(( FREE_KB / 1048576 )) GB free, under ${PRESSURE_GB} GB;" \
    "idle window ${PRESSURE_MIN} min instead of ${AGE_MIN}"
  AGE_MIN=$PRESSURE_MIN
  SETTLED_MIN=${CIVVIS_SETTLED_PR_IDLE_MINUTES:-60}
fi
[[ -f "$AUDIT" ]] || {
  print -u2 -r -- "missing CIVVIS worktree audit: $AUDIT"
  exit 66
}

command -v gh >/dev/null ||
  print -u2 -r -- "gh is not on PATH: no tree's pull request can be asked about, so only the ${AGE_MIN}-minute window applies"

exec python3 "$AUDIT" --repo "$REPO" --reap --apply --idle-minutes "$AGE_MIN" \
  --settled-idle-minutes "$SETTLED_MIN" --no-scan
