from marks import *
import random,math,statistics
def fisher(a,b,c,f):
 # exact hypergeometric, two-sided
 n=a+b+c+f;w=a+c;r=a+b
 p=lambda k:math.comb(w,k)*math.comb(n-w,r-k)
 ref=p(a)
 return min(1.,sum(p(k)for k in range(max(0,r-(n-w)),min(r,w)+1) if p(k)<=ref)/math.comb(n,r))
def estim(g,k):
 x=[r[k]for r in g if r.get(k)!=None]
 if not x:return '-'
 return f'{mean(x):.2f}/{len(x)}'
def test(a,b,k,pair=('mask','leader'),shuffle=0):
 # overlap-weighted on exact categorical keys. No extrapolation outside common support.
 groups=defaultdict(lambda:[[],[]])
 for i,g in enumerate((a,b)):
  for r in g:
   if r.get(k)==None:continue
   key=tuple(r[j]for j in pair)
   groups[key][i].append(float(r[k]))
 w=[]; vals=[];ns=[0,0];random.seed(41)
 s1=s2=0
 for x,y in groups.values():
  if x and y:
   u=len(x)*len(y)/(len(x)+len(y))
   w.append(u);ns[0]+=len(x);ns[1]+=len(y)
   s1+=u*statistics.fmean(x);s2+=u*statistics.fmean(y)
   vals.append((x+y,len(x),u))
 if not w:return '-'
 p=0
 for j in range(shuffle):
  r=0
  for xy,i,u in vals:
   random.shuffle(xy);r+=u*(statistics.fmean(xy[i:])-statistics.fmean(xy[:i]))
  if abs(r)>=abs(s2-s1)-1e-8:p+=1
 z=f'{s1/sum(w):.2f}->{s2/sum(w):.2f} ({(s2-s1)/sum(w):+.2f};{ns[0]}/{ns[1]}, {len(w)})'
 if shuffle:z+=f' perm {(1+p)/(1+shuffle):.3f}'
 return z
def overlap(a,b,keys,pair=('mask','leader'),shuffle=0):
 print('match',pair,len(a),len(b))
 for k in keys.split():
  print(k,estim(a,k),estim(b,k),'exact',test(a,b,k,pair,shuffle))
def data(l):
 rows=live(l);table={r['tag']:r for r in marked(l)}
 for r in rows:
  if r['tag']in table:
   # Preserve original summary metrics ('cities100' etc). Derived series end in _100.
   x=table[r['tag']]
   r.update({k:v for k,v in x.items()if k not in r})
   for k,t in [('cold_war',145),('concert',155),('t5theater',100),('t1lab',140),('rocketry',145)]:
    r[k+str(t)]=int((r.get(k)or 999)<=t)
   r['min_cold_war']=min(176,r.get('cold_war')or 176)
  r['earlyCities']=int('early-cities-keep-their-distance'in r['genome'])
  r['campaign2']=int('city-campaign-2'in r['genome'])
  r['droppedDeck']=int('culture-deck-seats-the-great-person-cards'in r['genome'])
  r['newStatic']=int('science-victory-drive-2'in r['genome'])
  r['fivecamp100']=int((r.get('campuses100')or 0)>=5)
  r['tech45']=int((r.get('techs150')or 0)>=45)
  r['theater5']=int((r.get('theater_100')or 0)>=5)
  r['faith75']=int((r.get('faith_per_turn_150')or 0)>=75)
  r['fast90']=int((r.get('culture_100')or 0)>=75)
  r['met100']=int('cities100'in r)
  r['met150']=int('techs150'in r)
 return rows
def summary(l):
 x=data(l)
 y=[r for r in x if r['cohort']!='T12 modded'and (not r['dpi']if l=='science'else r['mask']=='--')]
 pre,cut,rtn,rearm=[[r for r in y if r['cohort']==s]for s in ['T7 pre','T7 cut','T7 return','T11 restored']]
 print(l,'diplomatic disabled, n win own rivalScience, died, reach mark, tech45 or >=5 theaters t100')
 for tag,a in group(y, ['Nov16-21','T7 pre','T7 cut','T7 return','T11 restored']):
  print(tag,*[len(a)]+[sum(r[k] for r in a)for k in ('won','own','rival_science','dead','met100','met150','tech45' if l=='science'else 'theater5')])
 fields='cities100 population100 campuses100 science100 science150 techs150 tech45 port150' if l=='science'else 'cities100 population100 theater_100 culture_100 culture_150 faith_per_turn_150 works_150 cold_war145 concert155 concerts ctourism min_cold_war'
 overlap(pre,cut,fields)
 overlap(cut,rearm,fields)
 a=[r for r in rearm if not r['newStatic']]
 print(l,'T11 historical arms')
 for k in ['earlyCities','campaign2']:
  b,c=[[r for r in a if r[k]==v]for v in (0,1)]
  print(k,sum(r['own']for r in b),sum(r['own']for r in c))
  overlap(b,c,'own '+fields,pair=('day','mask'),shuffle=500 if k=='earlyCities' else 0)
if __name__=='__main__':
 for l in refs:summary(l)
