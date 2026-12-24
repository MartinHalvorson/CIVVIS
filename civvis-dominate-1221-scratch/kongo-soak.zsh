export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/Users/civvis/civvis-dominate-1221-scratch; cd /Users/civvis/civvis-great-works-and-slots-of-kongo-and-poland-a1b2
nice -n 10 cargo build --profile ci --locked --bin civvis 2>&1 | tail -1
C="Kongo,Poland,Kongo,Rome,Poland,India"
( CIVVIS_GW_CACHE_AUDIT=1 CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 nice -n 10 target/ci/civvis soak --games 12 --players 6 --turns 200 --civs "$C" > $S/kongo-soak.log 2>&1; echo "soak exit $?" ) &
( nice -n 10 target/ci/civvis site-bench --audit-kept-yields --games 2 --players 6 --turns 200 --civs "$C" > $S/kongo-kept.log 2>&1; echo "kept-yield audit exit $?" ) &
wait; tail -4 $S/kongo-soak.log; echo ---; tail -4 $S/kongo-kept.log; grep -ciE "panicked|mismatch|stale" $S/kongo-soak.log $S/kongo-kept.log
