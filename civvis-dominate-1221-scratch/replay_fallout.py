# Same decider, same logged turns, with and without the fallout the strikes left (radius 1, 10 turns): who ends the turn in it?
import json,glob,subprocess,sys,os,collections,shutil
from concurrent.futures import ThreadPoolExecutor
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; BIN=S+sys.argv[1]; per=int(sys.argv[2])
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
def nb(x,y,w): 
    o=[(1,0),(-1,0)]+([(0,-1),(1,-1),(0,1),(1,1)] if y&1 else [(-1,-1),(0,-1),(-1,1),(0,1)])
    return [((x+a)%w,y+b) for a,b in o]
jobs=[]; CL=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    lines=open(f,errors='replace').read().split('\n'); prev={}; zones=[]; seen=-1; w=0; known={}; cand=[]; pre={}
    for i,l in enumerate(lines):
        if '"tiles"' in l[:400] and '"plots"' in l:
            e=json.loads(l); w=e.get('width') or w
            for p in e['plots']: known[(p['x'],p['y'])]=p
            continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t
        for c in e['cities']:
            pil=any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])
            if pil and prev.get(c['id']) is False: zones.append((c['x'],c['y'],t))
            prev[c['id']]=pil
        hot={}
        for x,y,s in zones:
            if s<=t<s+10:
                for q in [(x,y)]+nb(x,y,w): hot[q]=max(hot.get(q,0),s+10)
        if hot:
            near=set(hot)|{q for h in hot for q in nb(h[0],h[1],w)}
            n=[u['id'] for u in e['units'] if (u['x'],u['y']) in near and u['kind']!='UNIT_TRADER']
            if n: cand.append((len(n),t,i,dict(hot),{q:known[q] for q in hot if q in known},{u['id']:(u['kind'],u['x'],u['y'],u['hp']) for u in e['units']},w))
    cand.sort(key=lambda c:(-c[0],c[1]))
    for c in cand[:per]: jobs.append((f,lines,)+c[1:])
def run(d,t,v):
    cmd=['nice','-n','10',BIN,'--mirror',d,'--turn',str(t),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=170)
    return json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
def ends(orders,units,hot):
    pos={i:(u[1],u[2]) for i,u in units.items()}
    for o in orders:
        if str(o.get('verb')).startswith('MOVE') and o.get('subject') in pos and o.get('x') is not None: pos[o['subject']]=(o['x'],o['y'])
    cleaned={pos[o['subject']] for o in orders if o.get('verb')=='CLEAR_CONTAMINATION' and o.get('subject') in pos}; CL.extend(cleaned)
    return {i for i,p in pos.items() if p in hot and p not in cleaned and units[i][0]!='UNIT_TRADER'}
def one(j):
    f,lines,t,i,hot,plots,units,w=j; d=os.path.dirname(f); v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
    q=S+f'fo/{os.path.basename(d)}-{t}'; shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
    tl=next(json.loads(l) for l in lines if '"plots"' in l and '"tiles"' in l[:400]); tl.update(turn=t,plots=[{**p,'fo':hot[k]} for k,p in plots.items()])
    open(q+'/events.jsonl','w').write('\n'.join(lines[:i]+[json.dumps(tl,separators=(',',':'))]+[lines[i]])+'\n')
    q0=q+'-plain'; shutil.rmtree(q0,ignore_errors=True); os.makedirs(q0)
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q0+'/'+n)
    open(q0+'/events.jsonl','w').write('\n'.join(lines[:i+1])+'\n')
    try: a=ends(run(q0,t,v),units,hot); b=ends(run(q,t,v),units,hot)
    except Exception as x: return d[-16:],t,'failed',repr(x)[-160:]
    shutil.rmtree(q0,ignore_errors=True)
    shutil.rmtree(q,ignore_errors=True)
    return d[-16:],t,sorted((units[k][0][5:],units[k][3]) for k in a),sorted((units[k][0][5:],units[k][3]) for k in b)
with ThreadPoolExecutor(3) as ex: R=list(ex.map(one,jobs))
A=B=0; ka=collections.Counter(); kb=collections.Counter()
for r in R:
    print(*r)
    if r[2]!='failed': A+=len(r[2]); B+=len(r[3]); ka.update(k for k,_ in r[2]); kb.update(k for k,_ in r[3])
print(len(R),'turns; units ending in fallout',A,'->',B); print(ka.most_common(8)); print(kb.most_common(8))
print('tiles cleaned',len(CL))
