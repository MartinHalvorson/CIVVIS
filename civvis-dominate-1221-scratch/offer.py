import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
off=C(); by=collections.defaultdict(C); made=C(); center=C(); ex=[]; outer=C(); prev=C(); again=C()
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2][11:]; last=None; since={}; pb={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn']==last: continue
        last=e['turn']
        for c in e['cities']:
            cc=[d for d in c['districts'] if d['type']=='DISTRICT_CITY_CENTER']
            if not(cc and cc[0]['pillaged']): since.pop(c['id'],None); continue
            k=(c['id']); n=len(c['pillaged_buildings'] or [])+sum(d['pillaged'] for d in c['districts'])
            if k in since and n>pb[k]: again['struck again?']+=1
            since.setdefault(k,last); pb[k]=n; age=last-since[k]
            names={b['t'] for b in (c['buildable'] or [])}; pil=set(c['pillaged_buildings'] or []); pd={d['type'] for d in c['districts'] if d['pillaged']}
            b=min(age//10*10,60)
            by[b]['turns']+=1; by[b]['offers City Center']+=('DISTRICT_CITY_CENTER' in names); by[b]['offers a pillaged building']+=bool(names&pil); by[b]['offers a pillaged district']+=bool(names&pd); by[b]['offers wall repair']+=('PROJECT_REPAIR_OUTER_DEFENSES' in names); by[b]['making nothing']+=(c.get('producing') is None); by[b]['makes a repair']+=(c.get('producing') in pil|pd|{'PROJECT_REPAIR_OUTER_DEFENSES'})
            for x in names&(pil|pd): off[x]+=1
            if age>=30 and len(ex)<3: ex.append((run,last,c['name'],age,sorted(names)[:30],sorted(pil)))
print(dict(again)); 
for b,v in sorted(by.items()): print('turns since',b,{k:(n if k=='turns' else f"{n/v['turns']:.0%}") for k,n in v.items()})
print(off.most_common(15)); [print(x) for x in ex]
