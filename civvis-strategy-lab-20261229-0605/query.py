"""Fresh decisions from the same prefix of the same event log, preserving the seat's lane additions."""
from pathlib import Path
import os,sys,json,hashlib,subprocess,statistics,time
from live_decisions import live_genes
lab=Path(os.environ['LAB'])
def digest(p):
 with open(p,'rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def replay(binary,case,arm,tags,serial):
 root=lab/'queries'/case['tag']/('t%d'%case['turn'])
 data=root/'events.jsonl'
 assert data.stat().st_size==case['bytes'] and digest(data)==case['sha256']
 cmd=[str(binary),'--mirror',str(root),'--turn',str(case['turn']),'--victory','science','--explain']
 for t in tags:cmd+=['--with',t]
 start=time.monotonic()
 proc=subprocess.run(cmd,capture_output=True,text=True,timeout=180)
 if proc.returncode:
  print('error',proc.returncode,proc.stderr[-460:]);sys.exit(1)
 genome=json.loads(proc.stderr.splitlines()[0]);payload=json.loads(proc.stdout)
 assert not str(payload.get('note')).lower().startswith('no board') and payload.get('orders') is not None
 stamp={'arm':arm,'argv':cmd,'exit':proc.returncode,'genome':genome,'payload':payload,'elapsed':time.monotonic()-start}
 if serial==0:stamp['why']=[l for l in proc.stderr.splitlines() if l.startswith('[why]') and ('Research/Decision' in l or 'Policies/Decision' in l)]
 return stamp
def main():
 binary=Path(sys.argv[1]).resolve(); gene=sys.argv[2]; label=sys.argv[3]
 other=Path(sys.argv[4]).resolve() if len(sys.argv)>4 else None
 genes=live_genes('science')
 out=lab/label;out.mkdir(exist_ok=True)
 cases=json.loads((lab/'queries'/'cases.json').read_text())
 rows=[];changes=0;ctimes=[]
 for n,c in enumerate(cases):
  rec=[]
  for arm in (['on','off'] if n%2 else ['off','on']):
   rec.append(replay(binary,c,arm,genes+([gene] if arm=='on' else []),0))
  rec.sort(key=lambda a:a['arm'])
  off,on=rec;g0=off['genome'].copy();g1=on['genome'].copy()
  for k in ['forced','treatments']:
   a=set(g0.pop(k));b=set(g1.pop(k))
   assert b-a=={gene} and not a-b,(k,b-a,a-b)
  assert g0==g1
  if other:
   old=replay(other,c,'before',genes,0)
   assert old['payload']==off['payload'] and old['why']==off['why'],(c,old['why'],off['why'])
  def sig(r):return [(a.get('kind'),a.get('verb'),a.get('subject')) for a in r['payload']['orders'] if a.get('kind') in ['civic','policy_deck','policies','policy']]
  change=off['payload']['orders']!=on['payload']['orders'];changes+=change
  rows.append({'complete':True,**c,'reads':[{'complete':True,'bytes':c['bytes'],'sha256':c['sha256'],'arms':rec}]})
  print(c['tag'],c['purpose'],c['turn'],change,str(sig(off))[:147],'->',str(sig(on))[:147])
  (out/('%03d.json'%n)).write_text(json.dumps(rows[-1],indent=1))
  ctimes.append(on['elapsed']/off['elapsed'])
 print('n',len(rows),'changes',changes,'median ratio',statistics.median(ctimes),'binary',digest(binary))
if __name__=='__main__':main()
