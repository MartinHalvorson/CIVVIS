from package_study import *
from math import erfc,sqrt,comb
def readpaper(path):
 p=read(path)
 assert p['shape']=='standard' and p['seats']==p['games']*6
 info=p['profile']
 assert info['design']=='independent'and not info['build']['dirty']
 symbols={g['tag']:g for g in p['genes']}
 first,last=p['batch']['seed_window_played']
 led=read(d/'batches.json')
 assert not any(min(last,b['seed'][1])>=max(first,b['seed'][0])for b in led)
 return p,symbols
def check(path):
 p,s=readpaper(path)
 g=read(d/'selection.json')
 print(p['games'],p['profile'].get('victory_mask'),p['profile']['build']['commit'][:10],p['batch']['seed_window_played'])
 f=[q for q in g if q.get('q')!=None and q['q']<.05]
 rows=[]
 for r in sorted(g,key=lambda q:q['z']):
  u=s.get(r['tag'])
  if u and u['win_delta_pp']!=None and u['win_se_pp']:
   z=u['win_delta_pp']/u['win_se_pp']
   rows.append(dict(tag=r['tag'],delta=u['win_delta_pp'],se=u['win_se_pp'],adj=u['adjusted_pp'],adjse=u['adjusted_se_pp'],discovery=r in f))
   if r in f or r['tag'] in ['naval-recon','never-an-empty-queue-3','science-victory-drive']:
    print(r['tag'],round(r['mean'],2),round(u['win_delta_pp'],2),round(z,2),'~',round(u['adjusted_pp'],2))
 signed={r['tag']:r['delta'] for r in rows}
 for keep in (True,False):
  sel=[r for r in f if (r['z']>0)==keep and r['tag']in signed]
  print(keep,len(sel),sum(signed[r['tag']]*r['z']>0 for r in sel))
 return rows
if __name__=='__main__':
 rows=check(d/'7048.json')
 dump_csv(out/'later.csv',rows)
