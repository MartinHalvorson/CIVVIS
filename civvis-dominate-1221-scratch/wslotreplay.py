# same decider, logged board v the board with free Wonder slots marked open
import json,os,re,collections,sys
sys.argv=['x','civvis_orders-engfix3','civvis_orders-engfix3','wslot-jobs.json','0']
src=open('abreplay2.py').read().split("for r in {j[0] for j in J}")[0]; exec(src)
J=[tuple(x) for x in json.load(open(S+'wslot-jobs.json'))]
W={'BUILDING_APADANA','BUILDING_GREAT_LIBRARY','BUILDING_HERMITAGE','BUILDING_OXFORD_UNIVERSITY','BUILDING_BOLSHOI_THEATRE','BUILDING_BROADWAY'}
def fix(q):
    L=open(q+'/events.jsonl').read().rstrip('\n').split('\n'); e=json.loads(L[-1]); w={(x['x'],x['y']):x['type'] for c in e['cities'] for x in c.get('wonders') or [] if isinstance(x,dict)}; ids={}
    for u in e['units']:
        p=u.get('great_person') or {}
        if u['kind'] not in('UNIT_GREAT_WRITER','UNIT_GREAT_ARTIST','UNIT_GREAT_MUSICIAN') or not p.get('empty_slots'): continue
        pl=p.get('activation_plots') or []
        if any(a.get('slot_open') for a in pl): continue
        for a in pl:
            if w.get((a['x'],a['y'])) in W: a['slot_open']=True; ids[u['id']]=(a['x'],a['y'],a['distance'],u.get('moves'))
    L[-1]=json.dumps(e); open(q+'/events.jsonl','w').write('\n'.join(L)+'\n'); return ids
def one(j):
    r,t=j; v=str(json.load(open(S+f'logs/{r}/summary.json')).get('victory_target') or 'science').lower(); q=cut(r,t)
    try:
        a=go(A,q,t,v); ids=fix(q); b=go(A,q,t,v)
    except Exception as x: return r,t,'failed',repr(x)[-200:],{}
    finally: shutil.rmtree(q,ignore_errors=True)
    return r,t,[json.loads(x) for x in a],[json.loads(x) for x in b],ids
for r in {j[0] for j in J}: lines(r)
with ThreadPoolExecutor(3) as ex: R=list(ex.map(one,J))
bad=[r for r in R if r[2]=='failed']; C=collections.Counter(); prod=collections.Counter(); ex1=[]
for r,t,a,b,ids in R:
    if a=='failed': continue
    f=lambda o,i:[(x['verb'],tuple(x.get('pos') or (x.get('x'),x.get('y')))) for x in o if x['kind']=='unit' and x.get('subject')==i]
    for i,(x,y,d,m) in ids.items():
        before,after=f(a,i),f(b,i); to=('MOVE_TO',(x,y)) in after
        C['people']+=1; C['walk to the Wonder' if to else 'already there' if d==0 else 'no moves left' if not m else 'other: '+str(after)[:60]]+=1; C['walked there before']+=('MOVE_TO',(x,y)) in before
    pa=collections.Counter(x['verb'] for x in a if x['kind']!='unit' and str(x.get('verb','')).startswith(('BUILDING','DISTRICT','UNIT_','PROJECT'))); pb=collections.Counter(x['verb'] for x in b if x['kind']!='unit' and str(x.get('verb','')).startswith(('BUILDING','DISTRICT','UNIT_','PROJECT')))
    for k in (pa-pb): prod['-'+k]+=1
    for k in (pb-pa): prod['+'+k]+=1
print(next(x for r in R if r[2]!='failed' for x in r[3] if x.get('verb')=='MOVE_TO')); print(len(R),'boards',len(bad),'failed',bad[:2]); print(dict(C)); print('builds changed',prod.most_common(14))
