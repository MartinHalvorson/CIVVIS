import json,sys
rows,mc,hc=json.load(open('/private/tmp/claude-501/s/925671207554/scratchpad/gap.json'))
ys=sys.argv[1].split(','); n=int(sys.argv[2])
for r in rows: print(r['name'][:18].ljust(18),{k:round(v,1) for k,v in r['delta'].items() if abs(v)>=.3},'pop',r['host'].get('population') or r['host'].get('pop'),'am',r['host'].get('amenities'))
for y in ys:
    print('=====',y)
    for r in sorted(rows,key=lambda r:-abs(r['delta'].get(y,0)))[:n]:
        h=r['host']; print('--',r['name'],r['delta'].get(y),'host',h['yields'].get(y),'model',r['model']['model_yields'].get(y))
        src=h.get('yield_sources') or {}
        print('   host src:',json.dumps(src.get(y) if isinstance(src,dict) else src,ensure_ascii=False)[:900])
        print('   districts',json.dumps(h.get('districts'))[:500]); print('   buildings',json.dumps(h.get('buildings'))[:700])
