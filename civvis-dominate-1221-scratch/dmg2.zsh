S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-hosts-damage-roll-97d6
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo test --profile ci --locked --no-fail-fast > $S/dmg-tests.log 2>&1; echo "suite exit $?"
cargo test --profile ci --locked --no-fail-fast --features developer-tools --bin gene_screen --bin live_divergence --bin victory_eval --bin science_race >> $S/dmg-tests.log 2>&1; echo "developer tools exit $?"
grep -E "^test result" $S/dmg-tests.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'
grep -E "^test .*FAILED" $S/dmg-tests.log | sort -u | head -80
