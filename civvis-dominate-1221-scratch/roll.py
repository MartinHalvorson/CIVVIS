import json,glob,collections,math,re,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
sh=lambda hp:(104-hp)//10
def shown(v,side):
    m=re.search(r'\](-?\d+)\[ENDCOLOR\] Damaged',json.dumps(v.get(side+'_modifier_text') or {})); return -int(m[1]) if m else 0
R=collections.defaultdict(list); skip=collections.Counter()
for p in glob.glob(S+'logs/*/events.jsonl'):
    for l in open(p,errors='ignore'):
        if '"kind": "combat"' not in l: continue
        e=json.loads(l); v=e.get('preview')
        if not v: skip['no preview']+=1; continue
        A,D=e.get('attacker') or {},e.get('defender') or {}
        if A.get('type')!='unit' or D.get('type')!='unit': skip['not units']+=1; continue
        if v.get('defender_wall_damage') : skip['walls']+=1; continue
        ha,hd=A.get('hp'),D.get('hp')
        if not ha or not hd: skip['hp']+=1; continue
        # hp stated is before the blow; the shown wounds must agree with it
        if sh(ha)!=shown(v,'attacker') or sh(hd)!=shown(v,'defender'): skip['wounds disagree']+=1; continue
        d=v['attacker_total_strength']+sh(ha)-(100-ha)/10-v['defender_total_strength']-sh(hd)+(100-hd)/10
        x,y=e['damage_to_defender'],e['damage_to_attacker']; ranged=y==0
        c=30*1.04**d
        if x and x<hd and x<100: R['def '+('ranged' if ranged else 'melee')].append((x,c,d))
        c2=30*1.04**-d
        if not ranged and y<ha and y<100: R['att melee'].append((y,c2,-d))
print(skip)
for k,r in R.items():
    # unbiased: only blows whose centre*1.2 cannot reach the cap/kill are judged for the spread
    q=[x/c for x,c,d in r]; print(k,len(q),'mean',round(st.mean(q),4),'median',round(st.median(q),4),'min/max',[round(z,3) for z in (sorted(q)[len(q)//200],sorted(q)[-len(q)//200])])
    h=collections.Counter(round(z*20)/20 for z in q); print('  ',{z:h[z] for z in sorted(h) if h[z]>=max(2,len(q)//200)})
allr=[(x,c) for r in R.values() for x,c,d in r if 28<=c<=60]
# which multiples of base unit: x/c*30 -> 24..36
h=collections.Counter(round(x/c*30) for x,c in allr); print(len(allr),{z:h[z] for z in sorted(h)})
