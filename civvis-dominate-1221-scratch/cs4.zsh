export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-city-strength-in-a-fight-a60d
cargo test --profile ci --locked --lib -- barbarian_research_prices native_frontier_prewar fight_strength 2>&1 | grep -E "FAILED|panicked|^test result|^error" | tee $S/cs4-focus.log
grep -qE "FAILED|panicked|^error" $S/cs4-focus.log && { echo "STOP: focused"; exit 1; }
zsh $S/suiteonly.zsh $PWD cs8941 8941
