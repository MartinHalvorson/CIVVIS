# score4.py KIND EVENTS...: the leftover score around each change in the number of finished districts of KIND (counted as 0)
import json,sys,collections,os
NOPOP={'CITY_CENTER','NEIGHBORHOOD','AQUEDUCT','SPACEPORT','WONDER','CANAL','DAM'}
UN={'ACROPOLIS','HANSA','LAVRA','STREET_CARNIVAL','ROYAL_NAVY_DOCKYARD','IKANDA','SEOWON','WATER_STREET_CARNIVAL','COTHON','SUGUBA','OBSERVATORY','HIPPODROME','OPPIDUM'}
Q=sys.argv[1]; tot=collections.Counter(); per=collections.defaultdict(collections.Counter)
for f in sys.argv[2:]:
    last={}; first={}
    for l in open(f,errors='ignore'):
        if '"kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: s=json.loads(l,strict=False)
        except: continue
        last[s['turn']]=s
        if not s.get('frame'): first.setdefault(s['turn'],s)
    S={}
    for t in sorted(first):
        if t-1 not in last or 'score' not in first[t]: continue
        s=last[t-1]; c=s['cities']; e=0; n=0
        for y in c:
            b_=y.get('buildings') or []; wn={w if isinstance(w,str) else w.get('type') for w in (y.get('wonders') or [])}&set(b_); e+=5+y['pop']+len(b_)+15*len(wn)
            for x in y.get('districts') or []:
                k=x['type'][9:]
                if x.get('complete',True):
                    n+=k==Q; e+=0 if k in NOPOP or k==Q else 4 if k in UN else 2
        b=len(s.get('religion_beliefs') or []) if s.get('founded_religion') else 0; own=sum(x.get('religion')==s.get('founded_religion') for x in c) if b else 0
        S[t]=(first[t]['score']-e-3*len(s.get('civics') or [])-2*len(s.get('techs') or [])-(s.get('era_score') or 0)-5*b-(2*((s.get('cities_following_religion') or 0)-own) if b else 0),n)
    if not any(n for _,n in S.values()): continue
    pv=None; row=[]
    for t,(r,n) in S.items():
        if (r,n)!=pv: row.append('t%d:%d/%d'%(t,r,n))
        pv=(r,n)
        if n: per[n][r%5]+=1
    print(os.path.basename(os.path.dirname(f)),'leftover/count',' '.join(row)[:700])
print({n:dict(c) for n,c in sorted(per.items())})
