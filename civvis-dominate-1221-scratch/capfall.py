import json,glob,sys
def cube(x,y): q=x-(y-(y&1))//2; return q,y,-q-y
def dist(a,b): A=cube(*a);B=cube(*b); return max(abs(i-j) for i,j in zip(A,B))
MIL=lambda u:(u.get('combat') or 0)>0 and u.get('class') not in('PROMOTION_CLASS_SUPPORT',)
def show(u,c): return f"{u['kind'][5:]}{u['hp']}@{dist((u['x'],u['y']),c)}"
for t in sys.argv[2:]:
    d=glob.glob('logs/*'+t+'Z')[0]; n=int(sys.argv[1]); rows=[]; last=None; who=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if who is None and '"kind": "seat"' in l: who=json.loads(l).get('leader')
        if '"favor_sources"' in l:
            e=json.loads(l)
            if e.get('frame') or e['turn']==last: continue
            last=e['turn']; rows.append(e)
    print('=====',t,who)
    cap=None
    for e in rows:
        for c in e['cities']:
            if c.get('original_capital') and c.get('original_owner')==0: cap=c['id']
    for e in rows[-n:]:
        C=[c for c in e['cities'] if c['id']==cap]
        if not C: print(e['turn'],'capital gone'); continue
        c=C[0]; p=(c['x'],c['y']); r=e['rivals'][0]
        ours=[u for u in e['units'] if MIL(u)]; th=[u for u in r.get('units',[]) if isinstance(u,dict) and MIL(u)]
        near=sorted([u for u in ours if dist((u['x'],u['y']),p)<=4],key=lambda u:dist((u['x'],u['y']),p)); tn=sorted([u for u in th if dist((u['x'],u['y']),p)<=6],key=lambda u:dist((u['x'],u['y']),p))
        print(e['turn'],r['diplomatic_state'][12:],'war' if r['at_war'] else '-',f"mil {e.get('military','?')} v {r['military']} techs {len(e['techs'])} v {r['techs']} | hp {c['max_damage']-c['damage']}/{c['max_damage']} wall {c['max_wall_damage']-c['wall_damage']}/{c['max_wall_damage']} def {c['defense']} making {str(c.get('producing'))[:22]} gold {int(e.get('gold') or 0)}",'| ours',len(ours),[show(u,p) for u in near][:7],'| theirs',len(th),[show(u,p) for u in tn][:9])
