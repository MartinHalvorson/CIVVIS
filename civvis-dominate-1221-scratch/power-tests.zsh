export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cd ~/civvis-the-board-reads-the-hosts-power-e2df
cargo build --profile ci --locked --bin civvis_orders > /private/tmp/claude-501/s/925671207554/scratchpad/power-bin.log 2>&1; echo "bin exit $?"
cargo test --profile ci --locked --no-fail-fast > /private/tmp/claude-501/s/925671207554/scratchpad/power-suite.log 2>&1; echo "suite exit $?"
grep -E "^test result" /private/tmp/claude-501/s/925671207554/scratchpad/power-suite.log | awk '{p+=$4; f+=$6} END{print p" passed, "f" failed"}'
grep -E "^test .* FAILED|^error" /private/tmp/claude-501/s/925671207554/scratchpad/power-suite.log | sort -u | head -40
