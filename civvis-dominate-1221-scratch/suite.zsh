# suite.zsh WORKTREE TAG: decider, whole suite, clippy
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd $1; T=$2
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo fmt --check > /dev/null 2>&1; echo "fmt exit $?"
cargo build --profile ci --locked --bin civvis_orders > $S/$T-bin.log 2>&1; echo "bin exit $?"
cargo test --profile ci --locked --no-fail-fast > $S/$T-suite.log 2>&1; echo "suite exit $?"
cargo test --profile ci --locked --no-fail-fast --features developer-tools --bin gene_screen --bin live_divergence --bin victory_eval --bin science_race >> $S/$T-suite.log 2>&1; echo "developer tools exit $?"
grep -E "^test result" $S/$T-suite.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked|^error" $S/$T-suite.log | head -20
cargo clippy --profile ci --locked --all-targets > $S/$T-clippy.log 2>&1; echo "clippy exit $?"; grep -E "^(warning|error)" -A4 $S/$T-clippy.log | head -20
python3 tools/rust_quality.py --base $(git merge-base HEAD origin/main) --head HEAD > $S/$T-quality.log 2>&1; echo "quality exit $?"; grep -E "^ +-->" $S/$T-quality.log | head
