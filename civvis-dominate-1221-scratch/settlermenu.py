import json,os,glob,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
tot=collections.Counter(); per={}
for d in sorted(glob.glob(S+'civvis-*')):
    last=None; c=collections.Counter(); spans=[]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']
        cs=[x for x in e['cities'] if x.get('buildable')]
        big=[x for x in cs if x['pop']>=2]
        if not big: continue
        have=[any(b['t']=='UNIT_SETTLER' for b in x['buildable']) for x in big]
        c['turns']+=1; c['city']+=len(big); c['cityno']+=len(big)-sum(have)
        if not any(have): c['none']+=1; spans.append((e['turn'],e.get('policies') if not spans else 0))
        elif not all(have): c['some']+=1
    per[os.path.basename(d)]=(c,spans); tot+=c
print(tot)
for k,(c,s) in per.items():
    if c['none'] or c['some']:
        print(k[7:],dict(c),'none on',s[0][0] if s else '', s[-1][0] if s else '',len(s))
        if s: print('    policies then:',json.dumps(s[0][1])[:300])
