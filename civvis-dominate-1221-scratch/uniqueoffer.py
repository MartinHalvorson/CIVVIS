import json,subprocess,collections,re,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
U={n for n,v in json.load(open('/Users/civvis/CIVVIS/data/improvements.json')).items() if v.get('unique_to')}
W=('MENELIK','GITARJA','PACHACUTI','WILHELMINA','QIN','PHILIP','LAUTARO','LAURIER','AMANITORE','NADER','ROBERT','CHANDRA','ALEXANDER')
for f in sorted(glob.glob(S+'logs/*/summary.json')):
    m=re.search(r'LEADER_([A-Z_]+)',open(f).read()); r=f.split('/')[-2]
    if not m or not m.group(1).startswith(W): continue
    out=[]
    for t in (50,80,110,140,170,200):
        p=subprocess.run(['nice','-n','10',S+'civvis_orders-unique','--mirror',S+'logs/'+r,'--turn',str(t),'--players','6','--victory','science','--explain-builders','--builder-strategy','science'],capture_output=True,text=True)
        try: d=json.loads(p.stdout)
        except Exception: continue
        if d['turn']!=t: continue
        if not d['builders']: out.append((t,'no builder')); continue
        best={}
        for j in d['builders'][0]['jobs']:
            q=tuple(j['position']); best.setdefault(q,[]).append((round(j['total_improvement_value'],1),j['improvement']))
        c=collections.Counter(); top=collections.Counter()
        for q,L in best.items():
            L.sort(reverse=True)
            for v,i in L:
                if i in U and i not in('qhapaq_nan',): c[i]+=1; top[i]+=(L[0][1]==i and v>0)
        out.append((t,{i:f'{top[i]} best of {c[i]} sites' for i in c}))
    print(r[11:],m.group(1),out)
