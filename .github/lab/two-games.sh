#!/bin/bash
# Usage: two-games.sh BINARY OUT: each game twice, in a folder of its own.
set -u
field=(--difficulty deity --rivals firaxis-faithful --handicap rivals --rival-chairs 5 --rival-host-tactics --rival-mod rhai-5-live --rival-war-pace 560 --rival-luxury-sales 60 --rival-live-yields --rival-peace-rate 65 --rival-victory-pace 280 --trace --rival-statue 100:89-116 --assigned-lanes-stay)
for again in 1 2; do
  mkdir -p "$2/globe-$again"
  (cd "$2/globe-$again" && "$1" --quiet --start-seed 1433305 --journal 1433305 --games 1 --jobs 1 --turns 220 --players 6 --city-states 6 --width 60 --height 38 --live-genome "${1%/target/ci/gene_screen}/deploy/live-force-on.txt" > report.txt 2> err.txt; echo "exit $?") &
done
wait
