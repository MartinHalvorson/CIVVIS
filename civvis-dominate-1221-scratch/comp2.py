import sys,json,os
sys.path.insert(0,os.path.expanduser('~/civvis-main/tools')); import civ6_yield_drift as y
B=os.path.expanduser('~/civvis-the-board-reads-the-hosts-power-e2df/target/ci/civvis_orders'); R=os.path.expanduser('~/civvis-civ6-runs/control/')
rank={r[0]:r for r in json.load(open('/private/tmp/claude-501/s/925671207554/scratchpad/rank-after.json'))}
for spec in sys.argv[1:]:
    who,yl,n=spec.split(':'); r=rank['LEADER_'+who]; t=r[2][-1][0]; st=y.load_states(R+r[1]); s=st[t]
    rows=y.city_comparisons(s,y.dump_mirror(B,R+r[1],t))
    print('#####',who,r[1],'t',t,yl,'gov',s.get('government'),'pol',[p[7:] for p in s.get('policies') or []],'| all deltas',[round(x['delta'].get(yl,0),1) for x in rows])
    for x in sorted(rows,key=lambda x:-abs(x['delta'].get(yl,0)))[:int(n)]:
        h=x['host']; src=(h.get('yield_sources') or {}).get(yl) or ''
        led=x['model'].get('model_ledger') or x['model'].get('ledger') or {}
        print('--',x['name'],'delta',round(x['delta'][yl],1),'host',round(h['yields'][yl],1),'pop',h.get('population',h.get('pop')),'power',{k:v for k,v in h.items() if 'power' in k},'\n   ',src.replace('\n',' ;')[:700])
        print('    bld',[b[9:] for b in h.get('buildings') or []])
