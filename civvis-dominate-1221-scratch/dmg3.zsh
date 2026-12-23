S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-hosts-damage-roll-97d6
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | grep -E "^error|^warning|Finished"
cp target/ci/civvis_orders $S/orders-dmg3; cp target/ci/civvis $S/civvis-dmg3
for b in civvis-combat6 civvis-dmg3; do /usr/bin/time -l $S/$b soak --games 6 --players 6 --turns 150 > $S/cost-$b.log 2>&1; echo "$b $(grep -E 'instructions retired' $S/cost-$b.log | awk '{print $1}') instructions"; done
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 $S/civvis-dmg3 soak --games 12 --players 6 --turns 200 > $S/dmg-soak.log 2>&1; echo "audited soak exit $?"; tail -1 $S/dmg-soak.log; echo "complaints $(grep -c 'AUDIT\|stale\|mismatch\|panicked' $S/dmg-soak.log)"
python3 $S/blows.py $S/orders-dmg3 $S/blowsd3.json | grep "^=="
