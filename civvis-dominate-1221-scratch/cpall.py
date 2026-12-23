import subprocess,glob,json,os
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def one(f):
    r=f.split('/')[-2]; p=subprocess.run(['nice','-n','10',S+'live_divergence',f],capture_output=True,text=True)
    d=json.loads(p.stdout); return r,d['subsystems']
with ThreadPoolExecutor(3) as ex: R=dict(ex.map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))))
json.dump(R,open(S+'cp/all.json','w'))
k=next(iter(R)); print({a:(len(v.get('pairs',[])),str(v.get('pairs',[])[:1])[:150]) for a,v in R[k].items()})
