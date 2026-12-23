import json,os,sys,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
R=os.path.expanduser('~/civvis-civ6-runs/control/')
fit=collections.Counter(); miss=collections.Counter(); show={}
for name in ('civvis-t12-20261222T123730Z','civvis-t12-20261222T123730Z-cont1'):
    run=R+name; st=y.load_states(run); tiles={}; evs=[]
    for l in open(run+'/events.jsonl',errors='replace'):
        if '"tiles"' not in l: continue
        try:e=json.loads(l)
        except Exception: continue
        if e.get('kind')=='tiles' and isinstance(e.get('plots'),list): evs.append((e['turn'],e['plots']))
    turns=sorted(st); i=0
    for t in turns:
        while i<len(evs) and evs[i][0]<=t:
            for p in evs[i][1]: tiles[(p['x'],p['y'])]=p
            i+=1
        if not tiles: continue
        for c in st[t]['cities']:
            f=(c.get('yield_sources') or {}).get('faith')
            if f is None: continue
            m=re.search(r'\+([\d.]+) from Resources',f); n=float(m.group(1)) if m else 0
            mine=[p for p in tiles.values() if p.get('r') and p.get('oc')==c['id']]
            imp=collections.Counter(p['r'] for p in mine if p.get('im') and not p.get('p') and not p.get('d') and p['im'] not in('IMPROVEMENT_FORT','IMPROVEMENT_GOODY_HUT'))
            sq=sum(v*v for v in imp.values()); li=sum(imp.values()); al=len(mine)
            fit[('squared',n==sq)]+=1; fit[('improved',n==li)]+=1; fit[('all',n==al)]+=1
            if n!=sq:
                miss[(c['name'],n,sq)]+=1; show[(c['name'],n,sq)]=(t,[(p['r'][9:],(p.get('im') or '')[12:],p.get('d'),p.get('p'),p.get('w')) for p in mine])
print(fit)
for k,v in miss.most_common(14): print(v,k,show[k])
