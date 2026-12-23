#!/bin/zsh
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-favor-follows-the-host-5963
cargo test --profile ci --locked --lib -- favor climate flood occupied_cities pollution emit co2 competition 2>&1 | grep -E "FAILED|panicked|^test result|left|right|^error"
python3 $S/repin.py $PWD $S/entry8925.md
