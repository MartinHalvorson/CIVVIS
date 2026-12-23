#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad
cd ~/civvis-favor-follows-the-host-5963
cargo test --profile ci --locked --lib -- favor climate occupied_cities pollution emit co2 competition 2>&1 | grep -v "^ *Compiling\|\.\.\. ok" | tail -50
cargo test --profile ci --locked --bin civvis -- advanced_v1_plays 2>&1 | grep -v "Compiling" | tail -22
cargo build --profile ci --locked --bin civvis 2>&1 | tail -3 && cp target/ci/civvis $S/civvis-fv
cargo build --profile ci --locked --features developer-tools --bin live_divergence 2>&1 | tail -3 && cp target/ci/live_divergence $S/live_divergence-fv
echo "exit $?"
