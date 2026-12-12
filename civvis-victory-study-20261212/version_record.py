from package_study import *
import shutil
def record(c):
 flags=read(c/'flag-audit.json')
 old=read(d/'flag-audit.json')
 summary={'commit':c.name,'probe':full(c/'flags'),'deployment_genes':len(read(c/'source/docs/gene_ledger.json')['rules']['deployment_genome'])}
 for lane in ['science','culture']:
  src=c/'arms'/lane/'base'
  dst=out/'arms'/c.name/lane/'base'
  dst.mkdir(parents=True,exist_ok=True)
  for f in src.glob('*'):
   if f.name not in ('arm.json','with.txt','without.txt'):continue
   p=dst/f.name
   if p.exists():
    if f.suffix=='.json':assert read(p)==read(f)
    else:assert p.read_bytes()==f.read_bytes()
   else:shutil.copyfile(f,p)
  report=set(read(dst/'arm.json')['active'])
  probe=flags[lane]['base']
  active=set(probe['on'])
  assert report-set(probe['report_only'])|set(probe['extra'])==active
  pre=set(read(d/'arms'/lane/'pre/arm.json')['active'])
  post=set(read(d/'arms'/lane/'post/arm.json')['active'])
  cut=pre-post
  baseline=set(old[lane]['base']['on'])
  desc=dict(report=len(report),on=len(active),returned=len(cut&active),reported_only=probe['report_only'],
          extra=probe['extra'],enabled=sorted(active-baseline),disabled=sorted(baseline-active))
  print(lane,desc['on'],desc['returned'],len(desc['enabled']),len(desc['disabled']))
  summary[lane]=desc
 dump_json(out/'arms'/c.name/'change.json',summary)
if __name__=='__main__':
 for arg in sys.argv[1:]:record(next((d/'refresh').glob(arg+'*')))
