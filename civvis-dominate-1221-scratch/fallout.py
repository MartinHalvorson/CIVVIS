import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/logs/'
def dist(a,b,w):
    def cube(x,y): q=x-(y-(y&1))//2; return q,y
    best=99
    for s in (0,w,-w):
        q1,r1=cube(*a); q2,r2=cube(b[0]+s,b[1]); dq=q1-q2; dr=r1-r2; best=min(best,max(abs(dq),abs(dr),abs(dq+dr)))
    return best
C=collections.Counter(); loss=collections.Counter(); inzone=collections.Counter(); died=collections.Counter(); kinds=collections.Counter(); base=collections.Counter()
for f in sorted(glob.glob(S+'*/events.jsonl')):
    seen=-1; prevc={}; prevu={}; zones=[]; fire=set(); g=collections.Counter()
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l or '"kind":"combat"' in l:
            try: e=json.loads(l)
            except Exception: continue
            for s in ('attacker','defender'):
                d=e.get(s) or {}
                if d.get('player')==0: fire.add(d.get('id'))
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t; w=0
        for u in e['units']:
            p=prevu.get(u['id'])
            if not p or u['id'] in fire: continue
            stood=(p['x'],p['y']); hot=[z for z in zones if z[1]<t<=z[1]+10 and dist(stood,z[0],w)<=1]
            hp=lambda v: v.get('hp',100-(v.get('damage') or 0)); d=hp(p)-hp(u)
            if hot and (u['x'],u['y'])==stood:
                inzone['stood still']+=1; loss['50' if d==50 else 'other loss' if d>0 else 'none']+=1; kinds[(u.get('kind') or u.get('type'),d)]+=1
        ids={u['id'] for u in e['units']}
        for i,p in prevu.items():
            if i in ids: continue
            hot=[z for z in zones if z[1]<t<=z[1]+10 and dist((p['x'],p['y']),z[0],w)<=1]
            if hot: died['gone, last seen in the zone']+=1; hp=p.get('hp',100-(p.get('damage') or 0)); died['gone with 50 or less']+=hp<=50
        for c in e['cities']:
            cc=[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER']; pil=bool(cc and cc[0].get('pillaged'))
            if pil and c['id'] in prevc and not prevc[c['id']]: zones.append(((c['x'],c['y']),t)); C['strikes']+=1
            prevc[c['id']]=pil
        prevu={u['id']:u for u in e['units']}; fire=set()
print(dict(C),dict(inzone),dict(loss),dict(died)); print(kinds.most_common(25))
