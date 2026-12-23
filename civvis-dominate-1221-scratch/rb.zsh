#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad
cd ~/civvis-replay-scores-a-shot-as-a-shot-a711
cargo test --profile ci --locked --features developer-tools --bin live_divergence 2>&1 | tail -30
cargo build --profile ci --locked --features developer-tools --bin live_divergence 2>&1 | tail -2 && cp target/ci/live_divergence $S/live_divergence2; echo "exit $?"
