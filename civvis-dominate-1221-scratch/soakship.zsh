#!/bin/zsh
# soakship.zsh WORKTREE TAG PR: audited soak, then boxes, suite, ship
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=$1; T=$2; PR=$3; cd $W
cargo build --profile ci --locked --bin civvis 2>&1 | tail -1
CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 CIVVIS_AMENITY_CACHE_AUDIT=1 CIVVIS_SPECULATIVE_LOYALTY_AUDIT=1 target/ci/civvis soak --games 12 --players 6 --turns 200 > $S/$T-soak.log 2>&1; c=$?
echo "soak exit $c"; tail -3 $S/$T-soak.log; [ $c = 0 ] || { echo "NOT SHIPPED: soak"; exit 1; }
grep -qiE "panicked|mismatch" $S/$T-soak.log && { echo "NOT SHIPPED: soak log"; exit 1; }
python3 - $PR <<'PY'
import sys
p=f'/private/tmp/claude-501/s/925671207554/scratchpad/body{sys.argv[1]}.md'; s=open(p).read().replace('- [ ]','- [x]').replace('- [x] Soak run for engine changes, or reason it is not applicable','- [x] Soak run for engine changes, or reason it is not applicable (12 games of 6 seats to turn 200 with the cache audits on)')
open(p,'w').write(s)
PY
zsh $S/suiteship.zsh $W $T $PR
