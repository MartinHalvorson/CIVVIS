import json,glob,re,subprocess,collections
from multiprocessing.pool import ThreadPool
S='/Users/civvis/civvis-dominate-1221-scratch/'; R=[]
for f in sorted(glob.glob(S+'logs/*/summary.json')):
    t=open(f).read(); r=f.split('/')[-2]
    L='NUBIA' if 'LEADER_AMANITORE' in t else 'KHMER' if 'LEADER_JAYAVARMAN' in t else 'MAYA' if '132436' in r else None
    if L: R+= [(r,L,t) for t in range(15,215,3)]
FAM={'seowon':'campus','observatory':'campus','lavra':'holy_site','bath':'aqueduct','royal_navy_dockyard':'harbor','cothon':'harbor','suguba':'commercial_hub','hansa':'industrial_zone','oppidum':'industrial_zone','acropolis':'theater_square','prasat':'holy_site'}
RES=json.load(open('/Users/civvis/CIVVIS/data/resources.json'))
def run(j):
    r,L,t=j; p=subprocess.run(['nice','-n','12',S+'civvis_orders-modeled4','--mirror',S+'logs/'+r,'--turn',str(t),'--players','6','--victory','science','--dump-mirror'],capture_output=True,text=True)
    try: d=json.loads(p.stdout)
    except Exception: return []
    if d.get('turn')!=t: return []
    P={(q['x'],q['y']):q for q in d['plots']}; W=d['width']; C={(c['x'],c['y']) for c in d['cities']}
    out=[]
    for (x,y),q in P.items():
        im=q['im']
        if not q['own'] or not q.get('hy') or q['p'] or im not in('farm','mine','nubian_pyramid'): continue
        o=[(x-1,y),(x+1,y)]+[(x+dx+(y%2),y+dy) for dy in(-1,1) for dx in(-1,0)]; o=[(a%W,b) for a,b in o]
        n=collections.Counter(FAM.get(P[k]['d'],P[k]['d']) for k in o if k in P and P[k].get('d')); n['centre']=sum(k in C for k in o)
        kind=(RES.get(q['r']) or {}).get('type') or (RES.get(q['r']) or {}).get('class')
        w=collections.Counter()
        if L=='NUBIA' and im=='mine':
            if kind=='strategic': w['production']+=1
            elif kind in('luxury','bonus'): w['gold']+=2
        if L=='NUBIA' and im=='nubian_pyramid':
            w['science']+=n['campus']; w['food']+=n['centre']; w['gold']+=n['commercial_hub']+n['harbor']; w['faith']+=n['holy_site']; w['production']+=n['industrial_zone']; w['culture']+=n['theater_square']
        if L=='KHMER' and im=='farm': w['food']+=2*(n['aqueduct']>0); w['faith']+=1*(n['holy_site']>0)
        if L=='MAYA' and im=='farm': w['gold']+=1; w['production']+=n['campus']
        D={k:round(q['hy'].get(k,0)-q['ty'].get(k,0),2) for k in('food','production','gold','science','culture','faith')}
        out.append((L,im,r,t,x,y,q['f'],D,dict(w),dict(n)))
    return out
with ThreadPool(6) as pool: A=[o for x in pool.imap_unordered(run,R) for o in x]
json.dump(A,open(S+'fourlands4.json','w')); print(len(A))
T=collections.defaultdict(collections.Counter)
for L,im,r,t,x,y,f,D,w,n in A:
    for k in D: T[(L,im,k)][(w.get(k,0),D[k])]+=1
for k in sorted(T):
    if any(a or b for a,b in T[k]): print(k,'(rule says, game pays extra): tiles',sorted(T[k].items(),key=lambda z:-z[1])[:9])
