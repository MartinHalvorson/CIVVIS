S=/private/tmp/claude-501/s/925671207554/scratchpad
~/civvis-runs/2026-12-22-swarm/slot.sh build zsh $S/cr3.zsh > $S/cr3.log 2>&1; cut -c1-250 $S/cr3.log; python3 $S/replay_ruin.py orders-cr 3 > $S/ruin3.txt 2>&1; tail -1 $S/ruin3.txt; grep -vE "^[^\[]*\[(\('[^']*', [^,]*, 'DISTRICT_CITY_CENTER'\)(, )?)+\]$" $S/ruin3.txt | cut -c1-260
