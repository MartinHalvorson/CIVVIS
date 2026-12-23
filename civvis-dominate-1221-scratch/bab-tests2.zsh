export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-babylon-plays-by-its-own-rules-0715
cargo build --profile ci --locked --bin science_race > $S/bab-race-build.log 2>&1; echo "race exit $?"
cargo test --profile ci --locked --no-fail-fast > $S/bab-suite2.log 2>&1; echo "suite exit $?"
grep -E "^test result" $S/bab-suite2.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked" $S/bab-suite2.log | head -20
cargo clippy --profile ci --locked --all-targets > $S/bab-clippy.log 2>&1; echo "clippy exit $?"; grep -E "boosts|completion.rs|city.rs" $S/bab-clippy.log | head
