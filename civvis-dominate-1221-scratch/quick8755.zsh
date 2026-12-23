# quick8755.zsh: related tests of the placement branch after a table-only merge, then ship; GitHub runs the whole suite
S=/private/tmp/claude-501/s/925671207554/scratchpad; cd ~/civvis-leaders-place-districts-by-their-own-rules-fe0b
export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
python3 tools/test_genes.py > $S/quick8755-genes.log 2>&1 || { echo "gene table tests failed"; exit 1; }
cargo test --profile ci --locked --lib -- district adjacency fingerprint genes campus holy_site rival > $S/quick8755.log 2>&1; R=$?; grep "^test result" $S/quick8755.log; echo "focused exit $R"; [ $R -eq 0 ] || { grep -E "FAILED|panicked|^error" $S/quick8755.log | head; exit 1; }
gh pr edit 8755 -R Civvis-operator/CIVVIS --body-file $S/body8755.md > /dev/null; git push -q 2>&1 | tail -1
python3 -u ~/CIVVIS/tools/civvis_collab.py ship --timeout-seconds 21600 > $S/ship8755.log 2>&1; echo "ship exit $?"; tail -3 $S/ship8755.log
