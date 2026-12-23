#!/bin/zsh
# After #8665 merges: merge main into the Favor branch, re-pin the ruleset, then full suite and soak side by side. Ships nothing.
export PATH=$HOME/.cargo/bin:$PATH; S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-favor-income-follows-the-host-a701
cd $W || exit 1
for i in {1..80}; do st=$(gh pr view 8665 --json state --jq .state); [[ $st = MERGED || $st = CLOSED ]] && break; grep -q "^ERROR" $S/ship8665.log && break; sleep 20; done; echo "8665 $st"; [[ $st = MERGED ]] || { tail -6 $S/ship8665.log | cut -c1-400; exit 1; }
git fetch -q origin main && git merge -q --no-edit origin/main || { echo "merge conflict"; git status -s | head; exit 1; }
python3 tools/harness_share.py --only src/rules/tests.rs > $S/pin.log 2>&1
new=$(grep -oE 'left: "fnv1a64:[0-9a-f]+"' $S/pin.log | grep -oE 'fnv1a64:[0-9a-f]+'); old=$(grep -oE 'right: "fnv1a64:[0-9a-f]+"' $S/pin.log | grep -oE 'fnv1a64:[0-9a-f]+'); echo "pin $old -> $new"; [[ -n $new && -n $old ]] || { grep -E "^error|test result" $S/pin.log | head -5; exit 1; }
python3 - $old $new <<'PY'
import sys
p='src/rules/tests.rs'; s=open(p).read(); a='    assert_eq!(\n        Rules::shipped().source_fingerprint(),\n        "%s"'%sys.argv[1]; assert s.count(a)==1
c='    // Then the Diplomatic Quarter pays 1 Favor for each foreign mission\n    // (`DIPLOMATIC_QUARTER_EMBASSY_FAVOR` and `_DELEGATION_FAVOR`).\n'
open(p,'w').write(s.replace(a,c+a.replace(sys.argv[1],sys.argv[2])))
PY
rustfmt --edition 2021 --check src/rules/tests.rs || exit 1
git add -- src/rules/tests.rs && git commit -q -m "Re-pin the ruleset fingerprint for the Diplomatic Quarter's Favor

Computer: mbp-m5-max-128
Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>" && git push -q
CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256 nice -n 5 cargo test --profile ci --locked > $S/favor-suite.log 2>&1 & a=$!
( nice -n 5 cargo build --release --locked --features developer-tools --bin gene_screen > $S/favor-build.log 2>&1 && cd /Users/civvis/civvis-runs/2026-12-22-statue-road && export CIVVIS_COMMIT=$(git -C $W rev-parse HEAD) CIVVIS_PRODUCIBLE_CACHE_AUDIT=1 && nice -n 5 $W/target/release/gene_screen --rivals oldguard --handicap rivals --rival-chairs 5 --rival-war-pace 100 --difficulty deity --deployment-genome --live-genome diplomatic-base.json --target-mix diplomatic --games 12 --jobs 6 --start-seed 68001000 --quiet --out $S/favor-soak.jsonl > $S/favor-soak.log 2>&1; echo "soak exit $? games $(grep -c '"kind":"game"' $S/favor-soak.jsonl) panics $(grep -c panicked $S/favor-soak.log)" ) & b=$!
wait $a; wait $b
echo "suite: failed lines $(grep -cE '^test result: FAILED|^error' $S/favor-suite.log), passed $(grep '^test result: ok' $S/favor-suite.log | sed -E 's/.*ok\. ([0-9]+) passed.*/\1/' | paste -sd+ - | bc)"; grep -E "^test .*FAILED$" $S/favor-suite.log; grep "panicked at" $S/favor-suite.log | cut -c1-200 | head
