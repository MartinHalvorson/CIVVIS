# kills.py: in-turn Faith/Culture/Gold/Science jumps next to the kills logged between the two frames
import json,glob,collections
for f in sorted(glob.glob('*/events.jsonl')):
    prev=None; fights=[]; rows=[]; bel=set(); lead=None
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l or '"kind":"combat"' in l:
            try: fights.append(json.loads(l))
            except Exception: pass
            continue
        if '"kind": "state"' not in l and '"kind":"state"' not in l: continue
        try: e=json.loads(l)
        except Exception: continue
        for b in e.get('religion_beliefs') or []: bel.add(str(b)[:60])
        if prev and prev['turn']==e['turn']:
            fa=round(e['faith']-prev['faith'],1); cu=round((e.get('civic_progress') or 0)-(prev.get('civic_progress') or 0),1) if e.get('civic')==prev.get('civic') else 0
            dead=[x for x in fights if x.get('defender_killed') or x.get('killed') or (x.get('defender_hp_after')==0)]
            if (fa>0.5 or cu>0.5) and fights: rows.append((e['turn'],fa,cu,[{k:v for k,v in x.items() if k in('defender','defender_type','target_type','defender_strength','killed','defender_killed','attacker_type','attacker')} for x in dead][:2]))
        prev=e; fights=[]
    if len(rows)>3: print(f[:40],sorted(bel)[:4],len(rows)); [print('   ',r) for r in rows[:10]]
