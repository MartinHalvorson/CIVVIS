#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-city-strength-in-a-fight-a60d
cargo test --profile ci --locked --lib -- fight_strength city_strength strike ranged_strength wall_finish combat_scenarios one_upgrade domination_target air_surge unbreachable garrison encampment defending_district siege city_pressure 'war_target' culture_defensive 2>&1 | grep -E "FAILED|panicked|^test result|left|right|^error|^  *-->|^warning: unused"
cargo build --profile ci --locked --bin civvis --bin civvis_orders 2>&1 | grep -E "^error|warning: unused"; cp target/ci/civvis $S/civvis-cs; cp target/ci/civvis_orders $S/orders-cs
python3 $S/paall.py $S/orders-cs pa_cs.json | cut -c1-700
