export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-board-knows-the-great-people-we-used-3e97
cargo test --profile ci --locked --no-fail-fast > $S/gp-suite2.log 2>&1; echo "suite exit $?"
grep -E "^test result" $S/gp-suite2.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked" $S/gp-suite2.log | head -20
