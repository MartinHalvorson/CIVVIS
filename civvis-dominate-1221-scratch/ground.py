import json,collections,re,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rows=json.load(open(S+'blows1.json'))
def val(x,pat):
    m=re.search(r'([+-]?\d+)[^"]*'+pat,json.dumps(x)); return int(m[1]) if m else 0
c=collections.Counter()
for run,ld,l in rows:
    for s,n in ((0,'attacker'),(1,'defender')):
        if l['civs'][s]=='Vietnam':
            v=val(l[n+'_text'],'Combat Strength from the Drive Out')
            f=lambda g:(g['feature'] in('forest','jungle','marsh'),g['owner']=='Vietnam')
            c[(n,'R' if l['ranged'] else 'M',v,'self',f(l['ground'][s]),'target',f(l['ground'][1]))]+=1
for k,v in sorted(c.items(),key=lambda z:-z[1])[:40]: print(v,k)
h=collections.defaultdict(collections.Counter)
for run,ld,l in rows:
    for s,n in ((0,'attacker'),(1,'defender')):
        if l['hp'][s] is None: continue
        m=re.search(r'\](-?\d+)\[ENDCOLOR\] Damaged',json.dumps(l[n+'_text'])); h[l['hp'][s]][int(m[1]) if m else 0]+=1
print({k:dict(v.most_common(3)) for k,v in sorted(h.items(),reverse=True)})
