S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-ruined-palace-and-wonders-pay-nothing-c222
cat > $S/rp8986-build.zsh <<'B'
export PATH=$HOME/.cargo/bin:$PATH
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=/Users/civvis/civvis-ruined-palace-and-wonders-pay-nothing-c222
python3 $S/repin.py $W - && zsh $S/suiteonly.zsh $W rp8986 8986
B
~/civvis-runs/2026-12-22-swarm/slot.sh build zsh $S/rp8986-build.zsh && zsh $S/shiponly.zsh $W rp8986 8986
