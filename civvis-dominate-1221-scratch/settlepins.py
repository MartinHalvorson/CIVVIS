# settlepins.py: in the current worktree, settle clashes of the fingerprint notes (keep both), the anchor and its log (keep ours)
import re,subprocess
C=re.compile(r'<<<<<<< [^\n]*\n(.*?)(?:\|\|\|\|\|\|\| [^\n]*\n.*?)?=======\n(.*?)>>>>>>> [^\n]*\n',re.S)
for p in subprocess.check_output(['git','diff','--name-only','--diff-filter=U'],text=True).split():
    s=open(p).read()
    if p.endswith('rules/tests.rs'): s=C.sub(lambda m:m.group(1) if 'fnv1a64' in m.group(1) else m.group(1)+m.group(2),s)
    elif p in('src/main.rs','docs/ELO_REPINS.md'): s=C.sub(lambda m:m.group(1),s)
    else: raise SystemExit('will not settle '+p)
    assert '<<<<<<<' not in s and '>>>>>>>' not in s and '|||||||' not in s; open(p,'w').write(s); print('settled',p)
