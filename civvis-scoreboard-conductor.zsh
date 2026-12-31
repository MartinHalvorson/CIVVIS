#!/bin/zsh
# Scoreboard conductor (operator 2026-12-09): fill the empty cells of the Home
# non-cheating scoreboard with T11 games, one targeted deal per game.
#
# T11's own conductor rule: deal the NEXT game's settings as soon as a game
# launches (the climb reads the policy once per attempt and passes that list
# to every reload of it). So: whenever a new civvis-t11-* run directory
# appears, pop the next line of the queue and write it into the policy.
#
# Queue line: lane kind difficulty
#   lane: civvis (JackOfAllTrades) | culture | domination | science | religious | diplomatic
#   kind: c6 | c6nd | c6ndr | duel
# Edit ~/civvis-scoreboard-queue.txt to re-target; a consumed line moves to
# ~/civvis-scoreboard-dealt.txt with the tag it was dealt after.
setopt NULL_GLOB
POLICY=$HOME/.civvis-verification-policy
QUEUE=$HOME/civvis-scoreboard-queue.txt
DEALT=$HOME/civvis-scoreboard-dealt.txt
LOG=$HOME/civvis-scoreboard-conductor.log
RUNS=$HOME/civvis-civ6-runs/control
# Newest root run of T11 (Firaxis' AI) or T12 (rivals on a mod), by its stamp:
# by name every civvis-t12-* would sort after every civvis-t11-*.
newest_root() {
  local root stamp newest=""
  for root in "$RUNS"/civvis-t1[12]-????????T??????Z(N/); do
    stamp=${root##*-}
    [[ $stamp =~ ^[0-9]{8}T[0-9]{6}Z$ && $stamp > ${newest##*-} ]] && newest=$root
  done
  print -r -- "$newest"
}

say() { print -r -- "[conductor] $(date -u +%FT%TZ) $*" >> $LOG; }

set_key() {  # set_key KEY VALUE (replace or append)
  local k=$1 v=$2
  if grep -q "^$k=" $POLICY; then
    sed -i '' "s|^$k=.*|$k=$v|" $POLICY
  else
    print -r -- "$k=$v" >> $POLICY
  fi
}

deal() {  # deal lane kind difficulty [rival-mod]   (no mod = Firaxis' own AI)
  local lane=$1 kind=$2 diff=$3 mods=$4 map size players off
  case $kind in
    c6)    map=Continents.lua size=MAPSIZE_SMALL players=6 off="" ;;
    c6nd)  map=Continents.lua size=MAPSIZE_SMALL players=6 off=VICTORY_DIPLOMATIC ;;
    c6ndr) map=Continents.lua size=MAPSIZE_SMALL players=6 off=VICTORY_DIPLOMATIC,VICTORY_RELIGIOUS ;;
    duel)  map=Pangaea.lua size=MAPSIZE_DUEL players=2 off=VICTORY_TECHNOLOGY,VICTORY_CULTURE,VICTORY_RELIGIOUS,VICTORY_DIPLOMATIC ;;
    *) say "bad kind $kind"; return 1 ;;
  esac
  set_key CIVVIS_SEAT_VICTORY_MIX $lane
  set_key CIVVIS_SEAT_DIFFICULTY_MIX $diff
  set_key CIVVIS_SEAT_MAP $map
  set_key CIVVIS_SEAT_MAP_SIZE $size
  set_key CIVVIS_SEAT_PLAYERS $players
  set_key CIVVIS_VICTORIES_OFF "$off"
  # Present and empty = Firaxis' own AI; a name = rivals on that mod
  # (civ6_control/rival_mods.py). Set every game, so a mod never carries over.
  set_key CIVVIS_SEAT_RIVAL_MODS "$mods"
  # 2026-12-11 civvis-3c: a game against a mod is T12's (elo_page.MOD_SERIES,
  # "played by the host's conductor beside T11"). Tagged civvis-t11-, Home
  # filed it as a Firaxis-level game and the mod cell stayed empty.
  set_key CIVVIS_TAG_PREFIX ${${mods:+civvis-t12-}:-civvis-t11-}
  print -r -- $lane > $HOME/.civvis-victory-lane
  say "dealt next game: lane=$lane kind=$kind difficulty=$diff rival_mods=${mods:-firaxis}"
}

last=$(newest_root)
say "up (pid $$), newest run ${last:t}"
while true; do
  newest=$(newest_root)
  # 2026-12-30: a launch that never began (another run held the game, or the
  # screen was locked) writes no events.jsonl. It keeps its deal and uses up no line.
  if [[ -n $newest && $newest != $last && -s $newest/events.jsonl ]]; then
    last=$newest
    line=$(grep -vE '^\s*(#|$)' $QUEUE 2>/dev/null | head -1)
    # 2026-12-11 civvis-3c (operator: Lv 8 Science/Culture/Domination/Score wins
    # filmed for YouTube): ~/civvis-scoreboard-every.txt = "N lane kind difficulty
    # [mod]" makes every Nth deal that line, between the queue and the picker.
    if [[ -z $line && -f $HOME/civvis-scoreboard-every.txt ]]; then
      every=( $(grep -vE '^\s*(#|$)' $HOME/civvis-scoreboard-every.txt | head -1) )
      # "N pick ARGS": every Nth deal is the picker's, run with ARGS (12-12:
      # "3 pick --lv8" = the Lv 8 mod cell that narrows most, in a column
      # whose Lv 8 win is a Science/Culture/Domination/Score one to film).
      if (( ${#every} >= 2 && $every[1] > 0 )) && (( $(grep -c -- '->' $DEALT) % $every[1] == 0 )); then
        if [[ $every[2] == pick ]]; then
          line=$(python3 $HOME/civvis-scoreboard-pick.py ${every[3,-1]} 2>>$LOG)
        else
          line="${every[2,-1]}"
        fi
        say "every-$every[1] deal: $line"
      fi
    fi
    if [[ -z $line ]]; then
      # Phase 2: the widest-margin cell on the live scoreboard.
      line=$(python3 $HOME/civvis-scoreboard-pick.py 2>>$LOG)
      [[ -n $line ]] && print -r -- "$line" >> $QUEUE
    fi
    if [[ -n $line ]]; then
      deal ${=line} && {
        print -r -- "${last:t} -> $line" >> $DEALT
        # drop the first non-comment line
        python3 - $QUEUE "$line" <<'PY'
import sys
p, line = sys.argv[1], sys.argv[2]
rows = open(p).read().split("\n")
for i, r in enumerate(rows):
    if r.strip() == line.strip():
        del rows[i]; break
open(p, "w").write("\n".join(rows))
PY
      }
    else
      say "queue empty after ${last:t}; policy left as is"
    fi
  fi
  # Publish every new summary through the lean publisher (the harness's own
  # publish is lock-filed off on this hotspot host: see civvis-lean-publish.py).
  STAMP=$HOME/.civvis-lean-publish.stamp
  [[ -f $STAMP ]] || touch -t 202612100400 $STAMP
  fresh=( $RUNS/civvis-t1[12]-*/summary.json(N.e:'[[ $REPLY -nt $STAMP ]]':) )
  if (( ${#fresh} )) && ! pgrep -f civvis-lean-publish.py >/dev/null; then
    touch $STAMP
    out=$(python3 $HOME/civvis-lean-publish.py ${${fresh%/summary.json}:t} 2>&1 | tr '\n' ' ')
    say "publish: $out"
  fi
  sleep 60
done
