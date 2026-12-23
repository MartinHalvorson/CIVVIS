import json,collections
exec(open('/private/tmp/claude-501/s/925671207554/scratchpad/olig.py').read().split("for run,rs in runs.items():")[0])
for run,rs in runs.items():
    gov={}
    for line in open(S+'logs/'+run+'/events.jsonl',errors='replace'):
        if '"rivals"' not in line or '"state"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='state': continue
        for v in e.get('rivals') or []: gov.setdefault((e['turn'],(v.get('civ') or '').replace('CIVILIZATION_','').lower()),[]).append(v.get('government'))
    for r in rs:
        l=r[2]; w=l['model'][1]-l['host'][1]
        g=gov.get((l['turn'],l['civs'][1].lower().replace(' ','_')))
        if g and 'GOVERNMENT_OLIGARCHY' in g and abs(w+4)<.5: print(run[11:],l['turn'],l['civs'][1],l['defender'],set(g),l['host'],l['model'],json.dumps(l['defender_text'])[:330])
