# theo2.py EVENTS...: every order to strike by a religious unit, with both healths before and after
import json,sys,os
REL={'UNIT_APOSTLE','UNIT_MISSIONARY','UNIT_INQUISITOR','UNIT_GURU'}; n=0
for f in sys.argv[1:]:
    st=None; K={}; H=[]; want=[]
    for l in open(f,errors='ignore'):
        if '"kind":"state"' in l:
            try: st=json.loads(l)
            except: continue
            for u in st['units']: K[u['id']]=u['kind']
            H.append((st['turn'],st.get('frame') or 0,{u['id']:(u['kind'][5:9],u['x'],u['y'],u.get('hp'),u.get('moves')) for u in st['units'] if u['kind'] in REL},{v.get('id'):(v['kind'][5:9],v['x'],v['y'],v.get('hp'),r['player'],v.get('religion')) for r in st['rivals'] for v in (r.get('units') or []) if v.get('kind') in REL}))
        elif 'ATTACK' in l and '"kind":"order' not in l and '"unit"' in l and 'RANGE' not in l:
            try: e=json.loads(l)
            except: continue
            if K.get(e.get('unit')) in REL: want.append((e.get('turn'),e['kind'],{k:v for k,v in e.items() if k not in('ctx','run','relay_utc','t')}))
        elif '"order_kind":"unit"' in l and 'ATTACK' in l and 'RANGE' not in l:
            e=json.loads(l)
            if K.get(e.get('subject')) in REL: want.append((e['turn'],e['kind'],{k:e.get(k) for k in('reason','subject','verb','checked_on')}))
    for w in want:
        n+=1
        if n>16: break
        print(os.path.basename(os.path.dirname(f))[-20:],str(w)[:420])
        s=w[2].get('subject') or w[2].get('unit')
        for t,fr,o,r in H:
            if w[0]<=t<=w[0]+1 and s in o:
                a=o[s]; print('     t%d.%d ours %s | beside it %s'%(t,fr,a,[v for v in r.values() if abs(v[1]-a[1])<=1 and abs(v[2]-a[2])<=1]))
