import json,os,subprocess,sys,collections,random,glob
from concurrent.futures import ThreadPoolExecutor
import importlib.util
S='/Users/civvis/civvis-dominate-1221-scratch/'; force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
lo,hi,N=int(sys.argv[1]),int(sys.argv[2]),int(sys.argv[3]); J=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    first={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e['turn'] not in first: first[e['turn']]=e
    for t,e in first.items():
        if lo<=t<=hi and (e.get('trade_capacity') or 0)>max(len(e.get('trade_routes') or []),sum(u['kind']=='UNIT_TRADER' for u in e['units']))+sum(c.get('producing')=='UNIT_TRADER' for c in e['cities']): J.append((f.split('/')[-2],t))
random.seed(2); tot=len(J); J=sorted(random.sample(J,min(N,len(J)))); ev={}
import shutil
def cut(r,t):
    d=S+'logs/'+r; q=S+f'ab/tp-{r}-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
    L=ev[r]; i=next(i for i,l in enumerate(L) if '"favor_sources"' in l and json.loads(l)['turn']==t)
    open(q+'/events.jsonl','w').write('\n'.join(L[:i+1])+'\n'); return q
def one(j):
    r,t=j; v=str(json.load(open(S+f'logs/{r}/summary.json')).get('victory_target') or 'science').lower(); q=cut(r,t)
    cmd=['nice','-n','10',S+'civvis_orders-tprobe','--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    try: p=subprocess.run(cmd,capture_output=True,text=True,timeout=170,env={**os.environ,'TRADERPROBE':'1'})
    finally: shutil.rmtree(q,ignore_errors=True)
    rows=sorted({tuple(x.split('|')[2:]) for x in p.stderr.splitlines() if x.startswith('TRADERPROBE|%d|'%t)})
    o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
    return r,t,rows,[x['verb'] for x in o if x['kind'] in('produce','purchase')]
for r in {j[0] for j in J}: ev[r]=open(S+f'logs/{r}/events.jsonl',errors='replace').read().split('\n')
with ThreadPoolExecutor(4) as ex: R=list(ex.map(one,J))
C=collections.Counter(); Q=collections.Counter(); T=collections.Counter()
for r,t,rows,o in R:
    if not rows: T['rule never reached']+=1; continue
    T['Trader ordered' if any('TRADER' in x for x in o) else 'candidate but not ordered' if any(x[2]=='candidate' for x in rows) else 'every city passed over']+=1
    for n,h,w in rows: C[w]+=1; Q[(w,h)]+=1
print(tot,'open turns, sampled',len(J),dict(T)); print('per city:',C.most_common()); print(Q.most_common(22)); json.dump(R,open(S+'traderprobe-%d.json'%lo,'w'))
