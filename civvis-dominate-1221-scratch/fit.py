# fit.py builds.json [min]: per (civ, class, model multiplier), the one host multiplier that fits most of the missed quotes
import sys,json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
off,item=json.load(open(S+sys.argv[1])); mn=int(sys.argv[2]) if len(sys.argv)>2 else 150
g=collections.defaultdict(list)
for r,l in off:
    i=l['item']; k=i.split('_')[0]
    if i in('UNIT_SETTLER','UNIT_BUILDER','BUILDING_WALLS'): k=i
    lo,hi=l['host']; g[r[13:],k,round(l['model'],3)].append((lo,hi,l))
def best(v):
    r=[]
    for i in range(10,121):
        m=i/40; r.append((sum(lo<=m+1e-6 and hi>m-1e-6 for lo,hi,_ in v),-abs(m-1),m))
    n,_,m=max(r); return m,n/len(v)
for k,v in sorted(g.items(),key=lambda x:-len(x[1])):
    if len(v)<mn: continue
    m,f=best(v); print(f"{k[0]:14} {k[1]:16} ours {k[2]:<6} host ~{m:<6} fits {100*f:3.0f}% of {len(v):5}  turns {min(l['turn'] for *_,l in v)}-{max(l['turn'] for *_,l in v)}", collections.Counter(l['item'][l['item'].index('_')+1:] for *_,l in v).most_common(2))
