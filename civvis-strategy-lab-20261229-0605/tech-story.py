"""Explain exploration of completed technologies through the two previous profiles."""
import csv,statistics as st,gzip,math,json,collections as C
def mean(q):
 mean=st.fmean(q);err=st.stdev(q)/math.sqrt(len(q))
 return f'{mean:+.2f} ± {err:.2f}'.replace('-', '−')
label='science-campus-and-library-pass-the-claims'
with gzip.open('paired-games.csv.gz','rt')as inp:
 raw=[v for v in csv.DictReader(inp) if v['run']=='early-scout' and v['rule']==label]
assert len(raw)==72
def paired(k,t):
 col=f'{k}_{t}'
 return [float(r['test_'+col])-float(r['base_'+col])for r in raw if (r['test_'+col]and r['base_'+col])]
tech=list(csv.DictReader(open('technology-60.csv')))
sig=sorted([r for r in tech if float(r['holm_p'])<.05],key=lambda r:float(r['holm_p']))
qualified=[r for r in tech if int(r['test_holds'])>=int(r['base_holds'])and float(r['techs_delta'])>=1 and int(r['all_blocks_gain'])and r['run']not in ('feudal-pilot','feudal-unassisted')and (r['rule']or'')]
best=max(tech,key=lambda x:float(x['techs_delta']))
assert best['rule']==label and not qualified
lines=['### Which rules close the early research gap?','',
 'The largest increase in completed technologies at turn 60 came from letting Campuses and Libraries go ahead of other claims. In the 72-map assisted Science pilot from 1862905000 at `5edb512d6e`, 39 seats knew more technologies, 14 knew fewer and every seat still had a city. The time saved came at the cost of growth and defence. Wins went from 38 to 35, with four gains and seven losses.','',
 '| Turn | Pairs | Technologies | Cities | Population | Science | Production | Military |','|---:|---:|---:|---:|---:|---:|---:|---:|']
for turn in [40,60,100]:
 v=[paired(k,turn)for k in ('techs','cities','population','science','production','military')]
 assert len(set(map(len,v)))==1;lines.append('| '+' | '.join([str(turn),str(len(v[0]))]+[mean(z)for z in v])+' |')
lines+=['',f'This comparison emerged from looking across all {len(tech)} contrasts. Take the paired difference in the seat’s completed technologies at turn 60. Every game with both counts enters. There were {sum(int(r["pairs"])-int(r["n"])for r in tech)} pairs without both. For each contrast, compare the absolute sum to all ways of assigning plus or minus signs to those magnitudes. The two-sided probability assumes exchangeable signs under no effect. Apply Holm’s correction across this one outcome, retaining repeated controls and inert tests. The following comparisons have an adjusted probability below 0.05.','',
 '| Trial | Change | Techs at 60 | Both still hold cities | Net seats with a city | Adjusted p |','|---|---|---:|---:|---:|---:|']
for r in sig:
 lines.append('| %s | %s | %+.2f ± %.2f | %+.2f ± %.2f | %+d | %.4g |'%(r['run'],r['experiment'],float(r['techs_delta']),float(r['techs_se']),float(r['both_holding_delta']),float(r['both_holding_se']),int(r['test_holds'])-int(r['base_holds']),float(r['holm_p'])))
lines+=['','The fourth column restricts the mean difference to maps on which both seats held a city. A rule can change whether a seat qualifies. The fifth column includes all pairs. None of the repeated rule tests gained a full technology on average, gained in both blocks and kept as many seats alive with a city. The search is exploratory. Neither a small probability here nor a better technology count proves a victory benefit. See `technology-60.csv` for all contrasts.']
open('research-screen.md','w').write('\n'.join(lines)+'\n')
