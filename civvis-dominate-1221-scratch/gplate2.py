# gplate.py: in the recorded ladder games, the era of each newly offered Great Person against the world's own recorded era
import json,glob,collections
GP=json.load(open('/Users/civvis/CIVVIS/data/great_people.json')); GE={k.upper():v['era'] for k,v in GP.items()}
N=collections.Counter(); ex=[]; late=[]
for f in glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl'):
    old={}; ge=set()
    for l in open(f,errors='ignore'):
        if '"great_person_offers"' not in l: continue
        try: e=json.loads(l,strict=False)
        except Exception: continue
        we=e.get('world_era'); t=e.get('turn',0)
        if we is None: continue
        ex8=set(x[19:] for x in e.get('great_person_exhausted') or [])
        if we>=7 and ex8-ge: late.append((f.split('/')[-2][-16:],t,we,sorted(ex8-ge),[(k,old.get('GREAT_PERSON_CLASS_'+k,('?',))[0]) for k in ex8-ge]))
        ge|=ex8
        for c,o in (e.get('great_person_offers') or {}).items():
            i=str((o or {}).get('individual'))[24:]; pe=GE.get(i); k=c[19:]
            if c in old and old[c][0]!=i and pe is not None:
                N[(we,pe-we)]+=1
                if pe<we: ex.append((f.split('/')[-2][-16:],t,k,i,'world',we,'person',pe,'prev',old[c]))
            old[c]=(i,we,t)
print(sorted(N.items())); print(len(ex)); print(*ex[:25],sep='\n'); print('exhausted late'); print(*late[:40],sep='\n')

print('total new',sum(N.values()),'past era',len(ex),'of them seen on the turn the world left that era',sum(x[9][1]==x[7] and x[1]-x[9][2]<=2 and x[5]==x[7]+1 for x in ex))
print([x for x in ex if not(x[9][1]==x[7] and x[1]-x[9][2]<=2 and x[5]==x[7]+1)][:10])
