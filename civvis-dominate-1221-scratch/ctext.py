import json,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter; B=json.load(open(S+'pa_cs.json')); at=C(); df=C(); miss=C(); n=0
norm=lambda s:re.sub(r'[+-]?\d+','#',re.sub(r'\[[^\]]*\]','',s)).strip()
for r,v in B.items():
    for e in v:
        if 'compared' in e or e['defender']!='city': continue
        n+=1; d=round(e['model'][0]-e['host'][0])
        for x in sum((e['attacker_text'] or {}).values(),[]): at[norm(x)]+=1; miss[norm(x)]+= d!=0
        for x in sum((e['defender_text'] or {}).values(),[]): df[norm(x)]+=1
print(n); [print(k,v,'model differs in',miss[k]) for k,v in at.most_common()]; print('--defender'); [print(k,v) for k,v in df.most_common()]
