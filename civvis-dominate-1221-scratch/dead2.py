import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
f=S+'logs/civvis-t12-20261222T145845Z/events.jsonl'; last=None; kinds=C(); nuke=C()
for l in open(f,errors='replace'):
    if 'NUCLEAR' in l or 'nuclear' in l or 'WMD' in l:
        try: e=json.loads(l)
        except: continue
        nuke[e.get('kind')]+=1
        if nuke[e.get('kind')]<=2 and e.get('kind')!='state':
            i=l.lower().find('nuclear'); i=i if i>=0 else l.find('WMD'); print(e.get('kind'),e.get('turn'),l[max(0,i-200):i+300].replace('\n',' '))
    if '"favor_sources"' in l:
        e=json.loads(l)
        if e['turn']==last or e['turn'] not in (184,185,186,190,195,200,215,240): 
            last=e['turn']; continue
        last=e['turn']
        for c in e['cities']:
            if c['name'] in('Nidaros','Oslo'):
                b=c['buildable'] or []
                print('t',e['turn'],c['name'],'pop',c['pop'],'dmg',c['damage'],'wall',c['wall_damage'],'/',c['max_wall_damage'],'prod',round(c['production'],1),'food',round(c['food'],1),'sci',round((c['yields'] or {}).get('science',0),1),'making',c.get('producing'),c.get('production_turns'),'pillaged b',len(c['pillaged_buildings'] or []),'pillaged d',[d['type'][9:] for d in c['districts'] if d['pillaged']],'n buildable',len(b))
                if e['turn'] in(186,200): print('     ',json.dumps(b)[:900]); print('     pb',c['pillaged_buildings'])
print(nuke)
