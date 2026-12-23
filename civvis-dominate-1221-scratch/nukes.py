import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/logs/'
tot=collections.Counter(); games=0; dur=[]; keysR=set()
for f in sorted(glob.glob(S+'*/events.jsonl')):
    prev={}; wars={}; seen=-1; out=[]; last=0; n150=False; decl=collections.Counter()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l); t=e['turn']
        if t==seen: continue
        seen=t; last=t
        for r in e.get('rivals',[]):
            keysR|=set(r)
            k=r.get('player',r.get('id'))
            if r.get('at_war'): wars.setdefault(k,t)
            else: wars.pop(k,None)
        cur={}
        for c in e['cities']:
            cc=[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER']
            cur[c['id']]=(c.get('damage') or 0, bool(cc and cc[0].get('pillaged')),c['name'])
        hit=[v[2] for i,v in cur.items() if v[1] and i in prev and not prev[i][1]]
        if hit:
            info=[]
            for r in e['rivals']:
                k=r.get('player',r.get('id'))
                if k in wars: info.append((r.get('civ') or r.get('name') or k, t-wars[k], len(r.get('cities',[])), r.get('score'), r.get('military')))
            out.append((t,len(hit),info)); tot['strikes_turns']+=1; tot['cities']+=len(hit); tot['at war with %d'%len(info)]+=1; dur+= [i[1] for i in info]
        prev=cur
    if last>=150: games+=1
    if out:
        v=json.load(open(f.replace('events.jsonl','summary.json')))
        print(f.split('/')[-2][-22:],'end t',last,v.get('victory_target'),(v.get('outcome') or {}).get('kind'),(v.get('outcome') or {}).get('won'))
        for o in out: print('   ',o)
print(games,dict(tot)); print('war age at strike',sorted(dur)); print(sorted(keysR))
