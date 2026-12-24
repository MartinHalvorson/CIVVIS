# afterround.zsh WORKTREE PR REF [BODY]: wait for the PR's round to finish, report failures, then forward.zsh
D=/Users/civvis/civvis-dominate-1221-scratch
for i in {1..120}; do
  o=$(gh pr checks $2 -R Civvis-operator/CIVVIS < /dev/null 2>/dev/null | cut -f1,2)
  [ -n "$o" ] && ! print -r -- "$o" | grep -q "pending" && break; sleep 60
done
print -r -- "$o" | grep -v "pass" ; zsh $D/forward.zsh $1 $2 $3 $4
