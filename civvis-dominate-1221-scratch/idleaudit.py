# idleaudit.py BINARY [N]: logged boards with an idle city that could build; does BINARY leave it idle under live settings?
import json,os,subprocess,sys,shutil,collections,random,glob
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; B=S+sys.argv[1]; N=int(sys.argv[2]) if len(sys.argv)>2 else 200
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
jobs=[]; ev={}
for d in sorted(glob.glob(S+'logs/*')):
    r=d.split('/')[-1]
    try: L=open(d+'/events.jsonl',errors='replace').read().split('\n')
    except Exception: continue
    seen=set(); prev={}
    for i,l in enumerate(L):
        if '"favor_sources"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        if e.get('kind')!='state' or e.get('ctx')!='agent' or e.get('frame') or e['turn'] in seen: continue
        seen.add(e['turn'])
        idle=[c['id'] for c in e.get('cities') or [] if not c.get('producing') and len(c.get('buildable') or [])>=3 and (c.get('damage') or 0)<100]
        long=[c for c in idle if c in prev]   # idle at the start of the turn before too
        prev=set(idle)
        if idle: jobs.append((r,e['turn'],idle,i,bool(long)))
    ev[r]=L
random.seed(1); a=[j for j in jobs if j[4]]; b=[j for j in jobs if not j[4]]; random.shuffle(b)
J=a+b[:max(0,N-len(a))]; print(len(jobs),'boards with an idle city,',len(a),'of them idle two turns running; replaying',len(J),flush=True)
def one(j):
    r,t,idle,i,lng=j; q=S+f'ab/idle-{r}-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q); d=S+'logs/'+r
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
    open(q+'/events.jsonl','w').write('\n'.join(ev[r][:i+1])+'\n')
    v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower() if os.path.exists(d+'/summary.json') else 'science'
    cmd=['nice','-n','10',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    try:
        p=subprocess.run(cmd,capture_output=True,text=True,timeout=170); o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
    except Exception as x: return r,t,'failed',repr(x)[-120:],lng
    finally: shutil.rmtree(q,ignore_errors=True)
    done={x.get('subject') for x in o if x.get('kind') in('produce','buy_produce','project')}
    return r,t,[c for c in idle if c not in done],len(idle),lng
with ThreadPoolExecutor(4) as ex: R=list(ex.map(one,J))
json.dump(R,open(S+'idleaudit-last.json','w'))
bad=[r for r in R if r[2]=='failed']; left=[r for r in R if r[2]!='failed' and r[2]]
print(len(R),'boards,',len(bad),'failed,',len(left),'leave a city idle:',sum(len(r[2]) for r in left),'of',sum(r[3] for r in R if r[2]!='failed'),'idle cities')
g=collections.Counter(r[0][-20:] for r in left); print(g.most_common(12))
for r in left[:25]: print(r)
