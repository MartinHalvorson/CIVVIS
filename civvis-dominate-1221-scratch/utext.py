import json,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; B=json.load(open(S+'pa_cs.json')); tot=C(); ms=collections.defaultdict(C); hp=C(); G=collections.defaultdict(set)
norm=lambda s:re.sub(r'\[[^\]]*\]','',s).strip()
for r,v in B.items():
    for e in v:
        if 'compared' in e: continue
        for i,side in enumerate(('attacker_text','defender_text')):
            d=round(e['model'][i]-e['host'][i])
            for x in set(norm(re.sub(r'(?<=[+-])\d+','#',s)) for s in sum((e[side] or {}).values(),[])):
                k=(('att','def')[i],x); tot[k]+=1
                if d: ms[k][d]+=1; hp[k]+=1; G[k].add(r)
for k,n in sorted(hp.items(),key=lambda x:-x[1]):
    if n>=3 and n/tot[k]>.5: print(k,'rows',tot[k],'wrong',n,'games',len(G[k]),ms[k].most_common(4))
