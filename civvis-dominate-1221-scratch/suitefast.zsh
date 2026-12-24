# suitefast.zsh WORKTREE TAG: every check of suiteonly.zsh + suite.zsh, overlapping where they do not share cargo's build lock.
# A real Civ VI game needs a nearly idle Mac: while HOLD exists, no build or test starts.
while [ -e ~/civvis-dominate-1221-scratch/HOLD ]; do sleep 60; done
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/Users/civvis/civvis-dominate-1221-scratch; W=$1; T=$2; cd $W; rm -f $S/$T.ok $S/$T-*.rc(N)
rc() { echo $1 > $S/$T-$2.rc }
cargo fmt --check > /dev/null 2>&1; rc $? fmt
python3 $S/repin.py $W - > $S/$T-anchor.log 2>&1; rc $? anchor; tail -1 $S/$T-anchor.log
cargo build --profile ci --locked --bin civvis --bin civvis_orders > $S/$T-bin.log 2>&1; rc $? bin
( CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 target/ci/civvis soak --games 12 --players 6 --turns 200 > $S/$T-soak.log 2>&1; c=$?
  grep -qiE "panicked|mismatch" $S/$T-soak.log && c=99; rc $c soak ) &
( python3 tools/rust_quality.py --base $(git merge-base HEAD origin/main) --head HEAD > $S/$T-quality.log 2>&1; rc $? quality ) &
( zsh $S/ratchets.zsh $W $T ) &
cargo test --profile ci --locked --no-run > $S/$T-norun.log 2>&1
( cargo test --profile ci --locked --no-fail-fast > $S/$T-suite.log 2>&1; rc $? suite ) &
sleep 5
cargo clippy --profile ci --locked --all-targets > $S/$T-clippy.log 2>&1; rc $? clippy
cargo test --profile ci --locked --no-fail-fast --features developer-tools --bin gene_screen --bin live_divergence --bin victory_eval --bin science_race > $S/$T-dev.log 2>&1; rc $? dev
wait
for n in fmt anchor bin soak quality ratchets suite clippy dev; do echo "$n exit $(cat $S/$T-$n.rc 2>/dev/null || echo MISSING)"; done
cat $S/$T-suite.log $S/$T-dev.log | grep -E "^test result" | awk '{p+=$4;f+=$6} END{print p" passed, "f" failed"}' | tee $S/$T-count.log
cat $S/$T-suite.log $S/$T-dev.log | grep -E "FAILED|panicked|^error" | head; grep -E "^(warning|error)" -A4 $S/$T-clippy.log | head -20
for n in fmt anchor bin soak quality ratchets suite clippy dev; do [ "$(cat $S/$T-$n.rc 2>/dev/null)" = 0 ] || { echo "STOP: $n"; exit 1; }; done
N=$(grep -oE "^[0-9]+ passed, 0 failed" $S/$T-count.log | grep -oE "^[0-9]+"); [ -n "$N" ] || { echo "STOP: count"; exit 1; }
echo $N > $S/$T.ok; echo "all passed: $N"
