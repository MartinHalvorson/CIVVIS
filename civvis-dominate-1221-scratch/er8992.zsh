S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-live-board-knows-when-its-era-began-358b
cat > $S/er8992-build.zsh <<'B'
export PATH=$HOME/.cargo/bin:$PATH
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-live-board-knows-when-its-era-began-358b
python3 $S/repin.py $W - && zsh $S/suiteonly.zsh $W er8992 8992
B
~/civvis-runs/2026-12-22-swarm/slot.sh build zsh $S/er8992-build.zsh && zsh $S/shiponly.zsh $W er8992 8992
