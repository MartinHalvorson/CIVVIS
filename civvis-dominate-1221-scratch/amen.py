import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/'
for g,n,a,b in (('142711Z','Taumutu',128,150),('141223Z','Frankfurt',114,134)):
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if x.split('/')[-2].endswith(g)][0]
    print('##',g,n)
    for l in open(f,errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if not a<=e['turn']<=b: continue
        for c in e['cities']:
            if c['name']==n:
                print(e['turn'],'pop',c.get('population') or c.get('pop'),'have',c['amenities'],'need',c['amenities_needed'],'mood',c.get('happiness'),'x',c.get('happiness_yield_mult'),{k[10:]:c[k] for k in c if k.startswith('amenities_') and k!='amenities_needed' and c[k]},'prod',c['yields']['production'],'gold',c['yields']['gold'])
