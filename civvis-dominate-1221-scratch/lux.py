import json,glob,collections
# one row a turn: luxuries held and every city's ledger, in the game's own city order
out=[]
for f in sorted(glob.glob('logs/*/events.jsonl')):
    run=f.split('/')[-2]; last={}; first={}; civ=None
    for l in open(f,errors='replace'):
        if civ is None and ('"kind": "seat"' in l or '"kind":"seat"' in l): civ=json.loads(l).get('civ')
        if not('"kind": "state"' in l or '"kind":"state"' in l): continue
        e=json.loads(l); last[e['turn']]=e; first.setdefault(e['turn'],e)
    for t,e in first.items():
        cs=e.get('cities') or []
        out.append(dict(run=run,civ=civ,turn=t,lux=e.get('luxury_counts'),cities=[{**{k:v for k,v in c.items() if k.startswith('amenit')},'pop':c['pop'],'id':c['id'],'name':c['name'],'happiness':c['happiness'],'cap':c.get('capital')} for c in cs]))
json.dump(out,open('lux.json','w')); print(len(out)); print(out[2000]['lux'],[(c['id'],c['pop'],c['amenities'],c['amenities_needed'],c['amenities_luxuries']) for c in out[2000]['cities']])
