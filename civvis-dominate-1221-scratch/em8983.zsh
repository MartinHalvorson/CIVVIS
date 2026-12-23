S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-emissions-follow-the-host-7d4c
~/civvis-runs/2026-12-22-swarm/slot.sh build zsh $S/em8983-build.zsh || exit 1
# main.rs and the log are claimed only if the anchor moved
cd $W; git diff --name-only origin/main...HEAD | grep -q ELO_REPINS || sed -i '' 's/, `docs\/ELO_REPINS.md`, `src\/main.rs`//' $S/body8983.md
zsh $S/shiponly.zsh $W em8983 8983
