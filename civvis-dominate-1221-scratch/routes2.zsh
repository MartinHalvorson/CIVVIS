# routes2.zsh: leader routes merged with main: build, gap, audited whole games; whole suite and ship only when the audits are clean
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=~/civvis-incoming-trade-routes-and-gitarjas-coast-ad86; cd $W
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | tail -1
cp target/ci/civvis_orders $S/orders-routes2; cp target/ci/civvis $S/civvis-routes2
( python3 $S/left.py $S/orders-routes2 2>&1 | head -12 > $S/routes2-gap.txt ) &
( $S/civvis-routes2 site-bench --audit-kept-yields --games 2 --players 6 --turns 200 > $S/routes2-kept.log 2>&1; echo "kept-yield audit exit $?" > $S/routes2-kept.exit ) &
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 $S/civvis-routes2 soak --games 12 --players 6 --turns 200 > $S/routes2-soak.log 2>&1; A=$?; echo "audited soak exit $A"; tail -1 $S/routes2-soak.log; B=$(grep -c "AUDIT\|stale\|mismatch\|panicked" $S/routes2-soak.log); echo "complaints $B"
wait; cat $S/routes2-kept.exit $S/routes2-gap.txt
[ $A -eq 0 ] && [ $B -eq 0 ] && grep -q "exit 0" $S/routes2-kept.exit || { echo "NOT SHIPPED: audits"; tail -5 $S/routes2-kept.log | cut -c1-300; exit 1; }
T=$(head -1 $S/routes2-gap.txt | grep -oE "[0-9]+$"); C=$(printf "%'d" $T 2>/dev/null || echo $T)
sed -i '' "s/from the host: GAPS/from the host: 1,162 before, $C now/; s/- \[x\] Soak: SOAK/- [x] Soak: \`civvis soak --games 12 --players 6 --turns 200\` with the menu, Amenity and Loyalty cache audits on, 12 of 12, no complaint; \`civvis site-bench --audit-kept-yields\`, no stale reading/" $S/body8824.md
gh pr ready 8824 -R Civvis-operator/CIVVIS > /dev/null 2>&1
zsh $S/suiteship.zsh $W routes2 8824
