import json,gzip,sys,collections as C
a=json.load(open('cases.json'));s=sys.argv[1];q=next(q for t,q in a.items() if t.endswith(s+'Z'))
print(q['tag'],q['lane']);z=json.load(open('active.json'))[q['tag']];print(z['rev'],[g for g in z['g'] if 'settle' in g])
ids=list(map(int,sys.argv[2:]));p={};count=C.Counter();acts=C.defaultdict(list)
for l in gzip.open(q['file']):
 if not any(str(k).encode()in l for k in ids):continue
 x=json.loads(l);t=x.get('turn',-1)
 if x['kind']=='state'and t not in p:
  us=[u for u in x['units']if u['id']in ids]
  if not us:continue
  if t%10==0 or not p: print(t,[(c['id'],c['x'],c['y'],c['pop'])for c in x['cities']][:8],[(u['id'],u['x'],u['y'],u['moves'],u.get('activity'),u['embarked'],u.get('formation_count'))for u in us],sum(r.get('at_war',0)for r in x['rivals']))
  p[t]=[(u['x'],u['y'])for u in us]
 elif x.get('subject')in ids or x.get('unit')in ids:
  k=(x['kind'],x.get('verb'),x.get('reason'));count[k]+=1;acts[t].append(x)
print(len(p), min(p),max(p),count.most_common(11))
for t in sorted(acts)[:3]: print(t,str(acts[t])[:258])
