import json,glob,collections,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
q=[]; mk=C(); first=[]; loss=[]; fate=C(); seen=set(); builds=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; last=None; since={}; off={}
    for l in open(f,errors='replace'):
        if 'CITY_CENTER' in l and '"kind": "build' in l: builds[l[:160]]+=1
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']; ids={c['id'] for c in e['cities']}
        for i in list(since):
            if i not in ids: loss.append((last-since[i],i in off)); fate['lost after an offer' if i in off else 'lost before any offer']+=1; del since[i]
        for c in e['cities']:
            cc=[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER']
            if not(cc and cc[0]['pillaged']): continue
            since.setdefault(c['id'],last)
            o=[b for b in (c['buildable'] or []) if b['t']=='DISTRICT_CITY_CENTER']
            if o:
                if c['id'] not in off: first.append(last-since[c['id']]); off[c['id']]=last
                q.append((o[0]['c'],o[0].get('p'),o[0].get('pr'),round(c['production'],1))); mk[c.get('producing')]+=1
    for i in since: fate['stood at the end, offered' if i in off else 'stood at the end, never offered']+=1
print('offers',len(q),'cost',C(x[0] for x in q).most_common(5),'turns',C(x[1] for x in q).most_common(8),'progress',C(x[2] for x in q).most_common(4),'median production',st.median(x[3] for x in q))
print('making meanwhile',mk.most_common(14)); print('first offer, turns after the strike',sorted(first)); print('lost, turns after the strike',sorted(x[0] for x in loss)); print(fate); print(list(builds)[:3])
