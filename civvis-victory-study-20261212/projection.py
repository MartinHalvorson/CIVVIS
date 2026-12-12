from budget import *
from pathlib import Path
import time, json,math,os,sys,statistics as st
def hours(j,blocks):
 return sum((n*sec/j/3600)for n,sec in blocks)
def nleft(l,labels):
 n=0
 for label in labels:
  f=d/'pilot'/l/(label+'.jsonl')
  n+=48-(len(f.read_text().splitlines())if f.exists()else 0)
 return n
def samples(l):
 data=[]
 for f in (d/'pilot'/l).glob('*.cpu'):
  for row in f.read_text().splitlines():
   x=json.loads(row)
   n=len(x['seeds'])
   if n<7:continue
   data.append((f.stat().st_mtime,x['jobs'],x['seconds']/n,x['jobs']*x['wall']/n))
 return sorted(data)
def project():
 lanes=['science','culture']
 data={l:samples(l)for l in lanes}
 speed=[duration/cpu for l in lanes for tm,jobs,cpu,duration in data[l]if tm>time.time()-3000]
 slowdown=st.median(speed) if speed else 10
 if len(sys.argv)>1:slowdown=float(sys.argv[1])
 speed={l:st.fmean(v[2] for v in data[l][-15:])*slowdown for l in lanes}
 print('wall per CPU',round(slowdown,1),'seconds per job',*[f'{k} {v:.1f}'for k,v in speed.items()])
 limits=[]
 for script,default in [('pilot',5),('supplement',4),('focused',6),('factor',4)]:
  f=next((p for p in [d/'pilot.jobs',d/(script+'.jobs')] if p.exists()),None)
  j=int(f.read_text()) if f else default
  groups=arm_lists(script+'.py')
  n={l:nleft(l,groups[l])for l in lanes}
  eff=hours(j,[(n[l],speed[l])for l in lanes])
  limits.append(eff)
  print(script,j,sum(n.values()),'remaining',round(eff,1),stamp(eff),'@6',stamp(eff*j/6))
 print('available after @6',round((1797146170-time.time())/3600-max([t*j/6 for t,j in zip(limits,[5,4,6,4])]),1))
 print('pairs/lane at original jobs then 18 before last 2h',int((1797146170-time.time()-7200-max(limits)*3600)*18/(sum(speed.values())*2)))
 for k in ['current','old','contact','priorLate','priorBoth']:
  fs=sorted((d/'model'/k).glob('*.jsonl'))
  games=[json.loads(r)for p in fs for r in p.read_text().splitlines()[1:]]
  x=[r for r in games if r['seat']==0]
  print(k,len(x),'cpu',round(st.fmean(r['cpu_secs']for r in x),1),'per game',round((192-len(x))*st.fmean(r['cpu_secs']for r in x)*slowdown/3/3600,1),'h remaining for arm @3')
if __name__=='__main__':project()
