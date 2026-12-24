# after8694.zsh: the flat-yield branch's whole suite and ship, once the placement rules' suite is off the processor
S=/Users/civvis/civvis-dominate-1221-scratch
until grep -qE "clippy exit|NOT SHIPPED" $S/place3.out || ! pgrep -f "suiteship.zsh.*place3" > /dev/null; do sleep 15; done
gh pr ready 8694 -R Civvis-operator/CIVVIS > /dev/null 2>&1
zsh $S/suiteship.zsh ~/civvis-civ-vi-civs-lose-invented-flat-yields-2061 flat3 8694
