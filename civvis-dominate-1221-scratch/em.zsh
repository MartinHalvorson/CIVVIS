S=/Users/civvis/civvis-dominate-1221-scratch
cd /Users/civvis/civvis-emissions-follow-the-host-7d4c; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo test --profile ci --locked --lib -- power strategic climate emission fuel disaster accords carbon mirror favor rivals 2>&1 | grep -E "FAILED|panicked|^test result|left:|right:|^error|^  -->"
cargo build --profile ci --locked --features developer-tools --bin live_divergence 2>&1 | grep -E "^error"; cp target/ci/live_divergence $S/live_divergence-em && echo built
