#!/bin/zsh
# Tier rule soak: whole games with every kept production menu compared with a fresh one (a mismatch panics)
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-plaza-buildings-wait-for-their-government-d010
until grep -qE "Finished|^error" $S/tier-build.log; do sleep 3; done
grep -q "^error" $S/tier-build.log && { grep -A8 "^error" $S/tier-build.log | head -20; exit 1; }
cd /Users/civvis/civvis-runs/2026-12-22-statue-road; export CIVVIS_COMMIT=$(git -C $W rev-parse HEAD) CIVVIS_PRODUCIBLE_CACHE_AUDIT=1; G=$W/target/release/gene_screen
$G --rivals oldguard --handicap rivals --rival-chairs 5 --rival-war-pace 100 --difficulty deity --deployment-genome --live-genome diplomatic-base.json --target-mix diplomatic --games 6 --jobs 3 --start-seed 68001000 --quiet --out $S/soak-deity.jsonl > $S/soak-deity.log 2>&1 & a=$!
$G --games 6 --jobs 3 --start-seed 20261223990000 --quiet --out $S/soak-standard.jsonl > $S/soak-standard.log 2>&1 & b=$!
wait $a; ra=$?; wait $b; rb=$?
echo "deity exit $ra games $(grep -c '"kind":"game"' $S/soak-deity.jsonl) | standard exit $rb games $(grep -c '"kind":"game"' $S/soak-standard.jsonl) | panics $(cat $S/soak-*.log | grep -c panicked)"; cat $S/soak-*.log | grep -A2 panicked | head -6
