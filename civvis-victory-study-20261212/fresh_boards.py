from package_study import *
import random
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(out))
import replay_boards as n
c=Path(os.environ['C'])
assert (c/'ready').read_text().strip()==c.name
n.brain=c/'decider';n.arm_root=c/'arms'
n.sha_cache=full(n.brain);n.output=c/'native'
n.output.mkdir(exist_ok=True)
n.env['CIVVIS_COMMIT']=c.name
n.comparison=read(c/('stock' if (c/'stock').is_dir() else 'confirm')/'protocol.json')['design']
assert n.comparison['source']==c.name
targets=[v for v in read(d/'board-selection.json') if v['lane'] in n.comparison['variants']]
random.Random(121888).shuffle(targets)
with ThreadPoolExecutor(max_workers=2)as pool:list(pool.map(n.run,targets))
rows=[]
for t in targets:
 q=read(n.output/(t['tag']+'.json'))
 assert q[-1]['done']
 for r in q:
  assert r['source']==t and r['build']==n.sha_cache
  assert set(n.get_profiles(t['lane']))==set(r['profile'])-{'repeat'}
  for name in r['profile']:
   w=n.board_row(r,name)
   if name in ('base','repeat'):assert not w['changed']and not w['reordered_only']
   rows.append(w)
prefix='confirm' if n.comparison['role']=='primary' else n.comparison['role']
dump_csv(out/(prefix+'-boards.csv'),rows)
dump_json(out/(prefix+'-decider.json'),dict(commit=c.name,sha256=n.sha_cache,profile="release"))
n.verify(targets)
