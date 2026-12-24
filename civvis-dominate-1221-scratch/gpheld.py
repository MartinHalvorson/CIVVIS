import json,glob,os,collections
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
want=[('t12-20261222T123730Z-cont1','ENGINEER'),('t12-20261222T100618Z','SCIENTIST'),('t12-20261222T161709Z-cont1','ENGINEER'),('t12-20261222T161709Z-cont1','SCIENTIST'),('t12-20261222T130815Z','SCIENTIST'),('t12-20261222T152134Z','SCIENTIST')]
for r,k in want:
    seen={}; last=None
    for l in open(S+'civvis-'+r+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        try:e=json.loads(l)
        except: continue
        if e.get('frame') or e['turn']==last: continue
        last=t=e['turn']
        for u in e['units']:
            if u['kind']=='UNIT_GREAT_'+k:
                s=seen.setdefault(u['id'],{'a':t,'pos':[],'u':u}); s['z']=t
                if not s['pos'] or s['pos'][-1][1:]!=(u['x'],u['y']): s['pos'].append((t,u['x'],u['y']))
    for i,s in seen.items():
        if s['z']-s['a']>=15: print(r,k,s['a'],s['z'],'moves',s['pos'][:8],{a:b for a,b in s['u'].items() if a not in('x','y','hp','class','level','xp','promotions','embarked','range','ranged','combat','fortified','fortify_turns','attacks_remaining','religious_strength','heal_charges','formation','formation_count','maintenance')})
