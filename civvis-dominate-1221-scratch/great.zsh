S=/private/tmp/claude-501/s/925671207554/scratchpad; W=~/civvis-great-people-join-the-roster-e584
until grep -q "clippy exit" $S/place2.out 2>/dev/null; do sleep 15; done
zsh $S/suite.zsh $W great1 > $S/great1.out 2>&1; cat $S/great1.out
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cd $S/clean && cargo build --profile ci --locked --bin civvis_orders 2>&1 | tail -1
cp target/ci/civvis_orders $S/civvis_orders-gpbase; cp $W/target/ci/civvis_orders $S/civvis_orders-gpnew; cmp $S/civvis_orders-gpbase $S/civvis_orders-gpnew | head -1
cd $W && python3 $S/two.py $S/civvis_orders-gpbase $S/civvis_orders-gpnew
cargo build --profile ci --locked --bin civvis 2>&1 | tail -1; ./target/ci/civvis soak --players 6 --turns 250 --games 12 2>&1 | tail -6
