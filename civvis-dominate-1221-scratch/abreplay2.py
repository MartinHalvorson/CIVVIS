# abreplay.py BIN_A BIN_B JOBS.json [N]: same logged boards, two deciders: which orders differ? JOBS rows start [run, turn]
import json,os,subprocess,sys,shutil,collections,random
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; A,B=S+sys.argv[1],S+sys.argv[2]; J=[tuple(x[:2]) for x in json.load(open(S+sys.argv[3]))]; N=int(sys.argv[4]) if len(sys.argv)>4 else 60
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
random.seed(1); J=sorted(random.sample(J,min(N,len(J)))); ev={}
def lines(r):
    if r not in ev: ev[r]=open(S+f'logs/{r}/events.jsonl',errors='replace').read().split('\n')
    return ev[r]
def cut(r,t):
    d=S+'logs/'+r; q=S+f'ab/{r}-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
    L=lines(r); i=next(i for i,l in enumerate(L) if '"favor_sources"' in l and json.loads(l)['turn']==t)
    open(q+'/events.jsonl','w').write('\n'.join(L[:i+1])+'\n'); return q
def go(b,q,t,v):
    cmd=['nice','-n','10',b,'--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=170); return [json.dumps(o,sort_keys=True) for o in json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']]
def one(j):
    r,t=j; v=str(json.load(open(S+f'logs/{r}/summary.json')).get('victory_target') or 'science').lower(); q=cut(r,t)
    try: a,b,c=go(A,q,t,v),go(B,q,t,v),go(A,q,t,v)
    except Exception as x: return r,t,'failed',repr(x)[-160:],0
    finally: shutil.rmtree(q,ignore_errors=True)
    return r,t,sorted((collections.Counter(a)-collections.Counter(b)).elements()),sorted((collections.Counter(b)-collections.Counter(a)).elements()),a==c
for r in {j[0] for j in J}: lines(r)
with ThreadPoolExecutor(3) as ex: R=list(ex.map(one,J))
json.dump(R,open(S+"abreplay-last.json","w")); bad=[r for r in R if r[2]=='failed']; diff=[r for r in R if r[2]!='failed' and (r[2] or r[3])]
print(len(R),'boards,',len(diff),'with different orders,',len(bad),'failed,',sum(not r[4] for r in R if r[2]!='failed'),'not repeatable')
for r in diff[:14]: print(r[0][-20:],r[1],'\n  A only',[x[:150] for x in r[2][:4]],'\n  B only',[x[:150] for x in r[3][:4]])
for r in bad[:4]: print(*r)
