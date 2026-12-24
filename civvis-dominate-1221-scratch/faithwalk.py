# faithwalk.py EVENTS...: what each religious unit did on each turn: spread, fought, healed, walked on, or came back to where it had been
import json,sys,collections,os
hx=lambda a,b:(lambda q,r:max(abs(q),abs(r),abs(q+r)))((a[0]-(a[1]-(a[1]&1))//2)-(b[0]-(b[1]-(b[1]&1))//2),a[1]-b[1])
def dist(a,b,w=74): return min(hx(a,(b[0]+k*w,b[1])) for k in(-1,0,1))
REL={'UNIT_APOSTLE','UNIT_MISSIONARY','UNIT_INQUISITOR','UNIT_GURU'}
for f in sys.argv[1:]:
    S={}; act=collections.defaultdict(set); noop=collections.Counter(); K={}
    for l in open(f,errors='ignore'):
        if '"kind":"state"' in l:
            try: e=json.loads(l)
            except: continue
            if not e.get('frame') and e['turn'] not in S:
                S[e['turn']]={u['id']:(u['x'],u['y'],u.get('hp'),u['kind']) for u in e['units'] if u['kind'] in REL}
                for i,v in S[e['turn']].items(): K[i]=v[3]
        elif '"order_verified"' in l:
            e=json.loads(l); v=str(e.get('verb'))
            if any(w in v for w in('SPREAD','RELIGIOUS_HEAL','ATTACK','CONDEMN','REMOVE_HERESY','LAUNCH_INQ','EVANGELIZE','PROMOTE','GURU')) : act[e.get('subject'),e['turn']].add(v.split(':')[0])
        elif '"move_noop"' in l:
            e=json.loads(l)
            if e.get('unit_kind') in REL: noop[e['unit_kind'],e.get('why')]+=1
    C=collections.Counter(); byk=collections.defaultdict(collections.Counter); shut=collections.Counter()
    for t in sorted(S):
        for i,v in S[t].items():
            n=S.get(t+1,{}).get(i); a=act.get((i,t))
            if a: r=sorted(a)[0]
            elif n is None: r='gone'
            elif n[:2]==v[:2]: r='stood still'
            else:
                back=[u for u in range(t-3,t+1) if S.get(u,{}).get(i) and S[u][i][:2]==n[:2]]
                r='back on a tile of the last 4 turns' if back else 'walked %s'%('1' if dist(v[:2],n[:2])==1 else '2+')
            C[r]+=1; byk[v[3][5:]][r]+=1
            if r.startswith('back'): shut[i]+=1
    print(os.path.basename(os.path.dirname(f))[-28:],sum(C.values()),'unit-turns',dict(C.most_common())); print('   no-op moves',dict(noop)); 
    for k,c in byk.items(): print('  ',k,dict(c.most_common(9)))
