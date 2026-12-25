# queue6.zsh: land tested engine PRs one by one; GitHub measures the replay anchor on each merge with main
D=/Users/civvis/civvis-dominate-1221-scratch; export PATH=$HOME/.cargo/bin:$PATH
for x in "9476 civvis-twilight-valor-is-a-card-bebb"; do
  a=(${=x}); P=$a[1]; W=/Users/civvis/$a[2]; cd $W || continue
  git fetch -q origin main < /dev/null
  if ! git merge-base --is-ancestor origin/main HEAD; then
    printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" > $D/mm$P.txt
    git merge -q --no-ff -F $D/mm$P.txt origin/main || { git merge --abort; echo "#$P clashes with main"; continue; }
  fi
  python3 $D/ghanchor.py $W $P $D/entry$P.txt; echo "#$P $(gh pr view $P -R Civvis-operator/CIVVIS --json state,mergedAt -q '[.state,.mergedAt]|@tsv' < /dev/null)"
done
