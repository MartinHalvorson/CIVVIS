from pairs import LAB
import collections as C,json,gzip,sys
def axial(u):return u['x']-u['y']//2,u['y']
def dist(u,v):
 a,b=axial(u);c,d=axial(v);return max(abs(a-c),abs(b-d),abs(a+b-c-d))
root=LAB/'uu-host';a=root/sys.argv[1]
groups=C.defaultdict(dict)
for r in json.load(open(a/'host-details.json')):
 if not(r['old_q'] and (r['old_q']['p']==1 or (r['head']=='UNIT_SETTLER'and r['old_q']['p']==2))and r['spent']>0 and sum(r['soldiers'].values())and not r['war']):continue
 groups[r['tag']][r['t'],r['f']]=r
for k,days in groups.items():
 for l in gzip.open(root/(k+'.gz')):
  if b'"state"'not in l:continue
  z=json.loads(l)
  if z['kind']!='state' or not(r:=days.get((z['turn'],z.get('frame',0)))):continue
  c=next(c for c in z['cities']if c['id']==r['cid'])
  print(k[-10:],r['t'],r['f'],r['city'],r['head'],r['old_t'],r['new']['p'],c['damage'],[(u.get('type',u.get('combat')),dist(c,u))for u in z.get('hostiles',[])],[(u.get('civ'),u.get('at_war'))for u in z.get('minors',[]) if u.get('at_war')])
