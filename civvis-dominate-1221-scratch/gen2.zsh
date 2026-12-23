S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-great-commanders-lead-the-host-board-8f5d
for b in civvis-dmg3 civvis-gen2; do ( /usr/bin/time -l $S/$b soak --games 6 --players 6 --turns 150 > $S/cost-$b.log 2>&1; echo "$b $(grep -E 'instructions retired' $S/cost-$b.log | awk '{print $1}') instructions" ) & done
( CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 $S/civvis-gen2 soak --games 12 --players 6 --turns 200 > $S/gen-soak.log 2>&1; echo "audited soak exit $?"; tail -1 $S/gen-soak.log; echo "complaints $(grep -c 'AUDIT\|stale\|mismatch\|panicked' $S/gen-soak.log)" ) &
wait
