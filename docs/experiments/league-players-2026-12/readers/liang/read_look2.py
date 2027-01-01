import json,math,collections
R=[]
for l in open('liang/look2.jsonl'):
    r=json.loads(l)
    if r.get('kind')=='game' and r['player_target'] in('science','civvis'): r['p']=r.get('project_turns') or {}; R.append(r)
d=lambda x:0 if not x else (x-10000)/10 if x>=9000 else x
def arm(r):
    if not r['p'].get('exp_liang'): return 'none'
    return 'FIRST' if r['p'].get('exp_liang_first') else 'HERSON'
by=collections.defaultdict(list)
for r in R: by[arm(r)].append(r)
print({k:len(v) for k,v in by.items()}, 'tables',len({r['seed'] for r in R}))
m=lambda v:sum(v)/max(1,len(v))
def se(v): 
    a=m(v); return math.sqrt(sum((x-a)**2 for x in v)/max(1,len(v)-1)/max(1,len(v)))
for t in (60,80,100,120,125):
    print('parks t%d'%t,{k:round(m([d(r['p'].get('am%d:parks'%t)) for r in v]),2) for k,v in by.items()})
at=lambda r,f,t:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0)
for f in('production','science','culture','cities'):
    for t in(60,80,100,125):
        n=[at(r,f,t) for r in by['none']]
        out=[]
        for k in('HERSON','FIRST'):
            v=[at(r,f,t) for r in by[k]]; diff=m(v)-m(n); e=math.hypot(se(v),se(n)); out.append(f'{k} {diff:+.1f} (z {diff/e if e else 0:+.1f})')
        print(f'{f} t{t} none {m(n):.1f}',*out)
ks=sorted({k for r in R for k in r['p'] if k.startswith('exp_park:')})
for k in ks: print(k,{a:round(m([r['p'].get(k,0) for r in v]),1) for a,v in by.items()})
for t in (60,80,100):
    print('titles t%d'%t,{a:{k.split(':',1)[1]:round(m([d(r['p'].get(k)) for r in v]),2) for k in ['am%d:gov:liang'%t]+['am%d:title:liang:%s'%(t,x) for x in('reinforced_materials','parks_and_recreation','guildmaster')]} for a,v in by.items()})
