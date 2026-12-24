# theo.py EVENTS...: chances for theological combat: our Apostle/Inquisitor-turns that began beside a rival religious unit, its health, and whether we struck
import json,sys,collections,os
hx=lambda a,b:(lambda q,r:max(abs(q),abs(r),abs(q+r)))((a[0]-(a[1]-(a[1]&1))//2)-(b[0]-(b[1]-(b[1]&1))//2),a[1]-b[1])
dist=lambda a,b:min(hx(a,(b[0]+k*74,b[1])) for k in(-1,0,1))
REL={'UNIT_APOSTLE','UNIT_MISSIONARY','UNIT_INQUISITOR','UNIT_GURU'}; FIGHT={'UNIT_APOSTLE','UNIT_INQUISITOR'}
T=collections.Counter(); A=collections.Counter(); res=collections.Counter(); g=0
for f in sys.argv[1:]:
    st=None; seen=set(); K={}; atk={}; chance={}; fate={}; prevr={}
    for l in open(f,errors='ignore'):
        if '"kind":"state"' in l:
            try: st=json.loads(l)
            except: continue
            for u in st['units']: K[u['id']]=u['kind']
            if st.get('frame') or st['turn'] in seen: continue
            t=st['turn']; seen.add(t)
            riv=[(v['kind'],(v['x'],v['y']),v.get('hp',100),r['player']) for r in st['rivals'] for v in (r.get('units') or []) if v.get('kind') in REL]
            for u in st['units']:
                if u['kind'] in FIGHT and (u.get('moves') or 0)>0:
                    n=[v for v in riv if dist((u['x'],u['y']),v[1])==1]
                    if n: b=min(n,key=lambda v:v[2]); chance[t,u['id']]=(u['kind'][5:],u.get('hp',100),b)
        elif '"kind":"strike"' in l and '"unit"' in l:
            e=json.loads(l,strict=False)
            if K.get(e.get('unit')) in REL: atk[e['turn'],e['unit']]='strike'; res[K[e['unit']][5:],'strike',None]+=1
        elif '"order_kind":"unit"' in l and 'ATTACK' in l and ('"order_verified"' in l or '"order_failed"' in l):
            e=json.loads(l,strict=False)
            if K.get(e.get('subject')) in REL and 'RANGE' not in str(e.get('verb')): atk[e['turn'],e['subject']]=e['kind']; res[K[e['subject']][5:],e['kind'],e.get('reason')]+=1
    if chance or atk: g+=1
    for k,(kind,hp,b) in chance.items():
        h='rival at 1-30 hp' if b[2]<=30 else 'rival at 31-60' if b[2]<=60 else 'rival at 61+'
        own='ours 70+' if hp>=70 else 'ours under 70'
        home=k and 0; T[kind,h,own]+=1; A[kind,h,own]+=k in atk
print(g,'seats; orders to strike',dict(res))
for k in sorted(T): print(k,'turns',T[k],'struck',A[k])
