S=/Users/civvis/civvis-dominate-1221-scratch
cd /Users/civvis/civvis-ruined-palace-and-wonders-pay-nothing-c222; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo test --profile ci --locked --lib -- ruined pillaged wonder palace housing amenit yield mirror 2>&1 | grep -E "FAILED|panicked|^test result|left:|right:|^error|^  -->"
cargo build --profile ci --locked --features developer-tools --bin live_divergence --bin civvis_orders 2>&1 | grep -E "^error"; cp target/ci/live_divergence $S/live_divergence-rw && cp target/ci/civvis_orders $S/civvis_orders-rw && echo built
