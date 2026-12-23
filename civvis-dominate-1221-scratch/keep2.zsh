# keep2.zsh: with the resumed-game fix in: the order tool, a dozen whole games, then (once the flat-yield run is done) the whole suite and ship
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-what-a-great-person-leaves-in-one-city-3d7b
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | tail -1; cp target/ci/civvis_orders $S/orders-keep2
target/ci/civvis soak --games 12 --players 6 --turns 200 > $S/keep2-soak.log 2>&1; echo "soak exit $?"; tail -3 $S/keep2-soak.log
