# flat4.zsh: once the failed run is off the processor, the flat-yield branch's whole suite again, then ship
S=/private/tmp/claude-501/s/925671207554/scratchpad
while pgrep -f "after8694.zsh" > /dev/null; do sleep 10; done
gh pr ready 8694 -R Civvis-operator/CIVVIS > /dev/null 2>&1
zsh $S/suiteship.zsh ~/civvis-civ-vi-civs-lose-invented-flat-yields-2061 flat4 8694
