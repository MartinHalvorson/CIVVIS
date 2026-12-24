# score3.py EVENTS...: the seat's total score (as read with the state) against the end-of-turn position before it; prints what is left for Great People
import json,sys,collections,os
WALL={'BUILDING_WALLS','BUILDING_CASTLE','BUILDING_STAR_FORT'}; NOPOP={'CITY_CENTER','NEIGHBORHOOD','AQUEDUCT','SPACEPORT','WONDER','CANAL','DAM'}
UN={'ACROPOLIS','HANSA','LAVRA','STREET_CARNIVAL','ROYAL_NAVY_DOCKYARD','IKANDA','SEOWON','WATER_STREET_CARNIVAL','COTHON','SUGUBA','OBSERVATORY','HIPPODROME','OPPIDUM'}; Q={'BATH','MBANZA','THANH'}
for f in sys.argv[1:]:
    last={}; first={}; civ=None
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l and '"kind": "state"' not in l: continue
        try: s=json.loads(l,strict=False)
        except: continue
        last[s['turn']]=s
        if not s.get('frame'): first.setdefault(s['turn'],s)
    if not last: continue
    if '--all' not in sys.argv:
        if not any(x['type'][9:] in Q for y in last[max(last)]['cities'] for x in y['districts']): continue
    fits=collections.defaultdict(collections.Counter)
    for t in sorted(first):
        if t-1 not in last or 'score' not in first[t]: continue
        s=last[t-1]; c=s['cities']; q=u=0; e=0
        for y in c:
            wn={w if isinstance(w,str) else w.get('type') for w in (y.get('wonders') or [])}; e+=5+y['pop']+len(y['buildings'])+15*len(wn&set(y['buildings']))
            for x in y['districts']:
                k=x['type'][9:]
                if not x.get('complete',True): continue
                if k in Q: q+=1
                elif k in UN: e+=4
                elif k not in NOPOP: e+=2
        b=len(s.get('religion_beliefs') or []) if s.get('founded_religion') else 0
        own=sum(x.get('religion')==s.get('founded_religion') for x in c) if b else 0
        tot=e+3*len(s.get('civics') or [])+2*len(s.get('techs') or [])+(s.get('era_score') or 0)+(5*b+2*((s.get('cities_following_religion') or 0)-own) if b else 0)
        r=first[t]['score']-tot
        for w in(0,2,4): fits[w][(r-w*q)%5==0]+=1 if q else 0
        if t%12==0: print('   t%d q%d rest %d'%(t,q,r),end=' ')
    print('\n',os.path.basename(os.path.dirname(f)),last[max(last)].get('civ') or last[max(last)].get('leader'),{w:dict(v) for w,v in fits.items()})
