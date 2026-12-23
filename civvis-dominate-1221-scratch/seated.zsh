# seated.zsh: once the combined build is free, seat each affected civilization in whole Deity games
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd $S/all
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
cargo build --profile ci --locked --features developer-tools --bin science_race > $S/seated-build.log 2>&1; echo "build exit $?"
mkdir -p $S/seated
for c in Japan Poland Brazil Netherlands Khmer Indonesia Maya Mapuche Ethiopia Korea Vietnam; do
  nice -n 5 ./target/ci/science_race --start-seed 7100 --games 4 --jobs 4 --civ $c --victory science --with $S/with-science.txt --label $c --out $S/seated/$c.jsonl > $S/seated/$c.log 2>&1; r=$?
  echo "$c exit $r games $(wc -l < $S/seated/$c.jsonl | tr -d ' ') panics $(grep -c panicked $S/seated/$c.log)"
done
