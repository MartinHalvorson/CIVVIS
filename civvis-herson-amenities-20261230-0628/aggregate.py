import random,math,json,collections as C,statistics as st,csv
sets=['study','recent','holdout'];tapes=json.load(open('tapes.json'));rng=random.Random(130259)
def bootstrap(values):
 y=sorted(sum(rng.choices(values,k=len(values)))/len(values) for _ in range(20000))
 return [y[499],y[19499]]
def exact(up,down):
 n=up+down
 return min(1,2*sum(math.comb(n,i) for i in range(min(up,down)+1))/(2**n))
report={}
with open('trade-rounds.csv','w')as f:
 output=csv.writer(f);output.writerow('cohort tag difficulty turn before after requested_before requested_min_after requested_max_after asked closed'.split())
 for lab in sets:
  vals={k:0 for k,r in tapes.items()if r['label']==lab}
  a=json.load(open(lab+'-paired.json'))
  changed=c=risks=0
  for d in a:
   if d['old']!=d['new']:changed+=1
   before,low,high=d['bounds'];assert low==high
   vals[d['tag']]+=low-before
   if low>before:
    for x in d['deal_closed']:
     if any(d['menu'][p]==[x['gave'].split(';')[0]]and d['observed'][p]==None for p in d['old']):risks+=1
   output.writerow([lab,d['tag'],tapes[d['tag']]['level'],d['t'],' '.join(d['old']),' '.join(d['new']),before,low,high,len(d['old']),len(d['deal_closed'])])
  values=list(vals.values());win=sum(x>0 for x in values);loss=sum(x<0 for x in values)
  stats=dict(panel=len(vals),usable=len(set(r['tag'] for r in a)),rounds=len(a),changed=changed,slots=sum(len(d['old'])for d in a),old=sum(d['bounds'][0]for d in a),new=sum(d['bounds'][1]for d in a),gains=win,losses=loss,per_game=st.mean(values),p=exact(win,loss),bootstrap=bootstrap(values),closed_contested=risks)
  print(lab,stats);report[lab]=stats
json.dump(report,open('trade-effect.json','w'),indent=1)
