export PATH=$HOME/.cargo/bin:$PATH
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-board-reads-the-hosts-power-e2df
rustfmt --edition 2021 --check src/mirror/city_power.rs src/mirror/city_power/tests.rs; echo "fmt exit $?"
cargo test --profile ci --locked --no-fail-fast > $S/power-suite2.log 2>&1; echo "suite exit $?"
grep -E "^test result" $S/power-suite2.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked" $S/power-suite2.log | head
cargo clippy --profile ci --locked --all-targets > $S/power-clippy.log 2>&1; echo "clippy exit $?"; grep -E "city_power|mirror.rs" $S/power-clippy.log | head
