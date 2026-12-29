from pairs import LAB,digest
from live_decisions import replay,orders_of,live_genes
from pathlib import Path
import json,sys,subprocess,gzip,tempfile,re,os
label=sys.argv[1];d=LAB/'history-replay';w=d/label
def read(p):return json.loads(p.read_text())
cases=read(w/'comparison.json')['diffs']
if label.startswith('guard'):
 tag='civvis-t12-20261229T012213Z'
 before,after=[read(w/(tag+'-'+str(i)+'.json'))['game']['decisions'] for i in (0,1)]
 for n,(t,f,a) in enumerate(before):
  if 69<=t<=70 and not any(c['tag']==tag and c['frame_index']==n for c in cases):
   moves=lambda k:[x for x in k if x[0]=='unit' and x[2]=='1900550']
   cases.append(dict(tag=tag,frame_index=n,turn=t,frame=f,old=moves(a),new=moves(after[n][2])))
for tag in sorted(set(c['tag'] for c in cases)):
 changes=[c for c in cases if c['tag']==tag]
 if os.getenv('CASE') and os.getenv('CASE') not in tag:continue
 idx={c['frame_index'] for c in changes}
 for i in [0,1]:
  run=read(w/f'{tag}-{i}.json');a=run['game'];lane=a['lane'];log=LAB/'plots-logs'/(lane+'--'+tag+'.gz')
  exe=(LAB/(label+'-pre') if i==0 else Path.cwd()).resolve()/'target/ci/civvis_orders'
  assert digest(exe)==run['inputs']['exe'] and digest(log)==run['inputs']['sha256']
  dst=w/(tag+f'-trace{i}.json')
  if dst.exists():continue
  with tempfile.TemporaryDirectory(dir=LAB) as tmp:
   cmd=[str(exe),'--mirror',tmp,'--serve','--fresh-board','--victory',lane,'--explain']
   for gene in run['inputs']['forces']:cmd+=['--with',gene]
   path=Path(tmp)/'lines';path.touch()
   with gzip.open(log) as stream,(Path(tmp)/'events.jsonl').open('wb') as events,path.open('w') as msg,path.open('r') as why,subprocess.Popen(cmd,text=True,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=msg) as proc:
    n=0;traces=[];genome=None;tiles={}
    for line in stream:
     events.write(line)
     if b'"kind": "tiles"' in line or b'"kind":"tiles"' in line:
      b=json.loads(line);tiles.update({(r['x'],r['y']):[b.get('turn'),r] for r in b['plots']})
     if b'"kind": "state"' not in line and b'"kind":"state"' not in line:continue
     s=json.loads(line);events.flush();proc.stdin.write(str(s['turn'])+'\n');proc.stdin.flush()
     r=json.loads(proc.stdout.readline());answers=why.read().splitlines()
     if not genome:genome=next((json.loads(u) for u in answers if u.startswith('{') and '"treatments"' in u),None)
     assert a['decisions'][n]==[s['turn'],s.get('frame',0) or 0,orders_of(r)],(n,s['turn'])
     if n in idx:
      row=next(k for k in changes if k['frame_index']==n)
      ids={int(action[2]) for action in row['new']+row['old'] if action[0]=='unit'}
      marks={(int(t[3]),int(t[4])) for t in row['new']+row['old'] if t[0]=='buy_plot' and t[3]!='None' and t[4]!='None'}
      units=[q for q in s['units'] if q['id'] in ids]
      marks.update((u['x'],u['y']) for u in units)
      marks.update(pos for pos,(t,q) in tiles.items() if q.get('o')==0 and q.get('p') and q.get('r') and q.get('im'))
      traces.append(dict(row=row,units=units,tiles=[tiles[p] for p in marks if p in tiles],why=[x for x in answers if x.startswith(('[why]','POST ','GUARD '))],proposals=r.get('orders')))
     n+=1
     if n>max(idx):break
    proc.stdin.close(); proc.wait(timeout=30);assert proc.returncode==0 and genome
   dst.write_text(json.dumps(dict(game=tag,arm=i,traces=traces,genome=genome,source=run['inputs']),indent=1))
   print(tag,i,n,'same as replay,',len(traces),'traced')
