# Which plots could still take a camp, with and without a memory of cleared camps?
import sys,os,csv,json,glob,collections; sys.path.insert(0,'/Users/civvis/civvis-dominate-1221-scratch')
from camps import dist,H
WATER=('COAST','OCEAN')
def run(d,run):
    camps=[]
    for r in csv.reader(open(d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),tuple(map(int,r[3].split('-')))))
    nov={int(r[0]):(int(r[1]),int(r[5])) for r in csv.reader(open(d+'/Barbarians.csv'),skipinitialspace=True) if len(r)==7 and r[1].isdigit()}
    seats=[]; allT={}
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        ev=[]; turn=0
        for l in open(f,errors='ignore'):
            if '"plots"' in l or '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                turn=e.get('turn',turn)
                if isinstance(e.get('plots'),list): ev.append((turn,'P',e['plots']))
                elif e.get('kind')=='state' and not e.get('frame'): ev.append((turn,'C',[(c['x'],c['y']) for c in e.get('cities') or []]+[(c['x'],c['y']) for rv in e.get('rivals') or [] for c in (rv.get('cities') or []) if isinstance(c,dict) and 'x' in c]))
        seats.append(ev)
        for _,k,p in ev:
            if k=='P':
                for q in p:
                    if q.get('t'): allT[q['x'],q['y']]=q
    W=max(k[0] for k in allT)+1; ptr=[0]*len(seats); vis=[{} for _ in seats]; camp={}; cities=set()
    print(d.split('/')[-1],'turn | standing by log | land no seat sees (log) | plots legal without memory | with memory of cleared camps')
    for t in range(1,max(nov)+1):
        for i,ev in enumerate(seats):
            while ptr[i]<len(ev) and ev[ptr[i]][0]<=t:
                _,k,p=ev[ptr[i]]; ptr[i]+=1
                if k=='C': cities|=set(p)
                else:
                    for q in p:
                        xy=(q['x'],q['y'])
                        if 'vis' in q: vis[i][xy]=q['vis']
                        if q.get('vis') and 'im' in q or q.get('vis'): camp[xy]=(t,'BARBARIAN' in str(q.get('im')))
        if t in(15,20,26,30,35,40,50,60,70,80,90,100,107,113,120):
            ever=[p for u,p in camps if u<=t]; gone={p for p in ever if camp.get(p,(0,True))[1] is False and camp[p][0]>=[u for u,q in camps if q==p][0]}
            alive=[p for p in ever if p not in gone]
            land=[xy for xy,q in allT.items() if not any(w in q['t'] for w in WATER) and 'MOUNTAIN' not in q['t'] and not str(q.get('f')).startswith('FEATURE_ICE') and not any(v.get(xy) for v in vis) and str(q.get('o','-1')) in('-1','None') or 0]
            land=[xy for xy in land if all(dist(xy,c,W)>=4 for c in cities)]
            a=[xy for xy in land if all(dist(xy,c,W)>=7 for c in alive)]; b=[xy for xy in a if all(dist(xy,c,W)>=7 for c in ever)]
            print('  t%d | %d (mine %d) | %d (mine %d) | %d | %d'%(t,nov[t][0],len(alive),nov[t][1],len(land),len(a),len(b)))
if __name__=='__main__':
    for x in sys.argv[1:]: run(*x.split('='))
