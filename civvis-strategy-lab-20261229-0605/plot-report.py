import runpy,sys,collections as C,statistics as S,json
from pairs import LAB
z=runpy.run_path(str(LAB/'cash-report.py'));stats=z['stats']
def rows(source):
 for a in z['results']('plots-'+source+'.json'):
  if not a['yields']:continue
  matches=[p for p in a['city']['idle']if all(x>=y for x,y in zip(p[1],a['yields']))]
  yield dict(a,same=len(matches),options=matches,anybetter=any(v[1]!=a['yields']for v in matches))
if __name__=='__main__':
 for k in sys.argv[1:]:
  if k.startswith('--'):continue
  d=list(rows(k));print(k,'n, unused, Gold, mean turns, district')
  for name,f in [('plain',lambda a:a['kind'] in ('plain12','plain13','plain22')),('12',lambda a:a['kind']=='plain12'),('22',lambda a:a['kind']=='plain22'),('13',lambda a:a['kind']=='plain13'),('special',lambda a:a['kind']=='special')]:
   for repeat in (True,False):
    r=[a for a in d if f(a)and bool(a['same'])==repeat]
    if not r:continue
    print(name,repeat,*stats(r),'games',len(set(a['tag']for a in r)),'T1',sum(a['t']+1 in a['worked'] for a in r))
  if '--detail'in sys.argv:
   for a in d:
    if a['same'] and a['kind']!='special':
     print(a['city']['name'],a['t'],a['kind'],a['price'],a['same'],a['city']['turns'],a['reason'],len(a['worked']),a['options'][0][1])
