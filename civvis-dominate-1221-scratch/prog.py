# real work landed: same item at the head on turns t and t+1, delta progress / city Production at t
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rows=[]; shown=0
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2]; civ=None; prev={}; pt=None
    for line in open(f,errors='replace'):
        if civ is None and ('"kind": "seat"' in line or '"kind":"seat"' in line):
            m=json.loads(line); civ=str(m.get('civ') or m.get('civilization'))[13:]
        if not('"kind": "state"' in line or '"kind":"state"' in line): continue
        e=json.loads(line)
        # last frame of a turn holds the queue the turn ends with, first frame of the next the work landed
        if pt is not None and e['turn']==pt[0]+1:
            for c in e.get('cities') or []:
                a=prev.get(c['id'])
                if a and a.get('producing') and a.get('producing')==c.get('producing') and a.get('production_progress') is not None and c.get('production_progress') is not None:
                    P=(a.get('yields') or {}).get('production'); P2=(c.get('yields') or {}).get('production')
                    d=c['production_progress']-a['production_progress']
                    if P and P2 and abs(P-P2)<.01 and a['production_progress']>=0:
                        q=next((b for b in a.get('buildable') or [] if b['t']==a['producing']),None)
                        rows.append(dict(run=run,civ=civ,turn=pt[0],city=a['name'],item=a['producing'],P=P,d=d,r=d/P,gov=pt[1].get('government'),pol=pt[1].get('policies'),ded=pt[1].get('dedications'),gold=pt[1].get('golden_age'),q=q and (q['c'],q.get('pr'),q['p'])))
        prev={c['id']:c for c in e.get('cities') or []}; pt=(e['turn'],e)
json.dump(rows,open(S+'prog.json','w'))
print(len(rows),rows[:2])
def fit(v):
    r=[]
    for i in range(10,121):
        m=i/40; r.append((sum(abs(x['P']*m-x['d'])<=.6 for x in v),-abs(m-1),m))
    n,_,m=max(r); return m,round(n/len(v),2),len(v)
def show(name,f):
    v=[x for x in rows if f(x)]
    print(f"{name:52}",fit(v) if v else 'none', collections.Counter(round(x['r'],1) for x in v).most_common(5))
D=lambda x:x['item'].startswith('DISTRICT'); U=lambda x:x['item'].startswith('UNIT')
B3=('DISTRICT_ENCAMPMENT','DISTRICT_HOLY_SITE','DISTRICT_THEATER')
show('all buildings',lambda x:x['item'].startswith('BUILDING'))
show('Japan, its three',lambda x:x['civ']=='JAPAN' and x['item'] in B3)
show('Japan, other districts',lambda x:x['civ']=='JAPAN' and D(x) and x['item'] not in B3)
show('Germany districts',lambda x:x['civ']=='GERMANY' and D(x))
show('Nubia districts',lambda x:x['civ']=='NUBIA' and D(x))
mr=lambda x:'MERCHANT' in str(x['gov'])
show('Merchant Republic districts, not Nubia/Japan',lambda x:mr(x) and D(x) and x['civ'] not in('NUBIA','JAPAN'))
show('other governments districts, same',lambda x:not mr(x) and D(x) and x['civ'] not in('NUBIA','JAPAN'))
for c in ('OTTOMAN','MONGOLIA','MACEDON','NUBIA','NORWAY'): show(c+' units',lambda x:x['civ']==c and U(x))
show('other civs units',lambda x:U(x) and x['civ'] not in('OTTOMAN','MONGOLIA','MACEDON','NUBIA','NORWAY'))
show('To Arms units',lambda x:U(x) and 'MILITARY' in str(x['ded']) and x['gold'])
