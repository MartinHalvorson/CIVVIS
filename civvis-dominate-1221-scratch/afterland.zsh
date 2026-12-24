# afterland.zsh WORKTREE TAG PR AFTER_PR: wait for AFTER_PR to merge, merge main, resolve only the fingerprint pin, ship
set -u; cd $1 || exit 9; D=~/civvis-dominate-1221-scratch
for i in {1..120}; do s=$(gh pr view $4 -R Civvis-operator/CIVVIS --json state --jq .state 2>/dev/null); [ "$s" = MERGED ] && break; [ "$s" = CLOSED ] && { echo "$4 closed"; exit 8; }; sleep 60; done
[ "$s" = MERGED ] || { echo "$4 still $s"; exit 7; }
[ -z "$(git status --short)" ] || { echo dirty; exit 6; }
git fetch -q origin main; git merge -q --no-commit --no-ff origin/main >/dev/null 2>&1
c=$(git diff --name-only --diff-filter=U); echo "conflicts: ${c:-none}"
if [ -n "$c" ]; then
  [ "$c" = src/rules/tests.rs ] || { echo "other conflicts, stopping"; git merge --abort; exit 5; }
  python3 - <<'P' || { git merge --abort; exit 4; }
import re
p='src/rules/tests.rs'; s=open(p).read(); n=0
def f(m):
    global n; n+=1; b=m.group(0)
    ours=b[b.index('\n')+1:b.index('||||||| ') if '||||||| ' in b else b.index('=======\n')]; theirs=b[b.index('=======\n')+8:b.rindex('>>>>>>> ')]
    pin=re.compile(r'"fnv1a64:[0-9a-f]+"')
    if pin.search(ours) and pin.search(theirs) and '//' not in ours+theirs: return theirs
    if all(l.strip().startswith('//') for l in (ours+theirs).splitlines() if l.strip()): return theirs+ours
    raise SystemExit('not a comment or a pin:\n'+b)
s=re.sub(r'<<<<<<< .*?>>>>>>> [^\n]*\n',f,s,flags=re.S); assert '<<<<<<<' not in s and '>>>>>>>' not in s; open(p,'w').write(s); print(n,'hunks')
P
fi
python3 tools/rules_fingerprint.py --write; git add src/rules/tests.rs; git diff --check --cached | head -3
printf "Merge remote-tracking branch 'origin/main'\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" | git commit -q -F - || exit 3
[ -z "$(git status --short)" ] || { git status --short | head; exit 2; }
python3 tools/overwrite_guard.py --base origin/main --head HEAD --body-file $D/body$3.md || exit 1
zsh $D/ship.zsh $1 $2 $3
