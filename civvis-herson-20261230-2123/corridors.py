from danger import *
import collections as C
if not Path('positions').is_dir():Path('positions').mkdir()
for q in json.load(open('cases.json')):
 out=Path('positions',q['tag']+'.json')
 if out.exists():continue
 todo=C.defaultdict(list)
 for x in hs:
  if x['tag']==q['tag']: todo[(x['t'],x['f'])].append(x)
 snaps={}
 for l in gzip.open(q['file']):
  if b'"kind": "state"'in l or b'"kind":"state"'in l:
   v=json.loads(l);t=v['turn'];f=v.get('frame')
   if t>99 or not todo:break
   if (t,f)in todo:
    for x in todo.pop((t,f)):
     s=extract(v,x,width)
     assert s['own']==x['origin']
     snaps[str(t)+'-'+str(x['uid'])]=s
  elif b'"width"'in l:width=json.loads(l)['width']
 assert not todo
 out.write_text(json.dumps(snaps))
print(len(list(Path('positions').glob('*.json'))))
