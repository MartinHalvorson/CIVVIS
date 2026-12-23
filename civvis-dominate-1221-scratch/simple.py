# simple.py FILE side: blows whose text on that side is explained by few modifiers; residual by civ
import json,re,collections,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rows=json.load(open(sys.argv[1])); side=int(sys.argv[2]); name=('attacker','defender')[side]
diff={}
for run in {r[0] for r in rows}:
    for l in open(S+'logs/'+run+'/events.jsonl',errors='ignore'):
        m=re.search(r'"difficulty": "DIFFICULTY_([A-Z_]+)"',l)
        if m: diff[run]=m[1]; break
c=collections.defaultdict(collections.Counter)
for run,ld,l in rows:
    x=l[name+'_text'] or {}
    ts=[a for v in x.values() for a in (v if isinstance(v,list) else [v])]
    ts=[a for a in ts if 'Damaged' not in a]
    if len(ts)<=1 and all('due to difficulty' in a for a in ts):
        c[(diff.get(run),l['civs'][side])][round(l['model'][side]-l['host'][side])]+=1
for k,v in sorted(c.items(),key=lambda z:(str(z[0][0]),-sum(z[1].values()))): print(k,dict(v.most_common(6)))
