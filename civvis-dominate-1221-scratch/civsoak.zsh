# civsoak.zsh WORKTREE TAG CIVS: whole games of these civilizations with every cache audit on
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/Users/civvis/civvis-dominate-1221-scratch; cd $1; T=$2; C=$3
nice -n 10 cargo build --profile ci --locked --bin civvis 2>&1 | tail -1
( CIVVIS_GW_CACHE_AUDIT=1 CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 nice -n 10 target/ci/civvis soak --games 12 --players 6 --turns 200 --civs "$C" > $S/$T-civsoak.log 2>&1; echo "soak exit $?" ) &
( nice -n 10 target/ci/civvis site-bench --audit-kept-yields --games 3 --players 6 --turns 200 --civs "$C" > $S/$T-kept.log 2>&1; echo "kept-yield audit exit $?" ) &
wait; for l in civsoak kept; do echo "$l: $(grep -ciE 'panicked|mismatch|stale' $S/$T-$l.log) bad lines"; grep -iE 'panicked|mismatch|stale' $S/$T-$l.log | head -3 | cut -c1-400; tail -1 $S/$T-$l.log | cut -c1-200; done
