# the multiplier each host build quote implies: c cost, pr progress, p turns, city production P
# p = ceil((c-pr)/(P*m)) -> m in [ (c-pr)/(P*p), (c-pr)/(P*(p-1)) )
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
c=collections.defaultdict(collections.Counter); shown=0; n=0
civ={}
for f in glob.glob(S+'logs/*/events.jsonl'):
    me=None
    for line in open(f,errors='replace'):
        if me is None and ('"kind": "seat"' in line or '"kind":"seat"' in line): me=json.loads(line); civ[f.split('/')[-2]]=str(me.get('civ') or me.get('civilization'))
        if not('"kind": "state"' in line or '"kind":"state"' in line): continue
        e=json.loads(line); pol=e.get('policies') or []
        for ci in e.get('cities') or []:
            if not shown: shown=1; print({k:v for k,v in ci.items() if k not in('buildable','plots','tiles')}.keys()); print('prod keys',{k:ci[k] for k in ci if 'prod' in k})
            P=ci.get('production_per_turn') or ci.get('production')
            if isinstance(P,dict) or not P: continue
            for b in ci.get('buildable') or []:
                left=b.get('c',0)-b.get('pr',0)
                if left<=0 or b.get('p',0)<3: continue
                lo=left/(P*b['p']); hi=left/(P*(b['p']-1)); n+=1
                k=b['t'].split('_')[0]
                c[k]['one' if lo<=1.0001 and hi>.9999 else 'more' if lo>1 else 'less']+=1
print(n,dict(c)); print(civ)
