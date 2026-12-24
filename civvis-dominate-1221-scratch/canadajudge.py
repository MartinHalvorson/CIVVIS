import json,collections
S='/Users/civvis/civvis-dominate-1221-scratch/'; R=json.load(open(S+'abreplay-last.json')); C=collections.Counter(); ex=[]; CL=collections.Counter()
for run in {r[0] for r in R}:
    P={}; ts={r[1]:r for r in R if r[0]==run and r[2]!='failed'}; done=set()
    for l in open(S+f'logs/{run}/events.jsonl',errors='replace'):
        if '"kind": "tiles"' in l:
            for v in json.loads(l).values():
                if isinstance(v,list):
                    for p in v:
                        if isinstance(p,dict) and 'x' in p: P[(p['x'],p['y'])]=p
        elif '"favor_sources"' in l:
            e=json.loads(l); t=e['turn']
            if t in ts and t not in done:
                done.add(t); u={x['id']:x['kind'] for x in e['units']}
                for side,L in (('old',ts[t][2]),('new',ts[t][3])):
                    for o in map(json.loads,L):
                        if o['kind']=='unit': CL[(side,u.get(o['subject'],'?')[5:],o['verb'].split(':')[0])]+=1
                        else: CL[(side,o['kind'],str(o['verb'])[:30])]+=1
                        if str(o['verb']).startswith('IMPROVE'):
                            p=P.get((o['x'],o['y']),{}); k=(side,o['verb'][20:],str(p.get('t'))[8:],str(p.get('f') or '')[8:],str(p.get('r') or '')[9:]); C[k]+=1
for side in('old','new'):
    print(side); [print('  ',n,*k[1:]) for k,n in C.most_common() if k[0]==side]
print([ (k,n) for k,n in CL.most_common(24)])
