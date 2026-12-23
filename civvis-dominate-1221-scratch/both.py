import json,glob,collections,math
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rows=json.load(open(S+'blowsd1.json')); n=old=new=0
for r,ld,l in rows:
    if l['defender']=='city' or l['model']!=l['host']: continue
    a,d=l['host']; n+=1; old+=l['damage'][0]==min(100,max(1,math.floor(30*math.exp((a-d)/25)+.5))); new+=l['damage'][0]==l['damage'][1]
print('same fights: old formula',old,'new',new,'of',n)
zero=collections.Counter(); prev=collections.Counter(); act=collections.Counter(); ex=[]; seen=set()
for p in glob.glob(S+'logs/*/events.jsonl'):
    for l in open(p,errors='ignore'):
        if '"kind": "combat"' in l:
            e=json.loads(l); A,D=e.get('attacker') or {},e.get('defender') or {}
            if A.get('type')=='unit' and D.get('type')=='unit' and A.get('hp') and D.get('hp'):
                x,y=e['damage_to_defender'],e['damage_to_attacker']
                if y>0:
                    act[('killed A' if e.get('attacker_killed') else 'A lives','killed D' if e.get('defender_killed') else 'D lives')]+=1
                    if D['hp']-x==1 or A['hp']-y==1:
                        act[('one hp left', 'D' if D['hp']-x==1 else 'A', 'other died' if (e.get('attacker_killed') or e.get('defender_killed')) else 'other lives')]+=1
        elif '"kind": "preview"' in l:
            e=json.loads(l); v=e['preview']; a,d=v.get('attacker_total_strength'),v.get('defender_total_strength')
            if a is None: continue
            if a<=0 or d<=0: zero[(e['verb'],a,d,v['damage_to_defender'],v['damage_to_attacker'],v.get('defender_wall_damage'))]+=1
print('zero-strength previews'); [print(k,c) for k,c in zero.most_common(40)]
print('melee outcomes',act)
# previews where both would die by the formula
c=collections.Counter()
for r,ld,l in rows:
    if l['ranged'] or l['defender']=='city' or l['model']!=l['host'] or None in l['hp']: continue
    a,d=l['host']; ha,hd=l['hp']
    sh=lambda h:(104-h)//10
    g=a+sh(ha)-(100-ha)/10-d-sh(hd)+(100-hd)/10
    out=round(30*1.04**g); back=round(30*1.04**-g)
    if out>=hd and back>=ha: c[('both would die','D left on 1' if l['damage'][0]==hd-1 else 'D dies' if l['damage'][0]>=hd else 'other')]+=1; ex.append((ha,hd,out,back,l['damage']))
    elif out>=hd: c[('only D dies','D left on 1' if l['damage'][0]==hd-1 else 'full')]+=1
print(c); print(ex[:12])
