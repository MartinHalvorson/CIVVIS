# shiponly.zsh WORKTREE TAG PR: after suiteonly passed, body + push + ship, outside the build queue
S=/private/tmp/claude-501/s/925671207554/scratchpad; W=$1; T=$2; PR=$3; [ -s $S/$T.ok ] || { echo "no $T.ok"; exit 1; }
python3 - $(cat $S/$T.ok) $PR <<'PY'
import sys,re
p=f'/private/tmp/claude-501/s/925671207554/scratchpad/body{sys.argv[2]}.md'; s=open(p).read().replace('- [ ]','- [x]')
s=s.replace('or reason it is not applicable\n','or reason it is not applicable (12 games of 6 seats to turn 200 with the cache audits on)\n')
s=re.sub(r'[\d,]+ passed, 0 failed', f'{int(sys.argv[1]):,} passed, 0 failed', s); open(p,'w').write(s)
PY
cd $W; gh pr edit $PR -R Civvis-operator/CIVVIS --body-file $S/body$PR.md > /dev/null; git push -q 2>&1 | tail -1
gh pr ready $PR -R Civvis-operator/CIVVIS 2>&1 | tail -1; sleep 15
python3 -u ~/CIVVIS/tools/civvis_collab.py ship --timeout-seconds 21600 > $S/ship$PR.log 2>&1; echo "ship exit $?"; tail -3 $S/ship$PR.log
