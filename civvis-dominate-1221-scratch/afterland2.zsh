# afterland.zsh WORKTREE TAG PR AFTER_PR: wait for AFTER_PR to merge, merge main, resolve the clashes resolve.py knows, ship
set -u; cd $1 || exit 9; D=~/civvis-dominate-1221-scratch
for i in {1..360}; do s=$(gh pr view $4 -R Civvis-operator/CIVVIS --json state --jq .state 2>/dev/null); [ "$s" = MERGED ] && break; [ "$s" = CLOSED ] && { echo "$4 closed"; exit 8; }; sleep 60; done
[ "$s" = MERGED ] || { echo "$4 still $s"; exit 7; }
[ -z "$(git status --short)" ] || { echo dirty; exit 6; }
git fetch -q origin main; git merge -q --no-commit --no-ff origin/main >/dev/null 2>&1
c=$(git diff --name-only --diff-filter=U); echo "conflicts: ${c:-none}"
if [ -n "$c" ]; then
  python3 $D/resolve.py ${(f)c} || { git merge --abort; exit 5; }
  export PATH=$HOME/.cargo/bin:$PATH; cargo fmt; git add ${(f)c}
fi
python3 tools/rules_fingerprint.py --write; git add src/rules/tests.rs; git diff --check --cached | head -3
printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" | git commit -q -F - || exit 3
[ -z "$(git status --short)" ] || { git status --short | head; exit 2; }
python3 tools/overwrite_guard.py --base origin/main --head HEAD --body-file $D/body$3.md || exit 1
zsh $D/ship.zsh $1 $2 $3
