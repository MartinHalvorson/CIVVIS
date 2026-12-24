import json,glob,collections,sys
R=json.load(open('/Users/civvis/civvis-dominate-1221-scratch/abreplay-last.json')); C=collections.Counter(); out=[]
by=collections.defaultdict(dict)
for r in R:
    if r[2]!='failed': by[r[0]][r[1]]=r
def plots(run):
    # turn -> {plot: (city id, name, wonder that was first being made there)}
    name={}; T={}
    for l in open(f'/Users/civvis/civvis-dominate-1221-scratch/logs/{run}/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e['turn'] in T: continue
        now={}
        for c in e['cities']:
            fin={(w['x'],w['y']) for w in c.get('wonders') or []}
            for d in c['districts']:
                p=(d['x'],d['y'])
                if d['type']=='DISTRICT_WONDER' and p not in fin:
                    if p not in name and str(c.get('producing')).startswith('BUILDING_'): name[p]=c['producing']
                    now[p]=(c['id'],c['name'],name.get(p),c.get('producing'))
        T[e['turn']]=now
    return T
for run,ts in by.items():
    T=plots(run)
    for t,r in ts.items():
        for side,L in (('A',r[2]),('B',r[3])):
            for o in map(json.loads,L):
                p=(o.get('x'),o.get('y')); w=T[t].get(p)
                if o['kind']=='produce':
                    k='no plot' if p[0] is None else 'free tile' if not w else 'own Wonder, right tile' if w[0]==o['subject'] and w[2]==o['verb'] else 'TAKEN by '+str(w[2])
                else: k=o['kind']+(' onto a taken tile' if w else '')
                C[(side,k.split(' by ')[0])]+=1
                if 'TAKEN' in k or 'taken' in k: out.append((run[-17:],t,o,w))
print('boards',sum(len(v) for v in by.values()),dict(C)); [print(x) for x in out[:12]]
