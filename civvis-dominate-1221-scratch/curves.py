# empire curves: real computer seats (hotseat games) against simulated ones (--trace)
import json,glob,os,re,sys,statistics as st,collections
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); T=(20,30,40,50,60,70,80,90,100)
L=collections.defaultdict(lambda:collections.defaultdict(list))
for run in sys.argv[2].split(','):
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        done=set()
        for l in open(f,errors='ignore'):
            if '"kind":"state"' not in l and '"kind": "state"' not in l: continue
            if not any(('"turn":%d,'%t in l) or ('"turn": %d,'%t in l) or ('"turn":%d}'%t in l) for t in T if t not in done): continue
            e=json.loads(l,strict=False); t=e['turn']
            if e.get('frame') or t not in T or t in done: continue
            done.add(t); C=e.get('cities') or []
            if not C: continue
            y=lambda k:sum(c['yields'].get(k,0) for c in C)
            D=lambda c:[d for d in (c.get('districts') or [])]
            row=dict(cities=len(C),population=sum(c['pop'] for c in C),largest=max(c['pop'] for c in C),food=y('food'),surplus=sum(c.get('food_surplus',0) for c in C),production=y('production'),science=y('science'),culture=y('culture'),gold=y('gold'),faith=y('faith'),housing=sum(c['housing'] for c in C)/len(C),amenity=sum(c['amenities']-c['amenities_needed'] for c in C)/len(C),techs=len(e['techs']) if isinstance(e.get('techs'),list) else e.get('techs'),civics=len(e['civics']) if isinstance(e.get('civics'),list) else e.get('civics'),districts=sum(sum('CITY_CENTER' not in str(d) and 'WONDER' not in str(d) for d in D(c)) for c in C),wonders=sum(len(c.get('wonders') or []) for c in C),units=len(e.get('units') or []))
            for k,v in row.items():
                if isinstance(v,(int,float)): L[k][t].append(v)
S=collections.defaultdict(lambda:collections.defaultdict(list))
for l in open(sys.argv[1]):
    if '"kind":"game"' not in l: continue
    for x in json.loads(l).get('trace') or []:
        if x['turn'] in T and x['cities']:
            for k,v in x.items():
                if isinstance(v,(int,float)) and not isinstance(v,bool): S[k][x['turn']].append(v)
print('live seats',max(len(v) for v in L['cities'].values()),'sim seats',max(len(v) for v in S['cities'].values()))
print('%-12s'%'',*['%13s'%('t%d'%t) for t in T])
for k in ('cities','population','largest','food','surplus','production','science','culture','gold','faith','housing','amenity','techs','civics','districts','wonders','units'):
    print('%-12s'%k,*['%13s'%('%s / %s'%('%.1f'%st.mean(L[k][t]) if L[k].get(t) else '-','%.1f'%st.mean(S[k][t]) if S[k].get(t) else '-')) for t in T])
