import json,sys,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/civvis-'
for r in sys.argv[1:]:
    sm=json.load(open(S+r+'/summary.json')); print('==',r,{k:sm.get(k) for k in('leader','civ','victory_target','outcome','turn','last_turn')})
    last=None
    for l in open(S+r+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        if t<90 or t%8: continue
        u=collections.Counter((x.get('type') or x.get('t') or x.get('kind') or '')[5:] for x in e['units'] if x.get('owner',0) in(0,None) and (x.get('type') or x.get('t') or x.get('kind') or '')[5:] in('MISSIONARY','APOSTLE','GURU','INQUISITOR'))
        rel=collections.Counter(c.get('religion') for c in e['cities'])
        pc=collections.defaultdict(set)
        for c in e['cities']:
            for p in c.get('purchasable') or []:
                if p.get('f') and p['t'] in('UNIT_MISSIONARY','UNIT_APOSTLE','UNIT_GURU','UNIT_ROCK_BAND'): pc[p['t'][5:]].add(p['f'])
        print(t,'faith',round(e['faith']),'+%.0f'%(e.get('faith_per_turn') or 0),'corps',dict(u),'cities',len(e['cities']),'buy',{k:min(v) for k,v in pc.items()},'our',e.get('religion'),dict(rel))
