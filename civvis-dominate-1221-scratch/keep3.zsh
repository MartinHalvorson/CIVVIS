# keep3.zsh: whole games with the menu, Amenity, Loyalty and kept-yield audits on, then the whole suite and clippy (no ship: #8694 moves the fingerprint first)
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=~/civvis-what-a-great-person-leaves-in-one-city-3d7b; cd $W
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis --bin gene_screen 2>&1 | tail -1
cp target/ci/civvis $S/civvis-keep; cp target/ci/gene_screen $S/screen-keep
zsh $S/suite.zsh $W keep3 > $S/keep3-suite.out 2>&1 &
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 $S/civvis-keep soak --games 4 --players 6 --turns 200 > $S/keep3-audit.log 2>&1; echo "audited soak exit $?"; tail -1 $S/keep3-audit.log; grep -c "AUDIT\|stale\|mismatch\|panicked" $S/keep3-audit.log
wait; grep -E "exit|passed|FAILED|panicked" $S/keep3-suite.out | head -20
