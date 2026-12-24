import json
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for r in('civvis-t12-20261222T183345Z','civvis-t12-20261222T180605Z'):
    print(r); last=None; prev=None
    for l in open(S+r+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']; iso='POLICY_ISOLATIONISM' in (e.get('policies') or [])
        k=(iso,len(e['cities']))
        if k!=prev: print('  t',last,'isolationism' if iso else '-','cities',len(e['cities']),'settlers',sum(u.get('type')=='UNIT_SETTLER' for u in e['units'] ),'age',e.get('age'),e.get('era'))
        prev=k
