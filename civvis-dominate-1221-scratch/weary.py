# weary.py BIN: forecast misses by a city's war weariness, and by how it changed
import json,glob,subprocess,sys,collections
from concurrent.futures import ThreadPoolExecutor
S='/Users/civvis/civvis-dominate-1221-scratch/'; b=sys.argv[1]
def one(f):
    d=json.loads(subprocess.run(['nice','-n','10',S+b,f],capture_output=True,text=True).stdout)
    rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows[e['turn']]={c['name']:c for c in e['cities']}
    out=[]
    for k in('production','science','culture','gold'):
        for q in d['subsystems']['city_'+k]['pairs']:
            t=q['turn']; n=q['key']; c=rows.get(t,{}).get(n); p=rows.get(t-1,{}).get(n)
            if not c or not p or q['live']<4: continue
            s=lambda x:x['amenities']-x['amenities_needed']
            out.append((k,f.split('/')[-2][-20:],n,t,p.get('amenities_war_weariness') or 0,c.get('amenities_war_weariness') or 0,s(p),s(c),p['happiness_yield_mult'],c['happiness_yield_mult'],q['sim'],q['live']))
    return out
with ThreadPoolExecutor(4) as ex: R=[x for o in ex.map(one,sorted(glob.glob(S+'logs/*/events.jsonl'))) for x in o]
json.dump(R,open(S+'weary.json','w'))
def show(name,key,rows):
    g=collections.defaultdict(list)
    for r in rows: g[key(r)].append(abs(r[10]-r[11])/r[11])
    print(name); [print('  ',k,'n',len(v),'mean miss %.1f%%'%(100*sum(v)/len(v)),'exact %.0f%%'%(100*sum(x<.005 for x in v)/len(v))) for k,v in sorted(g.items())]
P=[r for r in R if r[0]=='production']
show('production by weariness, mood unchanged',lambda r:min(r[4],8),[r for r in P if r[8]==r[9]])
show('production by mood last turn, mood unchanged',lambda r:r[8],[r for r in P if r[8]==r[9]])
show('production by mood change',lambda r:r[9]-r[8],P)
# implied mood of our forecast against the host's, where the host's stayed put
c=collections.Counter()
for r in P:
    if r[8]==r[9] and r[8]<=-20:
        base=r[11]/(1+r[9]/100); c[(r[9],round((r[10]/base-1)*10)*10)]+=1
print('host mood, mood our forecast implies:',c.most_common(16))
