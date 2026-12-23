# every forecast quantity, build by build: mean miss, share within 5% and share exact
import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; F=sorted(glob.glob(S+'logs/*/events.jsonl')); R={}
for b in sys.argv[1:]:
    T=collections.defaultdict(list)
    def one(f): return json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)
    with ThreadPoolExecutor(4) as ex:
        for d in ex.map(one,F):
            for k,v in d['subsystems'].items():
                for q in v['pairs']: T[k].append((abs(q['sim']-q['live']),abs(q['live'])))
    R[b]={k:(len(v),sum(x for x,_ in v)/len(v),sum(x<=.05*y+.05 for x,y in v)/len(v),sum(x<.05 for x,_ in v)/len(v)) for k,v in T.items() if v}
bs=sys.argv[1:]
for k in sorted(R[bs[0]]): print(f'{k:24}',*(f'{b[16:]:>5} n{R[b][k][0]:6} miss {R[b][k][1]:9.3f} within5% {R[b][k][2]:.3f} exact {R[b][k][3]:.3f} |' for b in bs if k in R[b]))
