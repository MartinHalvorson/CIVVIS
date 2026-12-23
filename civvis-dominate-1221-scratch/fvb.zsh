#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-favor-follows-the-host-5963
cargo build --profile ci --locked --bin live_divergence 2>&1 | tail -1; cp target/ci/live_divergence $S/live_divergence-fv; echo built
