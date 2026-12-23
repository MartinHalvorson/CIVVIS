import subprocess,glob,json,sys
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B,out=sys.argv[1:]
def one(d):
    p=subprocess.run(['nice','-n','10',B,'--mirror',d,'--audit-previews'],capture_output=True,text=True,timeout=170)
    return d.rstrip('/').split('/')[-1],[json.loads(l) for l in p.stdout.splitlines() if l.startswith('{')],p.stderr[-200:]
with ThreadPoolExecutor(4) as ex: R=list(ex.map(one,sorted(glob.glob(S+'logs/*/'))))
N={r:v for r,v,_ in R}; json.dump(N,open(S+out,'w'))
a=[e for v in N.values() for e in v if 'compared' not in e]; print('fights',len(a)); 
if not a: print(R[0][2]); sys.exit()
city=[(r,e) for r,v in N.items() for e in v if e.get('defender')=='city']; print('city rows',len(city))
import collections; print(collections.Counter(round(e['model'][1]-e['host'][1]) for _,e in city).most_common(20)); print(collections.Counter(round(e['model'][0]-e['host'][0]) for _,e in city).most_common(20))
if city: print(json.dumps(city[0][1])[:1500])
