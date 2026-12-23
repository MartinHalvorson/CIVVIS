#!/bin/zsh
# focused tests, preview replay, anchor, then soak + suite + ship
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=$HOME/civvis-city-strength-in-a-fight-a60d; cd $W
cargo test --profile ci --locked --lib --bin civvis_orders -- fight_strength city_strength strike ranged_strength wall_finish combat matchup visibility leader_combat previewed battle_board fight_model garrison encampment defending_district siege preview_audit forecast > $S/cs3-tests.log 2>&1; c=$?
grep -E "FAILED|panicked|^test result|left:|right:|^error|^  *-->|^warning: unused" $S/cs3-tests.log; [ $c = 0 ] || { echo "STOP: focused tests"; exit 1; }
cargo build --profile ci --locked --bin civvis_orders 2>&1 | grep -E "^error"; cp target/ci/civvis_orders $S/orders-cs
python3 $S/paall.py $S/orders-cs pa_cs.json | cut -c1-300; python3 $S/cscmp.py | head -24
python3 $S/repin.py $W $S/entry8941.md || exit 1
if ! git diff --quiet; then
  git add src/main.rs docs/ELO_REPINS.md && git commit -q -m "Re-pin the anchor: a city fights with its ground and its wounds

Computer: mbp-m5-max-128
Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"
  python3 - <<'PY'
p='/private/tmp/claude-501/s/925671207554/scratchpad/body8941.md'; s=open(p).read()
if 'ELO_REPINS' not in s: s=s.replace("`docs/FIDELITY.md`","`docs/FIDELITY.md`, `docs/ELO_REPINS.md`, `src/main.rs`",1); open(p,'w').write(s)
PY
fi
git status -s | head -3; zsh $S/soakship.zsh $W cs8941 8941
