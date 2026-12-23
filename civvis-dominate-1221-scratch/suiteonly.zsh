# suiteonly.zsh WORKTREE TAG PR: soak, whole suite, clippy; writes $S/$T.ok when all pass. Runs in a build slot; never waits for GitHub.
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=$1; T=$2; PR=$3; cd $W; rm -f $S/$T.ok
cargo build --profile ci --locked --bin civvis 2>&1 | tail -1
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 target/ci/civvis soak --games 12 --players 6 --turns 200 > $S/$T-soak.log 2>&1; c=$?
echo "soak exit $c"; [ $c = 0 ] || exit 1; grep -qiE "panicked|mismatch" $S/$T-soak.log && { echo "STOP: soak log"; exit 1; }
zsh $S/suite.zsh $W $T > $S/$T.out 2>&1; grep -E "exit|passed" $S/$T.out
N=$(grep -oE "^[0-9]+ passed, 0 failed" $S/$T.out | grep -oE "^[0-9]+")
if [ -z "$N" ] || ! grep -q "developer tools exit 0" $S/$T.out || ! grep -q "clippy exit 0" $S/$T.out || ! grep -q "fmt exit 0" $S/$T.out || ! grep -q "quality exit 0" $S/$T.out; then echo "STOP"; grep -E "FAILED|panicked" $S/$T.out | head; exit 1; fi
echo $N > $S/$T.ok; echo "all passed: $N"
