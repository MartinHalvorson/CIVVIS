# defenders Oligarchy could help, rival no longer an Oligarchy: named or not, against the governments seen before
import json,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b=json.load(open(S+'blowsg2.json')); runs=collections.defaultdict(list)
units=json.load(open('data/units.json'))
OK={'melee','anti_cavalry','naval_melee'}
for r in b: runs[r[0]].append(r[2])
tab=collections.Counter(); per=collections.defaultdict(collections.Counter); fields=collections.Counter()
for run,rs in runs.items():
    gov=collections.defaultdict(dict)
    for line in open(S+'logs/'+run+'/events.jsonl',errors='replace'):
        if '"rivals"' not in line: continue
        try: e=json.loads(line)
        except Exception: continue
        if e.get('kind')!='state': continue
        for v in e.get('rivals') or []:
            if v.get('government'): gov[(v.get('civ') or '').replace('CIVILIZATION_','').lower()][e['turn']]=v['government'][11:]
            for k in v:
                if 'gov' in k or 'polic' in k: fields[k]+=1
    for l in rs:
        civ=l['civs'][1].lower().replace(' ','_'); g=gov.get(civ)
        if not g: continue
        cls=(units.get(l['defender']) or {}).get('promotion_class') or (units.get(l['defender']) or {}).get('class')
        now=[g[t] for t in sorted(g) if t<=l['turn']]
        if not now or now[-1]=='OLIGARCHY': continue
        was='OLIGARCHY' in now; named='Oligarchy' in json.dumps(l['defender_text'])
        if cls not in OK and not named: continue
        tab[('was' if was else 'never seen'),named]+=1; per[(run,civ)][('was' if was else 'never'),now[-1],named]+=1
print(fields); print(tab)
for k,v in per.items(): print(k,dict(v))
