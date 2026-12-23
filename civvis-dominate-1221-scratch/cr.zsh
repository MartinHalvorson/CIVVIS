#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-repair-a-ruined-city-center-a323
cargo test --profile ci --locked --lib --bin civvis_orders -- repair pillage center_repair ruined capture conquer conquest production_choice endgame_army producible mirror::flood host_menu heal fingerprint player_view 2>&1 | grep -E "FAILED|panicked|^test result|left|right|^error|^  *-->|^warning: unused"
cargo build --profile ci --locked --bin civvis_orders 2>&1 | grep -E "^error|warning: unused"; cp target/ci/civvis_orders $S/orders-cr
python3 $S/repin.py $PWD $S/entry8949.md
