"""arms.py ROWS: nested arms and work marks of PREREG's eight coins."""
import json,sys
import read_groups as G
R=[r for r in map(json.loads,open(sys.argv[1])) if r.get('kind')=='game' and r['player_target'] in('science','civvis')]
pt=lambda r:r.get('project_turns') or {}
h=lambda r,c:bool(pt(r).get(c))
dec=lambda x:(x-10000)/10 if x>=9000 else x
am=lambda r,k:dec(pt(r).get(k,10000))
tr=lambda r,f,t:next((x.get(f) or 0 for x in r['trace'] if x['turn']==t),0)
def plan(r):
    for x in r['victory_portfolio']['trace']:
        if x.get('posture')=='science': return x['turn']
    return 150
def use(cols,names):
    G.NAMES=names; code={(r['seed'],r['seat']):sum(1<<j for j,f in enumerate(cols) if f(r)) for r in R}; G.bits=lambda s,p:code[s,p]
def show(n,y):
    b,e,_=G.fit(R,y); print(f'  {n:22s} mean {sum(map(y,R))/len(R):7.2f}  '+'  '.join(f'{m} {v:+.2f} ({s:.2f}, z {v/s if s else 0:+.1f})' for m,v,s in zip(G.NAMES,b,e)))
C=lambda c:(lambda r:h(r,c))
def arm(a,b): return [(lambda r:h(r,a) and not h(r,b)),(lambda r:h(r,a) and h(r,b))]
others=lambda *x:[C(c) for c in x]
camp=arm('exp_count_campus','exp_count_campus_more'); com=arm('exp_commit','exp_commit_sooner')
use(camp+com+others('exp_count_gold','exp_learn_mid','exp_learn_early','exp_medina'),['CAMPUS2','CAMPUS4','PLAN75','PLAN50','GOLD','MID','EARLY','MEDINA'])
Y=[('wins per 100',lambda r:100*r['win'])]
Y+=[(f'campus t{t}',lambda r,t=t:am(r,f'am{t}:n:campus')) for t in(60,80,100)]+[(f'hub t{t}',lambda r,t=t:am(r,f'am{t}:n:commercial_hub')) for t in(60,80)]
Y+=[('library t80',lambda r:am(r,'am80:n:library')),('zone t80',lambda r:am(r,'am80:n:industrial_zone')),('cities t60',lambda r:am(r,'am60:cities')),('cities t100',lambda r:am(r,'am100:cities')),('medina t100',lambda r:100*(am(r,'am100:card:medina_quarter')>0)),('plan on science',plan),('techs t100',lambda r:tr(r,'techs',100)),('techs t125',lambda r:tr(r,'techs',125)),('science t80',lambda r:tr(r,'science',80)),('science t100',lambda r:tr(r,'science',100)),('science t125',lambda r:tr(r,'science',125)),('production t100',lambda r:tr(r,'production',100)),('production t125',lambda r:tr(r,'production',125))]
for n,y in Y: show(n,y)
def med(f):
    v=sorted(plan(r) for r in R if f(r)); return v[len(v)//2],len(v)
print('plan first on science, median: none',med(lambda r:not h(r,'exp_commit')),'75',med(com[0]),'50',med(com[1]))
print('medina held t100 with the coin',sum(am(r,'am100:card:medina_quarter')>0 for r in R if h(r,'exp_medina')),sum(h(r,'exp_medina') for r in R),'cards like it',sorted({k for r in R[:200] for k in pt(r) if 'medina' in k})[:8])
nan=lambda r:pt(r).get('sptech:nanotechnology') or 155
last=lambda r:min(pt(r).get('exoplanet_expedition') or 155,155)
for n,y in(('satellite turn',lambda r:pt(r).get('launch_earth_satellite') or 155),('nanotech turn',nan),('last ship turn',last)): show(n,y)
