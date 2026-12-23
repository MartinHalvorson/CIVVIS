import sys,json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
off,item=json.load(open(S+sys.argv[1]))
print(len(off),'off; one turn off',sum(abs(l['host_turns']-l['model_turns'])==1 for _,l in off))
# distance in multiplier to the host's interval
def gap(l):
    lo,hi=l['host']; m=l['model']
    return lo-m if m<lo else hi-m if m>=hi else 0
c=collections.Counter(); 
for r,l in off: g=gap(l); c['host slower' if g<0 else 'host faster' if g>0 else 'in', 'tiny' if abs(g)<.02 else 'small' if abs(g)<.08 else 'big']+=1
print(c)
k=collections.defaultdict(list)
for r,l in off:
    g=gap(l)
    if abs(g)>=.08: k[l['item']].append((g,r,l))
print('item | big misses | of quotes | slower/faster | civs')
for i,v in sorted(k.items(),key=lambda x:-len(x[1]))[:45]:
    print(f"{i:44} {len(v):6} {item[i][0]:6}  -{sum(g<0 for g,*_ in v)} +{sum(g>0 for g,*_ in v)} ",collections.Counter(l['civ'] for _,_,l in v).most_common(4))
print(collections.Counter(l['civ'] for v in k.values() for _,_,l in v).most_common(40))
