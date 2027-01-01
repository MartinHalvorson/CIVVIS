"""late2.py ROWS...: what a league Science/free seat owns at each mark and what it adds late. Counts only, no win rate."""
import json,sys,collections
dec=lambda x:(x-10000)/10 if x>=9000 else x
R=[]; ends=[]
seen=set()
for f in sys.argv[1:]:
    for l in open(f):
        r=json.loads(l)
        if r.get('kind')!='game': continue
        if r['seed'] not in seen: seen.add(r['seed']); ends.append(r['turn'])
        if r.get('player_target') in('science','civvis') and r.get('project_turns'): R.append(r)
ends.sort(); n=len(ends); print('tables',n,'end turn p10/50/90',ends[n//10],ends[n//2],ends[9*n//10],'seats',len(R))
keys=collections.Counter(k.split(':')[0]+':'+(k.split(':')[1] if ':' in k else '') for r in R for k in r['project_turns'])
print(sorted({k for k in keys if k.startswith('am') and not k.endswith(':n')})[:80])
T=sorted({int(k[2:].split(':')[0]) for k in keys if k.startswith('am') and k[2:].split(':')[0].isdigit()}); print('marks',T)
names={k.split(':',2)[2] for r in R[:300] for k in r['project_turns'] if k.startswith('am') and ':n:' in k}
tab=[]
for m in names:
    v=[sum(dec(r['project_turns'].get(f'am{t}:n:{m}',0)) for r in R)/len(R) for t in T]
    tab.append((v[-1]-v[T.index(100)] if 100 in T else v[-1],m,v))
for d,m,v in sorted(tab,reverse=True)[:60]: print(f'{m:26s}',' '.join(f'{x:6.2f}' for x in v),f'  late +{d:.2f}')
