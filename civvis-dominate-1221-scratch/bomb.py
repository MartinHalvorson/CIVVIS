import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; R='civvis-t12-20261222T123730Z-cont1'; C=collections.Counter
s=json.load(open(S+'logs/'+R+'/summary.json')); print({k:s.get(k) for k in('victory_target','last_turn','outcome')})
cit={}; last=None
for l in open(S+'logs/'+R+'/events.jsonl',errors='replace'):
    if '"favor_sources"' in l:
        e=json.loads(l)
        if e['turn']<150 or e['turn']==last: continue
        last=e['turn']; near=[]
        def walk(o,pl=None):
            if isinstance(o,dict):
                pl=o.get('player',pl)
                if 'defense' in o and 'x' in o and 'y' in o and 'pop' in o and abs(o['x']-15)<=6 and abs(o['y']-22)<=5: near.append((o.get('name','?')[-12:],pl,o['x'],o['y'],o['defense'],o.get('damage'),o.get('wall_damage'),o.get('max_wall_damage')))
                for v in o.values(): walk(v,pl)
            elif isinstance(o,list):
                for v in o: walk(v,pl)
        walk(e)
        us=C(u['kind'][5:] for u in e['units'] if abs(u['x']-15)<=6 and abs(u['y']-22)<=5 and (u['combat'] or 0)>0)
        if e['turn']%6==0: print('t',e['turn'],near,dict(us),'bombers',sum(u['kind']=='UNIT_BOMBER' for u in e['units']))
    elif '"kind": "combat"' in l:
        e=json.loads(l); a,d=e.get('attacker') or {},e.get('defender') or {}
        if d.get('type')=='district' and a.get('player')==0 and e['turn']>=150: print('   t',e['turn'],a.get('kind','')[5:],'->',(d.get('x'),d.get('y')),'hp',d.get('hp'),'->',e.get('defender_hp_end'),'wall',d.get('wall_hp'),'->',e.get('defender_wall_hp_end'))
