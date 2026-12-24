# tilegap.py BIN STEP: our own tile pay against the host's, over every logged game
import json,glob,re,subprocess,collections,sys
from multiprocessing.pool import ThreadPool
S='/Users/civvis/civvis-dominate-1221-scratch/'; BIN,STEP=sys.argv[1],int(sys.argv[2])
J=[]
for f in sorted(glob.glob(S+'logs/*/summary.json')):
    m=re.search(r'LEADER_([A-Z_]+)',open(f).read()); r=f.split('/')[-2]; L=m.group(1) if m else '?'
    for t in range(20,240,STEP): J.append((r,L,t))
def run(j):
    r,L,t=j; p=subprocess.run(['nice','-n','12',S+BIN,'--mirror',S+'logs/'+r,'--turn',str(t),'--players','6','--victory','science','--dump-mirror'],capture_output=True,text=True)
    try: d=json.loads(p.stdout)
    except Exception: return None
    if d.get('turn')!=t: return None
    P={(q['x'],q['y']):q for q in d['plots']}; W=d['width']; out=[]; n=0
    for q in P.values():
        h,m=q.get('hy'),q.get('ty')
        if not h or not m or q.get('d') or q.get('wo'): continue
        n+=1
        D={k:round(h.get(k,0)-m.get(k,0),2) for k in('food','production','gold','science','culture','faith')}
        D={k:v for k,v in D.items() if abs(v)>.01}
        if D:
            x,y=q['x'],q['y']; o=[(x-1,y),(x+1,y)]+[(x+dx+(y%2),y+dy) for dy in(-1,1) for dx in(-1,0)]
            nb=sorted({str(P[(a%W,b)].get('d') or P[(a%W,b)].get('wo') or P[(a%W,b)].get('im')) for a,b in o if (a%W,b) in P}-{'None'})
            out.append((r,L,t,x,y,q['t'],q['f'],q['r'],q['im'],q['p'],q.get('own'),q.get('h'),nb,D))
    return n,out
with ThreadPool(5) as pool: R=[x for x in pool.imap_unordered(run,J) if x]
print('boards',len(R),'tiles read',sum(n for n,_ in R),'with a gap',sum(len(o) for _,o in R))
json.dump([o for _,o in R for o in o],open(S+'tilegap4.json','w'))
