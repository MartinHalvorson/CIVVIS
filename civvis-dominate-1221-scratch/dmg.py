import json,glob,collections,math,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
rnd=lambda x:int(math.floor(x+.5)); sh=lambda hp:(104-hp)//10
J=collections.defaultdict(list)
for r,ld,l in json.load(open(S+'blows5.json')): J[(r,l['turn'],tuple(l['host']),l['unit'])].append(l)
kinds=collections.Counter(); sample={}
P=[]
for p in glob.glob(S+'logs/*/events.jsonl'):
    run=p.split('/')[-2]
    for l in open(p,errors='ignore'):
        if '"damage' in l or '"kind": "combat"' in l:
            try: e=json.loads(l)
            except Exception: continue
            k=e.get('kind'); kinds[k]+=1; sample.setdefault(k,l[:900])
            if k=='strike':
                v=e.get('preview')
                if not v or v.get('defender_wall_damage') or e['verb'] not in('ATTACK','RANGE_ATTACK'): continue
                g=J.get((run,e['turn'],(v['attacker_total_strength'],v['defender_total_strength']),e['unit_kind'][5:].lower()))
                if not g: continue
                hd=g[0]['hp'][1]; m=re.search(r'\](-?\d+)\[ENDCOLOR\] Damaged',json.dumps(v.get('defender_modifier_text') or {})); s=-int(m[1]) if m else 0
                if hd is None or sh(hd)!=s: continue
                P.append((v['attacker_total_strength'],v['defender_total_strength'],v['damage_to_defender'],e['hp'],hd))
print(kinds.most_common()); 
for k in sample:
    if k!='strike': print(k,sample[k])
P=[q for q in P if q[2]>0]
print('n',len(P))
def t(name,f):
    c=collections.Counter()
    for a,d,x,ha,hd in P:
        D=a+sh(ha)-(100-ha)/10-d-sh(hd)+(100-hd)/10
        c[x-max(1,min(100,f(D,ha,hd,a,d)))]+=1
    print(f'{name:30}',{k:round(100*v/len(P),1) for k,v in c.most_common(5)})
t('1.04 round',lambda D,*z:rnd(30*1.04**D))
t('266/256 round',lambda D,*z:rnd(30*(266/256)**D))
t('e.04 round',lambda D,*z:rnd(30*math.exp(.04*D)))
t('1.04 floor(+.4)',lambda D,*z:int(30*1.04**D+.4))
t('1.04 int 24 + 6',lambda D,*z:int(24*1.04**D)+int(6*1.04**D+.5))
t('fixed8 pow',lambda D,*z:rnd(30*int(1.04**D*256)/256))
# residual frac
b=collections.defaultdict(collections.Counter)
for a,d,x,ha,hd in P:
    D=a+sh(ha)-(100-ha)/10-d-sh(hd)+(100-hd)/10; y=30*1.04**D
    if y<100: b[round((y%1)*10)/10][x-math.floor(y)]+=1
for k in sorted(b): print(k,dict(b[k].most_common(4)))
print([(a-d,ha,hd,x,round(30*1.04**(a+sh(ha)-(100-ha)/10-d-sh(hd)+(100-hd)/10),2)) for a,d,x,ha,hd in P if ha==100 and hd==100 and x!=rnd(30*1.04**(a-d)) and a-d<31][:20])
