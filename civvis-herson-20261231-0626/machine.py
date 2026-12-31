import json,collections
from pathlib import Path
from reduce import *
def group(name):
 return [r for r in json.load(open('cases.json'))if r['group']==name]
def summary(case):
 x=load(case['tag']);rows=x['states'];out={k:v for k,v in case.items()if k not in ['file','genes','revision','sha']}
 out['revision']=','.join(case['revision'])
 for g in ['chemistry-before-the-rocket','power-the-laboratory-2','campus-building-claims-the-queue','science-victory-drive']:
  out[g]=int(g in case['genes'])
 n=collections.Counter()
 for s in rows:
  t=s['turn'];cc=s['cities'];th=s['techs']
  active=[c for c in cc if c['has'][2]]
  lit=[c for c in active if (c['power']or{}).get('fully_powered')]
  uni=[c for c in cc if c['has'][1]]
  grantscount=sum(c['head']==grants for c in cc)
  for key,ok in [('campus',any(c['campus']for c in cc)),('library',any(c['has'][0]for c in cc)),('university',bool(uni)),('lab',bool(active)),('powered_lab',bool(lit)),('spaceport',any(c['space']for c in cc)),('grants',grantscount),('oxford_option',any(oxford in c['offers']for c in cc)),('oxford_started',any(c['head']==oxford for c in cc)),('oxford',any(oxford in c['wonders']for c in cc)),('chem_ready',any(z['t']=='TECH_CHEMISTRY' for z in s['research_quotes']or[]))]:
   if ok:out.setdefault(key,t)
  for k in ('education','chemistry','rocketry','industrialization','radio','scientific_theory','satellites','nanotechnology','smart_materials'):
   if 'TECH_'+k.upper() in th: out.setdefault(k,t)
  for k in s.get('science_projects')or[]:out.setdefault(str(k),t)
  if t in (80,100,120,130,140,150,160):
   for k,v in dict(campuses=sum(c['campus']for c in cc),libraries=sum(c['has'][0]for c in cc),universities=len(uni),labs=len(active),powered=len(lit),production=sum(c['prod']for c in cc),techs=len(th),science=s['science'],cities=len(cc),war=s['war']).items():out[k+str(t)]=v
  n['observed']+=1;n['labturns']+=len(active);n['poweredturns']+=len(lit);n['grantturns']+=grantscount
  for c in cc:
   for family,labels,has in zip(('lib','uni','lab'),families,c['has']):
    offer=next((c['offers'][k] for k in labels if k in c['offers']),None)
    if not offer or has or c['damaged']:continue
    n[family+'available']+=1
    if c['head'] in labels:continue
    n[family+'idle']+=int(not c['head'])
    n[family+'waiting']+=1
    if c['head']==grants:n[family+'overlap']+=1
    if offer.get('pr',0)>0:n[family+'paused']+=1
    if 0<offer.get('p',-1)<=8 and c['head']:n[family+'short_wait']+=1
 out.update(n)
 return out
def write_csv(name,rows):
 import csv
 with open(name+'.csv','w') as f:
  w=csv.DictWriter(f,fieldnames=list(dict.fromkeys(k for row in rows for k in row)));w.writeheader();w.writerows(rows)
if __name__=='__main__':
 data=[summary(c) for c in group(sys.argv[1])]
 write_csv(sys.argv[1],data)
 print(len(data),list(data[0])[:8])
