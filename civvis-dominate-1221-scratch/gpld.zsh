S=/private/tmp/claude-501/s/925671207554/scratchpad
cd ~/civvis-forecast-check-knows-used-great-people-b256; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo test --profile ci --locked --features developer-tools --lib --bin live_divergence -- great_people live_divergence tests:: 2>&1 | grep -E "FAILED|panicked|^test result|left:|right:|^error"
cargo build --profile ci --locked --features developer-tools --bin live_divergence 2>&1 | grep -E "^error"; cp target/ci/live_divergence $S/live_divergence-gp
