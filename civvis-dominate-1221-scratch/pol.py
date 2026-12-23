import json,sys,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
CARD=dict(horses='EQUESTRIAN',iron='EQUESTRIAN',niter='DRILL',coal='DRILL',aluminum='RESOURCE_MAN',oil='RESOURCE_MAN')
s=next(iter(y.load_states(S+'logs/'+rank['VICTORIA_ALT'][1]).values())); print([k for k in s if 'polic' in k or 'gover' in k])
C=collections.Counter(); ex={}
import concurrent.futures as cf
def one(a):
    w,t,run=a
    try: return a,y.dump_mirror(S+'civvis_orders-ten',run,t)
    except Exception: return a,None
jobs=[]; ST={}
for w in rank:
    run=S+'logs/'+rank[w][1]; ST[w]=y.load_states(run)
    for t in sorted(ST[w])[::4]:
        if t<60: continue
        pol=json.dumps(ST[w][t].get('policies') or ST[w][t].get('government') or '')
        if any(c in pol for c in set(CARD.values())): jobs.append((w,t,run))
print(len(jobs),'turns with a card')
with cf.ThreadPoolExecutor(5) as p:
    for (w,t,run),d in p.map(one,jobs):
        if not d: continue
        pol=json.dumps(ST[w][t].get('policies') or ''); D={(q['x'],q['y']) for c in ST[w][t]['cities'] for q in c.get('districts') or [] if q['type'] not in('DISTRICT_CITY_CENTER','DISTRICT_WONDER')}
        for k,c in CARD.items():
            if c not in pol: continue
            n=sum(1 for q in d['plots'] if q['r']==k and q['own'] and not q['p'] and (q['x'],q['y']) in D)
            v=(d['strategic_income_host_minus_model'] or {}).get(k,0)
            C[('district sources',n,'host-ours',v)]+=1
            if n: ex.setdefault((w,k,n,v),t)
for k,v in sorted(C.items()): print(v,*k)
print(ex)
