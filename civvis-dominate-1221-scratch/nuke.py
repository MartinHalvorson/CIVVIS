import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; rows=[]; late=0; rep=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; last=None; dead={}; healed=0; n=0; sci={}; ncity={}; wars=set(); fall=C()
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']; sci[last]=sum((c['yields'] or {}).get('science',0) for c in e['cities']); ncity[last]=len(e['cities'])
        now={c['id'] for c in e['cities'] if c['damage']>=200 and any(d['type']=='DISTRICT_CITY_CENTER' and d['pillaged'] for d in c['districts'])}
        ids={c['id'] for c in e['cities']}
        for i in list(dead):
            if i not in now:
                rep['repaired or healed' if i in ids else 'city gone']+=1; del dead[i]
        for i in now: dead.setdefault(i,last)
        if now and n==0: n=last
        mx=len(now)
        fall[mx]+=1
    for i in dead: rep['still ruined at the end']+=1
    s=json.load(open(f.replace('events.jsonl','summary.json'))); o=s.get('outcome') or {}
    if last and last>=150: late+=1
    if n: rows.append((run,s.get('victory_target'),'first ruin',n,'end',last,'most at once',max(fall),'cities',ncity.get(n-1),'->',ncity[last],'science',round(sci.get(n-1,0)),'->',round(sci[last]),o.get('won'),o.get('victory_type')))
print(len(rows),'games with a ruined city; games past t150:',late); print(rep)
for r in rows: print(r)
