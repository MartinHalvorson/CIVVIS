export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cd ~/civvis-the-board-reads-the-hosts-power-e2df
cargo build --profile ci --locked --bin civvis_orders > /Users/civvis/civvis-dominate-1221-scratch/power-bin.log 2>&1; echo "bin exit $?"
cargo test --profile ci --locked --no-fail-fast > /Users/civvis/civvis-dominate-1221-scratch/power-suite.log 2>&1; echo "suite exit $?"
grep -E "^test result" /Users/civvis/civvis-dominate-1221-scratch/power-suite.log | awk '{p+=$4; f+=$6} END{print p" passed, "f" failed"}'
grep -E "^test .* FAILED|^error" /Users/civvis/civvis-dominate-1221-scratch/power-suite.log | sort -u | head -40
