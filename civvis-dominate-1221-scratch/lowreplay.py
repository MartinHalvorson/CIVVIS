# lowreplay.py BINARY: replay the turns on which a district was ordered onto low ground; where does BINARY put it now?
import json,os,subprocess,sys,shutil,glob,collections
from concurrent.futures import ThreadPoolExecutor
OUT,B,VIC=sys.argv[2],os.path.abspath(sys.argv[1]),(sys.argv[3] if len(sys.argv)>3 else None); sys.argv=[sys.argv[0],'0']
SC='/private/tmp/claude-501/s/719078241382/scratchpad/'; exec(open(SC+'low2.py').read().split("def rep(")[0])
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
files=[(f,'seat '+p[:4]+f.split('/')[-2][-2:]) for p in('103652','124449','140811','165033') for f in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/events.jsonl'%p))]
files+=[(f,'own '+f.split('/')[-2][-16:]) for f in sorted(glob.glob(D+'*/events.jsonl'))]
cases=json.load(open(SC+'lowcases2.json')) if os.path.exists(SC+'lowcases2.json') else None
if cases is None:
    cases=[]
    for f,tag in files:
        r=run(f,tag); low=[k for k in r['placed'] if r['cl'].get(k[2:],-1)>=0]
        if not low: continue
        orders=[]; d=os.path.dirname(f)
        for l in open(d+'/decisions.jsonl',errors='ignore') if os.path.exists(d+'/decisions.jsonl') else []:
            try:e=json.loads(l)
            except:continue
            X=e.get('decision') or {}; t=e.get('turn') or X.get('turn')
            for o in e.get('orders') or X.get('orders') or []:
                if str(o.get('verb')).startswith('DISTRICT_') and o.get('x') is not None: orders.append((t,o['subject'],o['verb'],o['x'],o['y']))
        for k in low:
            ts=[o[0] for o in orders if o[1]==k[0] and o[2]==k[1] and (o[3],o[4])==k[2:] and o[0] is not None]
            cases.append(dict(f=f,tag=tag,city=k[0],name=r['placed'][k][1],d=k[1],xy=k[2:],band=r['cl'][k[2:]],turn=min(ts) if ts else None,lost=r['flood'].get(k) or r['gone'].get(k)))
    json.dump(cases,open(SC+'lowcases2.json','w'))
if VIC: cases=[c for c in cases if 'CAMPUS' in c['d'] or 'SEOWON' in c['d'] or 'OBSERV' in c['d']]
print(len(cases),'districts on low ground,',sum(c['turn'] is not None for c in cases),'with a recorded order')
def one(c):
    if c['turn'] is None: return c,None,'no order found'
    d=os.path.dirname(c['f']); q=SC+OUT+'/%s-%s-%s'%(c['tag'].replace(' ','_'),c['city'],c['d']); shutil.rmtree(q,ignore_errors=True); os.makedirs(q)
    for n in os.listdir(d):
        if n!='events.jsonl': os.symlink(d+'/'+n,q+'/'+n)
    with open(q+'/events.jsonl','w') as w:
        for l in open(c['f'],errors='ignore'):
            w.write(l)
            if '"kind":"state"' in l or '"kind": "state"' in l:
                e=json.loads(l)
                if e['turn']==c['turn'] and not e.get('frame'): break
    v='civvis' if 'hotseat' in d else 'science'
    if os.path.exists(d+'/summary.json'): v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
    v=VIC or v
    cmd=['nice','-n','15',B,'--mirror',q,'--turn',str(c['turn']),'--players','6','--victory',v]
    for g in force: cmd+=['--with',g]
    try:
        p=subprocess.run(cmd,capture_output=True,text=True,timeout=300,env=dict(os.environ,HG_DIAG='1')); o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])['orders']
    except Exception as x: return c,None,'failed '+repr(x)[-200:]
    finally: shutil.rmtree(q,ignore_errors=True)
    now=[(x['verb'],x['x'],x['y']) for x in o if x.get('subject')==c['city'] and str(x.get('verb')).startswith('DISTRICT_')]
    return c,now,[l for l in p.stderr.splitlines() if 'HGDIAG' in l]
with ThreadPoolExecutor(1) as ex: R=list(ex.map(one,cases))
S=collections.Counter()
for c,now,diag in R:
    same=[n for n in now or [] if n[0]==c['d']]
    st='no replay' if now is None else('other choice now' if not same else('still low' if (same[0][1],same[0][2])==tuple(c['xy']) else 'moved'))
    S[st]+=1; print(c['tag'],c['name'],c['d'][9:],'t%s'%c['turn'],'band',c['band']+1,'at',c['xy'],'lost',c['lost'],'->',st,same[:1]); 
    if diag and st in('still low','moved'):
        for l in (diag if isinstance(diag,list) else [diag])[:2]: print('       ',l[:420])
    elif st=='no replay': print('       ',diag)
print(S)
