import json,collections,re,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b=json.load(open(S+sys.argv[1]))
c=collections.Counter(); seen=collections.Counter(); runs=collections.defaultdict(collections.Counter)
none=collections.Counter()
for r in b:
    l=r[2]
    for s,n in((0,'attacker_text'),(1,'defender_text')):
        w=l['model'][s]-l['host'][s]
        if abs(w)<.5: continue
        hit=False
        for g in (l[n] or {}).values():
            for t in g if isinstance(g,list) else [g]:
                t=re.sub(r'\[[A-Za-z_]+\]|\[COLOR_RED\]|\[ENDCOLOR\]','',str(t)).strip(); m=re.search(r'([+-]\d+)',t)
                if m and abs(w+int(m[1]))<.5:
                    k=re.sub(r'[+-]?\d+','#',t)[:70]; c[n[:3],k]+=1; runs[n[:3],k][r[0][11:],l['civs'][1-0 if s else 0]]+=1; hit=True
        if not hit: none[n[:3],round(w)]+=1
for k,v in c.most_common(26): print(v,k,runs[k].most_common(3))
print('no single term',none.most_common(20))
