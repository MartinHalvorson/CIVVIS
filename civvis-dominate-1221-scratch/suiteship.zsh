# suiteship.zsh WORKTREE TAG PR: whole suite and clippy, then body + ship when all pass
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=$1; T=$2; PR=$3
zsh $S/suite.zsh $W $T > $S/$T.out 2>&1; grep -E "exit|passed" $S/$T.out
N=$(grep -oE "^[0-9]+ passed, 0 failed" $S/$T.out | grep -oE "^[0-9]+")
if [ -z "$N" ] || ! grep -q "developer tools exit 0" $S/$T.out || ! grep -q "clippy exit 0" $S/$T.out || ! grep -q "fmt exit 0" $S/$T.out || ! grep -q "quality exit 0" $S/$T.out; then echo "NOT SHIPPED"; grep -E "FAILED|panicked" $S/$T.out | head; exit 1; fi
python3 - $N $PR <<'PY'
import sys,re
p=f'/private/tmp/claude-501/s/925671207554/scratchpad/body{sys.argv[2]}.md'; s=open(p).read()
s=re.sub(r'[\d,]+ passed, 0 failed', f'{int(sys.argv[1]):,} passed, 0 failed', s); open(p,'w').write(s)
PY
cd $W; gh pr edit $PR -R Civvis-operator/CIVVIS --body-file $S/body$PR.md > /dev/null; git push -q 2>&1 | tail -1
gh pr ready $PR -R Civvis-operator/CIVVIS 2>&1 | tail -1; sleep 15
python3 -u ~/CIVVIS/tools/civvis_collab.py ship --timeout-seconds 21600 > $S/ship$PR.log 2>&1; echo "ship exit $?"; tail -3 $S/ship$PR.log
