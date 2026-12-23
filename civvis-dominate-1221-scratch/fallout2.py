import json,glob,collections
exec(open('/private/tmp/claude-501/s/925671207554/scratchpad/fallout.py').read().split('C=collections')[0])
gone=collections.Counter(); lostk=collections.Counter(); ex=[]; pergame=collections.Counter(); cost=collections.Counter(); firsthp=collections.Counter()
for f in sorted(glob.glob(S+'*/events.jsonl')):
    seen=-1; prevc={}; prevu={}; zones=[]; hist={}; lost={}; pend=[]
    for l in open(f,errors='replace'):
        if '"unit_lost"' in l:
            e=json.loads(l); lost[e.get('unit') or e.get('id')]=e; continue
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t; ids={u['id'] for u in e['units']}
        for i,p in prevu.items():
            if i in ids: continue
            hot=[z for z in zones if z[1]<=t<=z[1]+20 and dist((p['x'],p['y']),z[0],0)<=1]
            if hot and p['hp']<=50:
                gone[p['kind']]+=1; pergame[f.split('/')[-2][-22:]]+=1
                h=hist[i]; firsthp[tuple(x[3] for x in h[-3:])]+=1
                pend.append((i,t,p['kind'],h[-4:]))
        for c in e['cities']:
            cc=[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER']; pil=bool(cc and cc[0].get('pillaged'))
            if pil and c['id'] in prevc and not prevc[c['id']]: zones.append(((c['x'],c['y']),t))
            prevc[c['id']]=pil
        prevu={u['id']:u for u in e['units']}
        for u in e['units']: hist.setdefault(u['id'],[]).append((t,u['x'],u['y'],u['hp']))
    for i,t,k,h in pend:
        r=lost.get(i); lostk[(r or {}).get('cause') or (r or {}).get('reason') or ('killer '+str((r or {}).get('killer')) if r else 'no record')]+=1
        if len(ex)<12: ex.append((f[-60:-14],k,h,{a:b for a,b in (r or {}).items() if a not in('run','utc','t','ctx')}))
print(gone.most_common(20)); print(firsthp.most_common(12)); print(lostk.most_common(8)); print(dict(pergame)); [print(*x) for x in ex]
