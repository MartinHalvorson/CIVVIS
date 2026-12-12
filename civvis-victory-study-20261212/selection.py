from meta import *
import ledgerhistory as history
from math import erfc,sqrt
from statistics import NormalDist
def fdr(pvals):
 keys=sorted(pvals,key=pvals.get)
 adjusted={};q=1
 for i in reversed(range(len(keys))):
  t=keys[i];q=min(q,pvals[t]*len(keys)/(i+1))
  adjusted[t]=q
 return adjusted
def hetero(bs,t,adjusted=False):
 delta,se=('adjusted_pp','adjusted_se_pp')if adjusted else('win_delta_pp','win_se_pp')
 x=[(g[delta],g[se])for b in bs if (g:=b['genes'].get(t)) and g[delta]!=None and (g[se]or 0)>0]
 if len(x)<2:return (0,0,0)
 w=sum(1/s**2 for v,s in x);m=sum(v/s**2 for v,s in x)/w
 q=sum(((v-m)/s)**2 for v,s in x)
 tau=max(0,(q-(len(x)-1))/(w-sum(1/s**4 for v,s in x)/w))
 w2=sum(1/(s**2+tau)for v,s in x)
 rem=sum(v/(s**2+tau)for v,s in x)/w2
 return (rem,sqrt(1/w2),max(0.,1-(len(x)-1)/q)if q else 0)
def go():
 bs=[b for b in json.loads((d/'batches.json').read_bytes()) if b['r']!='old']
 p={r['t']:r for r in json.loads((d/'metas.json').read_bytes())}
 hist=history.read()
 earlier=depl('fa29ddc336^')-depl('fa29ddc336')
 universe={t for t,v in reg.items() if v.kind=='Kind::Production'and t in depl('HEAD')}
 active={l:make(l,'base').active |universe for l in refs}
 groups={'Nov12': earlier,'Nov28':held,'Science':dropped('science'),'Culture':dropped('culture')}
 groups.update({'Any':set().union(*groups.values()),'SinceOct':set().union(*(pre-next_ for (_,pre),(_,next_) in zip(hist,hist[1:])))})
 for l in refs:
  groups['absent_'+l]=groups['Any']-active[l]
 out={}
 for k,v in groups.items():
  if not v:continue
  valid={t for t in v if t in p and p[t]['n']}
  sig=fdr({t:erfc(abs(p[t]['z'])/sqrt(2))for t in valid})
  out[k]=sig
  print(k,len(v),len(valid),len(valid&active['science']),len(valid&active['culture']),'fdr+',sum(x<.05 and p[t]['z']>0 for t,x in sig.items()),'fdr-',sum(x<.05 and p[t]['z']<0 for t,x in sig.items()),'paired adj',sum(abs(p[t]['adj'])>=3 and abs(p[t]['z'])>=3 for t in valid))
  if k in ('Nov28','absent_culture','absent_science'):
   print('sig',[(t,round(p[t]['z'],2),round(x,4)) for t,x in sig.items() if x<0.05])
 rows=[]
 for t in sorted(groups['Any']|groups['SinceOct']):
  if t not in p:continue
  m=p[t];pi=hetero(bs,t);az=stat(bs,t,'adjusted_pp','adjusted_se_pp')
  rows.append(dict(tag=t,groups=[k for k,v in groups.items()if t in v],active=[l for l in refs if t in active[l]],batches=m['n'],positive=m['pos'],mean=m['m'],se=m['se'],z=m['z'],adjusted=az[1],adjse=az[2],DL=pi[0],DLse=pi[1],I2=pi[2],compute=m['compute'],tech_z=m['tech'],q=out['Any'].get(t)))
 (d/'selection.json').write_text(json.dumps(rows))
 for r in sorted((r for r in rows if r['q']is not None and r['q']<.05 and r['z']>0),key=lambda r:-r['z'])[:15]:
  print(r['tag'],round(r['mean'],2),round(r['z'],2),'active',len(r['active']),r['positive'],round(r['I2'],2))
if __name__=='__main__':go()
