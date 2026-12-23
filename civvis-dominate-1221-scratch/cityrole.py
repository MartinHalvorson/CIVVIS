# how much does this matter: our attacks on cities, what we expected and what we got; and cities of ours attacked
import json,glob,collections,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
tgt=C(); hills=C(); lost=C(); n=0
for f in sorted(glob.glob(S+'logs/*/summary.json')):
    s=json.load(open(f)); tgt[s.get('victory_target'),(s.get('outcome') or {}).get('won')]+=1
print(tgt.most_common(12))
rows=[]
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    run=f.split('/')[-2]; pop={}
    for l in open(f,errors='replace'):
        if '"kind": "combat"' in l:
            e=json.loads(l); a,d=e.get('attacker') or {},e.get('defender') or {}
            if d.get('type')=='district': rows.append((run,e['turn'],a.get('type'),a.get('kind'),a.get('player'),d.get('player'),d.get('hp'),d.get('wall_hp'),e.get('damage_to_defender'),e.get('defender_wall_hp_end'),(d.get('x'),d.get('y'))))
        elif '"kind": "city_' in l:
            k=json.loads(l)['kind']; lost[k]+=1
print(len(rows)); print(lost)
atk=[r for r in rows if r[4]==0]; dfn=[r for r in rows if r[5]==0]
sieges=collections.defaultdict(list)
for r in atk: sieges[r[0],r[10]].append(r)
print('our sieges',len(sieges)); 
for k,v in sorted(sieges.items(),key=lambda x:-len(x[1]))[:16]: print(k[0][11:],k[1],'t',v[0][1],'-',v[-1][1],'blows',len(v),'hp',v[0][6],'->',v[-1][6],'walls',v[0][7],'->',v[-1][9],C((r[3] or r[2] or '')[5:] for r in v).most_common(4))
