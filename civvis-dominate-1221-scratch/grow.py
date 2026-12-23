# every city turn's own growth numbers, one row a city a turn (last board of the turn)
import json,glob,collections
out=[]
for f in sorted(glob.glob('logs/*/events.jsonl')):
    run=f.split('/')[-2]; civ=lead=diff=speed=None; last={}
    for l in open(f,errors='replace'):
        if civ is None and ('"kind": "seat"' in l or '"kind":"seat"' in l):
            m=json.loads(l); civ=str(m.get('civ') or m.get('civilization')); lead=m.get('leader'); diff=m.get('difficulty'); speed=m.get('speed') or m.get('game_speed')
        if not('"kind": "state"' in l or '"kind":"state"' in l): continue
        e=json.loads(l); last[e['turn']]=e
    for t,e in last.items():
        for c in e.get('cities') or []:
            r={k:v for k,v in c.items() if k.startswith(('amenit','housing','happiness','overall_growth','growth','food')) or k in('pop','name','buildings','wonders','id','capital','x','y','pantheon_active')}
            r['dist']=[(d['type'],d.get('complete'),d.get('pillaged')) for d in c.get('districts') or []]; r['pill']=c.get('pillaged_buildings')
            r.update(run=run,civ=civ,lead=lead,diff=diff,speed=speed,turn=t,gov=e.get('government'),pol=e.get('policies'),yf=(c.get('yields') or {}).get('food'),civics=len(e.get('civics') or []),golden=e.get('golden_age'),ded=e.get('dedications'),rel=c.get('religion_next'),techs=None)
            out.append(r)
json.dump(out,open('grow.json','w')); print(len(out)); print({k:v for k,v in out[3000].items()})
