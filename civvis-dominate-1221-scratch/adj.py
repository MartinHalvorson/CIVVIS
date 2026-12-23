# host-paid district yields beside the plot's own neighbours: adj.py LEADER [turn]
import sys,json,os,re
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
B=os.path.expanduser('~/civvis-the-board-reads-the-hosts-power-e2df/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open(S+'rank-gp.json'))}
r=rank['LEADER_'+sys.argv[1]]; t=int(sys.argv[2]) if len(sys.argv)>2 else r[2][-1][0]
st=y.load_states(R+r[1]); s=st[t]; d=y.dump_mirror(B,R+r[1],t)
plots={}
for l in open(R+r[1]+'/events.jsonl',errors='ignore'):
    if '"plots"' not in l[:4000] and '"kind": "tiles"' not in l[:400] and '"kind":"tiles"' not in l[:400]: continue
    try: e=json.loads(l)
    except Exception: continue
    if e.get('turn',0)>t: break
    for p in (e.get('plots') if isinstance(e.get('plots'),list) else []): plots.setdefault((p['x'],p['y']),{}).update(p)
def nb(x,yy):
    o=[(1,0),(-1,0)]+([(0,1),(-1,1),(0,-1),(-1,-1)] if yy%2==0 else [(1,1),(0,1),(1,-1),(0,-1)])
    return [(x+a,yy+b) for a,b in o]
dist={(q['x'],q['y']):q['type'] for c in s['cities'] for q in c.get('districts',[]) if q.get('complete')}
print(r[1],'t',t,'plots',len(plots),'sample',list(plots.values())[:1])
model={x['name']:x for x in y.city_comparisons(s,d)}
for c in s['cities']:
    src=(c.get('yield_sources') or {})
    for q in c.get('districts',[]):
        k=q['type'].replace('DISTRICT_','')
        if not q.get('complete') or k in('CITY_CENTER','AQUEDUCT','ENCAMPMENT','GOVERNMENT','NEIGHBORHOOD','DAM','CANAL','WONDER','SPACEPORT','AERODROME'): continue
        paid=[f"{yl[:4]}:"+';'.join(m for m in re.findall(r'\+([\d.]+ from [A-Z][a-zA-Z ]+)',v) if any(w in m for w in k.title().replace('_',' ').split()))[:40] for yl,v in src.items() if isinstance(v,str) and 'Districts' in v]
        N=nb(q['x'],q['y']); near=[dist[n].replace('DISTRICT_','') for n in N if n in dist]
        tiles=[ '/'.join(str(plots.get(n,{}).get(a,'')).replace('TERRAIN_','').replace('FEATURE_','').replace('IMPROVEMENT_','').replace('RESOURCE_','') for a in ('t','f','i','r')) for n in N if n not in dist]
        print(c['name'][:12],k,'PAID',paid,'| DISTRICTS',near,'| river',plots.get((q['x'],q['y']),{}).get('river'),plots.get((q['x'],q['y']),{}).get('rv'),'|',tiles)
