# every produce order in the logs that names a plot: did it aim at a tile already holding an unfinished Wonder, and what happened?
import json,glob,collections
C=collections.Counter(); ex=[]; games=set()
for f in sorted(glob.glob('/Users/civvis/civvis-dominate-1221-scratch/logs/*/events.jsonl')):
    g=f.split('/')[-2][-17:]; prev={}; name={}; st=None
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); st=e; now={}
            for c in e['cities']:
                fin={(w['x'],w['y']):w['type'] for w in c.get('wonders') or []}
                for x in c['districts']:
                    if x['type']=='DISTRICT_WONDER':
                        p=(x['x'],x['y'])
                        if p in fin: name.pop(p,None)
                        else:
                            now[p]=(c['id'] if 'id' in c else c['name'])
                            if p not in name: name[p]=str(c.get('producing') or c.get('production') or c.get('building'))
            un=now
            continue
        if st is None or not un: continue
        if '"order_verified"' in l or 'order_refused' in l or 'produce' in l:
            try: e=json.loads(l)
            except Exception: continue
            k=e.get('kind'); 
            if (e.get('x'),e.get('y')) in un and k not in('host_move','state'):
                v=e.get('verb') or e.get('want') or e.get('item'); C[(k,'same wonder' if v==name[(e['x'],e['y'])] else 'other item')]+=1
                if len(ex)<5: ex.append((g,st['turn'],name[(e['x'],e['y'])],l[:330]))
print(C); [print(x) for x in ex]
