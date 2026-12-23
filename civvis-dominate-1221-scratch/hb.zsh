#!/bin/zsh
# build once, run the tests that this change touches, then keep the replay tool's binaries
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad
cd ~/civvis-housing-and-amenities-follow-the-host-9060
cargo test --profile ci --locked --lib -- leader_comforts housing amenit lighthouse 2>&1 | grep -v "^ *Compiling" | tail -60
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | tail -3 && cp target/ci/civvis_orders $S/orders-h && cp target/ci/civvis $S/civvis-h
echo "exit $?"
