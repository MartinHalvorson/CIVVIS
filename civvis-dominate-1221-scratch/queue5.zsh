# queue5.zsh: land tested engine PRs one by one; GitHub measures the replay anchor on each merge with main
D=/Users/civvis/civvis-dominate-1221-scratch; export PATH=$HOME/.cargo/bin:$PATH
for x in "9540 civvis-each-enemy-wearies-us-on-its-own-a4ad" "9553 civvis-lost-forest-warms-the-world-3919" "9544 civvis-the-score-counts-what-the-game-counts-5915" "9488 civvis-a-wonder-takes-the-tile-the-city-misses-least-37b0"; do
  a=(${=x}); P=$a[1]; W=/Users/civvis/$a[2]; cd $W || continue
  git fetch -q origin main < /dev/null
  if ! git merge-base --is-ancestor origin/main HEAD; then
    printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" > $D/mm$P.txt
    git merge -q --no-ff -F $D/mm$P.txt origin/main || { git merge --abort; echo "#$P clashes with main"; continue; }
  fi
  python3 $D/ghanchor.py $W $P $D/entry$P.txt; echo "#$P $(gh pr view $P -R Civvis-operator/CIVVIS --json state,mergedAt -q '[.state,.mergedAt]|@tsv' < /dev/null)"
done
