import json,glob
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
for d in sorted(glob.glob(S+'*')):
    who=None; last=None; p=None
    for l in open(d+'/events.jsonl',errors='replace'):
        if who is None and '"kind": "seat"' in l:
            who=json.loads(l).get('leader')
            if who not in('LEADER_SULEIMAN','LEADER_LADY_TRIEU','LEADER_JAYAVARMAN','LEADER_LAURIER'): break
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']
        if p:
            nt=set(map(str,e['techs']))-set(map(str,p['techs'])); 
            if any('GUNPOWDER' in x for x in nt): nc=set(map(str,e['civics']))-set(map(str,p['civics'])); print(who,e['turn'],'Gunpowder; governor points',p['governor_points'],'->',e['governor_points'],'spent',p['governor_points_spent'],'->',e['governor_points_spent'],'new civics',nc)
        p=e
