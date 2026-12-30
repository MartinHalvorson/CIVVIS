from pathlib import Path
import os,hashlib,json,collections,sys
import live_status as ls
L=Path(os.environ['LAB']);ref='d61d3dff'
prior=json.load(open(L/'cases.json'))
used={ls.game_key({'tag':k}) for k,v in prior.items() if v['label']!='recent'}
rows=[q['row'] for q in ls.games(ls.parse_rows((L/'ledger.jsonl').read_text())) if str(q['launched'])>='2026-12-23' and ls.benchmark_setup(q['row']) and q['key'] not in used and q['row']['tag']==q['key']]
by={r['tag']:r for r in rows if r.get('target')}
print(len(rows),len(by),collections.Counter(r['difficulty']for r in rows))
folder=L/'recent';folder.mkdir(exist_ok=True)
paths=['runs/'+k+'/events.jsonl.gz' for k in by]
if 'fetch' in sys.argv:print('fetched',ls.top_up(Path.cwd(),ref,paths,timeout=150))
done=[]
for path,blob in ls.tree_blobs(Path.cwd(),ref,paths):
 tag=path.split('/')[1];r=by[tag];f=folder/(r['target']+'--'+tag+'.gz')
 if not f.exists():f.write_bytes(blob)
 h=hashlib.sha256(blob).hexdigest();assert hashlib.sha256(f.read_bytes()).hexdigest()==h
 prior[tag]=dict(tag=tag,label='recent',lane=r['target'],file=str(f),source=h,level=r['difficulty'])
 done.append(r['difficulty'])
print('available',len(done),collections.Counter(done))
json.dump(prior,open(L/'cases.json','w'),indent=1)
