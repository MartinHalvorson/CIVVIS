# forward.zsh WORKTREE PR REF: merge REF into the branch, settle the clashes resolve.py knows, run the static checks, push. No compiling.
export PATH=$HOME/.cargo/bin:$PATH; D=/Users/civvis/civvis-dominate-1221-scratch; cd $1 || exit 9
[ -z "$(git status --porcelain)" ] || { echo "worktree not clean"; exit 1; }
git fetch -q origin main < /dev/null
git -c merge.conflictstyle=diff3 merge --no-commit --no-ff $3 > /dev/null 2>&1
git rev-parse -q --verify MERGE_HEAD > /dev/null || { echo "nothing to merge"; exit 0; }
c=$(git diff --name-only --diff-filter=U); echo "conflicts: ${c:-none}"
if [ -n "$c" ]; then python3 $D/resolve.py ${(f)c} || { echo "not settled; merge left open"; exit 5; }; git add ${(f)c}; fi
python3 tools/rules_fingerprint.py --write | head -1; git add src/rules/tests.rs
cargo fmt --check > /dev/null 2>&1 || { echo "fmt"; exit 6; }
nice -n 20 zsh $D/ratchets.zsh $1 fwd$2 | tail -1; [ "$(cat $D/fwd$2-ratchets.rc)" = 0 ] || { grep FAILED $D/fwd$2-ratchets.log; exit 7; }
git diff --cached --check || exit 8
printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" | git commit -q -F - || exit 3
python3 tools/overwrite_guard.py --base origin/main --head HEAD --body-file $D/${4:-body$2.md} > $D/fwd$2-guard.log 2>&1 || { tail -4 $D/fwd$2-guard.log; exit 4; }
git push -q 2>&1 | tail -2; git log -1 --format='%h %s'
