from live_events import *
import csv
def register():
 x={r['tag']:r for r in csv.DictReader((d/'evidence/wide.csv').open())}
 paths={}
 rows={}
 for g in json.loads((d/'rows.json').read_bytes()):
  tag=g['key']
  if tag not in x:continue
  w=x[tag]
  if w['lane']!='science'or w['mods']!='0'or w['clock']!='250'or w['role_enabled']!='1'or w['speed']!='GAMESPEED_ONLINE':continue
  q=json.loads((d/'live'/ls.last_segment(g)['tag']).read_bytes())
  if(q.get('launch_marks')or{}).get('launches_completed')!=4:continue
  segments=sorted({r['tag'] for r in g['runs']}|{tag},key=ls.segment)
  rows[tag]=dict(segments=segments,own=int(w['own']),mask=w['mask'],leader=g['row']['leader'],outcome=w['outcome'],last_launch=q['launch_marks'].get('last_launch_turn'))
  for p in segments:paths[f'runs/{p}/events.jsonl.gz']=tag
 assert len(rows)==66
 target=d/'market'
 target.mkdir(exist_ok=True)
 files=sp.check_output(['git','ls-tree','-r',ref,'--','runs'],text=True)
 items={p:v.split()[2] for l in files.splitlines() for v,p in [l.split('\t',1)] if p in paths}
 assert set(items)==set(paths),set(paths)-set(items)
 oids=sorted(set(items.values()))
 def missing():
  data=sp.check_output(['git','cat-file','--batch-check'],env=dict(os.environ,GIT_NO_LAZY_FETCH='1'),input=''.join(oid+'\n' for oid in oids),text=True)
  return [oid for oid,l in zip(oids,data.splitlines(),strict=True) if l.endswith(' missing')]
 need=missing()
 print(len(rows),'games',len(items),'events',len(need),'need cache',flush=True)
 for i in range(0,len(need),18):
  sp.run(['git','fetch','--quiet','--no-tags','--no-write-fetch-head','--no-recurse-submodules','--filter=blob:none','origin','--stdin'],text=True,input=''.join(x+'\n' for x in need[i:i+18]),check=True)
  print(i+len(need[i:i+18]),'cached',flush=True)
 assert not missing()
 for r in rows.values():
  r['blobs']=[items['runs/'+p+'/events.jsonl.gz']for p in r['segments']]
 (target/'games.json').write_text(json.dumps(rows,sort_keys=True,indent=1)+'\n')
if __name__=='__main__':register()
