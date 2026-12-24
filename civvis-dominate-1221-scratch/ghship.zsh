# ghship.zsh WORKTREE PR: merge main (git only), push, mark ready, ship on GitHub's checks. No build on this Mac.
D=/Users/civvis/civvis-dominate-1221-scratch; export PATH=$HOME/.cargo/bin:$PATH; W=$1; P=$2; cd $W || exit 9
git fetch -q origin main < /dev/null
printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" > $D/mm$P.txt
if ! git merge-base --is-ancestor origin/main HEAD; then git merge -q --no-ff -F $D/mm$P.txt origin/main || { git merge --abort; echo "#$P clashes with main"; exit 1; }; fi
gh pr edit $P -R Civvis-operator/CIVVIS --body-file $D/body$P.md > /dev/null < /dev/null
git push -q 2>&1 | tail -1; gh pr ready $P -R Civvis-operator/CIVVIS 2>&1 < /dev/null | tail -1; sleep 20
for t in 1 2 3; do zsh $D/reland.zsh $W $P && break; tail -2 $D/ship$P.log | cut -c1-300; sleep 120; done
echo "#$P $(gh pr view $P -R Civvis-operator/CIVVIS --json state,mergedAt -q '[.state,.mergedAt]|@tsv' < /dev/null)"
