import json,glob,re,math,collections,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; C=collections.Counter
L=math.log(1.04); out=[]
def hurt(hp): return (100-hp)/10
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cit={}; ev=[]; prev={}; ctx={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); cit={}; ctx=dict(pol=e['policies'],gov=e['government'],ga=e.get('golden_age'),her=e.get('heroic_golden_age'),dark=e.get('dark_age'))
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
            prev.setdefault(k,[]).append((e['preview']['defender_total_strength']-adj+round(hurt(d['hp'])),d['hp'],e['preview'].get('damage_to_attacker')==0,tuple(re.sub(r'[+-]\d+\s*','',x).strip()[:50] for x in t)))
        if a.get('type')=='district' and (a['x'],a['y']) in cit:
            ev.append((k,a,d,e,cit[a['x'],a['y']][0],ctx))
    for k,a,d,e,c,cx in ev:
        if k not in prev or not any(x[2] for x in prev[k]) or not e['damage_to_defender'] or e['defender_killed']: continue
        base=st.median(x[0] for x in prev[k] if x[2]); dmg=e['damage_to_defender']
        if dmg<4: continue
        att=math.log(dmg/29.5)/L+base-hurt(d['hp'])
        out.append((a['player']==0,200-(a.get('hp') if a.get('hp') is not None else 200),c['ranged_strength'],att-c['ranged_strength'],dmg,d['kind'],f.split('/')[-2],e['turn'],cx,prev[k][0],c.get('defense')))

o=[x for x in out if x[0] and x[1]==0]; m=st.mean(x[3] for x in o); print(len(o),round(m,2))
def eff(name,key):
    b=collections.defaultdict(list)
    for x in o:
        for k in key(x): b[k].append(x[3])
    r=[]
    for k,v in b.items():
        w=[x[3] for x in o if k not in key(x)]
        if len(v)>=25 and len(w)>=25: d=st.mean(v)-st.mean(w); se=(st.pvariance(v)/len(v)+st.pvariance(w)/len(w))**.5; r.append((round(d/se,1),k,len(v),round(st.mean(v),1),round(st.mean(w),1)))
    r.sort(key=lambda z:-abs(z[0])); print('##',name); [print('  ',z) for z in r[:9]]
eff('policy',lambda x:x[8]['pol']); eff('government',lambda x:[x[8]['gov']]); eff('age',lambda x:[('golden',bool(x[8]['ga'])),('dark',bool(x[8]['dark']))]); eff('defender text',lambda x:list(x[9][3])); eff('run',lambda x:[x[6]]); eff('defender hp',lambda x:['full' if x[9][1]==100 else 'hurt'])
b=collections.defaultdict(list)
for x in o: b[x[2]//10*10].append(x[3])
print({k:(len(v),round(st.mean(v),1)) for k,v in sorted(b.items())})
print('=== clean')
def exp_(x): return 35*1.04**(x[3]-x[3]) 
c=[]
for x in o:
    if any('Golden Age' in t for t in x[9][3]): continue
    b=x[9][0]-hurt(x[9][1])   # defender's strength
    att=x[2]+(5 if 'POLICY_BASTIONS' in x[8]['pol'] else 0)
    c.append((x[3]-(5 if 'POLICY_BASTIONS' in x[8]['pol'] else 0),35*1.04**(att-b),x))
# the target's hit points at the strike decide whether a hard roll could have been censored
print(len(c),round(st.mean(v[0] for v in c),2))
sel=[v for v in c if v[1]*1.15<v[2][9][1]]; print('could not have died',len(sel),round(st.mean(v[0] for v in sel),2),'median',round(st.median(v[0] for v in sel),2))
b=collections.defaultdict(list)
for v in sel: b[v[2][2]//10*10].append(v[0])
print({k:(len(v),round(st.mean(v),1)) for k,v in sorted(b.items())})
full=[v for v in sel if v[2][9][1]==100]; print('full health',len(full),round(st.mean(v[0] for v in full),2)); o=[v[2] for v in sel]; o=[tuple(list(x[:3])+[x[3]-(5 if 'POLICY_BASTIONS' in x[8]['pol'] else 0)]+list(x[4:])) for x in o]
eff('policy',lambda x:x[8]['pol']); eff('defender text',lambda x:list(x[9][3])); eff('run',lambda x:[x[6]]); eff('kind',lambda x:[x[5]])
