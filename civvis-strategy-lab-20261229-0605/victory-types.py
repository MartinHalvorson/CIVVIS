"""Identify which victory conditions actually account for changes in seat wins."""
from collections import Counter,defaultdict
import csv,gzip,json
from pathlib import Path
root=Path(__file__).resolve().parent
rows=defaultdict(list)
for r in csv.DictReader(gzip.open(root/'paired-games.csv.gz','rt')):
 rows[(r['run'],r['rule'])].append(r)
ans=[]
for record in csv.DictReader((root/'comparisons.csv').open()):
 name,rule=record['run'],record['rule']
 groups=defaultdict(list)
 for r in rows[name,rule]:groups[0 if record['category']=='code check' else int(r['block'])].append(r)
 assert len(groups)==len(record['start_seeds'].split()), (name,record['category'],len(groups))
 for block,group in sorted(groups.items()):
  labels=['base_','test_'];metrics=[]
  for r in group:
   for k in labels:
    assert int(r[k+'win'])==int(r[k+'winner']==r['seat'])
  def wins(k,condition):return Counter(r[k+'victory'] for r in group if r[k+'win']=='1' and condition(r))
  counts=[wins(k,lambda _:True)for k in labels];flips=[wins(k,lambda r:r['base_win']!=r['test_win'])for k in labels]
  kind=lambda k:Counter(r[k+'victory']for r in group if r[k+'win']=='0')
  net=sum(counts[1].values())-sum(counts[0].values());assert net==sum(flips[1].values())-sum(flips[0].values())
  row=dict(run=name,rule=rule,block=block,n=len(group),net=net,base_wins=counts[0],test_wins=counts[1],losses=flips[0],gains=flips[1],base_defeats=kind('base_'),test_defeats=kind('test_'))
  ans.append(row)
  if name in ('armed-whole','armed-unassisted','armed-science','trade-check') or name.startswith('uu-whole'):print(name,rule[:5],block,net,[dict(c)for c in counts],[dict(c)for c in flips])
 n1,n2=[sum(int(r[k+'win'])for r in rows[name,rule])for k in labels];assert (n1,n2)==tuple(int(record[k+'_wins'])for k in ['base','test'])
(root/'outcomes-by-block.json').write_text(json.dumps(ans,indent=1)+'\n')
