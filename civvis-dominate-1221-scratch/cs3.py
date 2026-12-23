import json,glob,re,math,collections,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
L=math.log(1.04); out=[]
def hurt(hp): return (100-hp)/10
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cit={}; ev=[]; prev={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); cit={}
            def walk(o,pl=None):
                if isinstance(o,dict):
                    pl=o.get('player',pl)
                    if 'ranged_strength' in o and 'defense' in o and 'x' in o: cit[o['x'],o['y']]=(o,pl)
                    for v in o.values(): walk(v,pl)
                elif isinstance(o,list):
                    for v in o: walk(v,pl)
            walk(e); continue
        if '"kind": "combat"' not in l: continue
        e=json.loads(l); a,d=e.get('attacker') or {},e.get('defender') or {}
        if d.get('type')!='unit': continue
        k=(e['turn'],d['player'],d['id'],d['x'],d['y'])
        if e.get('preview') and a.get('type')=='unit' and e['preview'].get('defender_total_strength') is not None:
            t=[re.sub(r'\[.*?\]','',x) for v in (e['preview'].get('defender_modifier_text') or {}).values() for x in v]
            # what depends on the attacker is not the city's to meet
            adj=sum(int(re.match(r'\s*([+-]\d+)',x).group(1)) for x in t if re.match(r'\s*[+-]\d+',x) and any(w in x for w in ('River','versus','against','Against','anti','Anti','vs')))
            prev.setdefault(k,[]).append((e['preview']['defender_total_strength']-adj+round(hurt(d['hp'])),d['hp'],e['preview'].get('damage_to_attacker')==0))
        if a.get('type')=='district' and (a['x'],a['y']) in cit:
            ev.append((k,a,d,e,cit[a['x'],a['y']][0]))
    for k,a,d,e,c in ev:
        if k not in prev or not any(x[2] for x in prev[k]) or not e['damage_to_defender'] or e['defender_killed']: continue
        base=st.median(x[0] for x in prev[k] if x[2]); dmg=e['damage_to_defender']
        if dmg<4: continue
        att=math.log(dmg/29.5)/L+base-hurt(d['hp'])
        out.append((a['player']==0,200-(a.get('hp') if a.get('hp') is not None else 200),c['ranged_strength'],att-c['ranged_strength'],dmg,d['kind'],f.split('/')[-2],e['turn']))
print(len(out))
for ours in (True,False):
    for lo,hi in ((0,1),(1,30),(30,70),(70,120),(120,201)):
        v=[x[3] for x in out if x[0]==ours and lo<=x[1]<hi]
        if v: print('ours' if ours else 'rival','damage',lo,'-',hi,'n',len(v),'median',round(st.median(v),1),'mean',round(st.mean(v),1),'sd',round(st.pstdev(v),1))
xs=[(x[1]/20,x[3]) for x in out if x[0]]; mx=st.mean(a for a,_ in xs); my=st.mean(b for _,b in xs)
sl=sum((a-mx)*(b-my) for a,b in xs)/sum((a-mx)**2 for a,_ in xs); print('slope per wound point',round(sl,2))
sea=C(); 
import random
def fit(v):
    mx=st.mean(a for a,_ in v); my=st.mean(b for _,b in v); d=sum((a-mx)**2 for a,_ in v); s=sum((a-mx)*(b-my) for a,b in v)/d if d else 0; return s,my-s*mx
random.seed(1); bs=sorted(fit([random.choice(xs) for _ in xs])[0] for _ in range(1000)); print('n',len(xs),'slope, intercept',[round(z,2) for z in fit(xs)],'95% of resamples',round(bs[25],2),round(bs[975],2))
U=json.load(open('/Users/civvis/CIVVIS/data/units.json')); by=collections.defaultdict(list)
for x in out:
    if x[0] and x[1]==0: by[(U.get(x[5][5:].lower()) or {}).get('domain') or 'land'].append(x[3])
print({k:(len(v),round(st.median(v),1),round(st.mean(v),1)) for k,v in by.items()})
z=collections.defaultdict(list)
for x in out:
    if x[0] and x[1]==0: z[x[5]].append(x[3])
print([(k,len(v),round(st.median(v),1)) for k,v in sorted(z.items(),key=lambda k:-len(k[1]))[:14]])
print('--- ships')
v=sorted(x[3] for x in out if x[0] and x[1]==0 and (U.get(x[5][5:].lower()) or {}).get('domain')=='sea'); print([round(q,1) for q in st.quantiles(v,n=10)]); h=C(int(x//3)*3 for x in v); print(sorted(h.items()))
v=sorted(x[3] for x in out if x[0] and x[1]==0 and (U.get(x[5][5:].lower()) or {}).get('domain')!='sea'); h=C(int(x//3)*3 for x in v); print('land',sorted(h.items()))
print(len({x[6] for x in out if (U.get(x[5][5:].lower()) or {}).get('domain')=='sea'}),'games')
