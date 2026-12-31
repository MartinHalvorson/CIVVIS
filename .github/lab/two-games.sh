#!/bin/bash
# Usage: two-games.sh BINARY OUT: each game twice, in a folder of its own.
set -u
field=(--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 560 --rival-luxury-sales 60 --rival-live-yields --rival-peace-rate 65 --rival-victory-pace 280 --trace --rival-statue 100:89-116 --assigned-lanes-stay)
for again in 1 2; do
  mkdir -p "$2/globe-$again" "$2/pangaea-$again"
  (cd "$2/globe-$again" && "$1" --quiet --start-seed 6239575 --journal 6239575 --games 1 --jobs 1 --turns 220 --players 6 --city-states 3 --width 44 --height 38 "${field[@]}" > report.txt 2> err.txt; echo "exit $?") &
  (cd "$2/pangaea-$again" && "$1" --quiet --start-seed 727037 --journal 727037 --games 1 --jobs 1 --turns 100 --players 6 --city-states 6 --width 60 --height 26 --map pangaea "${field[@]}" > report.txt 2> err.txt; echo "exit $?") &
done
wait
