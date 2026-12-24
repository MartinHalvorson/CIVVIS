import json,glob,collections,re
D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
R=collections.defaultdict(collections.Counter); ex={}; out=collections.Counter()
for f in sorted(glob.glob(D+'*/events.jsonl')):
    last={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); last[e['turn']]=e
    for t,e in last.items():
        tr=[r for r in e.get('resolutions') or [] if r['type']=='WC_RES_TRADE_TREATY']
        us=bool(tr) and tr[0]['option']==1 and tr[0]['target']=='0'
        for c in e['cities']:
            inc=c.get('incoming_routes') or {}
            n=inc.get('foreign') if isinstance(inc,dict) else None
            if not n: continue
            g=(c['yield_sources'] or {}).get('gold','')
            m=re.search(r'\+([\d.]+) from Incoming Trade Routes',g); paid=float(m.group(1)) if m else 0
            key='policy A on us' if us else 'A on another' if tr and tr[0]['option']==1 else 'option B' if tr else 'none'
            R[key][(n,paid)]+=1; ex.setdefault((key,n,paid),(f.split('/')[-2][-17:],t,c['name'],json.dumps(inc)[:200],g.replace('\n',' | ')[:160]))
for k,v in R.items(): print(k,sorted(v.items(),key=lambda x:-x[1])[:14])
for k,v in list(ex.items())[:12]: print(k,v)
