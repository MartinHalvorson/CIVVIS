S=/private/tmp/claude-501/s/925671207554/scratchpad; W=~/civvis-leaders-own-combat-strength-402f; cd $W
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | grep -E "^error|^warning|Finished"
cp target/ci/civvis_orders $S/orders-combat6; cp target/ci/civvis $S/civvis-combat6
( cargo test --profile ci --locked --bin civvis advanced_v1_plays > $S/combat-anchor.log 2>&1; grep -E "^test |left|right|decisions" $S/combat-anchor.log | head ) &
( python3 $S/blows.py $S/orders-combat6 $S/blows6.json | grep "^==" ) &
( $S/civvis-combat6 site-bench --audit-kept-yields --games 2 --players 6 --turns 200 > $S/combat-kept.log 2>&1; echo "kept-yield audit exit $?" ) &
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 $S/civvis-combat6 soak --games 12 --players 6 --turns 200 > $S/combat-soak.log 2>&1; echo "audited soak exit $?"; tail -1 $S/combat-soak.log; echo "complaints $(grep -c 'AUDIT\|stale\|mismatch\|panicked' $S/combat-soak.log)"
wait
for b in civvis-routes2 civvis-combat6; do /usr/bin/time -l $S/$b soak --games 6 --players 6 --turns 150 > $S/cost-$b.log 2>&1; echo "$b $(grep -E 'instructions retired' $S/cost-$b.log | awk '{print $1}') instructions, $(grep -oE '[0-9.]+ user' $S/cost-$b.log)"; done
