# reland.zsh WORKTREE PR: collab ship; when main moved into a clash resolve.py knows, settle it and ship again (GitHub's full checks validate the merge)
set -u; cd $1 || exit 9; D=~/civvis-dominate-1221-scratch; L=$D/ship$2.log
export PATH=$HOME/.cargo/bin:$PATH
for try in {1..8}; do
  python3 -u ~/CIVVIS/tools/civvis_collab.py ship --timeout-seconds 21600 > $L 2>&1 && { echo "shipped on try $try"; tail -2 $L; exit 0; }
  grep -q "did not merge cleanly" $L || { echo "ship failed"; tail -4 $L; exit 1; }
  git rev-parse -q --verify MERGE_HEAD >/dev/null || { git fetch -q origin main; git merge -q --no-commit --no-ff origin/main >/dev/null 2>&1; }
  c=$(git diff --name-only --diff-filter=U); echo "try $try, conflicts: ${c:-none}"
  if [ -n "$c" ]; then python3 $D/resolve.py ${(f)c} || { git merge --abort; exit 5; }; git add ${(f)c}; fi
  python3 tools/rules_fingerprint.py --write | head -1; git add crates/civvis-rules/src/rules/tests.rs
  printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" | git commit -q -F - || exit 3
  [ -z "$(git status --short)" ] || { git status --short | head; exit 2; }
  python3 tools/overwrite_guard.py --base origin/main --head HEAD --body-file $D/body$2.md || exit 4
  git push -q || exit 6
done
echo "gave up"; exit 7
