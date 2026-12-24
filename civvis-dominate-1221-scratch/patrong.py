import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
V=collections.Counter(); W=collections.defaultdict(list)
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; v=json.load(open(d+'/summary.json')).get('victory_target'); p=d+'/decisions.jsonl'
    if os.path.exists(p):
        for l in open(p,errors='replace'):
            if 'gp_patronize' in l:
                for o in json.loads(l)['orders']:
                    if 'patronize' in str(o['kind']): V[(o['kind'],)]+=1
    last=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for k,o in (e['great_person_offers'] or {}).items() if isinstance(e['great_person_offers'],dict) else ():
            if o.get('can_patron_gold'): W[(g,v,k[19:],o.get('individual','')[24:])].append((t,round(e['gold']),round(e['gold_per_turn']),o['patron_gold'],o.get('patron_faith')))
print(V); n=0
for k,x in W.items(): print(k,len(x),'turns',x[0],'...',x[-1]); n+=len(x)
print(n,'person-turns',len(W),'people')
