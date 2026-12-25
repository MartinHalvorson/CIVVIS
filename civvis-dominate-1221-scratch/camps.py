import sys,os,csv,json,glob,collections
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
def dist(a,b,W=None):
    def cube(p): q=p[0]-(p[1]-(p[1]&1))//2; r=p[1]; return q,r
    best=99
    for dx in ((0,) if not W else (0,W,-W)):
        (q1,r1),(q2,r2)=cube(a),cube((b[0]+dx,b[1])); best=min(best,(abs(q1-q2)+abs(r1-r2)+abs(q1+r1-q2-r2))//2)
    return best
for x in (sys.argv[1:] if __name__=="__main__" else []):
    d,run=x.split('='); camps=[]; stand={}
    for r in csv.reader(open(d+'/Barbarians.csv'),skipinitialspace=True):
        if len(r)==4 and '-' in r[3]: camps.append((int(r[0]),tuple(map(int,r[3].split('-'))),r[1].replace('LOC_BARBARIAN_','')))
        elif len(r)==7 and r[1].isdigit(): stand[int(r[0])]=int(r[1])
    cities={}; T={}; W=0
    for f in glob.glob(H+run+'/*-p*/events.jsonl'):
        for l in open(f,errors='ignore'):
            if '"plots"' in l or '"kind":"state"' in l:
                try: e=json.loads(l,strict=False)
                except Exception: continue
                if isinstance(e.get('plots'),list):
                    for p in e['plots']:
                        if p.get('t'): T[p['x'],p['y']]=p
                if e.get('kind')=='state':
                    for c in e.get('cities') or []: cities.setdefault((c['x'],c['y']),e['turn'])
                    for rv in e.get('rivals') or []:
                        for c in rv.get('cities') or []:
                            if isinstance(c,dict) and 'x' in c: cities.setdefault((c['x'],c['y']),e['turn'])
    W=max(k[0] for k in T)+1; print(d.split('/')[-1],'map width',W,'height',max(k[1] for k in T)+1,'camps',len(camps),'cities known',len(cities))
    for i,(t,p,n) in enumerate(camps):
        near=sorted((dist(p,q,W),u) for u,q,_ in camps[:i]); ct=sorted((dist(p,c,W),ft) for c,ft in cities.items() if ft<=t+1)
        tl=T.get(p,{}); print('  t%d %s %-11s nearest earlier camp %s nearest city %s | %s %s'%(t,p,n,near[0] if near else '',ct[0] if ct else '',str(tl.get('t'))[8:],tl.get('f')))
