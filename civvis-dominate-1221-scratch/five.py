import json,glob,collections
def load(t):
    d=glob.glob('logs/*'+t+'Z')[0]
    for l in open(d+'/events.jsonl',errors='replace'): yield l
def states(t):
    seen=set()
    for l in load(t):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn'] in seen: continue
        seen.add(e['turn']); yield e
if __name__=="__main__":
  for name,t in (('ELEANOR','121758'),('JADWIGA','103440'),('KUBLAI','165539'),('LAUTARO','130308'),('CYRUS','212600')):
      s=list(states(t)); e=s[-1]
      print(name,'turns',len(s),'last',e['turn'],'cities',len(e['cities']))
      if name in('ELEANOR',):
          print(sorted(k for k in e if 'work' in k.lower() or 'loyal' in k.lower()), sorted(k for k in e['cities'][0] if 'work' in k.lower() or 'loyal' in k.lower()))
          r=e['rivals'][0]; print(sorted(r)[:80])
      if name=='KUBLAI':
          print(sorted(k for k in e if 'boost' in k.lower() or 'post' in k.lower() or 'route' in k.lower()))
          print(collections.Counter(json.loads(l).get('kind') for l in load(t) if 'rading_post' in l or 'RADING_POST' in l or 'radingPost' in l))
