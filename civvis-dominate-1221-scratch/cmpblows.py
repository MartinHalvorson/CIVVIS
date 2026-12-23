import json,collections,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
a=json.load(open(S+sys.argv[1]));b=json.load(open(S+sys.argv[2]))
key=lambda r:(r[0],json.dumps({k:r[2][k] for k in r[2] if k in('attacker_text','defender_text','civs','unit','defender','turn','host','host_base','hp','ground','ranged','formation')},sort_keys=True))
A=collections.defaultdict(list)
for r in a:A[key(r)].append(r)
out=collections.Counter();bad=[]
for r in b:
    q=A.get(key(r))
    if not q: out['unmatched']+=1;continue
    p=q.pop(0)
    for s,n in((0,'attacker'),(1,'defender')):
        o=p[2]['model'][s]-p[2]['host'][s];w=r[2]['model'][s]-r[2]['host'][s]
        if abs(o-w)>1e-6:
            t='fixed' if abs(w)<.5 else 'broke' if abs(o)<.5 else 'nearer' if abs(w)<abs(o) else 'farther'
            out[n,t]+=1
            if t!='fixed': bad.append((r[0],n,t,o,w,r[2]))
for k,v in out.items(): print(k,v)
for x in bad[:14]: print(x[:5],json.dumps({k:x[5][k] for k in('turn','unit','defender','civs','host','host_base','model','hp','attacker_text','defender_text')}))
left=collections.Counter()
for r in b:
    for s,n in((0,'attacker_text'),(1,'defender_text')):
        w=r[2]['model'][s]-r[2]['host'][s];txt=json.dumps(r[2][n])
        for k in('Comandante','Great General','Great Admiral'):
            if k in txt: left[n,k,'same' if abs(w)<.5 else 'off5' if abs(w+5)<.5 else 'other']+=1
for k,v in sorted(left.items()): print(k,v)
