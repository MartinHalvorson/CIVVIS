from native import *
def source(tag):
 path=d/'event_paths.json'
 cases=json.loads(path.read_bytes())
 h=cases.get('runs/'+tag+'/events.jsonl.gz')
 if h:return h[1]
 j=json.loads((d/'market/games.json').read_bytes())
 return next(h for v in j.values()for s,h in zip(v['segments'],v['blobs'])if s==tag)
def slim(r):
 return {k:r.get(k)for k in ('kind','verb','pos','subject')}
def test(tag,start,end,names):
 dest=d/'market'/'decisions'/brain.name
 dest.mkdir(parents=True,exist_ok=True)
 b=sp.check_output(['git','cat-file','blob',source(tag)],env=dict(env,GIT_NO_LAZY_FETCH='1'))
 with tempfile.TemporaryDirectory(dir=d)as tmp:
  directory=Path(tmp)
  with (directory/'events.jsonl').open('wb')as out:
   seen=set()
   for i,line in enumerate(gzip.GzipFile(fileobj=io.BytesIO(b)),1):
    out.write(line)
    q=row(line)
    if q is None or q['turn']in seen:continue
    t=q['turn']
    if t>end:break
    if t<start:continue
    seen.add(t)
    out.flush()
    for name in names:
     f=dest/(tag+'-'+str(t)+'-'+name+'.json')
     if not f.exists():
      u=orders(directory,t,'science',name)
      f.write_text(canon(dict(line=i,q=u)))
     u=json.loads(f.read_bytes())['q']
     view=[r for r in u['orders']if r['kind']in ('buy','sell')or any(s in str(r)for s in ('LASER','laser','coal','COAL','ALUMINUM'))]
     print(tag,t,name,len(view),str(list(map(slim,view)))[:429],flush=True)
if __name__=='__main__':test(sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),sys.argv[4:])
