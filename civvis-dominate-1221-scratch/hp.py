# the wounds the host counts v the health our state row has, for both sides
import json,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b=json.load(open(S+'blowsf1.json')); c=collections.Counter(); ex=[]; turns=collections.defaultdict(list)
for i,r in enumerate(b):
    l=r[2]
    for s,n in((0,'attacker_text'),(1,'defender_text')):
        t=json.dumps(l[n]); m=re.search(r'-(\d+)(?:\[ENDCOLOR\])? Damaged unit',t); host=int(m[1]) if m else 0
        hp=l['hp'][s]
        if hp is None: continue
        ours=(100-hp)/10; off=host-ours
        c[n[:3],'agree' if abs(off)<=.5 else 'host hurt more' if off>0 else 'host hurt less']+=1
        if abs(off)>.5: ex.append((i,n[:3],r[0][11:],l['turn'],l['unit'] if s==0 else l['defender'],l['civs'][s],hp,'host wounds',host,'ranged' if l['ranged'] else 'melee'))
print(c)
for e in ex[:40]: print(e)
print(collections.Counter((e[1],e[-1]) for e in ex)); print(collections.Counter(e[2] for e in ex).most_common(8))
