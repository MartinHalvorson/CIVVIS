# greenship.zsh WORKTREE PR: a PR with no engine change. Wait for GitHub's whole round; ship only if every check passed.
D=/Users/civvis/civvis-dominate-1221-scratch; R=Civvis-operator/CIVVIS
for i in {1..120}; do
  sleep 60; o=$(gh pr checks $2 -R $R < /dev/null 2>/dev/null | cut -f1,2); [ -n "$o" ] || continue
  print -r -- "$o" | grep -q "pending" && continue
  n=$(print -r -- "$o" | grep -c "pass"); b=$(print -r -- "$o" | grep -v "pass\|skipping")
  [ -z "$b" ] && [ "$n" -ge 13 ] || { echo "not shipping #$2: $n passed; $b"; exit 1; }
  echo "#$2: all $n checks passed"; cp $D/body$2-passed.md $D/body$2.md
  gh pr edit $2 -R $R --body-file $D/body$2.md < /dev/null > /dev/null; gh pr ready $2 -R $R < /dev/null 2>&1 | tail -1; sleep 15
  zsh $D/reland.zsh $1 $2; exit $?
done; echo "still pending after two hours"; exit 2
