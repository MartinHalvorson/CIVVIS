S=/private/tmp/claude-501/s/925671207554/scratchpad
~/civvis-runs/2026-12-22-swarm/slot.sh build zsh $S/fo.zsh > $S/fo.log 2>&1; cut -c1-250 $S/fo.log; python3 $S/replay_fallout.py orders-fo 3 > $S/fallout3.txt 2>&1; tail -48 $S/fallout3.txt | cut -c1-300
