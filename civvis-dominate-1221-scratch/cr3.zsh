export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-repair-a-ruined-city-center-a323
cargo test --profile ci --locked --lib -- pillaged_repairs center_repair ruined siege reapply confirmed_defense production_value 2>&1 | grep -E "FAILED|panicked|^test result|left:|right:|^error|^  *-->|^warning: unused"
cargo build --profile ci --locked --bin civvis_orders 2>&1 | grep -E "^error|warning: unused"; cp target/ci/civvis_orders $S/orders-cr
