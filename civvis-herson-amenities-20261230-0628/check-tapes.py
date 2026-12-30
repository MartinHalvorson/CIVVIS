import json,gzip,collections as c,hashlib
a=json.load(open('cases.json'))
ids=c.defaultdict(list);maps=c.defaultdict(list);fields=set();starts=c.defaultdict(list)
records={}
for k,q in a.items():
 s={};tiles=[]
 for l in gzip.open(q['file']):
  z=json.loads(l)
  if z.get('kind')=='seat':s=z;fields.update(z)
  if z.get('kind')=='tiles':tiles.extend((x['x'],x['y'],x['t'],x.get('ct','')) for x in z.get('plots',[]))
  if z.get('kind')=='state':break
 h=hashlib.sha256(json.dumps(sorted(tiles)).encode()).hexdigest();starts[h].append(k)
 key=(s.get('game_seed'),s.get('map_seed'))
 ids[key].append(k);maps[key[1]].append(k)
 records[k]=dict(tag=k,label=q['label'],tape=q['source'],game_seed=key[0],map_seed=key[1],opening=h,level=q.get('level','DIFFICULTY_DEITY'),lane=q['lane'])
print(len(a),'games, distinct seed pairs',len(ids),len(maps),'maps,',len(starts),'openings')
for b in [ids,maps,starts]:
 print('repeats',[(k,len(x),x[:2])for k,x in b.items()if len(x)>1][:2])
print([k for k in fields if 'commit' in k or 'gene' in k or 'build' in k])
json.dump(records,open('tapes.json','w'),indent=1)
