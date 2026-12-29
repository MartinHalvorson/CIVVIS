from pathlib import Path
from live_decisions import live_genes,orders_of
from repairs_native import xy,dis
import os,json,sys,tempfile,subprocess,collections as C,hashlib
l=Path(os.environ['LAB']);root=l/'mine-probe';root.mkdir(exist_ok=True)
exe=Path(sys.argv[1]).resolve();gras=live_genes('science')
h=hashlib.sha256(exe.read_bytes()).hexdigest()
ms=[r for r in json.load((l/'boost-timing.json').open()) if r['tech']=='apprenticeship' and r['target']=='science' and r['end'] and not r['boost']]
windows=[]
for m in ms:
 tag=m['tag'];a=l/'replay'/tag/'events.jsonl';raw=bytearray();plots={};mines={};acts=[];seen=set()
 with tempfile.TemporaryDirectory(dir=l) as tmp:
  for line in a.open('rb'):
   raw.extend(line)
   if not any(b in line for b in [b'"tiles"',b'"state"',b'"improved"']):continue
   v=json.loads(line);t=v.get('turn',0);k=v.get('kind')
   if t>m['end']:break
   if k=='improved':
    act=[t,v['im'],xy(v)];acts.append(act)
    if v['im']=='IMPROVEMENT_MINE':mines[xy(v)]=t
   if k=='tiles':
    w=v['width']
    for q in v['plots']:
     if q.get('vis') and q.get('o')==0:plots[xy(q)]=q
     else:plots.pop(xy(q),None)
   if k!='state' or t<m['path'] or t>=m['end'] or t in seen:continue
   seen.add(t)
   builders=[u for u in v['units'] if u['kind']=='UNIT_BUILDER' and u.get('build_charges',0)>0 and u.get('moves',0)>0]
   if not builders:continue
   out=root/f'{tag}-{t}.json';sha=hashlib.sha256(raw).hexdigest()
   if out.exists():
    a0=json.loads(out.read_text());assert a0['exe']==h and a0['sha']==sha
   else:
    (Path(tmp)/'events.jsonl').write_bytes(raw)
    def run(extra):
     cmd=[str(exe),'--mirror',tmp,'--turn',str(t),'--victory','science',*extra]
     for x in gras:cmd+=['--with',x]
     f=subprocess.run(cmd,capture_output=True,text=True,check=True,timeout=60)
     return json.loads(f.stdout)
    j=run(['--explain-builders','--builder-strategy','science']);assert j['turn']==t and j['frame']==v.get('frame')
    o=run(['--explain'])
    a0=dict(tag=tag,t=t,exe=h,sha=sha,tech=m['end'],available=m['unlock'],builders=builders,mines=list(mines.items()),history=acts,plots=list(plots.values()),orders=orders_of(o),jobs=j,w=w,hostiles=v.get('hostiles',[]),research=v['research'] if 'research' in v else None)
    out.write_text(json.dumps(a0))
   windows.append(out.name)
 (root/f'{tag}-acts.json').write_text(json.dumps(acts))
 print(tag,'windows',len(seen),'charged',len([x for x in windows if x.startswith(tag)]),'mines when done',len(mines))
(root/'windows.json').write_text(json.dumps(windows))
