S=/Users/civvis/civvis-dominate-1221-scratch; W=/Users/civvis/civvis-emissions-follow-the-host-7d4c
nice -n 10 zsh $S/powerguard.zsh zsh $S/em8983-build.zsh || exit 1
cd $W; git diff --name-only origin/main...HEAD | grep -q ELO_REPINS || sed -i '' 's/, `docs\/ELO_REPINS.md`, `src\/main.rs`//' $S/body8983.md
zsh $S/shiponly.zsh $W em8983 8983
