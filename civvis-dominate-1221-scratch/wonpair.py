# wonreplay.py BINARY OUT [MAX]: replay the turns on which a Wonder was ordered; which plot does BINARY name, and what stood on the old and the new one?
import json,os,subprocess,sys,shutil,glob,collections,random
OLD,NEW,OUT,MAX=os.path.abspath(sys.argv[1]),os.path.abspath(sys.argv[2]),sys.argv[3],int(sys.argv[4])
SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
WON=set(json.load(open('/Users/civvis/CIVVIS/data/wonders.json')).get('wonders',json.load(open('/Users/civvis/CIVVIS/data/wonders.json'))))
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
files=[f for p in('103652','124449','140811','165033') for f in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/events.jsonl'%p))]+sorted(glob.glob(D+'*/events.jsonl'))
val=lambda y: y[0]+y[1]+0.5*y[2]+y[3]+y[4]+0.5*y[5]
cases=[]
for f in files:
    d=os.path.dirname(f); seen=set()
    if not os.path.exists(d+'/decisions.jsonl'): continue
    for l in open(d+'/decisions.jsonl',errors='ignore'):
        if 'BUILDING_' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        X=e.get('decision') or {}; t=e.get('turn') or X.get('turn')
        for o in e.get('orders') or X.get('orders') or []:
            v=str(o.get('verb'))
            if v.startswith('BUILDING_') and o.get('x') is not None and t is not None and v not in seen: seen.add(v); cases.append((f,t,o['subject'],v,o['x'],o['y']))
def board(f,turn):
    P={}; 
    for l in open(f,errors='ignore'):
        s='"kind":"state"' in l or '"kind": "state"' in l
        if s:
            e=json.loads(l)
            if e['turn']==turn and not e.get('frame'): break
        elif '"plots"' in l:
            e=json.loads(l)
            for p in e['plots'] if isinstance(e.get('plots'),list) else []: P[p['x'],p['y']]=p
    return P

turns=sorted({(f,t) for f,t,*_ in cases if t is not None}); random.Random(11).shuffle(turns); turns=turns[:MAX]; print(len(turns),'turns')
S=collections.Counter(); T=collections.Counter()
def show(P,k):
    p=P.get(k) or {}; return dict(im=str(p.get('im') or '').replace('IMPROVEMENT_',''),cl=p.get('cl'),v=val(p['yl']) if isinstance(p.get('yl'),list) and len(p['yl'])>5 else None,sub=p.get('submerged'))
isl=lambda o:(o['cl'] if o['cl'] is not None else -1)>=0 and not o['sub']
def go(B,q,t,v):
    cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    J=json.loads([l for l in subprocess.run(cmd,capture_output=True,text=True,timeout=300).stdout.splitlines() if l.startswith('{')][-1]); return J['orders']
for f,t in turns:
    P=board(f,t); d=os.path.dirname(f); q=SC+OUT+'/%s-%s'%(d.split('/')[-1][-20:],t); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for m in os.listdir(d):
        if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
    with open(q+'/events.jsonl','w') as w:
        for l in open(f,errors='ignore'):
            w.write(l)
            if '"kind":"state"' in l or '"kind": "state"' in l:
                e=json.loads(l)
                if e['turn']==t and not e.get('frame'): break
    v='diplomatic' if 'hotseat' in d else 'science'
    if os.path.exists(d+'/summary.json'): v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
    try: a,b=go(OLD,q,t,v),go(NEW,q,t,v)
    except Exception as x: S['failed']+=1; continue
    finally: shutil.rmtree(q,ignore_errors=True)
    W=lambda O:{(o['subject'],o['verb']):(o['x'],o['y']) for o in O if str(o.get('verb')).startswith('BUILDING_') and o.get('x') is not None}
    A,N=W(a),W(b); rest=lambda O:sorted(json.dumps(o,sort_keys=True) for o in O if not(str(o.get('verb')).startswith('BUILDING_') and o.get('x') is not None))
    S['turns with other orders changed']+=rest(a)!=rest(b)
    for k in sorted(set(A)|set(N)):
        if k not in A or k not in N: S['only one build orders it']+=1; continue
        o,n=show(P,A[k]),show(P,N[k]); S['same plot' if A[k]==N[k] else 'moved']+=1; S['low before']+=isl(o); S['low after']+=isl(n); S['improved before']+=bool(o['im']); S['improved after']+=bool(n['im'])
        if o['v'] is not None and n['v'] is not None: T['n']+=1; T['before']+=o['v']; T['after']+=n['v']
        if A[k]!=N[k] or isl(o): print(d.split('/')[-1][-20:],'t%d'%t,k[1][9:],A[k],o,'->',N[k],n,flush=True)
print(dict(S)); print(dict(T))
