import json,glob,collections,re
D='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for f in sorted(glob.glob(D+'*/events.jsonl')):
    last={}; T=collections.Counter(); lead=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); last[e['turn']]=e
        elif lead is None and 'LEADER_' in l: lead=re.search(r'LEADER_[A-Z_]+',l).group(0)
    span=[]
    for t,e in last.items():
        tr=[r for r in e.get('resolutions') or [] if r['type']=='WC_RES_TRADE_TREATY']
        us=bool(tr) and tr[0]['option']==1 and tr[0]['target']=='0'
        if us: span.append(t)
        for c in e['cities']:
            n=(c.get('incoming_routes') or {}).get('foreign')
            if not n: continue
            g=(c['yield_sources'] or {}).get('gold',''); m=re.search(r'\+([\d.]+) from Incoming Trade Routes',g); paid=float(m.group(1)) if m else 0
            o=[x['player'] for x in (c['incoming_routes'].get('origins') or [])]
            T[('US' if us else 'no',round(paid/n,1),'minor' if any(p>=6 for p in o) else 'major')]+=1
    if span: print(f.split('/')[-2][-21:],lead,'policy on us',min(span),'-',max(span),dict(T))
