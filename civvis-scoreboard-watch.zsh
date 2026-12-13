#!/bin/zsh
# One-shot watch for the Elo goal session (2026-12-13): exits with one line when
#   launch  : `watch launch TAG`  a run newer than TAG appears
#   else    : `watch games N`     N more results were dealt here, or
# the lane stalls (no new run directory for 50 min), the host asks for an
# operator, or the lane is halted.
setopt NULL_GLOB
RUNS=$HOME/civvis-civ6-runs/control
newest() { ls -d $RUNS/civvis-t1[12]-2026* 2>/dev/null | grep -vE -- "-cont[0-9]+$" | awk -F- '{print $NF" "$0}' | sort | tail -1 | cut -d' ' -f2 }
start=$(date +%s); last=$(newest); seen=$last; since=$start; n=0
while true; do
  now=$(date +%s); cur=$(newest)
  if [[ $cur != $seen ]]; then
    seen=$cur; since=$now; n=$((n+1))
    [[ $1 == launch ]] && { print "launched ${cur:t}"; exit 0 }
    [[ $1 == games ]] && (( n >= $2 )) && { print "$n games launched since $(date -r $start -u +%FT%TZ); newest ${cur:t}"; exit 0 }
  fi
  (( now - since > 3000 )) && { print "STALL: no new run for $(( (now-since)/60 )) min; newest ${cur:t}"; exit 1 }
  [[ -e $HOME/.civvis-operator-halt.json ]] && { print "HALTED: $(tr -d '\n' < $HOME/.civvis-operator-halt.json)"; exit 1 }
  tail -5 $HOME/civvis-climb-logs/supervisor.log | grep -a "HOST NEEDS AN OPERATOR" | tail -1 | cut -c1-300 | read -r bad && { print "$bad"; exit 1 }
  sleep 30
done
