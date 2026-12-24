import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
for g,ts,names in [('183345Z',(158,160,165,177),('Vimayapura',)),('121758Z',(197,203,207),None),('123730Z-cont1',(174,180),('Dire Dawa',))]:
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if g in x.split('/')[-2]][0]; rows={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l: e=json.loads(l); rows.setdefault(e['turn'],e)
    for t in ts:
        e=rows.get(t)
        if not e: print(g,t,'-'); continue
        print('##',g,t,'fuel',{k:v for k,v in (e.get('resources') or e.get('strategic') or {}).items() if any(w in k for w in('COAL','OIL','URAN'))} if isinstance(e.get('resources') or e.get('strategic'),dict) else '')
        for c in e['cities']:
            if names and c['name'] not in names: continue
            p=c.get('power'); plants=[b[9:] for b in c['buildings'] if 'POWER' in b]; pil=[b[9:] for b in c.get('pillaged_buildings') or []]
            print('  ',c['name'],(c['x'],c['y']),'power',json.dumps(p),'plants',plants,'pil',pil[:6],'sci',round(c['yields']['science'],1))
