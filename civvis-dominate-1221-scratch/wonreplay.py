# wonreplay.py BINARY OUT [MAX]: replay the turns on which a Wonder was ordered; which plot does BINARY name, and what stood on the old and the new one?
import json,os,subprocess,sys,shutil,glob,collections,random
B,OUT,MAX=os.path.abspath(sys.argv[1]),sys.argv[2],int(sys.argv[3]) if len(sys.argv)>3 else 90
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
low=[]; rest=[]
for c in cases:
    if c[0].startswith(H) or True: rest.append(c)
random.Random(7).shuffle(rest); print(len(rest),'Wonder orders in',len(files),'logs')
S=collections.Counter(); T=collections.Counter()
def show(P,k):
    p=P.get(k) or {}; return dict(im=str(p.get('im') or '').replace('IMPROVEMENT_',''),cl=p.get('cl'),v=val(p['yl']) if isinstance(p.get('yl'),list) and len(p['yl'])>5 else None,sub=p.get('submerged'))
n=0
for f,t,city,verb,x,y in rest:
    P=board(f,t); old=show(P,(x,y)); isl=(old['cl'] if old['cl'] is not None else -1)>=0 and not old['sub']
    if n>=MAX and not isl: continue
    n+=not isl; d=os.path.dirname(f); q=SC+OUT+'/%s-%s-%s'%(d.split('/')[-1][-20:],t,city); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for m in os.listdir(d):
        if m!='events.jsonl': os.symlink(d+'/'+m,q+'/'+m)
    with open(q+'/events.jsonl','w') as w:
        for l in open(f,errors='ignore'):
            w.write(l)
            if '"kind":"state"' in l or '"kind": "state"' in l:
                e=json.loads(l)
                if e['turn']==t and not e.get('frame'): break
    v='civvis' if 'hotseat' in d else 'science'
    if os.path.exists(d+'/summary.json'): v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
    cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    try: J=json.loads([l for l in subprocess.run(cmd,capture_output=True,text=True,timeout=300).stdout.splitlines() if l.startswith('{')][-1])
    except Exception as x2: S['failed']+=1; continue
    finally: shutil.rmtree(q,ignore_errors=True)
    now=[(o['x'],o['y']) for o in J['orders'] if o.get('subject')==city and o.get('verb')==verb and o.get('x') is not None]
    moved=[w for w in str(J.get('note') or J.get('notes') or '').replace(';',' ').replace(',',' ').split() if 'wonder_ground' in w]
    k='LOW ' if isl else ''
    if not now: S[k+'other choice now']+=1; continue
    new=show(P,now[0]); same=now[0]==(x,y); S[k+('same plot' if same else 'moved')]+=1
    if old['v'] is not None and new['v'] is not None: T[k+'n']+=1; T[k+'old value']+=old['v']; T[k+'new value']+=new['v']
    T[k+'old improved']+=bool(old['im']); T[k+'new improved']+=bool(new['im']); T[k+'new low']+=(new['cl'] if new['cl'] is not None else -1)>=0 and not new['sub']
    if not same or isl: print(d.split('/')[-1][-20:],'t%d'%t,verb[9:],k,(x,y),old,'->',now[0],new,moved,flush=True)
print(S); print(T)
