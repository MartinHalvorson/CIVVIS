import io, gzip,os,sys,subprocess as sp,json
from pathlib import Path
d=Path(os.environ['D'])
for tag in sys.argv[1:]:
 h=json.loads((d/'event_paths.json').read_bytes())[f'runs/{tag}/events.jsonl.gz'][1]
 f=sp.Popen(['git','cat-file','blob',h],stdout=sp.PIPE,env=dict(os.environ,GIT_NO_LAZY_FETCH='1'))
 with gzip.GzipFile(fileobj=f.stdout)as raw:
  for b in raw:
   if b'"state"'not in b: continue
   x=json.loads(b)
   if x.get("kind")!='state'or x.get("turn")!=155:continue
   def view(q):return {k:v for k,v in q.items()if any(s in k for s in ('cultur','touris','domestic','visitor','victory','science_project'))}
   print(tag,view(x),view(x['rivals'][0]),flush=True)
   f.stdout.close();break
 f.wait()
