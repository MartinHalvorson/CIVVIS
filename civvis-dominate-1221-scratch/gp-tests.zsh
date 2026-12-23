export PATH=$HOME/.cargo/bin:$PATH
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-board-knows-the-great-people-we-used-3e97
cargo build --profile ci --locked --bin civvis_orders > $S/gp-bin.log 2>&1; echo "bin exit $?"
cargo test --profile ci --locked --no-fail-fast > $S/gp-suite.log 2>&1; echo "suite exit $?"
grep -E "^test result" $S/gp-suite.log | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}'; grep -E "FAILED|panicked" $S/gp-suite.log | head
cargo clippy --profile ci --locked --all-targets > $S/gp-clippy.log 2>&1; echo "clippy exit $?"; grep -E "great_people|mirror.rs" $S/gp-clippy.log | head
