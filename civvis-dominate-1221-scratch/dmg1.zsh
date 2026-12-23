S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-the-hosts-damage-roll-97d6
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --bin civvis_orders --bin civvis 2>&1 | grep -E "^error|^warning|Finished"
cp target/ci/civvis_orders $S/orders-dmg1; cp target/ci/civvis $S/civvis-dmg1
( cargo test --profile ci --locked > $S/dmg-tests.log 2>&1; echo "suite exit $?"; grep -E "^test .*FAILED|^test result: FAILED" $S/dmg-tests.log | sort | uniq | head -80; grep -oE "[0-9]+ passed; [0-9]+ failed" $S/dmg-tests.log | awk '{p+=$1;f+=$3} END {print p" passed, "f" failed"}' ) &
( python3 $S/blows.py $S/orders-dmg1 $S/blowsd1.json | grep "^==" ) &
wait
