import sys,json,os
sys.path.insert(0,'tools'); import civ6_yield_drift as y
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
B=os.path.expanduser('~/civvis-the-board-reads-the-hosts-power-e2df/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open(S+'rank-after.json'))}
who,yl,val=sys.argv[1],sys.argv[2],float(sys.argv[3]); r=rank['LEADER_'+who]; t=r[2][-1][0]
st=y.load_states(R+r[1]); s=st[t]; rows=y.city_comparisons(s,y.dump_mirror(B,R+r[1],t))
def feats(x):
    h=x['host']; f={b for b in h.get('buildings') or []}|{d['type']+('' if d.get('complete') else '*')+('!' if d.get('pillaged') else '') for d in h.get('districts') or []}
    f|={('gov',str(g)[:60]) for g in ([h.get('governor')] if h.get('governor') else [])}
    im=[(w.get('im') or w.get('improvement') or w.get('d')) for w in h.get('worked') or []]
    f|={('works',i) for i in im if i}; f|={('prod',(h.get('producing') or '')[:40])}
    return f
hit=[feats(x) for x in rows if abs(x['delta'][yl]-val)<.4]; miss=[feats(x) for x in rows if abs(x['delta'][yl])<.4]
print(len(hit),len(miss),'in all hits, never in misses:',set.intersection(*hit)-set.union(*miss) if hit and miss else None)
print('any in hits, never in misses',sorted(map(str,set.union(*hit)-set.union(*miss)))[:40])
x=[x for x in rows if abs(x['delta'][yl]-val)<.4][-1]; h=dict(x['host']); 
print(x['name'],{k:v for k,v in h.items() if k not in('yield_sources','buildable','purchasable','plot_purchases','district_plots') and len(str(v))<260})
led=x['model'].get('ledger') or {}; print('model ledger',json.dumps(led)[:900]); print('host worked',json.dumps(h.get('worked'))[:700]); print('model keys',list(x['model'])[:30])
