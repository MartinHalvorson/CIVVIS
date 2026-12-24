import json,glob,collections,re,subprocess
G=json.loads(subprocess.run(['git','-C','/Users/civvis/CIVVIS','show','origin/main:data/governments.json'],capture_output=True,text=True).stdout)
def model(g):
    s=(G.get(g) or {}).get('slots') or {}
    return tuple(s.get(k,0) for k in ('military','economic','diplomatic','wildcard'))
R=collections.defaultdict(collections.Counter); ex={}
for f in glob.glob('logs/*/events.jsonl'):
    civ=None; lead=None; gov={}; wond={}; rb={}
    for l in open(f,errors='replace'):
        if civ is None:
            m=re.search(r'"(?:leader|leader_type|our_leader|civ)": "(CIVILIZATION_[A-Z_]+)"',l); civ=m.group(1)[13:] if m else None
        if lead is None:
            m=re.search(r'"(LEADER_[A-Z_]+)"',l); lead=m.group(1)[7:] if m and civ else None
        if '"favor_sources"' in l:
            e=json.loads(l); gov[e['turn']]=(e.get('government') or '').replace('GOVERNMENT_','').lower(); wond[e['turn']]=sorted(w if isinstance(w,str) else str(w.get('type')) for c in e['cities'] for w in (c.get('wonders') or []))
        elif '"policy_deck_readback"' in l:
            e=json.loads(l); s=e.get('slots') or []
            if s and all('slot_type' in x for x in s): rb[e['turn']]=collections.Counter(x['slot_type'][5:].lower() for x in s)
    for t,c in rb.items():
        g=gov.get(t) or gov.get(t-1)
        if not g: continue
        h=tuple(c.get(k,0) for k in ('military','economic','diplomatic','wildcard')); d=tuple(a-b for a,b in zip(h,model(g)))
        w=[x for x in wond.get(t,wond.get(t-1,[])) if any(q in x for q in ('ALHAMBRA','POTALA','FORBIDDEN','BIG_BEN'))]
        R[(civ,g,d,tuple(w))][f.split('/')[1][11:]]+=1
for k,v in sorted(R.items(),key=lambda x:(x[0][2]==(0,0,0,0),str(x[0]))):
    if k[2]!=(0,0,0,0): print(k,sum(v.values()),list(v)[:2])
print('agree',sum(sum(v.values()) for k,v in R.items() if k[2]==(0,0,0,0)),'civs',len({k[0] for k in R}))
