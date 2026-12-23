# batch.py: does one rev-list answer "is this commit on GitHub" as the per-commit for-each-ref does?
import subprocess,time
R='/Users/civvis/CIVVIS'
def g(*a,inp=None): return subprocess.run(['git','-C',R,*a],capture_output=True,text=True,input=inp).stdout
heads={l.split()[1] for l in g('worktree','list','--porcelain').splitlines() if l.startswith('HEAD ')}|set(g('for-each-ref','--format=%(objectname)','refs/heads').split())
heads.discard('0'*40)
s=time.time(); out=g('rev-list','--stdin',inp='\n'.join(sorted(heads))+'\n--not\n--remotes\n--glob=refs/civvis\n'); lost=set(out.split())&heads; b=time.time()-s
s=time.time(); one={h for h in heads if not g('for-each-ref','--contains',h,'--count=1','--format=%(refname)','refs/remotes','refs/civvis').strip()}; o=time.time()-s
print(len(heads),'commits; batch',round(b,2),'s; one by one',round(o,1),'s; missing',len(lost),len(one),'same',lost==one)
s=time.time(); g('rev-list','-1','--stdin',inp='HEAD\n--not\n--remotes\n'); print('stdin --not works', round(time.time()-s,2))
