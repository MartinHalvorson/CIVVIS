import json,glob,collections,math,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
R=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    for l in open(f,errors='replace'):
        if '"district"' not in l or '"kind": "combat"' not in l: continue
        e=json.loads(l); a,d=e['attacker'],e['defender']
        if d.get('type')!='district' or a.get('type')!='unit': continue
        if 'hp' not in d or 'hp' not in a: continue
        p=e.get('preview')
        R.append(dict(run=f.split('/')[-2][-9:],t=e['turn'],k=a['kind'][5:],ours=e.get('ours'),us=e.get('against_us'),hp=d['hp'],w=d.get('wall_hp'),dh=d['hp']-(e.get('defender_hp_end') if e.get('defender_hp_end') is not None else 0),dw=(d.get('wall_hp') or 0)-(e.get('defender_wall_hp_end') or 0),back=e.get('damage_to_attacker'),p=p,killed=e.get('defender_killed'),ahp=a['hp']))
json.dump(R,open(S+'city1.json','w')); print(len(R))
P=[r for r in R if r['p']]
g=collections.defaultdict(list)
for r in P:
    d=r['p']['attacker_total_strength']-r['p']['defender_total_strength']; full=30*1.04**d
    g[r['k']].append((r['w'],r['hp'],d,round(full,1),'preview',r['p']['damage_to_defender'],r['p'].get('defender_wall_damage'),r['p']['damage_to_attacker'],'actual',r['dh'],r['dw'],r['back']))
for k,v in sorted(g.items(),key=lambda z:-len(z[1])):
    print(k,len(v)); [print('   wall,hp',x) for x in sorted(v)[::max(1,len(v)//9)]]
