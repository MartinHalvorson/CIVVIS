# questeras.py: what city-states asked, by the player's era and the world's, over every recording
import re,collections,glob,json,os,sys
A=collections.defaultdict(collections.Counter); N=0; F=collections.Counter()
fs=glob.glob(os.path.expanduser('~/civvis-civ6-runs/hotseat/single-20261224*/single-*-p*/events.jsonl'))+glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')
for f in fs:
    old={}; first=True
    for l in open(f,errors='ignore'):
        if '"kind":"state"' not in l or '"quests"' not in l: continue
        try: e=json.loads(l,strict=False)
        except Exception: continue
        if first and N<1: print({k:(v if not isinstance(v,(list,dict)) else type(v).__name__) for k,v in e.items() if 'era' in k or 'turn' in k or k in('player','civ')}); 
        N+=1; now={}
        for m in e.get('minors',e.get('city_states',[])) or []:
            for q in m.get('quests') or []: now[(m.get('player',m.get('id')),q.get('type'),q.get('target'))]=1
        for k in now:
            if k not in old and not first: A[(k[1] or '')[6:],e.get('era'),e.get('world_era',e.get('game_era'))][re.sub('UNIT_|DISTRICT_|GREAT_PERSON_CLASS_|TECH_|CIVIC_','',str(k[2]))]+=1
        old=now; first=False
print(len(fs),'recordings',N,'states')
for k in sorted(A,key=str):
    if k[0][:5] in('RECRU','ZONE_','TRAIN'): print(k,sum(A[k].values()),dict(A[k].most_common(30)))
