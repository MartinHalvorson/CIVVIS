export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-fallout-reaches-the-live-board-9abd
cargo test --profile ci --locked --lib -- fallout flood mirror:: movement_risk commitments last_orders clean_the_city_center builder action_space legal 2>&1 | grep -E "FAILED|panicked|^test result|left|right|^error|^  *-->|^warning: unused"
cargo build --profile ci --locked --bin civvis_orders 2>&1 | grep -E "^error|warning: unused"; cp target/ci/civvis_orders $S/orders-fo
