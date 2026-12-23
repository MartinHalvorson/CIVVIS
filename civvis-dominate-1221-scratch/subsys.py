import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; b=sys.argv[1]
def run(f): return json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)
F=sorted(glob.glob(S+'logs/*/events.jsonl'))[::2]
with ThreadPoolExecutor(4) as ex: R=list(ex.map(run,F))
A=collections.defaultdict(list)
for d in R:
    for k,v in d['subsystems'].items():
        for q in v.get('pairs') or []:
            l,s=q.get('live'),q.get('sim')
            if isinstance(l,(int,float)) and isinstance(s,(int,float)): A[k].append((l,s))
print(len(F),'games; keys beside subsystems:',[k for k in R[0] if k!='subsystems'])
rows=[]
for k,v in A.items():
    e=[abs(l-s) for l,s in v]; scale=sum(abs(l) for l,_ in v)/len(v) or 1
    rows.append((sum(x<=.05*max(1,abs(l)) for x,(l,_) in zip(e,v))/len(v),k,len(v),sum(e)/len(v),scale,sum(s-l for l,s in v)/len(v)))
for r in sorted(rows): print(f'{r[1]:34s} n={r[2]:6d} within5%={r[0]:.3f} mean miss={r[3]:.2f} typical={r[4]:.1f} bias={r[5]:+.2f}')
