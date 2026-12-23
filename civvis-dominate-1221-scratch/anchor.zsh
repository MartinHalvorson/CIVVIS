#!/bin/zsh
# anchor.zsh WORKTREE: print what the anchor plays now, after the focused tests
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cd $1
cargo test --profile ci --locked --lib -- leader_comforts housing amenit lighthouse 2>&1 | grep -E "FAILED|panicked|^test result|left|right|^error"
cargo test --profile ci --locked --bin civvis -- advanced_v1_plays 2>&1 | grep -v "Compiling" | tail -22
