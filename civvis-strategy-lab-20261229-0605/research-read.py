from pathlib import Path
import json,os,tempfile,subprocess,hashlib,collections as C,statistics as st,sys
from live_decisions import live_genes
l=Path(os.environ['LAB']);cohort=json.load(open(l/'science-finish.json'));tags=live_genes('science');flag='chemistry-before-the-rocket'
def run(q,t,enabled):
 exe=l/'feud-pre/target/ci/civvis_orders'
 cmd=[str(exe),'--mirror',str(q),'--turn',str(t),'--victory','science','--explain']
 for gene in tags+([flag] if enabled else []):cmd+=['--with',gene]
 r=subprocess.run(cmd,capture_output=True,text=True,check=True,timeout=90);g=json.loads(r.stderr.splitlines()[0]);v=json.loads(r.stdout)
 assert (flag in g['treatments'])==enabled
 why=[s for s in r.stderr.splitlines() if 'Research/' in s or 'Tech/' in s]
 items=[z for z in v['orders'] if str(z['kind']).lower()=='research']
 return dict(genome=g,why=why,orders=items,decisions=v['orders'])
def group(b):
 links={x['t']:set(x['requires']) for x in b.get('research_tree',[]) if 'requires' in x}
 def anc(tag,stack=None):
  stack=stack or set()
  if tag not in stack:
   stack.add(tag)
   for p in links.get(tag,[]):anc(p,stack)
  return stack
 return {k:anc(k) for k in ('TECH_CHEMISTRY','TECH_INDUSTRIALIZATION','TECH_ROCKETRY')}
def main():
 out=l/'research-prefixes';out.mkdir(exist_ok=True);rows=[]
 with tempfile.TemporaryDirectory(dir=l) as tmp:
  d=Path(tmp)
  for c in cohort:
   if not c['education']:continue
   tag=c['tag'];data=(l/'replay'/tag/'events.jsonl')
   raw=bytearray();seen=set();n=0
   for line in data.open('rb'):
    raw.extend(line)
    if b'"kind":"state"' not in line and b'"kind": "state"' not in line:continue
    b=json.loads(line);t=b['turn']
    if t in seen:continue
    seen.add(t)
    if t>=min(c['chemistry'] or 161,c['rocketry'] or 161) or t>160:break
    if t<c['education'] or b.get('terminal_snapshot') or b.get('research'):continue
    f=out/(tag+f'-{t}.json')
    if not f.exists():
     (d/'events.jsonl').write_bytes(raw);z=group(b)
     both={}
     for arm in ([False,True] if len(rows)%2 else [True,False]):both[arm]=run(d,t,arm)
     a,y=both[False],both[True]
     assert set(a['genome']['treatments'])^set(y['genome']['treatments'])=={flag}
     old,new=[(w['orders'] or [{}])[0].get('verb') for w in [a,y]]
     def classes(p):return [k[5:] for k,u in z.items() if p in u]
     row=dict(tag=tag,t=t,frame=b.get('frame'),old=old,new=new,old_class=classes(old),new_class=classes(new),host_tree=len(z['TECH_ROCKETRY'])>1,old_why=a['why'],new_why=y['why'],hostiles=len(b['hostiles']),univ=c['university'] and t>=c['university'],industry=c['industrialization'] and t>=c['industrialization'])
     f.write_text(json.dumps(dict(summary=row,sha256=hashlib.sha256(raw).hexdigest(),base=a,changed=y)))
    r=json.load(f.open())['summary'];rows.append(r);n+=1
   print(tag,n,'decisions',sum(r['old']!=r['new'] for r in rows if r['tag']==tag),'changed')
 (out/'summary.json').write_text(json.dumps(rows,indent=1)+'\n')
 print('total',len(rows),'choices',sum(bool(x['old']) for x in rows),'differ',sum(x['old']!=x['new'] for x in rows),'tree',sum(x['host_tree'] for x in rows))
if __name__=='__main__':main()
