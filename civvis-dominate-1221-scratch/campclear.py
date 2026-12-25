# how long camps stand in the hotseat games, and who stands on the plot when one goes
import sys,csv,json,glob,collections,statistics as st
sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist,H
WATER=('COAST','OCEAN')
def go(d,run):
    camps=[]; log={}
    for r in csv.reader(open(d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),tuple(map(int,r[3].split('-')))))
        elif len(r)==7 and r[1].isdigit(): log[int(r[0])]=tuple(map(int,(r[1],r[3],r[4],r[5])))
    units=collections.defaultdict(lambda:collections.defaultdict(list)); cities=collections.defaultdict(dict); seen={}; first={}; W=74; minors=set()
    for i,f in enumerate(sorted(glob.glob(H+run+'/*-p*/events.jsonl'))):
        turn=0
        for l in open(f,errors='ignore'):
            if '"plots"' in l or '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                turn=e.get('turn',turn)
                if isinstance(e.get('plots'),list):
                    for q in e['plots']:
                        xy=(q['x'],q['y'])
                        if q.get('vis'):
                            b='BARBARIAN' in str(q.get('im'))
                            seen.setdefault(xy,[]).append((turn,b,i))
                            if b: first.setdefault((xy,i),turn)
                elif e.get('kind')=='state' and not e.get('frame'):
                    cities[i][turn]=[(c['x'],c['y']) for c in e.get('cities') or []]
                    units[i][turn]=[(u.get('kind') or u.get('type'),u['x'],u['y']) for u in e.get('units') or []]
                    for m in e.get('minors') or []:
                        for c in m.get('cities') or []:
                            if 'x' in c: minors.add((c['x'],c['y']))
    print('==',run,len(camps),'camps; seats',len(units)); out=[]
    for t,p in camps:
        s=[x for x in sorted(seen.get(p,[])) if x[0]>=t]; g=next((u for u,b,i in s if not b),None)
        # who was on or beside the plot
        who=[]
        if g:
            for i in units:
                for u in (g-1,g,g+1):
                    for k,x,y in units[i].get(u,[]):
                        if (x,y)==p: who.append(i)
        n=min([dist(p,c,W) for i in cities for c in cities[i].get(g or max(log),[])] or [99]); cs=min([dist(p,c,W) for c in minors] or [99])
        knew=min([v for (q,i),v in first.items() if q==p and v>=t] or [0])
        out.append((t,g,sorted(set(who)),n,cs,knew)); print('t%d %s known t%s gone %s by %s | major city %d, city-state %d'%(t,p,knew or '-',g,sorted(set(who)) or ('?' if g else ''),n,cs))
    life=[g-t for t,g,*_ in out if g]; print('gone',len(life),'median life',st.median(life),'| by a seat',sum(bool(o[2]) for o in out),'| from first sight to gone, median',st.median([o[1]-o[5] for o in out if o[1] and o[5]]))
    for t in (10,14,20,30,40,60): print('  t%d dark share %.2f standing %d'%(t,log[t][3]/log[t][2],log[t][0]))
for x in sys.argv[1:]: go(*x.split('='))
