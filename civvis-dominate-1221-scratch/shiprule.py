# board turns where the first-ship rule could act only with the era's start known
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
out=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    seen={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); seen[e['turn']]=e
    era=None; since=None
    for t in sorted(seen):
        e=seen[t]
        if e['world_era']!=era: era,since=e['world_era'],t
        if era<1 or (e.get('era_countdown') if e.get('era_countdown') is not None else -1)>=0: continue
        s=(e.get('normal_age_threshold') or 0)-(e.get('era_score') or 0)
        if 1<=s<=4 and not any('SHIP' in str(u) or u.get('domain')=='DOMAIN_SEA' for u in e['units']): out.append((f.split('/')[-2],t,s,since+20-t))
print(len(out),len({o[0] for o in out})); json.dump(out,open(S+'shiprule.json','w'))
print(collections.Counter(min(9,max(-1,o[3])) for o in out))
