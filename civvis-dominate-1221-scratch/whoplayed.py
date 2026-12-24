import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
own=collections.Counter(); riv=collections.Counter()
for d in sorted(glob.glob(S+'civvis-*')):
    f=None; last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' in l:
            f=f or json.loads(l); last=l
    if not last: continue
    e=json.loads(last); r=set()
    for x in e['rivals']: r.add(str(x.get('leader') or x.get('civ')))
    for x in r: riv[x]+=1
    s=json.load(open(d+'/summary.json')) if os.path.exists(d+'/summary.json') else {}
    own[str(e.get('leader') or e.get('my_leader') or s.get('leader') or (s.get('config') or {}).get('leader') or [k for k in e if 'leader' in k or 'civ' in k])]+=1
print('own',own.most_common(70)); print('rivals',riv.most_common(90))
