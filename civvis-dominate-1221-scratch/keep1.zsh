# keep1.zsh: focused tests of the one-city great people, and the order tool for the logged games
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-what-a-great-person-leaves-in-one-city-3d7b
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders 2>&1 | tail -1; cp target/ci/civvis_orders $S/orders-keep
cargo test --profile ci --locked --lib -- great_p great_people gifts mirror::great regional amenit housing loyalty appeal district fingerprint offer 2>&1 | grep -vE "\.\.\. (ok|ignored)" > $S/keep1.log; grep -E "FAILED|^test result|left:|right:|panicked" $S/keep1.log | head -60
