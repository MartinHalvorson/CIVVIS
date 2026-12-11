#!/bin/zsh
# Operator 2026-12-10: "Record Lv 8 science, culture, domination, and score
# victories on Lv 8 to desktop." Polls the newest live run every 2 s; when its
# events show OUR victory of one of those types in a Deity game, it captures
# the screen at once (the native victory movie and the CIVVIS view) as a PNG
# and a 30 s video into ~/Desktop/CIVVIS Lv8 wins/<root tag>/. The conductor
# adds the newest autosave and the summary to the same folder a minute later.
setopt NULL_GLOB
RUNS=$HOME/civvis-civ6-runs/control
LOG=$HOME/civvis-victory-recorder.log
done_runs=()
print -r -- "[recorder] $(date -u +%FT%TZ) up (pid $$)" >> $LOG
while true; do
  d=$(ls -d $RUNS/civvis-t1[12]-2026* 2>/dev/null | awk -F- '{print ($NF ~ /^cont/ ? $(NF-1)"-"$NF : $NF)" "$0}' | sort | tail -1 | cut -d' ' -f2)
  if [[ -n $d && ${done_runs[(Ie)$d]} -eq 0 ]]; then
    hit=$(tail -c 8000 $d/events.jsonl 2>/dev/null | grep '"kind": "victory"' | grep '"won": true' | grep -oE 'VICTORY_(TECHNOLOGY|CULTURE|CONQUEST|SCORE)' | tail -1)
    if [[ -n $hit ]] && grep -m1 '"kind": "seat"' $d/events.jsonl | grep -q 'DIFFICULTY_DEITY'; then
      done_runs+=$d
      root=${${d:t}%-cont<->}
      dest="$HOME/Desktop/CIVVIS Lv8 wins/$root"
      mkdir -p "$dest"
      stamp=$(date -u +%H%M%S)
      screencapture -x "$dest/victory-${hit#VICTORY_}-$stamp.png"
      screencapture -x -v -V 30 "$dest/victory-${hit#VICTORY_}-$stamp.mov" >/dev/null 2>&1 &!
      print -r -- "[recorder] $(date -u +%FT%TZ) LV8 ${hit} WIN ${d:t}: recording to $dest" >> $LOG
    fi
  fi
  sleep 2
done
