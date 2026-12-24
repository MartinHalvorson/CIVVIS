# wait for #9187's checks to finish (either way), then run every check on #9197; no push
D=/Users/civvis/civvis-dominate-1221-scratch
for i in {1..90}; do [ -s $D/wonders.ok ] && break; grep -q "^STOP" $D/ship-wonders.log && break; sleep 10; done
nice -n 10 zsh $D/powerguard.zsh zsh $D/suitefast.zsh /Users/civvis/civvis-the-cards-a-government-leaves-behind-acd2 cards
