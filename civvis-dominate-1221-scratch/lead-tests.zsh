export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-leaders-place-districts-by-their-own-rules-fe0b
cargo build --profile ci --locked --bin civvis_orders > $S/lead-bin.log 2>&1; echo "bin exit $?"
cargo test --profile ci --locked --no-fail-fast > $S/lead-suite.log 2>&1; echo "suite exit $?"
grep -E "^test result" $S/lead-suite.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked" $S/lead-suite.log | head -20
cargo clippy --profile ci --locked --all-targets > $S/lead-clippy.log 2>&1; echo "clippy exit $?"; grep -E "leader_adjacency|adjacency.rs|districts.rs" $S/lead-clippy.log | head
