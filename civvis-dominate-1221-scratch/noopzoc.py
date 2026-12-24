# noopzoc.py EVENTS...: each "unknown" no-op move: what stood next to the unit, had it already moved, and what it did next
import json,sys,collections,os
hx=lambda a,b:(lambda q,r:max(abs(q),abs(r),abs(q+r)))((a[0]-(a[1]-(a[1]&1))//2)-(b[0]-(b[1]-(b[1]&1))//2),a[1]-b[1])
dist=lambda a,b:min(hx(a,(b[0]+k*74,b[1])) for k in(-1,0,1))
REL={'UNIT_APOSTLE','UNIT_MISSIONARY','UNIT_INQUISITOR','UNIT_GURU'}; C=collections.Counter(); ex=[]
for f in sys.argv[1:]:
    st=None
    for l in open(f,errors='ignore'):
        if '"kind":"state"' in l:
            try: st=json.loads(l)
            except: pass
        elif '"kind":"move_noop"' in l and '"why":"unknown"' in l and st:
            e=json.loads(l); at=tuple(e['from']); k=e['unit_kind']; me=[u for u in st['units'] if u['id']==e['unit']]
            war={r['player'] for r in st['rivals'] if r.get('at_war')}; near=[]
            for r in st['rivals']:
                for v in r.get('units') or []:
                    if dist(at,(v['x'],v['y']))==1: near.append((v.get('kind','?')[5:],'war' if r['player'] in war else 'peace',v.get('religion')))
            rel=any('UNIT_'+n[0] in REL for n in near); mil=any(n[1]=='war' and 'UNIT_'+n[0] not in REL for n in near)
            mx=me[0].get('max_moves') if me else None
            C['religious unit' if k in REL else 'other unit','rival religious unit beside it' if rel else 'enemy soldier beside it' if mil else 'nothing seen beside it','moved already' if mx and e['moves']<mx else 'fresh','next: arrives turn %s'%((e.get('native') or {}).get('path_last_turn'))]+=1
            if len(ex)<4 and k in REL and not rel: ex.append((os.path.basename(os.path.dirname(f))[-3:],e['turn'],k,at,e['want'],e['moves'],near))
for k,n in C.most_common(20): print(n,k)
print(ex)
